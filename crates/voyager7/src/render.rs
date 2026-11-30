use crate::{platform, screen::Screen};
use alloc::{format, rc::Rc, string::String, vec, vec::Vec};
use v7_core::{
    Cell, Column, ColumnCount, DisplayScale, Geometry, GridSize, LogicalPx, Row, RowCount,
    ViewportOrigin,
};
use v7_gpu_d3d11::{ATLAS_SIZE, Instance, Renderer};
use v7_text::bidi::{Base, BaseSetting, Classes, classify, paragraph_base};
use v7_text::{Attrs, Bitmap, BitmapFormat, Engine, Family, Glyph, GlyphRun};
mod icons;
mod nostalgia;
/// Where a pane's grid sits: `window-padding-x`/`-y` in physical pixels,
/// `window-padding-balance`, and the pane it is balanced in (0 x 0 when not
/// known yet: the explicit padding).
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub padding: v7_core::window_config::Padding,
    pub balance: v7_core::window_config::Balance,
    pub pane: (u32, u32),
    /// The window's DPI (ADR 0020): cells and padding are measured at it.
    pub dpi: u16,
}
impl Place {
    /// `settings`' padding at the window's `dpi`, for a pane of `pane` pixels.
    pub(super) fn new(settings: &crate::settings::Settings, pane: (u32, u32), dpi: u16) -> Self {
        Self {
            padding: padding(settings, dpi),
            balance: settings.window.balance,
            pane,
            dpi,
        }
    }
}
/// `background-opacity` (f32 bits) and `background-opacity-cells` for every
/// frame: one configuration per process.
static OPACITY: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0x3f80_0000);
static OPACITY_CELLS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// `window-padding-color`: 0 background, 1 extend, 2 extend-always.
static PADDING_COLOR: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
/// Take `settings`' background opacity for the frames drawn from now on,
/// the renderer's clear and the window's composition.
fn apply_opacity(
    settings: &crate::settings::Settings,
    renderer: &Renderer,
    window: Option<&platform::Window>,
) {
    use core::sync::atomic::Ordering;
    let translucent = window
        .is_some_and(|w| w.set_background_opacity(settings.window.opacity, settings.window.blur));
    // Without composition the window stays opaque, and so do the frames.
    #[allow(clippy::cast_possible_truncation)] // 0..=1.
    let opacity = if translucent {
        settings.window.opacity as f32
    } else {
        1.0
    };
    OPACITY.store(opacity.to_bits(), Ordering::Relaxed);
    OPACITY_CELLS.store(settings.window.opacity_cells, Ordering::Relaxed);
    PADDING_COLOR.store(
        match settings.window.padding_color {
            v7_core::window_config::PaddingColor::Background => 0,
            v7_core::window_config::PaddingColor::Extend => 1,
            v7_core::window_config::PaddingColor::ExtendAlways => 2,
        },
        Ordering::Relaxed,
    );
    renderer
        .clear_alpha
        .set(if translucent { 0.0 } else { 1.0 });
}
/// The background opacity frames use: below 1 only while the window
/// composes translucently.
fn opacity() -> (f32, bool) {
    use core::sync::atomic::Ordering;
    (
        f32::from_bits(OPACITY.load(Ordering::Relaxed)),
        OPACITY_CELLS.load(Ordering::Relaxed),
    )
}
/// The explicit padding in physical pixels at the window's `dpi` (Ghostty's
/// `scaledPadding`).
pub(super) fn padding(
    settings: &crate::settings::Settings,
    dpi: u16,
) -> v7_core::window_config::Padding {
    settings.window.padding(u32::from(dpi).max(1))
}

#[derive(Clone, Copy)]
pub struct Session<'a> {
    pub interaction: &'a v7_core::interaction::Interaction,
    pub sprites: bool,
    pub bidi: bool,
    pub bidi_base: BaseSetting,
    pub shell: Option<&'a str>,
    pub cwd: Option<&'a str>,
    /// A profile's own starting directory, which wins over `cwd` (ADR 0013).
    pub directory: Option<&'a str>,
    pub title: Option<&'a str>,
    /// The profile's tab icon and colour (ADR 0013).
    pub tab_icon: Option<&'a v7_core::profiles::Icon>,
    pub tab_color: Option<[u8; 3]>,
    /// A profile's shell integration, over the configuration's.
    pub integration: Option<&'a v7_core::shell_integration::Integration>,
    /// A profile's own colours (ADR 0016), over the configuration's.
    pub colors: Option<&'a v7_core::colors::Colors>,
    /// The profile a Surface starts from: it re-reads its colours on reload.
    pub profile: Option<&'a str>,
    /// A profile's own `cursor-style` and `cursor-style-blink`.
    pub cursor: Option<&'a v7_core::cursor_config::CursorConfig>,
    /// A profile's own `env` over the configuration's.
    pub env: Option<&'a v7_core::env::Env>,
    /// A profile's own font keys (`font-family`, `font-size`, ...).
    pub font: Option<&'a v7_core::font_config::FontConfig>,

    pub conpty: &'a str,
    /// A console handed over (`--v7-handoff=`, ADR 0014, or the hook's
    /// `--v7-agent=`, ADR 0015), for the first surface created with this
    /// session only.
    pub handoff: Option<&'a str>,
}
impl<'a> Session<'a> {
    /// A session from `settings` that names no command, directory, title or
    /// profile yet.
    #[must_use]
    pub fn new(settings: &'a crate::settings::Settings, sprites: bool) -> Self {
        Self {
            interaction: &settings.interaction,
            sprites,
            bidi: settings.implicit,
            bidi_base: settings.base,
            shell: None,
            cwd: None,
            directory: None,
            title: None,
            tab_icon: None,
            tab_color: None,
            integration: None,
            colors: None,
            profile: None,
            cursor: None,
            env: None,
            font: None,
            conpty: settings.conpty,
            handoff: None,
        }
    }
}

#[allow(clippy::too_many_arguments)] // One initial presentation transaction.
pub fn render(
    mut terminal: v7_vt::Terminal,
    font: &str,
    output: Option<&String>,
    warp: bool,
    smoke: bool,
    start: i64,
    session: Session<'_>,
    settings: Rc<crate::settings::Settings>,
    restore: Option<&v7_core::session::Session>,
) -> Result<(), ()> {
    // The caller's settings: the configuration is read once per start.
    if let Some((window, scene)) = prepare(
        &mut terminal,
        font,
        output,
        warp,
        smoke,
        start,
        session,
        Some(settings),
        None,
    )? {
        tabs::run(window, terminal, scene, session, restore)?;
    }
    Ok(())
}
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn prepare(
    terminal: &mut v7_vt::Terminal,
    font: &str,
    output: Option<&String>,
    warp: bool,
    smoke: bool,
    start: i64,
    session: Session<'_>,
    shared: Option<Rc<crate::settings::Settings>>,
    font_size: Option<v7_core::font_size::FontSize>,
) -> Result<Option<(platform::Window, Presentation)>, ()> {
    let settings = if let Some(settings) = shared {
        settings
    } else {
        Rc::new(crate::settings::Settings::load(&platform::arguments()).map_err(|_| ())?)
    };
    let sprites = session.sprites;
    let mut state = v7_vt::render::RenderState::new().map_err(|_| ())?;
    state.update(terminal).map_err(|_| ())?;
    let mut screen = Screen::capture(&mut state)?;
    // The first surface's profile may have its own font (`surface_fonts`).
    let config = session.font.unwrap_or(&settings.font);
    let (mut engine, fallback) = crate::fonts::configured(&screen, font, config)?;
    let attrs = crate::fonts::attrs(config);
    let font_size = surface_fonts::start_size(
        session.font,
        font_size.unwrap_or_else(|| v7_core::font_size::FontSize::configured(settings.font.size)),
        settings.font.size,
    );
    // `window-decoration = none`: no title bar or borders.
    platform::placement::decorate(
        settings.window.decoration != v7_core::window_config::Decoration::None,
    );
    let placed = platform::next_window_placed();
    // The window opens first: its monitor's DPI sizes the cells (ADR 0020).
    let mut window = if output.is_none() {
        Some(platform::Window::open(smoke, settings.colors.background).map_err(|_| ())?)
    } else {
        None
    };
    let dpi = window
        .as_ref()
        .map_or_else(platform::system_dpi, platform::Window::dpi);
    let _dpi = platform::DpiScope::at(dpi);
    let place = Place::new(&settings, (0, 0), dpi);
    let geometry = geometry_size(&screen, &mut engine, &attrs, pixels(font_size), place)?;
    if cell_pixels(terminal, geometry)? {
        state.update(terminal).map_err(|_| ())?;
        screen = Screen::capture(&mut state)?;
    }
    let (width, height) = v7_core::window_config::client_size(
        (screen.cols, screen.rows),
        cell_size(geometry)?,
        place.padding,
    );
    let mut initial_top = 0;
    if let Some(window) = &mut window {
        initial_top = window.reserve_tab_bar(settings.tab_bar);
        configure_window(window, &settings.bindings, (width, height))?;
        // `window-position-x`/`-y`, unless the window opens under the
        // pointer (a torn-off tab); either way it stays on a monitor.
        window.place(if placed {
            None
        } else {
            settings.window.initial_position()
        });
        crate::profiles::serve(window, &settings);
        // Invalid values and a theme that cannot be found are said at once
        // (ADR 0016); the window opens with them ignored, as in Ghostty.
        let problems = startup_problems(&settings);
        if !problems.is_empty() {
            reload_notice(window, &problems, false);
        }
        if initial_top != 0 {
            if warp {
                window.software_rendering();
            }
            window
                .tabs(
                    &[],
                    settings.tab_bar,
                    &settings.colors,
                    settings.tab_animations,
                )
                .map_err(|_| ())?;
        }
    }
    let mut renderer = Renderer::new(
        window.as_ref().map(platform::Window::render_handle),
        width,
        height,
        warp,
    )
    .map_err(|code| platform::debug(&format!("D3D create {code:08x}\n")))?;
    renderer.log = Some(platform::debug);
    renderer
        .inject_after
        .set(platform::arguments().iter().find_map(|a| {
            a.strip_prefix("--gpu-loss-after=")
                .and_then(|n| n.parse().ok())
        }));
    renderer.sync_interval = 0;
    apply_opacity(&settings, &renderer, window.as_ref());
    initial_focus(window.as_ref(), &mut screen, state.cursor.shape);
    let mut frame = Frame::new(width, height, session.bidi, &screen);
    frame.base_setting = session.bidi_base;
    frame.cursor_opacity = settings.terminal.cursor_opacity;
    frame.build(&screen, geometry, &mut engine, &attrs, sprites)?;
    renderer
        .configure(&frame.atlas, &frame.color_atlas, &frame.instances)
        .map_err(|_| ())?;
    sync_images(&mut renderer, &screen, terminal);
    state.clean().map_err(|_| ())?;
    renderer
        .paint()
        .map_err(|code| platform::debug(&format!("D3D paint {code:08x}\n")))?;
    export(&renderer, &frame, geometry, output, start)?;
    if smoke || output.is_some() {
        verify_cached_frames(
            &mut frame,
            &mut screen,
            geometry,
            &mut engine,
            &attrs,
            sprites,
        )?;
    }
    if let Some(mut window) = window {
        if warp {
            window.software_rendering();
        }
        gpu_notice(&mut window, &renderer, &settings);
        window.presented();
        return Ok(Some((
            window,
            Presentation {
                top: initial_top,
                font_size,
                dpi,
                layer: 0,
                target: (width, height),
                pointer_origin: (0, 0),
                defer_paint: false,
                paint_pending: false,
                settings,
                attrs,
                renderer,
                frame,
                screen,
                geometry,
                state,
                engine,
                fallback,
                blink_epoch: platform::fonts::milliseconds(),
                previewed: None,
                font: session.font.cloned().map(Rc::new),
                shown_font: session.font.cloned().map(Rc::new),
                fonts: Vec::new(),
            },
        )));
    }
    Ok(None)
}
/// What the first notice lists: invalid values, then theme problems.
fn startup_problems(settings: &crate::settings::Settings) -> String {
    format!("{}{}", settings.errors, settings.theme_problems)
}
/// Show the graphics notice the renderer raised; whether it replaced the
/// window's notice. The configuration's errors and theme problems
/// (`startup_problems`) stay in view beside the no-hardware notice.
fn gpu_notice(
    window: &mut platform::Window,
    renderer: &Renderer,
    settings: &crate::settings::Settings,
) -> bool {
    use v7_core::app_state::{self, GpuNotice};
    let strip_notice = window.graphics_software_notice();
    if renderer.software_notice.replace(false) || strip_notice {
        renderer.software_rendering();
        window.software_rendering();
        // A machine with no Direct3D 11 hardware starts in software rendering:
        // nothing was reset, and saying so sends people after a driver fault.
        let reset = renderer.reset.get() || window.graphics_software_reset();
        let notice = if reset {
            GpuNotice::DriverReset
        } else {
            GpuNotice::NoHardware
        };
        // Hiding the notice never changes rendering: software rendering is
        // already selected above. Only a hideable notice reads the file.
        if notice.hideable() {
            let state = state_path().and_then(|(_, path)| platform::read_file(&path).ok());
            if !app_state::shows(notice, state.as_deref()) {
                return false;
            }
        }
        // One notice at a time: the configuration's problems keep theirs,
        // with software rendering as one more line.
        let problems = startup_problems(settings);
        if !reset && !problems.is_empty() {
            let lines = format!(
                "{problems}Software rendering: no Direct3D 11 graphics hardware was found."
            );
            reload_notice(window, &lines, false);
            return true;
        }
        window.config_notice(Some(&platform::Notice {
            heading: if reset {
                "Graphics driver reset"
            } else {
                "Software rendering"
            },
            detail: if reset {
                "Switched to software rendering."
            } else {
                "No Direct3D 11 graphics hardware was found."
            },
            lines: "",
            hint: "",
            open: false,
            hideable: notice.hideable(),
            severity: platform::Severity::Warning,
        }));
        return true;
    }
    false
}
/// `(directory, file)` of the per-user state file under `%LOCALAPPDATA%`,
/// beside the font cache; None without a local profile directory.
fn state_path() -> Option<(String, String)> {
    let root = platform::fonts::environment("LOCALAPPDATA");
    if root.is_empty() {
        return None;
    }
    let directory = format!("{root}\\Voyager7");
    let file = format!("{directory}\\{}", v7_core::app_state::FILE);
    Some((directory, file))
}
/// "Don't show again" on the notice stored under `key` (`app_state`). A
/// failure only means the notice shows again next time.
fn hide_notice(key: &str) {
    let Some((directory, path)) = state_path() else {
        return;
    };
    let previous = platform::read_file(&path).ok();
    let bytes = v7_core::app_state::hide(key, previous.as_deref());
    platform::fonts::create_directory(&directory);
    if let Err(code) = platform::write_file(&path, &bytes) {
        platform::debug(&format!("state: cannot write {path}: {code}\n"));
    }
}
fn configure_window(
    window: &platform::Window,
    bindings: &v7_core::bindings::Bindings,
    size: (u32, u32),
) -> Result<(), ()> {
    window.config_menu(bindings);
    window.set_client_size(size.0, size.1).map_err(|_| ())
}

// Offscreen exports retain the approved cursor appearance. Native first frames
// use the same focus policy as updates, avoiding an immediate corrective frame.
fn initial_focus(window: Option<&platform::Window>, screen: &mut Screen, shape: u32) {
    if let Some(window) = window {
        screen.cursor.shape = cursor_shape(window.focused(), shape);
    }
}

fn verify_cached_frames(
    frame: &mut Frame,
    screen: &mut Screen,
    geometry: Geometry,
    engine: &mut Engine,
    attrs: &Attrs<'_>,
    sprites: bool,
) -> Result<(), ()> {
    screen.dirty.fill(true);
    let before = platform::allocation_count();
    frame.build(screen, geometry, engine, attrs, sprites)?;
    assert_eq!(platform::allocation_count(), before);
    screen.dirty.fill(false);
    let before = platform::allocation_count();
    frame.build(screen, geometry, engine, attrs, sprites)?;
    assert_eq!(platform::allocation_count(), before);
    Ok(())
}
fn export(
    renderer: &Renderer,
    frame: &Frame,
    geometry: Geometry,
    output: Option<&String>,
    start: i64,
) -> Result<(), ()> {
    let (width, height) = (frame.width, frame.height);
    let report = format!(
        "path={} feature-level={:04x} size={}x{} cell={}x{} draw-calls=1 paint-allocations=0 missing-clusters={} color-glyphs={}\n",
        if renderer.warp.get() {
            "WARP"
        } else {
            "hardware"
        },
        renderer.feature_level,
        width,
        height,
        geometry.cell_width_px().0,
        geometry.cell_height_px().0,
        frame.missing_clusters,
        frame.color_glyphs
    );
    let report = format!(
        "{report}shape-size={} baseline={} cache-hits={} cache-misses={}\n",
        frame.shape_size.unwrap_or(0.0),
        geometry
            .glyph_baseline(Cell {
                column: Column(0),
                row: Row(0)
            })
            .y
            .0
            - 4,
        frame.row_cache.hits,
        frame.row_cache.misses
    );
    let report = format!(
        "{}first-frame-us={}\n",
        report,
        platform::fonts::elapsed_us(start)
    );
    let report = format!("{report}{}", frame.statistics());
    platform::debug(&report);
    if let Some(output) = output {
        let allocations = platform::allocation_count();
        for _ in 0..8 {
            renderer.paint().map_err(|_| ())?;
        }
        assert_eq!(platform::allocation_count(), allocations);
        platform::write_file(output, &renderer.bitmap().map_err(|_| ())?).map_err(|_| ())?;
        platform::write_file(&format!("{output}.txt"), report.as_bytes()).map_err(|_| ())?;
    }
    Ok(())
}
fn diagnostic_write(terminal: &mut v7_vt::Terminal, arguments: &[String]) -> Result<(), ()> {
    if let Some(path) = arguments
        .iter()
        .position(|a| a == "--diag-vt")
        .and_then(|i| arguments.get(i + 1))
    {
        terminal.write(&platform::read_file(path).map_err(|_| ())?);
    } else {
        terminal.write(b"diagnostic Surface change\r\n");
    }
    Ok(())
}
fn capture_diagnostic(input: &mut crate::backend::SurfaceInput, arguments: &[String]) {
    if let Some(inspector) = &mut input.inspector
        && let Some(path) = arguments
            .iter()
            .position(|a| a == "--diag-vt")
            .and_then(|i| arguments.get(i + 1))
        && let Ok(bytes) = platform::read_file(path)
    {
        inspector.io.record(v7_core::inspector_view::line(
            v7_core::inspector_view::NOTE,
            &["Diagnostic fixture injected below: decoder test input, not PTY traffic."],
        ));
        inspector.receive(&bytes);
    }
}
struct Presentation {
    top: u32,
    /// The focused split's font size; geometry, frame and atlas follow it.
    font_size: v7_core::font_size::FontSize,
    /// The window's DPI the geometry was measured at (ADR 0020).
    dpi: u16,
    /// The renderer layer of the shown drawing (one per visible split).
    layer: usize,
    /// The renderer target's size: the terminal area.
    target: (u32, u32),
    /// The focused split's pane origin: `Window::pointer` is in
    /// terminal-area pixels, this drawing in its pane's.
    pointer_origin: (i32, i32),
    /// Several splits present before one paint.
    defer_paint: bool,
    paint_pending: bool,
    settings: Rc<crate::settings::Settings>,
    attrs: Attrs<'static>,
    renderer: Renderer,
    frame: Frame,
    screen: Screen,
    geometry: Geometry,
    state: v7_vt::render::RenderState,
    engine: Engine,
    fallback: crate::fonts::Fallback,
    /// The link target the preview shows (`link-previews`), if any.
    previewed: Option<String>,
    /// The font `engine`, `attrs` and `fallback` are for, and the shown
    /// drawing's font (`surface_fonts`).
    font: surface_fonts::SurfaceFont,
    shown_font: surface_fonts::SurfaceFont,
    /// Engines of the window's other fonts.
    fonts: Vec<surface_fonts::FontSlot>,
    /// When the focused cursor's blink last restarted visible (typing,
    /// focus), in `platform::fonts::milliseconds`.
    blink_epoch: u64,
}
#[path = "actions.rs"]
mod actions;
#[path = "host_crash.rs"]
mod host_crash;
#[path = "mark.rs"]
mod mark;
#[path = "splits.rs"]
mod splits;
#[path = "surface_fonts.rs"]
mod surface_fonts;
#[path = "tabs.rs"]
mod tabs;
pub use tabs::session_state::first as restored_first;
#[path = "thumbnails.rs"]
mod thumbnails;
impl Presentation {
    /// Show a surface's search highlights from the next frame on.
    fn search_highlights(&mut self, cells: &[u8]) {
        self.frame.set_highlights(cells, &self.screen);
    }
    fn refresh_inspector(
        &mut self,
        window: &platform::Window,
        terminal: &v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
    ) {
        let Some(inspector) = &mut input.inspector else {
            return;
        };
        let (panel, paused, clear) = window.inspector_controls();
        inspector.keys.paused = paused;
        inspector.io.paused = paused;
        inspector.raw.paused = paused;
        if inspector.clear != clear {
            inspector.clear = clear;
            inspector.keys.clear();
            inspector.io.clear();
            inspector.raw.clear();
        }
        if platform::fonts::elapsed_us(inspector.refresh) < 100_000 {
            return;
        }
        inspector.refresh = platform::fonts::ticks();
        let text = match panel {
            0 => crate::inspector::Inspector::screen(terminal, &self.state, self.geometry, window),
            1 => crate::inspector::Inspector::backend(input.backend.as_ref()),
            2 => crate::inspector::Inspector::modes(terminal),
            3 => inspector.keyboard(),
            5 => self.inspector_cell(terminal, inspector),
            6 => crate::inspector::Inspector::surface(
                self.geometry,
                window,
                self.font_size.points,
                inspector,
            ),
            _ => inspector.transport(),
        };
        if inspector.last != text {
            window.inspector_update(&text);
            inspector.last = text;
        }
    }
    fn inspector_cell(
        &mut self,
        terminal: &v7_vt::Terminal,
        inspector: &mut crate::inspector::Inspector,
    ) -> String {
        let Some(c) = inspector.picked else {
            return crate::inspector::no_cell(
                "Click a cell in the terminal to inspect it. While the Inspector is open, clicks pick cells instead of selecting text.",
            );
        };
        let Ok(report) = terminal.inspector_cell(c.column.0, c.row.0) else {
            return crate::inspector::no_cell("This cell is no longer on screen.");
        };
        let Some(cell) = self
            .screen
            .cells
            .get(usize::from(c.row.0) * usize::from(self.screen.cols) + usize::from(c.column.0))
        else {
            return crate::inspector::no_cell("This cell is no longer on screen.");
        };
        if inspector.font_key != cell.text {
            inspector.font_key.clone_from(&cell.text);
            inspector.font_info =
                crate::fonts::inspector_face(&cell.text, &mut self.engine, &self.attrs);
        }
        inspector.cell(c, &report, (cell.foreground, cell.background))
    }
    /// The variables a new surface's shell gets: `env` (its profile's, else
    /// the configuration's) and `TERM` when `term` names one.
    fn spawn_env(&self, session: Session<'_>, window: &platform::Window) -> v7_core::env::Env {
        let mut env = session.env.unwrap_or(&self.settings.env).clone();
        if let Some(term) = &self.settings.terminal.term {
            env.set(&format!("TERM={term}"));
        }
        // Ghostty's quick terminal programs see GHOSTTY_QUICK_TERMINAL=1 (ADR 0021).
        if window.quick().is_some() {
            env.set("GHOSTTY_QUICK_TERMINAL=1");
        }
        env
    }
    /// A new surface's terminal: scrollback limits for a shell, the
    /// configured or profile cursor, and kitty images.
    fn configure_terminal(
        &self,
        terminal: &mut v7_vt::Terminal,
        session: Session<'_>,
        handoff: bool,
    ) -> Result<(), ()> {
        if session.shell.is_some() || handoff {
            let limits = self.settings.scrollback;
            terminal
                .set_scrollback_limits(limits.bytes, limits.lines)
                .map_err(|_| ())?;
        }
        let cursor = session.cursor.unwrap_or(&self.settings.cursor);
        terminal
            .set_default_cursor(cursor.style.ffi(), cursor.default_blink())
            .map_err(|_| ())?;
        let options = &self.settings.terminal;
        terminal
            .set_reports(
                options.title_report,
                options.checksum_report,
                options.checksum_extension,
            )
            .map_err(|_| ())?;
        configure_images(terminal, &self.settings)
    }
    /// The Backend and input of Surface `surface`, whose id its program
    /// sees as `VOYAGER7_SURFACE_ID` (Ghostty's `GHOSTTY_SURFACE_ID`).
    fn surface_input(
        &self,
        window: &platform::Window,
        terminal: &mut v7_vt::Terminal,
        session: Session<'_>,
        surface: u64,
    ) -> Result<(crate::backend::SurfaceInput, crate::mouse::Input), ()> {
        let handoff = session
            .handoff
            .and_then(v7_core::default_terminal::Console::parse);
        // A received console already runs its program: no shell integration.
        let session = if handoff.is_some() {
            Session {
                shell: None,
                ..session
            }
        } else {
            session
        };
        self.configure_terminal(terminal, session, handoff.is_some())?;
        let integration = session.integration.unwrap_or(&self.settings.integration);
        let program = platform::ipc::executable_path().unwrap_or_default();
        let plan = session.shell.map(|shell| {
            integration.plan_with(shell, &platform::fonts::environment("PROMPT"), &program)
        });
        terminal.cmd_directory.enabled = plan.as_ref().is_some_and(|p| p.1.is_some());
        let (cols, rows) = terminal.size().map_err(|_| ())?;
        let (prompt, command) = launch_parts(session.shell, session.conpty, plan.as_ref());
        let id = v7_core::launch::surface_id_text(surface);
        // WSL takes its folder as `--cd`, which also reads `\\wsl$` and Linux paths.
        let directory = session.directory.or(session.cwd);
        let wsl = command.and_then(|s| v7_backend_conpty::wsl::starting_directory(s, directory));
        let (command, directory) = wsl
            .as_deref()
            .map_or((command, directory), |c| (Some(c), None));
        let mut input = platform::ipc::with_prompt(prompt, || {
            platform::ipc::with_variable(v7_core::launch::SURFACE_ID_VARIABLE, Some(&id), || {
                platform::environment::with(&self.spawn_env(session, window), || {
                    platform::ipc::in_directory(directory, || {
                        crate::backend::SurfaceInput::new(
                            window,
                            terminal,
                            cols,
                            rows,
                            command,
                            session.conpty,
                            &self.settings,
                            handoff.as_ref(),
                        )
                    })
                })
            })
        })
        .map_err(|_| ())?
        .map_err(|_| ())?
        .map_err(|_| ())?
        .map_err(|_| ())??;
        install_clipboard(
            terminal,
            window,
            Session {
                interaction: &self.settings.interaction,
                ..session
            },
            self.settings.notifications,
        )?;
        input.settings = self.settings.interaction.clone();
        input.scroll_on_key = self.settings.terminal.scroll_on_key;
        let mut mouse = crate::mouse::Input::new(
            self.settings.interaction.clone(),
            self.settings.notifications,
        )?;
        mouse.click_repeat_ms = self.settings.terminal.click_repeat_ms;
        mouse.font = copy_font(&self.settings);
        Ok((input, mouse))
    }

    /// The cursor cell in surface pixels, where the system caret and the IME
    /// windows (Win+. emoji panel, candidate lists) belong. A hidden cursor
    /// keeps its cell: TUIs that draw their own cursor still place it there.
    fn caret_cell(&self) -> Option<v7_core::PhysicalRect> {
        let cursor = self.screen.cursor;
        if !cursor.positioned || cursor.column >= self.screen.cols || cursor.row >= self.screen.rows
        {
            return None;
        }
        Some(self.geometry.cell_rect(Cell {
            column: Column(self.frame.visual_column(cursor.row, cursor.column)),
            row: Row(cursor.row),
        }))
    }

    /// Milliseconds to the focused cursor's next blink edge; None when it
    /// does not blink now.
    fn blink_due(&self) -> Option<u32> {
        let cursor = self.state.cursor;
        (cursor.blinking && cursor.visible && cursor.positioned).then(|| {
            v7_core::cursor_config::blink_due(
                platform::fonts::milliseconds().saturating_sub(self.blink_epoch),
            )
        })
    }
    fn present_changes(
        &mut self,
        size: (u32, u32),
        terminal: &mut v7_vt::Terminal,
        mouse: &mut crate::mouse::Input,
        session: Session<'_>,
        changed: bool,
        visibility: (bool, bool),
    ) -> Result<u64, ()> {
        let mut builds = 0;
        // Kitty images are measured in cells of this size (ADR 0017).
        let changed = cell_pixels(terminal, self.geometry)? || changed;
        let resized = self.resize(size, terminal, session)?;
        if resized {
            mouse.refresh(terminal, &self.screen)?;
            self.frame.selection = mouse.selection;
            builds += 1;
        }
        let grid = (self.screen.cols, self.screen.rows);
        let bar = mouse.scrollbar.drawing();
        if bar.serial != self.frame.scrollbar.serial {
            self.frame.scrollbar.copy_from(bar);
            self.frame.selection_dirty = true;
        }
        let mut dirty = self.update(terminal, changed, visibility.1, session)?;
        if dirty {
            builds += 1;
        }
        // New images, and every image after a lost device, need textures.
        dirty |= sync_images(&mut self.renderer, &self.screen, terminal);
        if grid != (self.screen.cols, self.screen.rows) {
            // The VT changed its own grid (DECCOLM); re-map the selection as a resize does.
            mouse.refresh(terminal, &self.screen)?;
            self.frame.selection = mouse.selection;
        }
        if dirty || visibility.0 || resized || self.renderer.recovering() {
            if self.defer_paint {
                self.paint_pending = true;
            } else {
                self.paint()?;
            }
        }
        Ok(builds)
    }

    fn action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &mut platform::Window,
        terminal: &mut v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
        mouse: &mut crate::mouse::Input,
        session: Session<'_>,
    ) {
        use v7_core::bindings::Action;
        let result = match action {
            Action::About => window.app_tool(false, terminal.has_selection()),
            Action::Palette => window.app_tool(true, terminal.has_selection()),
            Action::AppMenu => {
                window.app_menu(&self.settings.bindings, terminal.has_selection(), false);
                Ok(())
            }
            Action::ProfileMenu => window.profile_menu(None),
            // Bound action: focus the ☰; without a visible ☰ the menu opens directly.
            Action::AppMenuFocus => {
                if !window.focus_app_menu() {
                    window.app_menu(&self.settings.bindings, terminal.has_selection(), false);
                }
                Ok(())
            }
            Action::Settings => open_settings(window),
            Action::Open => crate::cli::config::edit_detached(),
            Action::Reload => self
                .reload(window, terminal, input, mouse, session)
                .map(|()| reload_toast(window, &self.settings)),
            Action::Copy | Action::CopyAs(_) => {
                mouse.copy_as(window, terminal, false, action.copy_format());
                Ok(())
            }
            Action::MarkMode | Action::Mark(_) => self.mark_action(action, window, terminal, mouse),
            Action::Paste => input.backend.as_mut().map_or(Ok(()), |b| {
                crate::backend::paste(window, b, terminal, &input.settings).map(|_| ())
            }),
            Action::Inspector => window.toggle_inspector(),
            Action::ClearScreen => {
                if terminal.active_screen().unwrap_or(1) == 0 {
                    let coordinated = input.backend.as_mut().map_or(Ok(false), |b| b.clear(true));
                    match coordinated {
                        Ok(true) => {
                            let _ = terminal.clear_keep_cursor_row();
                        }
                        Ok(false) => terminal.write(b"\x1b[2J\x1b[3J\x1b[H"),
                        Err(error) => {
                            return failure_notice(
                                window,
                                action,
                                &format!("ConPTY clear failed: {error:#x}"),
                                &self.settings.bindings,
                            );
                        }
                    }
                    mouse.selection.clear();
                    let _ = terminal.select(None, self.screen.cols);
                }
                Ok(())
            }
            Action::Reset => {
                reset_terminal(terminal, input.backend.as_mut());
                mouse.selection.clear();
                Ok(())
            }
            // Per tab, until the next configuration reload (Ghostty).
            Action::ToggleMouseReporting => {
                mouse.settings.reporting = !mouse.settings.reporting;
                input.settings.reporting = mouse.settings.reporting;
                Ok(())
            }
            // Ghostty copies the hovered link only (`over_link`).
            Action::CopyUrl => mouse.copy_link(window),
            _ => self.surface_action(action, window, terminal, input),
        };
        if let Err(error) = result {
            failure_notice(window, action, &error, &self.settings.bindings);
        }
    }
    /// The notice for a paste that failed outside a bound action (right-click).
    fn paste_failed(&self, window: &mut platform::Window, mouse: &mut crate::mouse::Input) {
        if let Some(error) = mouse.paste_failure.take() {
            failure_notice(
                window,
                v7_core::bindings::Action::Paste,
                &error,
                &self.settings.bindings,
            );
        }
    }
    fn reload(
        &mut self,
        window: &mut platform::Window,
        terminal: &mut v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
        mouse: &mut crate::mouse::Input,
        session: Session<'_>,
    ) -> Result<(), String> {
        let next = crate::settings::Settings::load(&platform::arguments())?;
        let (mut engine, fallback) =
            crate::fonts::configured(&self.screen, &crate::fonts::cli_font(), &next.font)
                .map_err(|()| String::from("cannot configure font"))?;
        let attrs = crate::fonts::attrs(&next.font);
        let mut font_size = self.font_size;
        font_size.reload(next.font.size);
        let mut size = window
            .client_size()
            .map_err(|_| String::from("client size failed"))?;
        if size.0 == 0 || size.1 == 0 {
            // Minimized: the area a restore brings back, not a 1x1 grid.
            size = self.target;
        }
        let place = Place::new(&next, size, self.dpi);
        let geometry = geometry_size(&self.screen, &mut engine, &attrs, pixels(font_size), place)
            .map_err(|()| String::from("invalid font geometry"))?;
        let grid = resized_grid(size.0, size.1, geometry, place.padding)
            .map_err(|()| String::from("invalid grid"))?;
        let restart = next.conpty != session.conpty || next.class != self.settings.class;
        terminal
            .set_colors(&next.colors)
            .map_err(|_| String::from("colors failed"))?;
        input
            .resize(grid.0, grid.1, terminal)
            .map_err(|()| String::from("terminal resize failed"))?;
        input.settings = next.interaction.clone();
        mouse.configure(&next.interaction, next.notifications, copy_font(&next));
        if let Some(backend) = &mut input.backend {
            backend.set_legacy_default_colors(next.legacy_default_colors);
        }
        install_clipboard(
            terminal,
            window,
            Session {
                interaction: &next.interaction,
                ..session
            },
            next.notifications,
        )
        .map_err(|()| String::from("clipboard failed"))?;
        self.settings = Rc::new(next);
        apply_opacity(&self.settings, &self.renderer, Some(window));
        self.font_size = font_size;
        self.main_font(engine, fallback, attrs);
        self.state =
            v7_vt::render::RenderState::new().map_err(|_| String::from("capture failed"))?;
        self.state
            .update(terminal)
            .map_err(|_| String::from("capture failed"))?;
        self.screen =
            Screen::capture(&mut self.state).map_err(|()| String::from("capture failed"))?;
        self.fallback
            .refresh(&self.screen, &mut self.engine)
            .map_err(|()| String::from("cannot configure fallback fonts"))?;
        self.geometry = geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            pixels(self.font_size),
            Place::new(&self.settings, size, self.dpi),
        )
        .map_err(|()| String::from("geometry failed"))?;
        mouse
            .refresh(terminal, &self.screen)
            .map_err(|()| String::from("selection refresh failed"))?;
        self.rebuild(size, session.sprites, mouse.selection)?;
        window.config_menu(&self.settings.bindings);
        crate::profiles::serve(window, &self.settings);
        reload_notice(window, &self.settings.diagnostics, restart);
        Ok(())
    }

    fn rebuild(
        &mut self,
        size: (u32, u32),
        sprites: bool,
        selection: crate::selection::Selection,
    ) -> Result<(), String> {
        let (highlights, dim) = (core::mem::take(&mut self.frame.highlights), self.frame.dim);
        let scrollbar = core::mem::take(&mut self.frame.scrollbar);
        self.frame = Frame::configured(size, &self.settings, &self.screen);
        self.frame.selection = selection;
        self.frame.dim = dim;
        self.frame.scrollbar = scrollbar;
        self.frame.set_highlights(&highlights, &self.screen);
        self.frame
            .build(
                &self.screen,
                self.geometry,
                &mut self.engine,
                &self.attrs,
                sprites,
            )
            .map_err(|()| String::from("frame failed"))?;
        self.renderer
            .configure(
                &self.frame.atlas,
                &self.frame.color_atlas,
                &self.frame.instances,
            )
            .map_err(|_| String::from("atlas failed"))?;
        if self.defer_paint {
            self.paint_pending = true;
        } else {
            self.paint().map_err(|()| String::from("paint failed"))?;
        }
        Ok(())
    }

    fn paint(&self) -> Result<(), ()> {
        platform::desktop::trace_mark(7);
        platform::desktop::trace_mark(8);
        self.renderer.paint().map_err(|_| ())?;
        platform::desktop::trace_mark(9);
        platform::desktop::trace_finish();
        Ok(())
    }

    /// The window's mouse event, in this drawing's pixels; whether it
    /// scrolled the view.
    fn pointer(
        &self,
        mouse: &mut crate::mouse::Input,
        window: &platform::Window,
        terminal: &mut v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
    ) -> Result<bool, ()> {
        let Some(event) = window.mouse else {
            return Ok(false);
        };
        let bounds = self.geometry.grid_rect();
        let captured = event.pressed || event.action == 1;
        let point = v7_core::PhysicalPoint {
            x: v7_core::PhysicalPx(if captured {
                event.x.clamp(bounds.left.0, bounds.right.0 - 1)
            } else {
                event.x
            }),
            y: v7_core::PhysicalPx(if captured {
                event.y.clamp(bounds.top.0, bounds.bottom.0 - 1)
            } else {
                event.y
            }),
        };
        let cell = self.geometry.hit_test(point).and_then(|c| {
            v7_core::logical_hit(
                self.geometry,
                point,
                self.frame.inverse_maps.get(usize::from(c.row.0))?,
            )
        });
        if let Some(inspector) = &mut input.inspector
            && event.wheel == 0
        {
            if event.action == 0 {
                inspector.picked = cell;
                inspector.last_click = Some(point);
            }
            return Ok(false);
        }
        if event.action == 2 {
            window.show_pointer();
        }
        if let Some(scrolled) = mouse.scrollbar.pointer(event, terminal) {
            return Ok(scrolled);
        }
        mouse.event(event, cell, window, &self.screen, terminal, input)
    }
    /// A mouse event for an unfocused split: reports, wheel and selection,
    /// without its keyboard or its output (`backend::SurfaceInput::tick`).
    fn pointer_only(
        &mut self,
        mouse: &mut crate::mouse::Input,
        window: &platform::Window,
        terminal: &mut v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
    ) -> Result<bool, ()> {
        let previous = mouse.selection;
        let scrolled = self.pointer(mouse, window, terminal, input)?;
        if previous != mouse.selection {
            terminal
                .select_shape(
                    mouse.selection.range(),
                    self.screen.cols,
                    mouse.selection.rectangle,
                )
                .map_err(|_| ())?;
        }
        mouse.refresh(terminal, &self.screen)?;
        self.link_hover(mouse, window, terminal);
        if previous != mouse.selection {
            self.frame.selection = mouse.selection;
            self.frame.selection_dirty = true;
        }
        Ok(scrolled || previous != mouse.selection)
    }
    /// Follow the hovered link (`mouse::Input::hover`) and underline it.
    fn link_hover(
        &mut self,
        mouse: &mut crate::mouse::Input,
        window: &platform::Window,
        terminal: &v7_vt::Terminal,
    ) {
        let cell = self.pointer_cell(window);
        mouse.hover(window, terminal, cell, self.screen.cols);
        let cells = mouse.link.as_ref().map_or(&[][..], |l| &l.cells);
        if self.frame.links != cells {
            self.frame.links = cells.to_vec();
            self.frame.selection_dirty = true;
        }
        // Ghostty's `link-previews`: the target over the pane's bottom edge,
        // moved to the right while the pointer is at the bottom left.
        let preview = mouse
            .link
            .as_ref()
            .filter(|link| mouse.settings.link_previews.shows(link.osc8))
            .map(|link| link.url.as_str());
        if preview == self.previewed.as_deref() {
            return;
        }
        self.previewed = preview.map(String::from);
        let (x, y) = self.pointer_origin;
        let pane = [
            x,
            y,
            x + i32::try_from(self.frame.width).unwrap_or(0),
            y + i32::try_from(self.frame.height).unwrap_or(0),
        ];
        let right = cell
            .is_some_and(|c| c.row.0 + 2 >= self.screen.rows && c.column.0 < self.screen.cols / 2);
        window.link_preview(preview.map(|text| (pane, text, right)));
    }
    fn input(
        &mut self,
        mouse: &mut crate::mouse::Input,
        window: &platform::Window,
        terminal: &mut v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
        bound: bool,
    ) -> Result<(bool, bool), ()> {
        let previous = mouse.selection;
        let skip_key = mouse.key(window, terminal, bound) || bound;
        // A key that types scrolls to the bottom in `tick`.
        let mut scrolled = window.input().is_some() && !skip_key;
        scrolled |= self.pointer(mouse, window, terminal, input)?;
        if previous != mouse.selection {
            terminal
                .select_shape(
                    mouse.selection.range(),
                    self.screen.cols,
                    mouse.selection.rectangle,
                )
                .map_err(|_| ())?;
        }
        let (updated, exited) = input.tick(window, terminal, skip_key)?;
        let options = &self.settings.terminal;
        if input.typed {
            self.blink_epoch = platform::fonts::milliseconds();
            if options.hide_mouse_typing {
                window.hide_pointer();
            }
        }
        if updated && options.scroll_on_output {
            terminal.scroll(None);
        }
        if input.typed && mouse.settings.clear_typing {
            terminal.select(None, self.screen.cols).map_err(|_| ())?;
        }
        // A key that reaches the program, or a selection gone, ends mark mode.
        if mouse.selection.mark && (input.typed || !terminal.has_selection()) {
            mouse.selection.mark = false;
        }
        mouse.refresh(terminal, &self.screen)?;
        self.link_hover(mouse, window, terminal);
        if previous != mouse.selection {
            self.frame.selection = mouse.selection;
            self.frame.selection_dirty = true;
        }

        Ok((updated || scrolled, exited))
    }

    fn snapshot(&self, path: &[u16], dispatches: u64, builds: u64) -> Result<(), ()> {
        let [frames, last, max, resizes, uploads, updates] = self.renderer.metrics.get();
        let trace = platform::desktop::trace_snapshot();
        platform::desktop::snapshot(
            path,
            &[
                dispatches,
                frames,
                last,
                max,
                platform::desktop::cpu_time(),
                resizes,
                builds,
                uploads,
                updates,
                u64::from(self.renderer.sync_interval),
                u64::from(self.screen.cols),
                u64::from(self.screen.rows),
                trace[0],
                trace[1],
                trace[2],
                trace[3],
                trace[4],
                trace[5],
                trace[6],
                trace[7],
                trace[8],
                trace[9],
                trace[10],
                trace[11],
            ],
        )
        .map_err(|_| ())?;
        crate::memory::snapshot(
            path,
            &self.engine,
            &self.screen,
            [
                self.frame.row_cache.storage_bytes(),
                self.frame
                    .rows
                    .iter()
                    .map(|row| row.capacity() * size_of::<Instance>())
                    .sum(),
                self.frame.instances.capacity() * size_of::<Instance>(),
                self.frame.atlas.capacity(),
                self.frame.color_atlas.capacity(),
            ],
        )
    }

    fn snapshot_grid(
        &self,
        path: &[u16],
        terminal: &v7_vt::Terminal,
        arguments: &[String],
    ) -> Result<(), ()> {
        if !arguments.iter().any(|a| a == "--diag-capture") {
            return Ok(());
        }
        let path = String::from_utf16(path.strip_suffix(&[0]).unwrap_or(path)).map_err(|_| ())?;
        platform::write_file(
            &format!("{path}.gpu.txt"),
            &self.renderer.diagnostic_log.borrow(),
        )
        .map_err(|_| ())?;
        let dump = terminal.dump().map_err(|_| ())?;
        platform::write_file(&format!("{path}.vt.txt"), dump.as_bytes()).map_err(|_| ())?;
        let mut text = String::new();
        for row in self
            .screen
            .cells
            .chunks_exact(usize::from(self.screen.cols))
        {
            for cell in row {
                text.push_str(&cell.text);
            }
            text.push('\n');
        }
        platform::write_file(&format!("{path}.screen.txt"), text.as_bytes()).map_err(|_| ())?;
        platform::write_file(
            &format!("{path}.bmp"),
            &self.renderer.bitmap().map_err(|_| ())?,
        )
        .map_err(|_| ())
    }

    fn update(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        changed: bool,
        focused: bool,
        session: Session<'_>,
    ) -> Result<bool, ()> {
        let previous_cursor = (
            cursor_appearance(self.screen.cursor),
            self.screen.cursor_color,
        );
        if changed {
            self.state.update(terminal).map_err(|_| ())?;
            if self.screen.update(&mut self.state)? {
                self.regrid((self.frame.width, self.frame.height), session)?;
                self.state.clean().map_err(|_| ())?;
                return Ok(true);
            }
        }
        let rows_changed =
            changed && (self.screen.dirty.iter().any(|row| *row) || self.screen.images_changed);
        if rows_changed && self.fallback.refresh(&self.screen, &mut self.engine)? {
            let (selection, dim) = (self.frame.selection, self.frame.dim);
            let highlights = core::mem::take(&mut self.frame.highlights);
            let scrollbar = core::mem::take(&mut self.frame.scrollbar);
            let size = (self.frame.width, self.frame.height);
            self.frame = Frame::configured(size, &self.settings, &self.screen);
            self.frame.selection = selection;
            self.frame.dim = dim;
            self.frame.scrollbar = scrollbar;
            self.frame.set_highlights(&highlights, &self.screen);
            self.screen.dirty.fill(true);
        }
        let shape = cursor_shape(focused, self.state.cursor.shape);
        self.screen.cursor.shape = shape;
        // Ghostty blinks only the focused cursor, and restarts it visible.
        let now = platform::fonts::milliseconds();
        if !focused {
            self.blink_epoch = now;
        }
        self.screen.cursor.visible = self.state.cursor.visible
            && (!self.state.cursor.blinking
                || v7_core::cursor_config::blink_visible(now.saturating_sub(self.blink_epoch)));
        let cursor_changed = previous_cursor
            != (
                cursor_appearance(self.screen.cursor),
                self.screen.cursor_color,
            );
        if !rows_changed && !cursor_changed && !self.frame.selection_dirty {
            self.state.clean().map_err(|_| ())?;
            return Ok(false);
        }
        if !changed {
            self.screen.dirty.fill(false);
        }
        platform::desktop::trace_mark(11);
        let attrs = &self.attrs;
        live_frame(
            &mut self.renderer,
            &mut self.frame,
            &self.screen,
            self.geometry,
            &mut self.engine,
            attrs,
            session.sprites,
        )?;
        self.frame.selection_dirty = false;
        self.state.clean().map_err(|_| ())?;
        Ok(true)
    }
    fn resize(
        &mut self,
        size: (u32, u32),
        terminal: &mut v7_vt::Terminal,
        session: Session<'_>,
    ) -> Result<bool, ()> {
        if size == (self.frame.width, self.frame.height) {
            return Ok(false);
        }
        if terminal.size().map_err(|_| ())? == (self.screen.cols, self.screen.rows) {
            self.frame.viewport(size)?;
            self.frame.assemble(&self.screen, self.geometry)?;
            self.renderer
                .update_instances(&self.frame.instances)
                .map_err(|_| ())?;
            return Ok(true);
        }
        self.state.update(terminal).map_err(|_| ())?;
        self.screen = Screen::capture(&mut self.state)?;
        self.regrid(size, session)?;
        self.state.clean().map_err(|_| ())?;
        Ok(true)
    }
    /// Rebuild geometry and frame after the screen's grid size changed, either
    /// from a window resize or from the VT itself (DECCOLM). The grid may then
    /// extend past the window; the viewport clips it, as in Ghostty.
    fn regrid(&mut self, size: (u32, u32), session: Session<'_>) -> Result<(), ()> {
        self.fallback.refresh(&self.screen, &mut self.engine)?;
        self.geometry = geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            pixels(self.font_size),
            Place::new(&self.settings, size, self.dpi),
        )?;
        self.frame
            .resize(size.0, size.1, &mut self.screen, self.settings.implicit);
        self.frame.base_setting = self.settings.base;
        self.frame.cursor_opacity = self.settings.terminal.cursor_opacity;
        self.frame.build(
            &self.screen,
            self.geometry,
            &mut self.engine,
            &self.attrs,
            session.sprites,
        )?;
        self.renderer
            .configure(
                &self.frame.atlas,
                &self.frame.color_atlas,
                &self.frame.instances,
            )
            .map_err(|_| ())
    }
}

/// Give the terminal the cell size kitty images are measured in; whether it
/// changed (a font size or DPI change), which redraws the images.
fn cell_pixels(terminal: &mut v7_vt::Terminal, geometry: Geometry) -> Result<bool, ()> {
    let width = u32::try_from(geometry.cell_width_px().0).map_err(|_| ())?;
    let height = u32::try_from(geometry.cell_height_px().0).map_err(|_| ())?;
    terminal.set_cell_pixels(width, height).map_err(|_| ())
}

/// Upload, from terminal storage, every texture the screen's images need
/// and the device lacks; whether any was uploaded. Pixels are read only
/// here, so the Renderer keeps no copy (ADR 0017).
fn sync_images(renderer: &mut Renderer, screen: &Screen, terminal: &v7_vt::Terminal) -> bool {
    if screen.images.is_empty() {
        return false;
    }
    // A lost device comes back here rather than in the next paint, so its
    // textures are uploaded before that paint draws.
    if renderer.recovering() && renderer.restore_device().is_err() {
        return false;
    }
    let mut uploaded = false;
    let side = renderer.max_texture_side();
    for placement in &screen.images {
        if renderer.has_image(placement.generation) {
            continue;
        }
        let Some(image) = terminal
            .image(placement.image_id)
            .filter(|i| i.generation == placement.generation)
        else {
            continue;
        };
        let Some((width, height, rgba)) = v7_gpu_d3d11::images::texture(
            image.pixels,
            image.format.bytes_per_pixel(),
            [image.width, image.height],
            side,
        ) else {
            continue;
        };
        match renderer.upload_image(placement.generation, width, height, &rgba) {
            Ok(()) => uploaded = true,
            Err(code) => platform::debug(&format!("Voyager7: image upload failed: {code}\n")),
        }
    }
    uploaded
}

/// `image-storage-limit` and the kitty media (ADR 0017): temporary files
/// must be in the user's temporary directory, as `GetTempPathW` finds it.
fn configure_images(
    terminal: &mut v7_vt::Terminal,
    settings: &crate::settings::Settings,
) -> Result<(), ()> {
    terminal
        .set_image_storage_limit(settings.image_storage_limit)
        .map_err(|_| ())?;
    let temporary = ["TMP", "TEMP", "USERPROFILE"]
        .into_iter()
        .map(platform::fonts::environment)
        .find(|value| !value.is_empty());
    terminal
        .set_image_media(v7_vt::graphics::Media {
            file: true,
            temporary_directory: temporary.as_deref(),
            shared_memory: true,
        })
        .map_err(|_| ())
}

/// What split layers are drawn over: the divider colour, or nothing in a
/// see-through window, where the dividers show what is behind it.
fn layers_backdrop(divider: [f32; 3]) -> [f32; 4] {
    if opacity().0 < 1.0 {
        [0.0; 4]
    } else {
        [divider[0], divider[1], divider[2], 1.0]
    }
}
/// Ghostty's `extend` keeps the padding beside this row plain: a cell with
/// the default background, or a powerline glyph.
fn plain_row(screen: &Screen, row: u16) -> bool {
    let cols = usize::from(screen.cols);
    (0..cols).any(|col| {
        screen
            .cells
            .get(usize::from(row) * cols + col)
            .is_none_or(|c| {
                c.background == screen.background
                    || c.text
                        .chars()
                        .any(|ch| ('\u{e0b0}'..='\u{e0d7}').contains(&ch))
            })
    })
}
/// A colour at `opacity`, premultiplied as the renderer blends.
fn translucent(color: [f32; 4], opacity: f32) -> [f32; 4] {
    let alpha = color[3] * opacity;
    [color[0] * alpha, color[1] * alpha, color[2] * alpha, alpha]
}
/// The grid a pane of `width` x `height` holds inside `padding`.
fn resized_grid(
    width: u32,
    height: u32,
    geometry: Geometry,
    padding: v7_core::window_config::Padding,
) -> Result<(u16, u16), ()> {
    Ok(v7_core::window_config::grid(
        (width, height),
        cell_size(geometry)?,
        padding,
        (256, u16::MAX),
    ))
}
/// A geometry's cell in physical pixels.
fn cell_size(geometry: Geometry) -> Result<(u32, u32), ()> {
    Ok((
        u32::try_from(geometry.cell_width_px().0).map_err(|_| ())?,
        u32::try_from(geometry.cell_height_px().0).map_err(|_| ())?,
    ))
}

/// Background and foreground of a selected (3) or search-highlighted cell:
/// the configured colors, resolving `cell-foreground` and `cell-background`
/// against the cell. An unset selection color inverts the window's colors.
fn marked_colors(screen: &Screen, cell: &crate::screen::Cell, mark: u8) -> ([u8; 3], [u8; 3]) {
    let colors = &screen.colors;
    let resolve = |c: v7_core::colors::Color| c.resolve(cell.foreground, cell.background);
    match mark {
        3 => (
            colors
                .selection_background
                .map_or(screen.foreground, resolve),
            colors
                .selection_foreground
                .map_or(screen.background, resolve),
        ),
        v7_vt::search::SELECTED => (
            resolve(colors.search_selected_background),
            resolve(colors.search_selected_foreground),
        ),
        _ => (
            resolve(colors.search_background),
            resolve(colors.search_foreground),
        ),
    }
}
fn live_frame(
    renderer: &mut Renderer,
    frame: &mut Frame,
    screen: &Screen,
    geometry: Geometry,
    engine: &mut Engine,
    attrs: &Attrs<'_>,
    sprites: bool,
) -> Result<(), ()> {
    let position = (frame.x, frame.y, frame.row_height, frame.color_position);
    frame.build(screen, geometry, engine, attrs, sprites)?;
    if position == (frame.x, frame.y, frame.row_height, frame.color_position) {
        renderer.update_instances(&frame.instances).map_err(|_| ())
    } else {
        renderer
            .configure(&frame.atlas, &frame.color_atlas, &frame.instances)
            .map_err(|_| ())
    }
}

/// The font a formatted copy names: the configured families and size.
fn copy_font(settings: &crate::settings::Settings) -> (Vec<String>, f32) {
    let font = &settings.font;
    let mut families = font.families.clone();
    if families.is_empty() && !font.family.is_empty() {
        families.push(font.family.clone());
    }
    (families, font.size)
}
fn cursor_appearance(cursor: v7_vt::render::Cursor) -> (bool, bool, u16, u16, u32) {
    (
        cursor.positioned,
        cursor.visible,
        cursor.column,
        cursor.row,
        cursor.shape,
    )
}

fn cursor_shape(focused: bool, shape: u32) -> u32 {
    if focused { shape } else { 3 }
}

/// A font size in points as the pixel size at 96 DPI that geometry takes; the
/// display scale is applied by `Geometry`.
fn pixels(size: v7_core::font_size::FontSize) -> f32 {
    size.points * 4.0 / 3.0
}
/// Offscreen bursts keep their fixed 4 pixel border.
fn geometry(screen: &Screen, engine: &mut Engine, attrs: &Attrs<'_>) -> Result<Geometry, ()> {
    let four = v7_core::window_config::Padding {
        left: 4,
        right: 4,
        top: 4,
        bottom: 4,
    };
    geometry_size(
        screen,
        engine,
        attrs,
        16.0,
        Place {
            padding: four,
            balance: v7_core::window_config::Balance::False,
            pane: (0, 0),
            dpi: platform::system_dpi(),
        },
    )
}
fn geometry_size(
    screen: &Screen,
    engine: &mut Engine,
    attrs: &Attrs<'_>,
    size: f32,
    place: Place,
) -> Result<Geometry, ()> {
    let metrics = if let Some(font) = engine.bitmap_font() {
        nostalgia::metrics(font, size, place.dpi)
    } else {
        let metrics = engine.font_metrics(attrs, size).ok_or(())?;
        v7_core::FontMetrics {
            advance: LogicalPx(f64::from(metrics.advance)),
            ascent: LogicalPx(f64::from(metrics.ascent)),
            descent: LogicalPx(f64::from(metrics.descent)),
            line_gap: LogicalPx(f64::from(metrics.line_gap)),
            underline_offset: LogicalPx(1.0),
            strikethrough_offset: LogicalPx(-5.0),
            decoration_thickness: LogicalPx(1.0),
        }
    };
    let scale = f64::from(place.dpi) / 96.0;
    let build = |(x, y): (u32, u32)| {
        Geometry::new(
            metrics,
            GridSize {
                columns: ColumnCount(screen.cols),
                rows: RowCount(screen.rows),
            },
            DisplayScale(scale),
            ViewportOrigin {
                x: LogicalPx(f64::from(x) / scale),
                y: LogicalPx(f64::from(y) / scale),
            },
        )
    };
    let explicit = build((place.padding.left, place.padding.top));
    if place.balance == v7_core::window_config::Balance::False
        || place.pane.0 == 0
        || place.pane.1 == 0
    {
        return Ok(explicit);
    }
    Ok(build(v7_core::window_config::origin(
        place.pane,
        cell_size(explicit)?,
        (screen.cols, screen.rows),
        place.padding,
        place.balance,
    )))
}
#[derive(Clone, Copy, Debug)]
struct Raster {
    uv: [f32; 4],
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    color: bool,
    /// Placed by a Nerd Font constraint relative to the cell's pen origin.
    constrained: bool,
}
/// A Nerd Font glyph's code point and the cells it may use.
type Icon = Option<(u32, u8)>;
#[derive(Debug)]
struct Scratch {
    layout: v7_text::bidi::RowLayout,
    key: Vec<u8>,
    text: String,
    mapping: Vec<(usize, u16)>,
    run: GlyphRun,
    bitmap: Bitmap,
}
type RasterPolicy = (
    v7_text::RasterHinting,
    Option<v7_text::nostalgia::PixelGrid>,
);
#[derive(Debug)]
struct Frame {
    selection: crate::selection::Selection,
    /// An unfocused split's dimming rectangle: premultiplied RGBA over the
    /// whole frame, drawn last (`unfocused-split-fill`, `-opacity`).
    dim: Option<[f32; 4]>,
    selection_dirty: bool,
    /// The scrollbar drawn over the grid, as its surface's `Bar` left it.
    scrollbar: crate::scrollbar::Drawing,
    /// Search highlights per viewport cell (`v7_vt::search::MATCH`,
    /// `SELECTED`), sized with the grid; `searching` while any is set.
    highlights: Vec<u8>,
    searching: bool,
    /// The hovered link's viewport cells, underlined (Ghostty: single, or
    /// double over a single underline).
    links: Vec<u32>,
    shape_allocations: u64,
    shape_calls: u64,
    row_cost: [[u64; 3]; 2],
    shape_size: Option<f32>,
    implicit_bidi: bool,
    base_setting: BaseSetting,
    classes: Vec<Classes>,
    bases: Vec<Base>,
    dirty: Vec<bool>,
    // A Frame owns one immutable font-set/size/bidi/sprite generation. Reconfiguration
    // replaces Frame and its atlas together, so cache entries never cross generations.
    row_cache: v7_gpu_d3d11::row_cache::RowCache,
    maps: Vec<Vec<u16>>,
    inverse_maps: Vec<Vec<u16>>,
    sprite_uv: Vec<(char, [f32; 4])>,
    decoration_uv: [Option<[f32; 4]>; 6],
    sprite_mask: Vec<u8>,
    // v7-nostalgia: the bitmap strike and scale step; sprite masks above and
    // bitmap glyphs follow it.
    nostalgia: Option<(alloc::sync::Arc<v7_text::nostalgia::BitmapFont>, u16)>,
    /// `cursor-opacity`: the cursor over its cell's background.
    cursor_opacity: f32,
    weight: u16,
    rows: Vec<Vec<Instance>>,
    scratch: Option<Scratch>,
    cache: Vec<(Glyph, u16, RasterPolicy, Icon, Raster)>,
    // Nerd Font icon grid for this Frame (None in nostalgia mode), and the
    // cells each icon of the row being built may use.
    icon_metrics: Option<v7_text::nerd_font::GridMetrics>,
    icon_widths: Vec<u8>,
    atlas: Vec<u8>,
    color_atlas: Vec<u8>,
    color_position: [u32; 3],
    instances: Vec<Instance>,
    x: u32,
    y: u32,
    row_height: u32,
    width: u32,
    height: u32,
    missing_clusters: usize,
    color_glyphs: usize,
}
impl Frame {
    /// A frame of `size` for `screen` with the configuration's bidi and
    /// cursor opacity, as every frame after the first window's uses.
    fn configured(size: (u32, u32), settings: &crate::settings::Settings, screen: &Screen) -> Self {
        let mut frame = Self::new(size.0, size.1, settings.implicit, screen);
        frame.base_setting = settings.base;
        frame.cursor_opacity = settings.terminal.cursor_opacity;
        frame
    }
    fn new(width: u32, height: u32, implicit_bidi: bool, screen: &Screen) -> Self {
        let layout = v7_gpu_d3d11::row_cache::Layout::for_grid(screen.cols, screen.rows);
        let mut atlas = vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        if let Some(pixel) = atlas.get_mut(..1) {
            pixel.fill(255);
        }
        Self {
            selection: crate::selection::Selection::default(),
            dim: None,
            selection_dirty: false,
            scrollbar: crate::scrollbar::Drawing::default(),
            highlights: vec![0; usize::from(screen.cols) * usize::from(screen.rows)],
            searching: false,
            links: Vec::new(),
            shape_allocations: 0,
            shape_calls: 0,
            row_cost: [[0; 3]; 2],
            shape_size: None,
            implicit_bidi,
            base_setting: BaseSetting::Auto,
            classes: vec![Classes::default(); usize::from(screen.rows)],
            dirty: vec![false; usize::from(screen.rows)],
            bases: vec![Base::Ltr; usize::from(screen.rows)],
            row_cache: v7_gpu_d3d11::row_cache::RowCache::new(
                layout.entries,
                layout.key_bytes,
                layout.row_instances,
                screen.cols,
            ),
            inverse_maps: (0..screen.rows)
                .map(|_| (0..screen.cols).collect())
                .collect(),
            maps: (0..screen.rows)
                .map(|_| (0..screen.cols).collect())
                .collect(),
            sprite_uv: Vec::with_capacity(164),
            decoration_uv: [None; 6],
            sprite_mask: vec![0; 65536],
            nostalgia: None,
            weight: 400,
            cursor_opacity: 1.0,
            rows: (0..screen.rows)
                .map(|_| Vec::with_capacity(layout.row_instances as usize))
                .collect(),
            scratch: Some(Scratch {
                layout: v7_text::bidi::RowLayout::new(256, 16384, 4096),
                key: Vec::with_capacity(layout.key_bytes as usize),
                text: String::with_capacity(16384),
                mapping: Vec::with_capacity(256),
                run: GlyphRun::new(4096),
                bitmap: Bitmap::new(256 * 256 * 4),
            }),
            cache: Vec::with_capacity(4096),
            icon_metrics: None,
            icon_widths: Vec::with_capacity(usize::from(screen.cols)),
            atlas,
            color_atlas: vec![0; 256 * 256 * 4],
            color_position: [1, 1, 0],
            instances: Vec::with_capacity(
                usize::from(screen.cols) * usize::from(screen.rows) * 32
                    + 512
                    + crate::scrollbar::QUADS_MAX,
            ),
            x: 1,
            y: 1,
            row_height: 0,
            width,
            height,
            missing_clusters: 0,
            color_glyphs: 0,
        }
    }
    fn viewport(&mut self, size: (u32, u32)) -> Result<(), ()> {
        let x = f32::from(u16::try_from(self.width).map_err(|_| ())?)
            / f32::from(u16::try_from(size.0).map_err(|_| ())?);
        let y = f32::from(u16::try_from(self.height).map_err(|_| ())?)
            / f32::from(u16::try_from(size.1).map_err(|_| ())?);
        self.row_cache.rescale(x, y);
        for row in &mut self.rows {
            v7_gpu_d3d11::row_cache::rescale_instances(row, x, y);
        }
        self.width = size.0;
        self.height = size.1;
        Ok(())
    }
    fn resize(&mut self, width: u32, height: u32, screen: &mut Screen, bidi: bool) {
        let (setting, dim) = (self.base_setting, self.dim);
        let highlights = core::mem::take(&mut self.highlights);
        let scrollbar = core::mem::take(&mut self.scrollbar);
        *self = Self::new(width, height, bidi, screen);
        self.base_setting = setting;
        self.dim = dim;
        self.scrollbar = scrollbar;
        self.set_highlights(&highlights, screen);
        screen.dirty.fill(true);
    }
    /// Install search highlights; a grid size mismatch clears them until the
    /// search reads the new grid. A wide character's spacer cell takes its
    /// head's class, as Ghostty's renderer compares the head column.
    fn set_highlights(&mut self, cells: &[u8], screen: &Screen) {
        if cells.len() == self.highlights.len() {
            self.highlights.copy_from_slice(cells);
        } else {
            self.highlights.fill(0);
        }
        let cols = usize::from(screen.cols).max(1);
        for index in 1..self.highlights.len() {
            if index % cols != 0
                && screen.cells.get(index).is_some_and(|c| c.wide == 2)
                && let Some(&head) = self.highlights.get(index - 1)
                && let Some(tail) = self.highlights.get_mut(index)
            {
                *tail = (*tail).max(head);
            }
        }
        self.searching = self.highlights.iter().any(|c| *c != 0);
        self.selection_dirty = true;
    }
    /// What covers a viewport cell: 3 for the selection, which takes
    /// precedence as in Ghostty, else its search highlight or 0.
    fn mark(&self, screen: &Screen, index: u32) -> u8 {
        if self.selected(screen, index) {
            return 3;
        }
        self.highlights
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(0)
    }
    /// Whether the selection covers a viewport cell. A wide character is
    /// taken whole when either of its cells is inside, as Ghostty's copy
    /// does (a block's edge, a one-cell mark). A block's columns are
    /// logical, so a row that bidi reorders shows them where they are
    /// drawn (ADR 0009).
    fn selected(&self, screen: &Screen, index: u32) -> bool {
        if self.selection.contains(index) {
            return true;
        }
        if self.selection.anchor.is_none() {
            return false;
        }
        let column = index % u32::from(screen.cols.max(1));
        match usize::try_from(index)
            .ok()
            .and_then(|i| screen.cells.get(i))
            .map(|c| c.wide)
        {
            Some(2) if column > 0 => self.selection.contains(index - 1),
            Some(1) if column + 1 < u32::from(screen.cols) => self.selection.contains(index + 1),
            _ => false,
        }
    }
    /// Pixel edges (left, top, right, bottom) as normalized device coordinates.
    fn ndc(&self, [left, top, right, bottom]: [i32; 4]) -> [f32; 4] {
        [
            f32::from(i16::try_from(left).unwrap_or(i16::MAX)) * 2.0
                / f32::from(u16::try_from(self.width).unwrap_or(u16::MAX))
                - 1.0,
            1.0 - f32::from(i16::try_from(top).unwrap_or(i16::MAX)) * 2.0
                / f32::from(u16::try_from(self.height).unwrap_or(u16::MAX)),
            f32::from(i16::try_from(right).unwrap_or(i16::MAX)) * 2.0
                / f32::from(u16::try_from(self.width).unwrap_or(u16::MAX))
                - 1.0,
            1.0 - f32::from(i16::try_from(bottom).unwrap_or(i16::MAX)) * 2.0
                / f32::from(u16::try_from(self.height).unwrap_or(u16::MAX)),
        ]
    }
    /// The kitty images of one layer, clipped to the grid (ADR 0017).
    fn image_quads(&mut self, screen: &Screen, geometry: Geometry, layer: v7_vt::render::Layer) {
        let grid = geometry.grid_rect();
        let clip = [grid.left.0, grid.top.0, grid.right.0, grid.bottom.0];
        let cell = [geometry.cell_width_px().0, geometry.cell_height_px().0];
        for p in screen.images.iter().filter(|p| p.layer == layer) {
            if self.instances.len() >= self.instances.capacity() {
                return;
            }
            let edge = |origin: i32, index: i32, size: i32, offset: u32| {
                origin
                    .saturating_add(index.saturating_mul(size))
                    .saturating_add(i32::try_from(offset).unwrap_or(i32::MAX))
            };
            let left = edge(clip[0], p.column, cell[0], p.offset[0]);
            let top = edge(clip[1], p.row, cell[1], p.offset[1]);
            let right = left.saturating_add(i32::try_from(p.size[0]).unwrap_or(i32::MAX));
            let bottom = top.saturating_add(i32::try_from(p.size[1]).unwrap_or(i32::MAX));
            if let Some((rect, uv)) = v7_gpu_d3d11::images::place(
                [left, top, right, bottom],
                p.source,
                p.image_size,
                clip,
            ) {
                let ndc = self.ndc(rect);
                self.instances.push(Instance::image(ndc, uv, p.generation));
            }
        }
    }
    fn quad(&mut self, rect: [i32; 4], uv: [f32; 4], color: [u8; 3]) {
        assert!(self.instances.len() < self.instances.capacity());
        let rect = self.ndc(rect);
        self.instances.push(Instance {
            rect,
            uv,
            color: [
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
                1.0,
            ],
        });
    }
    fn build(
        &mut self,
        screen: &Screen,
        geometry: Geometry,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
        sprites: bool,
    ) -> Result<(), ()> {
        let memory_before = platform::allocation_bytes();
        self.paragraphs(screen)?;
        let mut scratch = self.scratch.take().ok_or(())?;
        let size = self.shape_size(geometry, engine, attrs)?;
        let pixels =
            u8::try_from(self.nostalgia.as_ref().map_or(0, |(_, k)| *k)).map_err(|_| ())?;
        for row in 0..screen.rows {
            if !self.dirty.get(usize::from(row)).copied().ok_or(())? {
                continue;
            }
            self.instances.clear();
            screen.row_key(row, &mut scratch.key)?;
            for text in [screen.context(row).before, screen.context(row).after] {
                let text = text.unwrap_or("");
                scratch
                    .key
                    .extend_from_slice(&u16::try_from(text.len()).map_err(|_| ())?.to_le_bytes());
                scratch.key.extend_from_slice(text.as_bytes());
            }
            scratch.key.push(u8::from(
                *self.bases.get(usize::from(row)).ok_or(())? == Base::Rtl,
            ));
            assert!(scratch.key.len() < scratch.key.capacity());
            scratch.key.push(
                u8::from(engine.raster_hinting() == v7_text::RasterHinting::Enabled) | pixels << 1,
            );
            let origin = -2.0
                * f32::from(row)
                * f32::from(u16::try_from(geometry.cell_height_px().0).map_err(|_| ())?)
                / f32::from(u16::try_from(self.height).map_err(|_| ())?);
            let map = self.maps.get_mut(usize::from(row)).ok_or(())?;
            if !self
                .row_cache
                .restore(&scratch.key, origin, &mut self.instances, map)
            {
                self.row_miss(
                    screen,
                    geometry,
                    engine,
                    attrs,
                    (sprites, row, size),
                    &mut scratch,
                )?;
                self.row_cache.insert(
                    &scratch.key,
                    origin,
                    &self.instances,
                    self.maps.get(usize::from(row)).ok_or(())?,
                );
            }
            let cached = self.rows.get_mut(usize::from(row)).ok_or(())?;
            cached.clear();
            cached.extend_from_slice(&self.instances);
        }
        self.scratch = Some(scratch);
        self.invert_maps()?;
        self.assemble(screen, geometry)?;
        crate::memory::text_growth(memory_before);
        Ok(())
    }
    /// Shaping size for this Frame, and sprite masks synced to nostalgia mode.
    fn shape_size(
        &mut self,
        geometry: Geometry,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
    ) -> Result<f32, ()> {
        let nostalgia = nostalgia::frame_font(engine, geometry);
        let key = |n: &Option<(alloc::sync::Arc<_>, u16)>| {
            n.as_ref().map(|(f, k)| (alloc::sync::Arc::as_ptr(f), *k))
        };
        if key(&self.nostalgia) != key(&nostalgia) {
            self.nostalgia = nostalgia;
            self.sprite_uv.clear();
            self.shape_size = None;
        }
        if let Some(size) = self.shape_size {
            return Ok(size);
        }
        let size = if let Some((_, scale)) = &self.nostalgia {
            // Text the bitmap font lacks fills its cell height on the logical grid.
            engine.nostalgia_size(attrs).ok_or(())? * f32::from(*scale)
        } else {
            let metrics = engine.font_metrics(attrs, 16.0).ok_or(())?;
            16.0 * f32::from(u16::try_from(geometry.cell_width_px().0).map_err(|_| ())?)
                / metrics.advance
        };
        // Nostalgia mode keeps icons on its logical pixel grid, unconstrained.
        self.icon_metrics = if self.nostalgia.is_some() {
            None
        } else {
            icons::metrics(engine, attrs, size, geometry)
        };
        engine.configure_simple_text(attrs, size);
        self.shape_size = Some(size);
        Ok(size)
    }
    fn paragraphs(&mut self, screen: &Screen) -> Result<(), ()> {
        let dirty = &mut self.dirty;
        dirty.copy_from_slice(&screen.dirty);
        for (row, cells) in screen
            .cells
            .chunks_exact(usize::from(screen.cols))
            .enumerate()
        {
            if *dirty.get(row).ok_or(())? {
                let classes = self.classes.get_mut(row).ok_or(())?;
                *classes = Classes::default();
                for cell in cells {
                    let value = classify(&cell.text);
                    classes.ltr |= value.ltr;
                    classes.rtl |= value.rtl;
                }
            }
        }
        for row in 0..screen.rows {
            let context = screen.context(row);
            let neighbour_dirty = (context.before.is_some()
                && screen
                    .dirty
                    .get(usize::from(row.saturating_sub(1)))
                    .copied()
                    .unwrap_or(false))
                || (context.after.is_some()
                    && screen
                        .dirty
                        .get(usize::from(row + 1))
                        .copied()
                        .unwrap_or(false));
            *dirty.get_mut(usize::from(row)).ok_or(())? |= neighbour_dirty;
        }
        let mut start = 0;
        while start < usize::from(screen.rows) {
            let mut end = start + 1;
            while end < usize::from(screen.rows) {
                if screen.row_flags.get(end - 1).copied().ok_or(())? & 1 == 0
                    || screen.row_flags.get(end).copied().ok_or(())? & 2 == 0
                {
                    break;
                }
                end += 1;
            }
            let base = paragraph_base(
                self.classes.get(start..end).ok_or(())?.iter().copied(),
                screen.alternate,
                self.base_setting,
            );
            for row in start..end {
                let target = if screen.row_flags.get(row).copied().ok_or(())? & 4 != 0 {
                    Base::Ltr
                } else {
                    base
                };
                let old = self.bases.get_mut(row).ok_or(())?;
                *dirty.get_mut(row).ok_or(())? |= *old != target;
                *old = target;
            }
            start = end;
        }
        Ok(())
    }
    fn row_miss(
        &mut self,
        screen: &Screen,
        geometry: Geometry,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
        options: (bool, u16, f32),
        scratch: &mut Scratch,
    ) -> Result<(), ()> {
        let (sprites, row, size) = options;
        let start = platform::fonts::ticks();
        let allocations = platform::allocation_count();
        let rtl = self.resolve_row(screen, row, &mut scratch.layout)?;
        self.icon_widths(screen, row)?;
        self.backgrounds(screen, geometry, row)?;
        if rtl {
            self.bidi_glyphs(
                screen,
                geometry,
                engine,
                attrs,
                (sprites, row, size),
                scratch,
            )?;
        } else {
            self.build_row(
                screen,
                geometry,
                engine,
                attrs,
                (sprites, row, size),
                scratch,
            )?;
        }
        self.decorations(screen, geometry, row)?;
        let cost = self.row_cost.get_mut(usize::from(rtl)).ok_or(())?;
        cost[0] += 1;
        cost[1] += u64::try_from(platform::fonts::elapsed_us(start)).map_err(|_| ())?;
        cost[2] += platform::allocation_count() - allocations;
        Ok(())
    }
    fn statistics(&self) -> String {
        format!(
            "shape-calls={} shape-allocations={} cache-capacity={} cache-bytes={} cache-hits={} cache-misses={} RTL-base-rows={} LTR-rows-us-allocs={:?} RTL-rows-us-allocs={:?}\n",
            self.shape_calls,
            self.shape_allocations,
            self.row_cache.capacity(),
            self.row_cache.storage_bytes(),
            self.row_cache.hits,
            self.row_cache.misses,
            self.bases.iter().filter(|&&b| b == Base::Rtl).count(),
            self.row_cost[0],
            self.row_cost[1]
        )
    }
    /// `background-opacity`: the backdrop quad (`backdrop`), or with
    /// `background-opacity-cells` the explicit backgrounds from `from`.
    fn see_through(&mut self, from: usize, backdrop: bool) {
        let (opacity, cells) = opacity();
        if opacity >= 1.0 || !(backdrop || cells) {
            return;
        }
        let end = if backdrop {
            from + 1
        } else {
            self.instances.len()
        };
        for instance in self.instances.get_mut(from..end).unwrap_or_default() {
            instance.color = translucent(instance.color, opacity);
        }
    }
    /// `window-padding-color = extend` / `extend-always`: each padding side
    /// takes the backgrounds of the cells along it. Ghostty's `extend` keeps
    /// the top or bottom padding plain on the primary screen when that edge
    /// row has a cell with the default background or a powerline glyph
    /// (Voyager7 does not track prompt rows, Ghostty's third case).
    fn padding_extend(&mut self, screen: &Screen, geometry: Geometry) {
        let mode = PADDING_COLOR.load(core::sync::atomic::Ordering::Relaxed);
        if mode == 0 || screen.rows == 0 || screen.cols == 0 {
            return;
        }
        let needed = 2 * (usize::from(screen.cols) + usize::from(screen.rows)) + 4;
        if self.instances.len() + needed > self.instances.capacity() {
            return;
        }
        let (Ok(width), Ok(height)) = (i32::try_from(self.width), i32::try_from(self.height))
        else {
            return;
        };
        let grid = geometry.grid_rect();
        let (cols, rows) = (screen.cols, screen.rows);
        let background = |row: u16, col: u16| {
            screen
                .cells
                .get(usize::from(row) * usize::from(cols) + usize::from(col))
                .map_or(screen.background, |c| c.background)
        };
        let cell = |row: u16, col: u16| {
            geometry.cell_rect(Cell {
                column: Column(col),
                row: Row(row),
            })
        };
        let extend_rows = mode == 2 || screen.alternate;
        // Top and bottom: runs of one colour along the edge row.
        for (row, top, bottom) in [(0, 0, grid.top.0), (rows - 1, grid.bottom.0, height)] {
            if bottom <= top || (!extend_rows && plain_row(screen, row)) {
                continue;
            }
            let mut col = 0;
            while col < cols {
                let color = background(row, col);
                let mut end = col + 1;
                while end < cols && background(row, end) == color {
                    end += 1;
                }
                let left = if col == 0 { 0 } else { cell(row, col).left.0 };
                let right = if end == cols {
                    width
                } else {
                    cell(row, end - 1).right.0
                };
                self.quad([left, top, right, bottom], [0.5 / 2048.0; 4], color);
                col = end;
            }
        }
        // Left and right: each row's edge cell, over the grid's height.
        for (col, left, right) in [(0, 0, grid.left.0), (cols - 1, grid.right.0, width)] {
            if right <= left {
                continue;
            }
            for row in 0..rows {
                let r = cell(row, col);
                self.quad(
                    [left, r.top.0, right, r.bottom.0],
                    [0.5 / 2048.0; 4],
                    background(row, col),
                );
            }
        }
    }
    fn assemble(&mut self, screen: &Screen, geometry: Geometry) -> Result<(), ()> {
        self.instances.clear();
        self.quad(
            [
                0,
                0,
                i32::try_from(self.width).map_err(|_| ())?,
                i32::try_from(self.height).map_err(|_| ())?,
            ],
            [0.5 / 2048.0; 4],
            screen.background,
        );
        self.see_through(0, true);
        self.padding_extend(screen, geometry);
        // Kitty images go where Ghostty draws them: below the backgrounds,
        // between backgrounds and text, and above the text (ADR 0017).
        self.image_quads(screen, geometry, v7_vt::render::Layer::BelowBackground);
        // All backgrounds precede glyphs, preserving overhang across row boundaries.
        for backgrounds in [true, false] {
            if !backgrounds {
                self.image_quads(screen, geometry, v7_vt::render::Layer::BelowText);
            }
            for row_index in 0..usize::from(screen.rows) {
                let row = self.rows.get(row_index).ok_or(())?;
                let split = usize::from(screen.cols);
                let instances = if backgrounds {
                    row.get(..split)
                } else {
                    row.get(split..)
                }
                .ok_or(())?;
                if self.instances.len() + instances.len() > self.instances.capacity() {
                    return Err(());
                }
                if !backgrounds && (self.selection.anchor.is_some() || self.searching) {
                    self.selection_glyphs(screen, geometry, row_index)?;
                    continue;
                }
                let offset = self.instances.len();
                self.instances.extend_from_slice(instances);
                if backgrounds {
                    for logical in 0..screen.cols {
                        let mark = self.mark(
                            screen,
                            u32::try_from(row_index).map_err(|_| ())? * u32::from(screen.cols)
                                + u32::from(logical),
                        );
                        if mark != 0 {
                            let instance = self
                                .instances
                                .get_mut(offset + usize::from(logical))
                                .ok_or(())?;
                            let source = screen
                                .cells
                                .get(row_index * usize::from(screen.cols) + usize::from(logical))
                                .ok_or(())?;
                            instance.color = rgba(marked_colors(screen, source, mark).0);
                        }
                    }
                    v7_gpu_d3d11::backgrounds::compact(
                        &mut self.instances,
                        offset,
                        rgba(screen.background),
                    );
                    self.see_through(offset, false);
                }
            }
        }
        self.link_underlines(screen, geometry)?;
        self.cursor(screen, geometry);
        self.mark_box(screen, geometry);
        self.image_quads(screen, geometry, v7_vt::render::Layer::AboveText);
        self.scrollbar_quads(screen);
        self.dim_quad()
    }
    /// The scrollbar over the grid and images, under an unfocused split's
    /// dimming (`crate::scrollbar`).
    fn scrollbar_quads(&mut self, screen: &Screen) {
        let drawing = core::mem::take(&mut self.scrollbar);
        for quad in &drawing.quads {
            if self.instances.len() >= self.instances.capacity() {
                break;
            }
            self.quad(quad.rect, [0.5 / 2048.0; 4], [0; 3]);
            if let Some(last) = self.instances.last_mut() {
                last.color = crate::scrollbar::rgba(quad.paint, drawing.alpha, screen);
            }
        }
        self.scrollbar = drawing;
    }
    fn link_underlines(&mut self, screen: &Screen, geometry: Geometry) -> Result<(), ()> {
        let cols = u32::from(screen.cols);
        for index in core::mem::take(&mut self.links) {
            let mut cell = index;
            // A wide character's spacer tail is underlined with its head.
            while let Some(source) = screen.cells.get(usize::try_from(cell).map_err(|_| ())?) {
                if cell != index && (cell % cols == 0 || source.wide != 2) {
                    break;
                }
                let kind = if source.style.underline == 1 { 2 } else { 1 };
                let uv = self.decoration(geometry, kind)?;
                let row = u16::try_from(cell / cols).map_err(|_| ())?;
                let rect = geometry.cell_rect(Cell {
                    column: Column(
                        self.visual_column(row, u16::try_from(cell % cols).map_err(|_| ())?),
                    ),
                    row: Row(row),
                });
                if self.instances.len() < self.instances.capacity() {
                    self.solid_rect(rect, uv, source.style.underline_color);
                }
                cell += 1;
            }
            self.links.push(index);
        }
        Ok(())
    }
    /// An unfocused split's dimming rectangle over everything, last.
    fn dim_quad(&mut self) -> Result<(), ()> {
        if let Some(color) = self.dim {
            let (width, height) = (
                i32::try_from(self.width).map_err(|_| ())?,
                i32::try_from(self.height).map_err(|_| ())?,
            );
            self.quad([0, 0, width, height], [0.5 / 2048.0; 4], [0; 3]);
            if let Some(last) = self.instances.last_mut() {
                last.color = color;
            }
        }
        Ok(())
    }
    fn selection_glyphs(
        &mut self,
        screen: &Screen,
        geometry: Geometry,
        row: usize,
    ) -> Result<(), ()> {
        let glyphs = self
            .rows
            .get(row)
            .and_then(|r| r.get(usize::from(screen.cols)..))
            .ok_or(())?;
        for glyph in glyphs {
            for visual in 0..screen.cols {
                let logical = self
                    .inverse_maps
                    .get(row)
                    .and_then(|m| m.get(usize::from(visual)))
                    .copied()
                    .unwrap_or(visual);
                let mark = self.mark(
                    screen,
                    u32::try_from(row).map_err(|_| ())? * u32::from(screen.cols)
                        + u32::from(logical),
                );
                let rect = geometry.cell_rect(Cell {
                    column: Column(visual),
                    row: Row(u16::try_from(row).map_err(|_| ())?),
                });
                let width = f32::from(u16::try_from(self.width).map_err(|_| ())?);
                let bounds = [
                    if visual == 0 {
                        glyph.rect[0]
                    } else {
                        f32::from(i16::try_from(rect.left.0).map_err(|_| ())?) * 2.0 / width - 1.0
                    },
                    glyph.rect[1],
                    if visual + 1 == screen.cols {
                        glyph.rect[2]
                    } else {
                        f32::from(i16::try_from(rect.right.0).map_err(|_| ())?) * 2.0 / width - 1.0
                    },
                    glyph.rect[3],
                ];
                if let Some(mut clipped) = clip_instance(*glyph, bounds) {
                    if mark != 0 && glyph.color[3] >= 0.0 {
                        let source = screen
                            .cells
                            .get(row * usize::from(screen.cols) + usize::from(logical))
                            .ok_or(())?;
                        clipped.color = rgba(marked_colors(screen, source, mark).1);
                    }
                    if self.instances.len() == self.instances.capacity() {
                        return Err(());
                    }
                    self.instances.push(clipped);
                }
            }
        }
        Ok(())
    }
    fn visual_column(&self, row: u16, logical: u16) -> u16 {
        self.maps
            .get(usize::from(row))
            .and_then(|m| m.get(usize::from(logical)))
            .copied()
            .unwrap_or(logical)
    }
    fn invert_maps(&mut self) -> Result<(), ()> {
        for (map, inverse) in self.maps.iter().zip(&mut self.inverse_maps) {
            for (logical, &visual) in map.iter().enumerate() {
                *inverse.get_mut(usize::from(visual)).ok_or(())? =
                    u16::try_from(logical).map_err(|_| ())?;
            }
        }
        Ok(())
    }
    fn logical_column(&self, row: u16, visual: u16) -> u16 {
        self.inverse_maps
            .get(usize::from(row))
            .and_then(|m| m.get(usize::from(visual)))
            .copied()
            .unwrap_or(visual)
    }
    fn resolve_row(
        &mut self,
        screen: &Screen,
        row: u16,
        layout: &mut v7_text::bidi::RowLayout,
    ) -> Result<bool, ()> {
        let sources = screen
            .cells
            .chunks_exact(usize::from(screen.cols))
            .nth(usize::from(row))
            .ok_or(())?;
        let base = *self.bases.get(usize::from(row)).ok_or(())?;
        let rtl = self.implicit_bidi
            && (base == Base::Rtl || sources.iter().any(|c| v7_text::bidi::contains_rtl(&c.text)));
        if !rtl {
            for (column, visual) in self
                .maps
                .get_mut(usize::from(row))
                .ok_or(())?
                .iter_mut()
                .enumerate()
            {
                *visual = u16::try_from(column).map_err(|_| ())?;
            }
            return Ok(false);
        }
        let mut cells = [v7_text::bidi::Cell { text: "", width: 1 }; 256];
        let mut count = 0;
        for source in screen
            .cells
            .chunks_exact(usize::from(screen.cols))
            .nth(usize::from(row))
            .ok_or(())?
        {
            if source.wide == 2 || source.wide == 3 {
                continue;
            }
            *cells.get_mut(count).ok_or(())? = v7_text::bidi::Cell {
                text: &source.text,
                width: if source.wide == 1 { 2 } else { 1 },
            };
            count += 1;
        }
        layout.resolve(
            cells.get(..count).ok_or(())?,
            if self.implicit_bidi {
                v7_text::bidi::Mode::Implicit(base)
            } else {
                v7_text::bidi::Mode::Explicit
            },
            screen.context(row),
        );
        let map = self.maps.get_mut(usize::from(row)).ok_or(())?;
        for (logical, target) in map.iter_mut().enumerate() {
            *target = layout
                .logical_to_visual()
                .get(logical)
                .copied()
                .unwrap_or(u16::try_from(logical).map_err(|_| ())?);
        }
        Ok(true)
    }
    fn bidi_glyphs(
        &mut self,
        screen: &Screen,
        geometry: Geometry,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
        options: (bool, u16, f32),
        scratch: &mut Scratch,
    ) -> Result<(), ()> {
        let (sprites, row, size) = options;
        let sources = screen
            .cells
            .chunks_exact(usize::from(screen.cols))
            .nth(usize::from(row))
            .ok_or(())?;
        // Shape full context for each used face style; color boundaries never break joining.
        for variant in 0..4 {
            if !sources
                .iter()
                .any(|c| usize::from(c.style.bold()) + 2 * usize::from(c.style.italic()) == variant)
            {
                continue;
            }
            self.weight =
                if variant & 1 != 0 { 700 } else { 400 } + if variant & 2 != 0 { 1000 } else { 0 };
            let styled = attrs
                .clone()
                .weight(v7_text::fontdb::Weight(if variant & 1 != 0 {
                    700
                } else {
                    400
                }))
                .style(if variant & 2 != 0 {
                    v7_text::fontdb::Style::Italic
                } else {
                    v7_text::fontdb::Style::Normal
                });
            let before = platform::allocation_count();
            scratch.layout.shape(
                engine,
                &styled,
                size,
                u16::try_from(geometry.cell_width_px().0).map_err(|_| ())?,
            );
            self.shape_allocations += platform::allocation_count() - before;
            self.shape_calls += 1;
            self.bidi_overlay(
                sources,
                geometry,
                engine,
                (sprites, row, size, variant),
                &scratch.layout,
                &mut scratch.bitmap,
            )?;
        }
        for (column, source) in sources.iter().enumerate() {
            if !source.style.invisible() {
                let rtl = scratch.layout.directions().get(column)
                    == Some(&v7_text::Direction::RightToLeft);
                self.whole_cell(
                    source,
                    (
                        self.visual_column(row, u16::try_from(column).map_err(|_| ())?),
                        row,
                    ),
                    geometry,
                    (sprites, rtl),
                )?;
            }
        }
        Ok(())
    }
    fn bidi_overlay(
        &mut self,
        sources: &[crate::screen::Cell],
        geometry: Geometry,
        engine: &mut Engine,
        options: (bool, u16, f32, usize),
        layout: &v7_text::bidi::RowLayout,
        bitmap: &mut Bitmap,
    ) -> Result<(), ()> {
        let (sprites, row, size, variant) = options;
        for anchored in layout.glyphs() {
            let source = sources
                .get(usize::from(anchored.logical_column))
                .ok_or(())?;
            if source.style.invisible()
                || usize::from(source.style.bold()) + 2 * usize::from(source.style.italic())
                    != variant
            {
                continue;
            }
            if self.claims(source, sprites) {
                continue;
            }
            let glyph = &anchored.glyph;
            self.missing_clusters += usize::from(glyph.glyph_id() == 0);
            let baseline = geometry.glyph_baseline(Cell {
                column: Column(anchored.visual_column),
                row: Row(row),
            });
            let policy = self.grid_policy(&source.text);
            // Reordered rows keep icons in their own cell.
            let icon = if policy.is_none() && glyph.glyph_id() != 0 {
                self.icon(&source.text, anchored.logical_column, 1)
            } else {
                None
            };
            let raster = self.raster(engine, glyph, (size, policy, icon), bitmap)?;
            if raster.width == 0 || raster.height == 0 {
                continue;
            }
            let (dx, dy) = if raster.constrained {
                (-glyph.x(), 0.0)
            } else {
                glyph.offset()
            };
            let left = baseline.x.0 + raster.left + nostalgia::offset(glyph.x() + dx, policy);
            let top = baseline.y.0 - raster.top - nostalgia::offset(dy, policy);
            self.quad(
                [left, top, left + raster.width, top + raster.height],
                raster.uv,
                if raster.color {
                    [255; 3]
                } else {
                    source.foreground
                },
            );
            if raster.color {
                self.instances.last_mut().ok_or(())?.color[3] = -1.0;
            }
        }
        Ok(())
    }
    fn build_row(
        &mut self,
        screen: &Screen,
        geometry: Geometry,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
        options: (bool, u16, f32),
        scratch: &mut Scratch,
    ) -> Result<(), ()> {
        let (sprites, row, size) = options;
        let mut column = 0;
        while column < screen.cols {
            let first = screen
                .cells
                .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                .ok_or(())?;
            let color = first.foreground;
            let style = first.style;
            if style.invisible() {
                column += 1;
                continue;
            }
            if self.whole_cell(first, (column, row), geometry, (sprites, false))? {
                column += 1;
                continue;
            }
            let text = &mut scratch.text;
            text.clear();
            let mapping = &mut scratch.mapping;
            mapping.clear();
            while column < screen.cols {
                let source = screen
                    .cells
                    .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                    .ok_or(())?;
                if source.foreground != color
                    || source.style != style
                    || self.claims(source, sprites)
                {
                    break;
                }
                if source.wide != 2 && source.wide != 3 {
                    mapping.push((text.len(), column));
                    text.push_str(if source.text.is_empty() {
                        " "
                    } else {
                        &source.text
                    });
                }
                if text.len() > 16 * 1024 {
                    return Err(());
                }
                column += 1;
            }
            self.weight =
                if style.bold() { 700 } else { 400 } + if style.italic() { 1000 } else { 0 };
            let styled = attrs
                .clone()
                .weight(v7_text::fontdb::Weight(if style.bold() {
                    700
                } else {
                    400
                }))
                .style(if style.italic() {
                    v7_text::fontdb::Style::Italic
                } else {
                    v7_text::fontdb::Style::Normal
                });
            let before = platform::allocation_count();
            engine.shape(text, &styled, size, &mut scratch.run);
            self.shape_allocations += platform::allocation_count() - before;
            self.shape_calls += 1;
            self.missing_clusters += scratch.run.missing_clusters().len();
            self.glyphs(engine, geometry, row, size, color, scratch)?;
        }
        Ok(())
    }
    fn glyphs(
        &mut self,
        engine: &mut Engine,
        geometry: Geometry,
        row: u16,
        size: f32,
        color: [u8; 3],
        scratch: &mut Scratch,
    ) -> Result<(), ()> {
        for glyph in scratch.run.glyphs() {
            let col = scratch
                .mapping
                .iter()
                .rev()
                .find(|(byte, _)| *byte <= glyph.cluster().start as usize)
                .ok_or(())?
                .1;
            if glyph.glyph_id() == 0 {
                let range = glyph.cluster();
                let cluster = scratch
                    .text
                    .get(range.start as usize..range.end as usize)
                    .unwrap_or_default();
                if self.fallback_sprite(cluster, color, (col, row), geometry)? {
                    continue;
                }
            }
            let baseline = geometry.glyph_baseline(Cell {
                column: Column(col),
                row: Row(row),
            });
            let range = glyph.cluster();
            let cluster = scratch
                .text
                .get(range.start as usize..range.end as usize)
                .unwrap_or_default();
            let policy = self.grid_policy(cluster);
            let icon = if policy.is_none() && glyph.glyph_id() != 0 {
                self.icon(cluster, col, 2)
            } else {
                None
            };
            let raster = self.raster(engine, glyph, (size, policy, icon), &mut scratch.bitmap)?;
            if raster.width == 0 || raster.height == 0 {
                continue;
            }
            let uv = raster.uv;
            let (dx, dy) = if raster.constrained {
                (0.0, 0.0)
            } else {
                glyph.offset()
            };
            let left = baseline.x.0 + raster.left + nostalgia::offset(dx, policy);
            let top = baseline.y.0 - raster.top - nostalgia::offset(dy, policy);
            self.quad(
                [left, top, left + raster.width, top + raster.height],
                uv,
                if raster.color { [255; 3] } else { color },
            );
            if raster.color {
                self.instances.last_mut().ok_or(())?.color[3] = -1.0;
            }
        }
        Ok(())
    }
    // Frame fixes physical size, variation defaults and integer raster origin.
    // Cache keys include face, glyph, weight/style, hinting and the nostalgia pixel
    // policy; monochrome color is applied in the shader.
    fn raster(
        &mut self,
        engine: &mut Engine,
        glyph: &Glyph,
        (size, grid, icon): (f32, Option<v7_text::nostalgia::PixelGrid>, Icon),
        bitmap: &mut Bitmap,
    ) -> Result<Raster, ()> {
        let policy = (engine.raster_hinting(), grid);
        if let Some((.., raster)) = self.cache.iter().find(|(key, weight, cached, i, _)| {
            *weight == self.weight
                && *cached == policy
                && *i == icon
                && key.font_id() == glyph.font_id()
                && key.glyph_id() == glyph.glyph_id()
        }) {
            return Ok(*raster);
        }
        assert!(self.cache.len() < 4096);
        let constraint =
            icon.and_then(|(cp, width)| Some((v7_text::nerd_font::render_constraint(cp)?, width)));
        let constrained = match (constraint, &self.icon_metrics) {
            (Some((constraint, width)), Some(metrics)) => {
                engine.rasterize_constrained(glyph, size, (&constraint, width), metrics, bitmap)
            }
            _ => false,
        };
        if !constrained {
            if let Some(grid) = grid {
                engine.rasterize_grid(glyph, size, grid, bitmap);
            } else {
                engine.rasterize(glyph, size, bitmap);
            }
        }
        if bitmap.format() == BitmapFormat::Rgba {
            self.color_glyphs += 1;
        }
        let raster = Raster {
            uv: if bitmap.width() > 0 && bitmap.height() > 0 {
                self.insert(bitmap)?
            } else {
                [0.0; 4]
            },
            left: bitmap.left(),
            top: bitmap.top(),
            width: i32::try_from(bitmap.width()).map_err(|_| ())?,
            height: i32::try_from(bitmap.height()).map_err(|_| ())?,
            color: bitmap.format() == BitmapFormat::Rgba,
            constrained,
        };
        self.cache
            .push((glyph.clone(), self.weight, policy, icon, raster));
        Ok(raster)
    }
    fn backgrounds(&mut self, screen: &Screen, geometry: Geometry, row: u16) -> Result<(), ()> {
        for column in 0..screen.cols {
            let source = screen
                .cells
                .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                .ok_or(())?;
            let cell = Cell {
                column: Column(self.visual_column(row, column)),
                row: Row(row),
            };
            let rect = geometry.cell_rect(cell);
            self.quad(
                [rect.left.0, rect.top.0, rect.right.0, rect.bottom.0],
                [0.5 / 2048.0; 4],
                source.background,
            );
        }
        Ok(())
    }
    fn copy_pixels(&mut self, width: u32, height: u32, data: &[u8], color: bool) -> Result<(), ()> {
        assert!(!color);
        for (row, source) in data
            .chunks_exact(width as usize)
            .take(height as usize)
            .enumerate()
        {
            let offset = (self.y as usize + row) * ATLAS_SIZE as usize + self.x as usize;
            self.atlas
                .get_mut(offset..offset + source.len())
                .ok_or(())?
                .copy_from_slice(source);
        }
        Ok(())
    }
    fn insert_color(&mut self, bitmap: &Bitmap) -> Result<[f32; 4], ()> {
        let (width, height) = (bitmap.width(), bitmap.height());
        let [mut x, mut y, mut row_height] = self.color_position;
        if x + width + 1 >= 256 {
            x = 1;
            y += row_height + 1;
            row_height = 0;
        }
        if y + height + 1 >= 256 {
            return Err(());
        }
        for row in 0..height {
            for col in 0..width {
                let offset = ((row * width + col) * 4) as usize;
                let [red, green, blue, alpha]: [u8; 4] = bitmap
                    .data()
                    .get(offset..offset + 4)
                    .ok_or(())?
                    .try_into()
                    .map_err(|_| ())?;
                let target = (((y + row) * 256 + x + col) * 4) as usize;
                self.color_atlas
                    .get_mut(target..target + 4)
                    .ok_or(())?
                    .copy_from_slice(&[
                        premultiply(red, alpha),
                        premultiply(green, alpha),
                        premultiply(blue, alpha),
                        alpha,
                    ]);
            }
        }
        self.color_position = [x + width + 1, y, row_height.max(height)];
        Ok([x, y, x + width, y + height].map(|v| f32::from(u16::try_from(v).unwrap_or(0)) / 256.0))
    }
    fn sprite(
        &mut self,
        source: &crate::screen::Cell,
        column: u16,
        row: u16,
        geometry: Geometry,
    ) -> Result<bool, ()> {
        let Some(character) = source.text.chars().next().filter(|ch| is_sprite(*ch)) else {
            return Ok(false);
        };
        self.draw_sprite(character, source.foreground, (column, row), geometry)
    }
    /// Draw a last-resort sprite for a cluster no face could shape (glyph id 0).
    fn fallback_sprite(
        &mut self,
        cluster: &str,
        color: [u8; 3],
        cell: (u16, u16),
        geometry: Geometry,
    ) -> Result<bool, ()> {
        let mut characters = cluster.chars();
        let (Some(character), None) = (characters.next(), characters.next()) else {
            return Ok(false);
        };
        let mut probe = [0_u8; 1];
        if !v7_text::sprite::rasterize_fallback(character, 1, 1, &mut probe) {
            return Ok(false);
        }
        self.draw_sprite(character, color, cell, geometry)
    }
    fn draw_sprite(
        &mut self,
        character: char,
        color: [u8; 3],
        (column, row): (u16, u16),
        geometry: Geometry,
    ) -> Result<bool, ()> {
        let width = u16::try_from(geometry.cell_width_px().0).map_err(|_| ())?;
        let height = u16::try_from(geometry.cell_height_px().0).map_err(|_| ())?;
        let uv = if let Some((_, uv)) = self.sprite_uv.iter().find(|(ch, _)| *ch == character) {
            *uv
        } else if let Some(uv) = self.base_grid_sprite(character)? {
            self.sprite_uv.push((character, uv));
            uv
        } else {
            let mut mask = core::mem::take(&mut self.sprite_mask);
            let size = usize::from(width) * usize::from(height);
            let data = mask.get_mut(..size).ok_or(())?;
            if !v7_text::sprite::rasterize(character, width, height, data) {
                v7_text::sprite::rasterize_fallback(character, width, height, data);
            }
            let uv = self.insert_data(u32::from(width), u32::from(height), data, false)?;
            self.sprite_mask = mask;
            self.sprite_uv.push((character, uv));
            uv
        };
        let rect = geometry.cell_rect(Cell {
            column: Column(column),
            row: Row(row),
        });
        self.solid_rect(rect, uv, color);
        Ok(true)
    }
    fn solid_rect(&mut self, rect: v7_core::PhysicalRect, uv: [f32; 4], color: [u8; 3]) {
        self.quad(
            [rect.left.0, rect.top.0, rect.right.0, rect.bottom.0],
            uv,
            color,
        );
    }
    fn decorations(&mut self, screen: &Screen, geometry: Geometry, row: u16) -> Result<(), ()> {
        for column in 0..screen.cols {
            let source = screen
                .cells
                .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                .ok_or(())?;
            if source.style.invisible() {
                continue;
            }
            let cell = Cell {
                column: Column(self.visual_column(row, column)),
                row: Row(row),
            };
            if source.style.strike() {
                self.solid_rect(
                    geometry.strikethrough_rect(cell),
                    [0.5 / 2048.0; 4],
                    source.foreground,
                );
            }
            let kind = usize::try_from(source.style.underline).map_err(|_| ())?;
            if kind == 0 {
                continue;
            }
            let uv = self.decoration(geometry, kind)?;
            self.solid_rect(geometry.cell_rect(cell), uv, source.style.underline_color);
        }
        Ok(())
    }
    fn decoration(&mut self, geometry: Geometry, kind: usize) -> Result<[f32; 4], ()> {
        if let Some(uv) = self.decoration_uv.get(kind).copied().flatten() {
            return Ok(uv);
        }
        let cell = Cell {
            column: Column(0),
            row: Row(0),
        };
        let bounds = geometry.cell_rect(cell);
        let rect = geometry.underline_rect(cell);
        let width = u32::try_from(bounds.width().0).map_err(|_| ())?;
        let height = u32::try_from(bounds.height().0).map_err(|_| ())?;
        let mut mask = core::mem::take(&mut self.sprite_mask);
        let data = mask.get_mut(..(width * height) as usize).ok_or(())?;
        data.fill(0);
        let pixel = self.pixel_scale();
        for y in 0..height {
            for x in 0..width {
                // Patterns step in font pixels in nostalgia mode.
                let phase = i32::try_from(x / u32::from(pixel)).map_err(|_| ())?;
                if (kind == 4 && phase % 2 != 0) || (kind == 5 && phase % 6 >= 4) {
                    continue;
                }
                let offset = if kind == 3 {
                    ((phase % 4 - 1).abs() - 1) * i32::from(pixel)
                } else {
                    0
                };
                let top = rect.top.0 - bounds.top.0 + offset;
                let bottom = rect.bottom.0 - bounds.top.0 + offset;
                let y = i32::try_from(y).map_err(|_| ())?;
                let gap = 2 * i32::from(pixel);
                if (y >= top && y < bottom) || (kind == 2 && y >= top - gap && y < bottom - gap) {
                    *data
                        .get_mut(usize::try_from(y).map_err(|_| ())? * width as usize + x as usize)
                        .ok_or(())? = 255;
                }
            }
        }
        let uv = self.insert_data(width, height, data, false)?;
        self.sprite_mask = mask;
        *self.decoration_uv.get_mut(kind).ok_or(())? = Some(uv);
        Ok(uv)
    }
    /// Mark mode's box inside the selection's end cell, in the selected
    /// text's colour so it shows on the highlight; a wide character's box
    /// covers both its cells.
    fn mark_box(&mut self, screen: &Screen, geometry: Geometry) {
        let selection = self.selection;
        if !selection.mark || selection.anchor.is_none() {
            return;
        }
        let cols = u32::from(screen.cols.max(1));
        let (Ok(row), Ok(mut column)) = (
            u16::try_from(selection.end / cols),
            u16::try_from(selection.end % cols),
        ) else {
            return;
        };
        let index = usize::from(row) * usize::from(screen.cols) + usize::from(column);
        if row >= screen.rows {
            return;
        }
        let Some(mut source) = screen.cells.get(index) else {
            return;
        };
        if source.wide == 2 && column > 0 {
            column -= 1;
            source = screen.cells.get(index - 1).unwrap_or(source);
        }
        let mut rect = geometry.cell_rect(Cell {
            column: Column(self.visual_column(row, column)),
            row: Row(row),
        });
        if source.wide == 1 {
            rect.right.0 += geometry.cell_width_px().0;
        }
        let color = marked_colors(screen, source, 3).1;
        // One pixel (a font pixel in nostalgia mode): a cell's glyph stays legible.
        let t = i32::from(self.pixel_scale());
        let (left, top, right, bottom) = (rect.left.0, rect.top.0, rect.right.0, rect.bottom.0);
        for edges in [
            [left, top, right, top + t],
            [left, bottom - t, right, bottom],
            [left, top, left + t, bottom],
            [right - t, top, right, bottom],
        ] {
            if self.instances.len() < self.instances.capacity() {
                self.quad(edges, [0.5 / 2048.0; 4], color);
            }
        }
    }
    fn cursor(&mut self, screen: &Screen, geometry: Geometry) {
        let cursor = screen.cursor;
        if !cursor.visible || !cursor.positioned {
            return;
        }
        let visual = self.visual_column(cursor.row, cursor.column);
        assert_eq!(self.logical_column(cursor.row, visual), cursor.column);
        let cell = Cell {
            column: Column(visual),
            row: Row(cursor.row),
        };
        // Two device pixels, or two font pixels in nostalgia mode.
        let thickness = v7_core::PhysicalPx(2 * i32::from(self.pixel_scale()));
        let shape = match cursor.shape {
            0 => v7_core::CursorShape::Bar(thickness),
            2 => v7_core::CursorShape::Underline(thickness),
            _ => v7_core::CursorShape::Block,
        };
        let rect = geometry.cursor_rect(cell, shape);
        let source = screen
            .cells
            .get(usize::from(cursor.row) * usize::from(screen.cols) + usize::from(cursor.column));
        let foreground = source.map_or(screen.foreground, |c| c.foreground);
        let background = source.map_or(screen.background, |c| c.background);
        let color = screen.cursor_color.unwrap_or_else(|| {
            screen
                .colors
                .cursor
                .map_or(screen.foreground, |c| c.resolve(foreground, background))
        });
        let color = v7_core::colors::blend(color, background, self.cursor_opacity);
        if cursor.shape == 3 {
            for edges in [
                [rect.left.0, rect.top.0, rect.right.0, rect.top.0 + 1],
                [rect.left.0, rect.bottom.0 - 1, rect.right.0, rect.bottom.0],
                [rect.left.0, rect.top.0, rect.left.0 + 1, rect.bottom.0],
                [rect.right.0 - 1, rect.top.0, rect.right.0, rect.bottom.0],
            ] {
                self.quad(edges, [0.5 / 2048.0; 4], color);
            }
        } else {
            self.solid_rect(rect, [0.5 / 2048.0; 4], color);
            if cursor.shape == 1 {
                self.cursor_text(
                    screen,
                    screen
                        .colors
                        .cursor_text
                        .map_or(screen.background, |c| c.resolve(foreground, background)),
                );
            }
        }
    }
    fn cursor_text(&mut self, screen: &Screen, color: [u8; 3]) {
        let row = screen.cursor.row;
        let Some(cursor) = self.instances.last().copied() else {
            return;
        };
        let Some(instances) = self.rows.get(usize::from(row)) else {
            return;
        };
        for glyph in instances {
            if glyph.uv.map(f32::to_bits) == [f32::to_bits(0.5 / 2048.0); 4] {
                continue;
            }
            if let Some(mut clipped) = clip_instance(*glyph, cursor.rect) {
                if glyph.color[3] >= 0.0 {
                    clipped.color = rgba(color);
                }
                assert!(self.instances.len() < self.instances.capacity());
                self.instances.push(clipped);
            }
        }
    }
    fn insert(&mut self, bitmap: &Bitmap) -> Result<[f32; 4], ()> {
        if bitmap.format() == BitmapFormat::Rgba {
            return self.insert_color(bitmap);
        }
        self.insert_data(
            bitmap.width(),
            bitmap.height(),
            bitmap.data(),
            bitmap.format() == BitmapFormat::Rgba,
        )
    }
    fn insert_data(
        &mut self,
        width: u32,
        height: u32,
        data: &[u8],
        color: bool,
    ) -> Result<[f32; 4], ()> {
        if width + 2 >= ATLAS_SIZE || height + 2 >= ATLAS_SIZE {
            return Err(());
        }
        if self.x + width + 1 >= ATLAS_SIZE {
            self.x = 1;
            self.y += self.row_height + 1;
            self.row_height = 0;
        }
        if self.y + height + 1 >= ATLAS_SIZE {
            return Err(());
        }
        self.copy_pixels(width, height, data, color)?;
        let uv = [
            f32::from(u16::try_from(self.x).unwrap_or(u16::MAX)) / 2048.0,
            f32::from(u16::try_from(self.y).unwrap_or(u16::MAX)) / 2048.0,
            f32::from(u16::try_from(self.x + width).unwrap_or(u16::MAX)) / 2048.0,
            f32::from(u16::try_from(self.y + height).unwrap_or(u16::MAX)) / 2048.0,
        ];
        self.x += width + 1;
        self.row_height = self.row_height.max(height);
        Ok(uv)
    }
}

// Bounded nearest-pixel conversion without a platform math/CRT import.
fn round_pixel(value: f32) -> i32 {
    assert!(value.is_finite());
    assert!(value.abs() < 32768.0);
    let mut remainder = value.abs();
    let mut result = 0_i32;
    for bit in (0..15).rev() {
        let step = 1_i16 << bit;
        if remainder >= f32::from(step) {
            remainder -= f32::from(step);
            result += i32::from(step);
        }
    }
    if remainder >= 0.5 {
        result += 1;
    }
    if value < 0.0 { -result } else { result }
}

fn premultiply(value: u8, alpha: u8) -> u8 {
    u8::try_from((u16::from(value) * u16::from(alpha) + 127) / 255).unwrap_or(0)
}
fn is_sprite(ch: char) -> bool {
    matches!(u32::from(ch),0x2500..=0x259f|0xe0b0..=0xe0b3)
}

fn clip_instance(mut instance: Instance, rect: [f32; 4]) -> Option<Instance> {
    let [left, top, right, bottom] = instance.rect;
    let clipped = [
        left.max(rect[0]),
        top.min(rect[1]),
        right.min(rect[2]),
        bottom.max(rect[3]),
    ];
    if clipped[0] >= clipped[2] || clipped[1] <= clipped[3] {
        return None;
    }
    let [u0, v0, u1, v1] = instance.uv;
    instance.uv = [
        u0 + (u1 - u0) * (clipped[0] - left) / (right - left),
        v0 + (v1 - v0) * (clipped[1] - top) / (bottom - top),
        u0 + (u1 - u0) * (clipped[2] - left) / (right - left),
        v0 + (v1 - v0) * (clipped[3] - top) / (bottom - top),
    ];
    instance.rect = clipped;
    Some(instance)
}

// Offscreen ConPTY + VT + frame-builder measurement, usable in guest session 0.
pub fn burst(arguments: &[String]) -> Result<(), ()> {
    let output = arguments
        .iter()
        .position(|a| a == "--render-burst")
        .and_then(|i| arguments.get(i + 1))
        .ok_or(())?;
    let shell = burst_shell(arguments);
    let mut terminal = v7_vt::Terminal::new(80, 24).map_err(|_| ())?;
    let mut state = v7_vt::render::RenderState::new().map_err(|_| ())?;
    state.update(&mut terminal).map_err(|_| ())?;
    let mut screen = Screen::capture(&mut state)?;
    let (mut engine, _) = crate::fonts::configure(&screen, "")?;
    let attrs = Attrs::new().family(Family::Monospace);
    let geometry = geometry(&screen, &mut engine, &attrs)?;
    let width = u32::try_from(geometry.grid_rect().right.0 + 4).map_err(|_| ())?;
    let height = u32::try_from(geometry.grid_rect().bottom.0 + 4).map_err(|_| ())?;
    let mut renderer = Renderer::new(None, width, height, true).map_err(|_| ())?;
    let mut frame = Frame::new(width, height, true, &screen);
    frame.build(&screen, geometry, &mut engine, &attrs, true)?;
    renderer
        .configure(&frame.atlas, &frame.color_atlas, &frame.instances)
        .map_err(|_| ())?;
    state.clean().map_err(|_| ())?;
    let mut child =
        v7_backend_conpty::ConPty::start(shell, 80, 24, core::ptr::null_mut()).map_err(|_| ())?;
    let mut frames = 0;
    let before = platform::allocation_count();
    let mut idle_ticks = 0;
    for _ in 0..3000 {
        let changed = crate::backend::drain(&mut child, &mut terminal);
        if changed {
            state.update(&mut terminal).map_err(|_| ())?;
            // The burst geometry is fixed; a VT-driven resize (DECCOLM)
            // invalidates the measurement, so stop with an error.
            if screen.update(&mut state)? {
                return Err(());
            }
            live_frame(
                &mut renderer,
                &mut frame,
                &screen,
                geometry,
                &mut engine,
                &attrs,
                true,
            )?;
            state.clean().map_err(|_| ())?;
            renderer.paint().map_err(|_| ())?;
            frames += 1;
        }
        idle_ticks = if changed { 0 } else { idle_ticks + 1 };
        if child.exit_code().is_some() && idle_ticks >= 100 {
            break;
        }
        platform::pause_ms(1);
    }
    let allocations = platform::allocation_count() - before;
    verify_cached_frames(&mut frame, &mut screen, geometry, &mut engine, &attrs, true)?;
    let report = format!(
        "frames={frames} pipeline-allocations={allocations} repeated-dirty-frame-allocations=0 unchanged-frame-allocations=0\n{}",
        frame.statistics()
    );
    platform::write_file(
        &format!("{output}.screen.txt"),
        terminal.dump().map_err(|_| ())?.as_bytes(),
    )
    .map_err(|_| ())?;
    platform::write_file(output, report.as_bytes()).map_err(|_| ())
}

fn burst_shell(arguments: &[String]) -> &str {
    let default_shell = if arguments.iter().any(|a| a == "--arabic-burst") {
        r"powershell.exe -NoProfile -Command Get-Content -Encoding UTF8 C:\v7\b9\render\fixtures\bidi-arabic.vt"
    } else {
        r"cmd.exe /c dir /s C:\Windows\System32"
    };
    arguments
        .iter()
        .position(|a| a == "--shell")
        .and_then(|i| arguments.get(i + 1))
        .map_or(default_shell, String::as_str)
}

fn install_clipboard(
    terminal: &mut v7_vt::Terminal,
    window: &platform::Window,
    session: Session<'_>,
    notifications: v7_core::notifications::Notifications,
) -> Result<(), ()> {
    terminal
        .clipboard(
            alloc::boxed::Box::new(crate::clipboard::Clipboard {
                owner: window.handle(),
                settings: session.interaction.clone(),
                notifications,
            }),
            session.interaction.clipboard_limit,
        )
        .map_err(|_| ())?;
    Ok(())
}

fn diagnostic_path(arguments: &[String]) -> Option<Vec<u16>> {
    arguments
        .iter()
        .position(|a| a == "--diag-file")
        .and_then(|i| arguments.get(i + 1))
        .map(|path| path.encode_utf16().chain(core::iter::once(0)).collect())
}

#[derive(Default)]
struct RenderHold {
    start: Option<i64>,
    serial: u64,
}
impl RenderHold {
    fn active(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        window: &platform::Window,
        changed: &mut bool,
    ) -> Result<bool, ()> {
        let serial = terminal.hold_serial();
        if terminal.mode(2026) {
            if self.start.is_none() || serial != self.serial {
                self.start = Some(platform::fonts::ticks());
                window.render_hold_timer(true);
            }
            if self
                .start
                .is_some_and(|start| platform::fonts::elapsed_us(start) >= 1_000_000)
            {
                terminal.expire_render_hold().map_err(|_| ())?;
                *changed = true;
            }
        }
        self.serial = serial;
        if !terminal.mode(2026) && self.start.take().is_some() {
            window.render_hold_timer(false);
        }
        Ok(terminal.mode(2026))
    }
}

/// The native Settings window, with this configuration's loaders.
fn open_settings(window: &mut platform::Window) -> Result<(), String> {
    window.open_settings(
        crate::settings::editor,
        crate::settings::validate_editor,
        crate::settings::open_file,
        crate::settings::profile_snapshot,
    )
}

fn rgba([r, g, b]: [u8; 3]) -> [f32; 4] {
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ]
}

/// The action a menu command or key asks for. `performable` decides
/// `performable:` key bindings; a menu command always runs.
/// `marking`: the surface is in mark mode, whose keys come first.
fn bound_action(
    window: &platform::Window,
    bindings: &v7_core::bindings::Bindings,
    consumed: &mut v7_core::bindings::Presses,
    marking: bool,
    performable: impl Fn(v7_core::bindings::Action) -> bool,
) -> (bool, Option<v7_core::bindings::Action>) {
    if let Some(action) = window.command() {
        return (true, Some(action));
    }
    if let Some(key) = window.input() {
        let event = v7_core::input::translate(key);
        let overlay = if marking {
            v7_core::mark_mode::key(event)
        } else {
            None
        };
        return consumed.dispatch_overlay(bindings, event, overlay, performable);
    }
    (false, None)
}

/// Notice for a failed action; a failed reload keeps the last working configuration.
fn failure_notice(
    window: &mut platform::Window,
    action: v7_core::bindings::Action,
    error: &str,
    bindings: &v7_core::bindings::Bindings,
) {
    use v7_core::bindings::Action;
    let reload = action == Action::Reload;
    let hint = bindings
        .menu_label("", Action::Reload)
        .split_once('\t')
        .map_or_else(
            || String::from("Fix the file, then choose Reload configuration from the window menu."),
            |(_, keys)| format!("Fix the file, then press {keys} to reload."),
        );
    let heading = match action {
        Action::Reload => "Configuration not applied",
        Action::Settings => "Settings could not be opened",
        Action::Open => "The configuration file could not be opened",
        Action::Inspector => "Terminal Inspector could not be opened",
        Action::Paste => "Paste failed",
        Action::NewTab => "The tab could not be opened",
        Action::NewSplit(_) => "The split could not be opened",
        _ => "The action failed",
    };
    window.config_notice(Some(&platform::Notice {
        heading,
        detail: if reload {
            "The last working configuration is still active."
        } else {
            ""
        },
        lines: error,
        hint: if reload { &hint } else { "" },
        open: reload,
        hideable: false,
        severity: if reload {
            platform::Severity::Warning
        } else {
            platform::Severity::Error
        },
    }));
}
/// Ghostty's "Reloaded the configuration" toast (`app-notifications`).
fn reload_toast(window: &platform::Window, settings: &crate::settings::Settings) {
    if let Some(message) = settings
        .notifications
        .toast(v7_core::notifications::Toast::Reloaded)
    {
        window.toast(message);
    }
}
/// Notice after a successful reload: ignored settings and restart requirements.
fn reload_notice(window: &mut platform::Window, diagnostics: &str, restart: bool) {
    let warnings = !diagnostics.trim().is_empty();
    if !warnings && !restart {
        window.config_notice(None);
        return;
    }
    let mut lines = String::from(diagnostics);
    if restart {
        lines.push_str("\nv7-conpty: takes effect after Voyager7 restarts");
    }
    let (heading, detail) = if warnings {
        (
            "Configuration applied with warnings",
            "Everything else is active. These settings were ignored:",
        )
    } else {
        (
            "Restart required",
            "The new configuration is active, except for one setting:",
        )
    };
    window.config_notice(Some(&platform::Notice {
        heading,
        detail,
        lines: &lines,
        hint: "",
        open: warnings,
        hideable: false,
        severity: platform::Severity::Information,
    }));
}

fn reset_terminal(terminal: &mut v7_vt::Terminal, backend: Option<&mut v7_backend_conpty::ConPty>) {
    // Reset the display and provider together, retaining the negotiated
    // Win32 input transport (clearing does not renegotiate that protocol).
    let win32_input = terminal.mode(9001);
    let coordinated = backend.map_or(Ok(false), |b| b.clear(false));
    terminal.write(b"\x1bc");
    match coordinated {
        Ok(true) if win32_input => terminal.write(b"\x1b[?9001h"),
        Err(error) => {
            platform::debug(&format!("ConPTY reset clear failed: {error:#x}\n"));
        }
        _ => {}
    }
}

/// The PROMPT a new shell gets and the command it runs: the shell
/// integration `plan`, except that the scraper and old Windows run the
/// command as given.
fn launch_parts<'a>(
    shell: Option<&'a str>,
    conpty: &str,
    plan: Option<&'a (String, Option<String>)>,
) -> (Option<&'a str>, Option<&'a str>) {
    if conpty == "scraper" || !v7_backend_conpty::ConPty::available() {
        (None, shell)
    } else {
        (
            plan.and_then(|p| p.1.as_deref()),
            plan.map(|p| p.0.as_str()),
        )
    }
}
