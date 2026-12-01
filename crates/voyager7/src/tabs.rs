//! Window-owned sessions. A tab is a split tree of surfaces; the focused
//! surface of the active tab drives the shared renderer, its other visible
//! surfaces draw on their own layers (`splits.rs`).
use super::{
    Presentation, RenderHold, Screen, Session, String, Vec, bound_action, capture_diagnostic,
    diagnostic_path, diagnostic_write, geometry_size, install_clipboard, pixels, platform,
    resized_grid, vec,
};
use alloc::borrow::ToOwned;
use v7_core::font_size::FontSize;
use v7_core::manual_title::{Program, TabTitles, TitleTarget};
use v7_core::split_tree::{Metrics, Panes, Rect, SplitTree};
#[path = "closing.rs"]
mod closing;
#[path = "quick_terminal.rs"]
mod quick_terminal;
#[path = "session_state.rs"]
pub(super) mod session_state;
#[path = "tab_drag.rs"]
mod tab_drag;
#[path = "tab_splits.rs"]
mod tab_splits;
#[path = "undo.rs"]
mod undo;
const MAX_TABS: usize = 64;
/// A zoomed tab's title mark (Ghostty's GTK `tab.zig`).
const ZOOMED: &str = "🔍 ";
/// One terminal: a split of a tab, with its own Backend and VT.
struct Surface {
    id: u64,
    terminal: v7_vt::Terminal,
    input: crate::backend::SurfaceInput,
    mouse: crate::mouse::Input,
    hold: RenderHold,
    /// The program's title, resolved (or the static title).
    program: String,
    fixed_title: Option<String>,
    /// Ghostty's surface title override and `set_surface_title:`.
    titles: TabTitles,
    /// Ghostty scopes font size to the surface.
    font_size: FontSize,
    /// The pane size and grid this surface was last laid out for.
    viewport: Option<((u32, u32), (u16, u16))>,
    /// Its last pane size, kept across reloads: a change shows Ghostty's
    /// resize overlay.
    sized: Option<(u32, u32)>,
    progress: crate::progress::TabProgress,
    /// What this surface's progress shows this frame.
    shown: Option<v7_core::progress::Shown>,
    /// Its command-finish clock and bell (`crate::alerts`).
    alert: crate::alerts::SurfaceAlert,
    /// Its drawing while it is visible and not focused.
    view: Option<super::splits::View>,
    /// Output arrived since it was last drawn (unfocused surfaces).
    dirty: bool,
    /// Ghostty's per-surface search and its find bar state.
    search: crate::search::SurfaceSearch,
    /// Its profile's tab icon and colour (ADR 0013).
    tab_look: (Option<v7_core::profiles::Icon>, Option<[u8; 3]>),
    /// The profile it started from: its colours on reload (ADR 0016).
    profile: Option<String>,
    /// Its profile's own font, None for the main one (`surface_fonts`).
    font: super::surface_fonts::SurfaceFont,
    /// How dropped paths are written for the shell it started, unless its
    /// profile says (`v7-profile-path-style`).
    path_style: v7_core::drop_paths::Style,
}
impl Surface {
    /// A surface laid out at `size` (its pane), or the Presentation's grid
    /// before the window has a size.
    fn new(
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        font_size: FontSize,
        size: (u32, u32),
    ) -> Result<Self, ()> {
        Self::restored(window, scene, session, font_size, size, None)
    }
    /// A surface showing `output` (saved window state) above its program's.
    fn restored(
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        font_size: FontSize,
        size: (u32, u32),
        output: Option<&[u8]>,
    ) -> Result<Self, ()> {
        let font = session.font.cloned().map(alloc::rc::Rc::new);
        let font_size =
            super::surface_fonts::start_size(session.font, font_size, scene.settings.font.size);
        let (cols, rows) = if size.0 == 0 || size.1 == 0 {
            (scene.screen.cols, scene.screen.rows)
        } else {
            resized_grid(
                size.0,
                size.1,
                scene.geometry_for(font_size, font.as_ref())?,
                super::padding(&scene.settings, scene.dpi),
            )?
        };
        let mut terminal = v7_vt::Terminal::new(cols, rows).map_err(|_| ())?;
        terminal
            .set_colors(session.colors.unwrap_or(&scene.settings.colors))
            .map_err(|_| ())?;
        if let Some(output) = output {
            crate::session_files::show_output(&mut terminal, output);
        }
        let id = next_id();
        let (input, mouse) = scene.surface_input(window, &mut terminal, session, id)?;
        let mut surface = Self::with(id, terminal, input, mouse, session, font_size);
        surface.font = font;
        Ok(surface)
    }
    fn with(
        id: u64,
        terminal: v7_vt::Terminal,
        input: crate::backend::SurfaceInput,
        mouse: crate::mouse::Input,
        session: Session<'_>,
        font_size: FontSize,
    ) -> Self {
        Self {
            id,
            terminal,
            input,
            mouse,
            hold: RenderHold::default(),
            program: String::new(),
            fixed_title: session.title.map(String::from),
            titles: TabTitles::default(),
            font_size,
            viewport: None,
            sized: None,
            progress: crate::progress::TabProgress::default(),
            shown: None,
            alert: crate::alerts::SurfaceAlert::default(),
            view: None,
            dirty: false,
            search: crate::search::SurfaceSearch::default(),
            tab_look: (session.tab_icon.cloned(), session.tab_color),
            profile: session.profile.map(String::from),
            font: session.font.cloned().map(alloc::rc::Rc::new),
            // A console handed over runs a program nobody named here.
            path_style: if session.handoff.is_some() {
                v7_core::drop_paths::Style::Windows
            } else {
                v7_core::drop_paths::Style::detect(session.shell.unwrap_or_default())
            },
        }
    }
    /// Fill `pane` with this surface's own cell size: resize its Backend
    /// when its grid changed, true when that resized the terminal. On a
    /// shown tab a new pane size shows Ghostty's resize overlay.
    fn fit(
        &mut self,
        pane: Rect,
        scene: &mut Presentation,
        shown: Option<&mut platform::Window>,
    ) -> Result<bool, ()> {
        let pane_size = (
            u32::try_from(pane.width()).map_err(|_| ())?,
            u32::try_from(pane.height()).map_err(|_| ())?,
        );
        let grid = resized_grid(
            pane_size.0,
            pane_size.1,
            scene.geometry_for(self.font_size, self.font.as_ref())?,
            super::padding(&scene.settings, scene.dpi),
        )?;
        let overlay = scene.settings.splits.overlay;
        if let Some(window) = shown
            && overlay.shows(self.sized, pane_size)
        {
            window.resize_label(
                self.id,
                platform::ResizeLabel {
                    pane: [pane.left, pane.top, pane.right, pane.bottom],
                    text: &v7_core::resize_overlay::label(grid),
                    align: overlay.position.align(),
                    duration_ms: overlay.timer_ms(),
                },
            );
        }
        self.sized = Some(pane_size);
        if self.viewport == Some((pane_size, grid)) {
            return Ok(false);
        }
        self.viewport = Some((pane_size, grid));
        let resized = self.input.resize(grid.0, grid.1, &mut self.terminal)?;
        self.dirty |= resized;
        Ok(resized)
    }
    /// The program's title this frame (`v7_core::manual_title::Program`).
    fn program_title(&mut self, configured: Option<&str>, integrated_title: bool) {
        let serial = self.terminal.title_serial();
        let fixed = self.fixed_title.as_deref().or(configured);
        match self
            .titles
            .program(fixed, &self.terminal.osc_title(), serial)
        {
            Program::Static(title) => title.clone_into(&mut self.program),
            Program::Keep => {}
            Program::Set(raw) => {
                let raw = String::from(raw);
                self.program = program_title(
                    &raw,
                    &self.terminal.osc_directory(),
                    integrated_title,
                    self.terminal.cmd_directory.directory.as_deref(),
                );
            }
        }
    }
    fn cwd(&self) -> Option<String> {
        crate::mouse::directory(&self.terminal)
    }
}
/// A title the program set (or `set_surface_title:`), resolved: an empty one
/// falls back to the local directory or "Voyager7", and with cmd shell
/// integration a running command or the prompt's directory stands for cmd's
/// own titles.
fn program_title(
    raw: &str,
    directory: &str,
    integrated_title: bool,
    cmd_directory: Option<&str>,
) -> String {
    if integrated_title && let Some(command) = v7_core::surface_title::cmd_running_command(raw) {
        return command.into();
    }
    if integrated_title && let Some(directory) = cmd_directory {
        let automatic = raw
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("cmd.exe"));
        if raw.is_empty() || automatic {
            return directory.into();
        }
    }
    v7_core::surface_title::resolve(
        raw,
        directory,
        &platform::fonts::environment("COMPUTERNAME"),
    )
}
/// A tab: its surfaces, their split tree and the focused one.
struct Tab {
    id: u64,
    surfaces: Vec<Surface>,
    tree: SplitTree,
    focused: u64,
    /// `prompt_tab_title` / `set_tab_title:`.
    title_override: Option<String>,
    /// What the tab shows: its override, else the focused surface's.
    title: String,
    /// The length of `title`'s leading marks (🔔, 🔍).
    marks: usize,
    /// This tab's own taskbar progress (`TBPF_*`, value) for its thumbnail.
    taskbar: (u32, u8),
    /// The tree laid out for `laid_out`'s area, generation and metrics.
    panes: Panes,
    laid_out: Option<(Rect, u64, Metrics)>,
}
impl Tab {
    fn new(surface: Surface) -> Self {
        let mut panes = Panes::default();
        panes.panes.reserve(v7_core::split_tree::SPLITS_MAX);
        panes.dividers.reserve(v7_core::split_tree::SPLITS_MAX);
        Self {
            id: next_id(),
            tree: SplitTree::new(surface.id),
            focused: surface.id,
            surfaces: vec![surface],
            title_override: None,
            title: String::new(),
            marks: 0,
            taskbar: (0, 0),
            panes,
            laid_out: None,
        }
    }
    fn surface(&self) -> Option<&Surface> {
        self.surfaces.iter().find(|s| s.id == self.focused)
    }
    fn surface_mut(&mut self) -> Option<&mut Surface> {
        let focused = self.focused;
        self.surfaces.iter_mut().find(|s| s.id == focused)
    }
    fn find_mut(&mut self, id: u64) -> Option<&mut Surface> {
        self.surfaces.iter_mut().find(|s| s.id == id)
    }
    /// Lay the tree out in `area`, reusing the last layout when nothing changed.
    fn lay_out(&mut self, area: Rect, metrics: Metrics) {
        let key = (area, self.tree.generation(), metrics);
        if self.laid_out != Some(key) {
            self.tree.layout(area, metrics, &mut self.panes);
            self.laid_out = Some(key);
        }
    }
    /// Each surface's program title, then the tab's: its override, else the
    /// focused surface's override or program title; "🔔 " while that
    /// surface's bell rings (`bell-features = title`) and "🔍 " when zoomed
    /// (GTK).
    fn title(&mut self, configured: Option<&str>, integrated_title: bool, bell_title: bool) {
        for surface in &mut self.surfaces {
            surface.program_title(configured, integrated_title);
        }
        let zoomed = self.tree.zoomed().is_some();
        let Self {
            surfaces,
            focused,
            title_override,
            title,
            ..
        } = self;
        let Some(surface) = surfaces.iter().find(|s| s.id == *focused) else {
            return;
        };
        let plain = title_override
            .as_deref()
            .unwrap_or_else(|| surface.titles.shown(&surface.program));
        let ringing = bell_title && surface.alert.ringing;
        let marks = [(crate::alerts::RINGING, ringing), (ZOOMED, zoomed)];
        // Unchanged: the same marks, then the same plain title.
        let mut at = 0;
        let mut same = true;
        for (mark, _) in marks.iter().filter(|(_, on)| *on) {
            same &= title.get(at..).is_some_and(|t| t.starts_with(mark));
            at += mark.len();
        }
        if !same || title.get(at..) != Some(plain) {
            title.clear();
            for (mark, _) in marks.iter().filter(|(_, on)| *on) {
                title.push_str(mark);
            }
            title.push_str(plain);
        }
        self.marks = at;
    }
    /// The title for text Windows draws itself: without the marks and other
    /// emoji where that can't show them (Windows 7 and 8 draw a box for 🔔
    /// and 🛰️); the tab strip keeps them.
    fn native_title(&self) -> alloc::borrow::Cow<'_, str> {
        if platform::native_emoji() {
            alloc::borrow::Cow::Borrowed(&self.title)
        } else {
            v7_core::manual_title::without_emoji(
                self.title.get(self.marks..).unwrap_or(&self.title),
            )
        }
    }
    /// Apply `set_surface_title:` or `set_tab_title:` from a keybind.
    fn set_title(&mut self, target: TitleTarget, title: &str) {
        match target {
            TitleTarget::Surface => {
                if let Some(surface) = self.surface_mut() {
                    let serial = surface.terminal.title_serial();
                    surface.titles.set_program(title, serial);
                }
            }
            TitleTarget::Tab => self.title_override = v7_core::manual_title::manual(title),
            TitleTarget::Window => {}
        }
    }
}
struct Tabs {
    items: Vec<Tab>,
    active: usize,
    /// Rebuild the active tab's drawings: a tab switch or a new split
    /// layout. Pane moves alone only place the layers again.
    capture: bool,
    /// The active tab's panes as the renderer's layers are placed.
    placed: Vec<(u64, Rect)>,
    /// `prompt_window_title` / `set_window_title:`: overrides the active
    /// tab's title in the window's caption and taskbar button.
    window_title: Option<String>,
    /// What the open title prompt changes: its target and the surface or
    /// tab id.
    prompt: Option<(TitleTarget, u64)>,
    /// The surface a mouse button went down in; it keeps the drag.
    pointer: Option<u64>,
    /// The divider being dragged.
    drag: Option<v7_core::split_tree::Divider>,
    /// The window's hideable notice is the console host one (`host_crash`),
    /// not the software rendering one.
    host_notice: bool,
    /// Tabs a close action took since the last pass, with their places,
    /// for `undo`.
    closed: Vec<(Tab, usize)>,
    /// The grid to keep at the window's new DPI (`keep_grid`).
    keep: Option<(u16, u16)>,
    /// A new tab or split whose program or folder could not start, with the
    /// notice's lines: the window shows it on its next pass and keeps running.
    launch_failure: Option<(v7_core::bindings::Action, String)>,
}
impl Tabs {
    fn tab(&self) -> Option<&Tab> {
        self.items.get(self.active)
    }
    fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.items.get_mut(self.active)
    }
    /// The active tab's focused surface.
    fn surface_mut(&mut self) -> Option<&mut Surface> {
        self.tab_mut()?.surface_mut()
    }
    /// Ghostty's title actions and `copy_title_to_clipboard`, on the active
    /// tab and its focused surface. False for any other action.
    fn title_action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &mut platform::Window,
        settings: &crate::settings::Settings,
    ) -> bool {
        use v7_core::bindings::Action;
        let Some(tab) = self.items.get_mut(self.active) else {
            return false;
        };
        match action {
            Action::PromptTitle(target) => {
                if window.title_prompt_open() {
                    // The open prompt keeps its target; this brings it forward.
                    window.prompt_title(target.heading(), "");
                    return true;
                }
                let Some(surface) = tab.surface() else {
                    return false;
                };
                let (initial, id) = match target {
                    TitleTarget::Window => (
                        v7_core::manual_title::window(self.window_title.as_deref(), &tab.title),
                        tab.id,
                    ),
                    TitleTarget::Tab => (
                        tab.title_override
                            .as_deref()
                            .unwrap_or_else(|| surface.titles.shown(&surface.program)),
                        tab.id,
                    ),
                    TitleTarget::Surface => {
                        (surface.titles.initial(target, &surface.program), surface.id)
                    }
                };
                window.prompt_title(target.heading(), initial);
                self.prompt = Some((target, id));
            }
            Action::SetTitle(target, _) => {
                let title = settings.bindings.title(action).unwrap_or_default();
                if target == TitleTarget::Window {
                    self.window_title = v7_core::manual_title::manual(title);
                } else {
                    tab.set_title(target, title);
                }
            }
            Action::CopyTitle => {
                let Some(surface) = tab.surface() else {
                    return false;
                };
                let osc = surface.terminal.osc_title();
                let title = surface.titles.copy(&osc, surface.terminal.title_serial());
                if !title.is_empty() {
                    match platform::set_clipboard(window, title) {
                        Ok(()) => super::actions::copied_toast(window, settings),
                        Err(error) => {
                            platform::debug(&alloc::format!(
                                "Voyager7: copy title failed: {error}\n"
                            ));
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    /// Ghostty's search actions on the focused split. False for any other.
    fn search_action(
        &mut self,
        action: v7_core::bindings::Action,
        settings: &crate::settings::Settings,
    ) -> bool {
        use v7_core::bindings::Action;
        let Some(surface) = self.surface_mut() else {
            return false;
        };
        let (search, terminal) = (&mut surface.search, &mut surface.terminal);
        match action {
            Action::StartSearch => search.start(terminal),
            Action::SearchSelection => {
                search.start_selection(terminal);
            }
            Action::EndSearch => {
                search.end();
            }
            Action::NavigateSearch(next) => {
                search.navigate(terminal, next);
            }
            Action::Search(_) => {
                let needle = settings.bindings.search_text(action).unwrap_or_default();
                search.set_needle(terminal, needle);
            }
            _ => return false,
        }
        true
    }
    /// The title prompt's answer: empty clears the manual title.
    fn title_answer(&mut self, answer: &str) {
        let Some((target, id)) = self.prompt.take() else {
            return;
        };
        match target {
            TitleTarget::Window => self.window_title = v7_core::manual_title::manual(answer),
            TitleTarget::Tab => {
                if let Some(tab) = self.items.iter_mut().find(|t| t.id == id) {
                    tab.title_override = v7_core::manual_title::manual(answer);
                }
            }
            TitleTarget::Surface => {
                if let Some(surface) = self
                    .items
                    .iter_mut()
                    .flat_map(|t| t.surfaces.iter_mut())
                    .find(|s| s.id == id)
                {
                    surface.titles.set_override(target, answer);
                }
            }
        }
    }
    /// A new tab or split could not start: it is not added, and the window
    /// shows why on its next pass instead of closing (F1).
    fn launch_failed(&mut self, action: v7_core::bindings::Action, session: Session<'_>) {
        let lines =
            v7_core::launch::failure_lines(session.shell, session.directory.or(session.cwd));
        platform::debug("Voyager7: a new tab or split could not be started\n");
        self.launch_failure = Some((action, lines));
    }
    fn action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        inherit: bool,
    ) -> Result<bool, ()> {
        use v7_core::bindings::Action;
        let count = self.items.len();
        match action {
            Action::NewTab => {
                if count < MAX_TABS {
                    let focused = self.tab().and_then(Tab::surface);
                    let inherited = (scene.settings.tab_inherit && inherit)
                        .then(|| focused.and_then(Surface::cwd))
                        .flatten();
                    let font_size = FontSize::inherit(
                        focused.map(|s| s.font_size),
                        scene.settings.font_inherit,
                        scene.settings.font.size,
                    );
                    let size = tab_splits::layout_size(window, scene)?;
                    let session = Session {
                        cwd: inherited.as_deref().or(session.cwd),
                        ..session
                    };
                    let Ok(surface) = Surface::new(window, scene, session, font_size, size) else {
                        self.launch_failed(Action::NewTab, session);
                        return Ok(false);
                    };
                    // `window-new-tab-position`: after this tab, or last.
                    self.active = match scene.settings.window.new_tab_position {
                        v7_core::window_config::NewTabPosition::Current => self.active + 1,
                        v7_core::window_config::NewTabPosition::End => self.items.len(),
                    };
                    self.items.insert(self.active, Tab::new(surface));
                }
            }
            Action::CloseTab => {
                self.close_undoable(self.active);
            }
            Action::CloseIndex(index) => {
                self.close_undoable(usize::from(index));
            }
            Action::CloseOtherTabs | Action::CloseTabsRight => {
                let closing = v7_core::surface_actions::tabs_to_close(action, self.active, count);
                if closing.is_empty() {
                    return Ok(false);
                }
                for index in closing {
                    self.close_undoable(index);
                }
            }
            Action::NextTab => self.active = (self.active + 1) % count,
            Action::PreviousTab => self.active = (self.active + count - 1) % count,
            Action::LastTab => self.active = count - 1,
            Action::GotoTab(n) => {
                // Past the last tab goes to the last one (Ghostty).
                self.active = v7_core::surface_actions::goto_target(n, count).ok_or(())?;
            }
            Action::MoveTab(n) => {
                let target =
                    v7_core::surface_actions::move_target(n, self.active, count).ok_or(())?;
                let tab = self.items.remove(self.active);
                self.items.insert(target, tab);
                self.active = target;
            }
            _ => return self.split_action(action, window, scene, session),
        }
        // Another tab's drawings replace this one's.
        self.capture = true;
        Ok(true)
    }
    /// Apply every surface's progress: background tab marks, the taskbar
    /// button, the wakeup timer and the active tab's bar. A tab shows its
    /// focused surface's progress, else its other surfaces' (as a window
    /// shows its active tab's, else its other tabs').
    fn progress(&mut self, window: &mut platform::Window, scene: &Presentation) {
        let now = platform::fonts::milliseconds();
        let visible = window.client_size().is_ok_and(|s| s.0 > 0 && s.1 > 0);
        let settings = scene.settings.notifications;
        let mut marks = Vec::with_capacity(self.items.len());
        let mut background = Vec::with_capacity(self.items.len());
        let (mut active, mut since, mut deadline) = (None, 0, None::<u64>);
        for (index, tab) in self.items.iter_mut().enumerate() {
            let mut others = [None; v7_core::split_tree::SPLITS_MAX];
            let mut count = 0;
            let (mut focused, mut focused_since) = (None, 0);
            for surface in &mut tab.surfaces {
                surface.shown = surface
                    .progress
                    .update(&mut surface.terminal, settings, now);
                if let Some(due) = surface.progress.deadline() {
                    deadline = Some(deadline.map_or(due, |d| d.min(due)));
                }
                if surface.id == tab.focused {
                    (focused, focused_since) = (surface.shown, surface.progress.since());
                } else if let Some(slot) = others.get_mut(count) {
                    *slot = surface.shown;
                    count += 1;
                }
            }
            let shown = v7_core::progress::window(focused, others.get(..count).unwrap_or_default());
            if focused.is_none()
                && let Some(surface) = tab.surfaces.iter().find(|s| s.shown == shown)
            {
                focused_since = surface.progress.since();
            }
            tab.taskbar = if settings.taskbar_mirror() {
                v7_core::progress::taskbar(shown)
            } else {
                (0, 0)
            };
            marks.push(shown.map(|s| platform::TabMark {
                color: crate::progress::color(s.tone),
                value: s.value,
            }));
            if index == self.active {
                (active, since) = (shown, focused_since);
                background.push(None);
            } else {
                background.push(shown);
            }
        }
        window.tab_marks(&marks);
        let (flags, value) = if settings.taskbar_mirror() {
            v7_core::progress::taskbar(v7_core::progress::window(active, &background))
        } else {
            (0, 0)
        };
        window.taskbar_progress(flags, value);
        let bouncing = visible && active.is_some_and(|s| s.value.is_none());
        window.progress_timer(crate::progress::wakeup(bouncing, deadline, now));
        let width = window.client_size().map_or(0, |s| s.0);
        window.progress_bar(crate::progress::bar(
            active,
            (since, now),
            width,
            scene.screen.background,
            scene.dpi,
        ));
    }
    /// Command-finish notifications and the bell for every surface (GTK's
    /// `commandFinished` and `ringBell`). A surface that gets the focus or
    /// closes takes its notifications with it; a clicked one shows its
    /// surface.
    fn alerts(&mut self, window: &platform::Window, scene: &Presentation) {
        if let Some(id) = window.notification_clicked() {
            self.present_surface(window, id);
        }
        let now = platform::fonts::milliseconds();
        let settings = &scene.settings.command_finish;
        let active = window.focused();
        let mut ring = false;
        for (index, tab) in self.items.iter_mut().enumerate() {
            for surface in &mut tab.surfaces {
                let focused = active && index == self.active && surface.id == tab.focused;
                let alert = surface.alert.update(
                    &mut surface.terminal,
                    &mut surface.input.notify_next,
                    settings,
                    focused,
                    now,
                );
                if alert.focus_gained {
                    window.withdraw_notification(surface.id);
                }
                ring |= alert.ring;
                if let Some(finished) = alert.notify {
                    window.notify(surface.id, finished.title(), &finished.body(), focused);
                }
            }
        }
        let items = &self.items;
        window
            .retain_notifications(|id| items.iter().any(|t| t.surfaces.iter().any(|s| s.id == id)));
        if ring {
            if settings.bell.system {
                platform::beep();
            }
            if settings.bell.audio
                && let Some(path) = &settings.audio_path
            {
                window.bell_audio(path, settings.volume_per_mille());
            }
            if settings.bell.attention {
                window.attention();
            }
        }
    }
    /// A clicked notification: show its tab and split, and the window
    /// (Ghostty's `present-surface`).
    fn present_surface(&mut self, window: &platform::Window, id: u64) {
        let Some(index) = self
            .items
            .iter()
            .position(|t| t.surfaces.iter().any(|s| s.id == id))
        else {
            return;
        };
        self.active = index;
        if let Some(tab) = self.items.get_mut(index)
            && tab.tree.contains(id)
        {
            tab.focused = id;
        }
        self.capture = true;
        window.activate();
    }
    /// One taskbar thumbnail per tab (`v7-taskbar-tabs`), in tab order.
    fn taskbar(&self, window: &platform::Window, scene: &Presentation) {
        let option = scene.settings.taskbar_tabs;
        if !window.taskbar_tabs_wanted(option) {
            return;
        }
        let titles: Vec<_> = self.items.iter().map(Tab::native_title).collect();
        let list: Vec<_> = if option {
            self.items
                .iter()
                .zip(&titles)
                .map(|(t, title)| v7_core::taskbar_tabs::Tab {
                    id: t.id,
                    title,
                    progress: t.taskbar,
                })
                .collect()
        } else {
            Vec::new()
        };
        window.taskbar_tabs(option, &list, self.items.get(self.active).map(|t| t.id));
    }
    /// A tab as its thumbnail shows it: every visible split, packed top-down
    /// BGRA of `scene.terminal_size()`, and the focused split's default
    /// background for the letterbox.
    fn bitmap(
        &mut self,
        index: usize,
        scene: &mut Presentation,
        offscreen: &mut super::thumbnails::Offscreen,
        session: Session<'_>,
    ) -> Option<(Vec<u8>, [u8; 3])> {
        let active = index == self.active;
        let tab = self.items.get_mut(index)?;
        if tab.panes.panes.len() <= 1 {
            if active {
                return scene.active_bitmap(offscreen);
            }
            let surface = tab.surface_mut()?;
            return scene.tab_bitmap(
                offscreen,
                &mut surface.terminal,
                (surface.font_size, surface.font.as_ref()),
                surface.mouse.selection,
                session.sprites,
            );
        }
        tab_splits::tab_bitmap(tab, active, scene, offscreen, session)
    }
    /// `--diag-taskbar-thumbs DIR`: on the diagnostic message, write each
    /// tab's thumbnail drawing (`tab-N.bmp`) and a 200x120 thumbnail
    /// (`thumb-N.bmp`), N from 1 in tab order, without asking Windows.
    fn dump_thumbnails(
        &mut self,
        scene: &mut Presentation,
        offscreen: &mut super::thumbnails::Offscreen,
        session: Session<'_>,
    ) {
        let arguments = platform::arguments();
        let Some(directory) = arguments
            .iter()
            .position(|a| a == "--diag-taskbar-thumbs")
            .and_then(|i| arguments.get(i + 1))
        else {
            return;
        };
        let size = scene.terminal_size();
        for index in 0..self.items.len() {
            let Some((pixels, background)) = self.bitmap(index, scene, offscreen, session) else {
                continue;
            };
            let thumb = (200, 120);
            let thumbnail = super::thumbnails::thumbnail(&pixels, size, background, thumb);
            for (name, data, size) in [("tab", &pixels, size), ("thumb", &thumbnail, thumb)] {
                let path = alloc::format!("{directory}\\{name}-{}.bmp", index + 1);
                let _ = platform::write_file(&path, &super::thumbnails::bmp(data, size));
            }
        }
    }
    /// Answer the thumbnails and previews Windows asked for.
    fn iconic(
        &mut self,
        window: &platform::Window,
        scene: &mut Presentation,
        offscreen: &mut super::thumbnails::Offscreen,
        session: Session<'_>,
    ) {
        let size = scene.terminal_size();
        for (id, request) in window.iconic_requests() {
            let Some(index) = self.items.iter().position(|t| t.id == id) else {
                continue;
            };
            let Some((pixels, background)) = self.bitmap(index, scene, offscreen, session) else {
                platform::debug("Voyager7: a tab thumbnail could not be drawn\n");
                continue;
            };
            match request {
                platform::Iconic::Thumbnail(width, height) => {
                    let requested = (width, height);
                    let thumbnail =
                        super::thumbnails::thumbnail(&pixels, size, background, requested);
                    window.iconic_thumbnail(id, &thumbnail, requested);
                }
                platform::Iconic::Preview => window.iconic_preview(id, &pixels, size),
            }
        }
    }
    /// Apply a title prompt's answer, then each tab's title, and the
    /// window's: its override, else the active tab's.
    fn titles(&mut self, scene: &Presentation, window: &platform::Window) {
        if let Some(answer) = window.title_answer() {
            self.title_answer(&answer);
        }
        for tab in &mut self.items {
            tab.title(
                scene.settings.title.as_deref(),
                scene.settings.integration.title,
                scene.settings.command_finish.bell.title,
            );
        }
        if let Some(tab) = self.items.get(self.active) {
            window.title(v7_core::manual_title::window(
                self.window_title.as_deref(),
                &tab.native_title(),
            ));
        }
    }
    /// Close a whole tab and every split in it.
    fn close(&mut self, index: usize) {
        drop(self.take(index));
    }
    /// Close a tab as a close action does: `undo` may bring it back.
    fn close_undoable(&mut self, index: usize) {
        if let Some(tab) = self.take(index) {
            self.closed.push((tab, index));
        }
    }
    /// Remove a tab, keeping its splits' terminals and programs, and show
    /// the next.
    fn take(&mut self, index: usize) -> Option<Tab> {
        if index >= self.items.len() {
            return None;
        }
        self.capture = true;
        let mut tab = self.items.remove(index);
        for surface in &mut tab.surfaces {
            surface.view = None;
        }
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        Some(tab)
    }
    /// Whether `action` can run now, for a `performable:` key binding: on
    /// the active tab and its focused split.
    fn performable(&self, action: v7_core::bindings::Action) -> bool {
        use v7_core::bindings::Action;
        let tab = self.items.get(self.active);
        if let Action::GotoSplit(goto) = action {
            // Ghostty's GTK: nowhere to go is not performed.
            return tab.is_some_and(|t| t.tree.goto(t.focused, goto).is_some());
        }
        let surface = tab.and_then(Tab::surface);
        let state = v7_core::surface_actions::State {
            tabs: self.items.len(),
            active: self.active,
            selection: surface.is_some_and(|s| s.terminal.has_selection()),
            search: surface.is_some_and(|s| s.search.active()),
            find_bar: surface.is_some_and(|s| s.search.open),
            link: surface.is_some_and(|s| s.mouse.link.is_some()),
        };
        v7_core::surface_actions::performable(action, state)
    }
    /// Lay every tab out in the terminal area and resize each surface's
    /// Backend to its pane; true when the active tab's drawing changed.
    /// Each tab shows its focused split's profile icon and colour (ADR 0013,
    /// as Windows Terminal shows the active pane's).
    fn profile_looks(&self, window: &mut platform::Window, scene: &Presentation) {
        let looks: Vec<_> = self
            .items
            .iter()
            .map(|t| {
                t.surface()
                    .map_or((None, None), |s| (s.tab_look.0.as_ref(), s.tab_look.1))
            })
            .collect();
        window.tab_profiles(scene.settings.profile_config.enabled, &looks);
    }
    fn layout(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
    ) -> Result<bool, ()> {
        // Progress first: the strip shows background tabs' marks.
        self.progress(window, scene);
        let model: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, t.title.clone(), i == self.active))
            .collect();
        self.profile_looks(window, scene);
        let top = window
            .tabs(
                &model,
                scene.settings.tab_bar,
                &scene.settings.colors,
                scene.settings.tab_animations,
            )
            .map_err(|_| ())?;
        let mut changed = top != scene.top;
        scene.top = top;
        step_resize(window, scene);
        let geometry = geometry_size(
            &scene.screen,
            &mut scene.engine,
            &scene.attrs,
            pixels(scene.font_size),
            super::Place::new(
                &scene.settings,
                (scene.frame.width, scene.frame.height),
                scene.dpi,
            ),
        )?;
        scene.geometry = geometry;
        self.keep_grid(window, scene)?;
        if window.sizing() {
            return Ok(changed);
        }
        // Minimized, the surfaces still fill the area the restore brings
        // back (a split made meanwhile resizes its neighbour at once, as
        // GTK's allocation does); nothing is drawn or placed until then.
        let shown = window.client_size().is_ok_and(|s| s.0 > 0 && s.1 > 0);
        let size = tab_splits::layout_size(window, scene)?;
        if size.0 == 0 || size.1 == 0 {
            return Ok(changed);
        }
        if shown {
            changed |= scene.target(size)?;
        }
        let area = Rect {
            left: 0,
            top: 0,
            right: i32::try_from(size.0).map_err(|_| ())?,
            bottom: i32::try_from(size.1).map_err(|_| ())?,
        };
        let metrics = tab_splits::metrics(scene)?;
        if let Some(tab) = self.items.get(self.active) {
            window.resize_labels_tab(tab.id);
        }
        for (index, tab) in self.items.iter_mut().enumerate() {
            tab.lay_out(area, metrics);
            let Tab {
                panes, surfaces, ..
            } = tab;
            // Each surface fills its pane with its own cell size.
            for pane in &panes.panes {
                let Some(surface) = surfaces.iter_mut().find(|s| s.id == pane.id) else {
                    continue;
                };
                let overlay = (shown && index == self.active).then_some(&mut *window);
                changed |= surface.fit(pane.rect, scene, overlay)? && index == self.active;
            }
        }
        if shown {
            changed |= self.place(scene)?;
        }
        Ok(changed)
    }
    fn finish_output(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
        active_exited: bool,
    ) -> Result<bool, ()> {
        let geometry = scene.geometry;
        let mut ended: Vec<(usize, u64)> = Vec::new();
        let mut deccolm = false;
        let mut crashed = false;
        for (index, tab) in self.items.iter_mut().enumerate() {
            let alone = tab.panes.panes.len() <= 1;
            for surface in &mut tab.surfaces {
                let driving = index == self.active && surface.id == tab.focused;
                let exited = if driving {
                    active_exited
                } else {
                    let (exited, output) =
                        surface.input.background(window, &mut surface.terminal)?;
                    if output {
                        window.taskbar_tab_dirty(tab.id);
                        surface.dirty = true;
                    }
                    exited
                };
                if exited {
                    // A crashed console host keeps its pane (`host_crash`).
                    if surface.input.host_crashed() {
                        surface.terminal.write(super::host_crash::PANE_LINE);
                        surface.dirty = true;
                        window.taskbar_tab_dirty(tab.id);
                        crashed = true;
                    } else {
                        ended.push((index, surface.id));
                    }
                    continue;
                }
                // DECCOLM resizes the window only for a tab's only pane.
                if let Some(request) = surface.input.column_resize(&mut surface.terminal)
                    && alone
                    && surface.id == tab.focused
                    && let Some(columns) =
                        v7_core::column_resize::window_request(request.columns, index, self.active)
                {
                    let cell_width = u32::try_from(geometry.cell_width_px().0).map_err(|_| ())?;
                    if window
                        .resize_columns(
                            columns,
                            cell_width,
                            super::padding(&scene.settings, scene.dpi).horizontal(),
                        )
                        .is_err()
                    {
                        platform::debug("Voyager7: could not resize the window for DECCOLM\n");
                    }
                    deccolm = true;
                }
            }
        }
        // A DECCOLM viewport change preserves each surface's own grid.
        if deccolm {
            self.keep_grids(window, scene)?;
        }
        let closed = !ended.is_empty();
        for (index, id) in ended.into_iter().rev() {
            self.close_surface(index, id);
        }
        if crashed && super::host_crash::notice(window) {
            self.host_notice = true;
        }
        Ok(closed || crashed)
    }
    fn reload(
        &mut self,
        window: &platform::Window,
        scene: &Presentation,
        session: Session<'_>,
    ) -> Result<(), ()> {
        window.taskbar_tabs_dirty();
        let configured = scene.settings.title.is_some();
        self.capture = true;
        for tab in &mut self.items {
            tab.laid_out = None;
            for surface in &mut tab.surfaces {
                // A static title replaces `set_surface_title:` again (Ghostty).
                surface
                    .titles
                    .reload(configured || surface.fixed_title.is_some());
                surface.viewport = None;
                let profile = surface
                    .profile
                    .as_deref()
                    .and_then(|key| scene.settings.profiles().find(key));
                // Its profile's font, cursor and variables, read again.
                let look = crate::profiles::look(&scene.settings, profile);
                surface.font = look.font.map(alloc::rc::Rc::new);
                let cursor = look.cursor.unwrap_or(scene.settings.cursor);
                surface
                    .terminal
                    .set_default_cursor(cursor.style.ffi(), cursor.default_blink())
                    .map_err(|_| ())?;
                // An adjusted size survives; others follow the new font-size.
                surface.font_size.reload(
                    surface
                        .font
                        .as_ref()
                        .map_or(scene.settings.font.size, |f| f.size),
                );
                let own = profile.and_then(|p| scene.settings.profile_colors_of(p));
                surface
                    .terminal
                    .set_colors(own.as_ref().unwrap_or(&scene.settings.colors))
                    .map_err(|_| ())?;
                let options = &scene.settings.terminal;
                surface
                    .terminal
                    .set_reports(
                        options.title_report,
                        options.checksum_report,
                        options.checksum_extension,
                    )
                    .map_err(|_| ())?;
                surface.input.scroll_on_key = options.scroll_on_key;
                surface.mouse.click_repeat_ms = options.click_repeat_ms;
                surface.input.settings = scene.settings.interaction.clone();
                surface.mouse.settings = scene.settings.interaction.clone();
                surface.mouse.notifications = scene.settings.notifications;
                if let Some(backend) = &mut surface.input.backend {
                    backend.set_legacy_default_colors(scene.settings.legacy_default_colors);
                }
                install_clipboard(
                    &mut surface.terminal,
                    window,
                    Session {
                        interaction: &scene.settings.interaction,
                        ..session
                    },
                    scene.settings.notifications,
                )?;
            }
        }
        Ok(())
    }
}
impl Tabs {
    /// The grid a DPI change keeps: the active tab's when it has one pane.
    /// A split tab keeps the window's logical size instead.
    fn kept_grid(&self) -> Option<(u16, u16)> {
        let tab = self.items.get(self.active)?;
        if tab.tree.is_split() {
            return None;
        }
        let surface = tab.surfaces.iter().find(|s| s.id == tab.focused)?;
        surface.viewport.map(|(_, grid)| grid)
    }
    /// After a DPI change the window keeps its grid (`keep`), as in Ghostty
    /// and Windows Terminal: its terminal area is made again from the cells
    /// and padding at the new DPI. The rectangle `WM_DPICHANGED` suggests
    /// only scales the old pixels, and cells round at each DPI (9 px at 96
    /// is 14 at 144, not 13.5), so it can lose a column or a row. A
    /// maximized, full-screen or quick terminal window keeps the place
    /// Windows gave it, and a window being resized the size it is given.
    fn keep_grid(&mut self, window: &platform::Window, scene: &mut Presentation) -> Result<(), ()> {
        let Some(grid) = self.keep.take() else {
            return Ok(());
        };
        if window.sizing()
            || window.is_fullscreen()
            || window.quick().is_some()
            || window.placement().is_none_or(|p| p.maximized)
        {
            return Ok(());
        }
        let Some(surface) = self
            .items
            .get(self.active)
            .and_then(|tab| tab.surfaces.iter().find(|s| s.id == tab.focused))
        else {
            return Ok(());
        };
        let cell = super::cell_size(scene.geometry_for(surface.font_size, surface.font.as_ref())?)?;
        let size = v7_core::window_config::client_size(
            grid,
            cell,
            super::padding(&scene.settings, scene.dpi),
        );
        if window.client_size().is_ok_and(|now| now != size)
            && window.set_client_size(size.0, size.1).is_err()
        {
            platform::debug("Voyager7: the grid could not be kept at the new DPI\n");
        }
        Ok(())
    }
    /// The window moved to `dpi`: the shown geometry is measured there, and
    /// every surface fits its pane and every tab is drawn again at it.
    fn rescale(&mut self, scene: &mut Presentation, dpi: u16) {
        // Two changes before a layout keep the grid from before the first.
        self.keep = self.kept_grid().or(self.keep);
        scene.dpi = dpi;
        self.capture = true;
        for tab in &mut self.items {
            tab.laid_out = None;
            for surface in &mut tab.surfaces {
                surface.viewport = None;
                surface.view = None;
            }
        }
    }
}
struct LiveWindow {
    window: platform::Window,
    scene: Presentation,
    tabs: Tabs,
    consumed: v7_core::bindings::Presses,
    dispatches: u64,
    builds: u64,
    changed: bool,
    events: platform::Events,
    /// Draws tab thumbnails while Windows asks for them.
    offscreen: super::thumbnails::Offscreen,
    /// A close waiting for its confirmation (`closing`), with the tab that
    /// was active when it was asked.
    pending_close: core::cell::Cell<Option<(v7_core::bindings::Action, Option<u64>)>>,
}
impl LiveWindow {
    fn new(
        window: platform::Window,
        mut terminal: v7_vt::Terminal,
        scene: Presentation,
        session: Session<'_>,
    ) -> Result<Self, ()> {
        let id = next_id();
        let (input, mouse) = scene.surface_input(&window, &mut terminal, session, id)?;
        let surface = Surface::with(id, terminal, input, mouse, session, scene.font_size);
        let tab = Tab::new(surface);
        let tabs = Tabs {
            placed: vec![(tab.focused, Rect::default())],
            items: vec![tab],
            active: 0,
            capture: false,
            window_title: None,
            prompt: None,
            pointer: None,
            drag: None,
            host_notice: false,
            closed: Vec::new(),
            keep: None,
            launch_failure: None,
        };
        Ok(Self {
            window,
            scene,
            tabs,
            consumed: v7_core::bindings::Presses::default(),
            dispatches: 0,
            builds: 1,
            changed: false,
            events: platform::Events::default(),
            offscreen: super::thumbnails::Offscreen::default(),
            pending_close: core::cell::Cell::new(None),
        })
    }
    fn present(&mut self, session: Session<'_>) -> Result<(), ()> {
        let _dpi = self.window.dpi_scope();
        let built = self.builds;
        if let Some((action, lines)) = self.tabs.launch_failure.take() {
            let bindings = &self.scene.settings.bindings;
            super::failure_notice(&mut self.window, action, &lines, bindings);
        }
        self.draw(session)?;
        let Self {
            window,
            scene,
            tabs,
            events,
            offscreen,
            ..
        } = self;
        if self.builds != built
            && let Some(tab) = tabs.items.get(tabs.active)
        {
            window.taskbar_tab_dirty(tab.id);
        }
        if events.client_resize() {
            window.taskbar_tabs_dirty();
        }
        tabs.taskbar(window, scene);
        if events.iconic_idle() {
            offscreen.free();
        }
        if events.iconic() {
            tabs.iconic(window, scene, offscreen, session);
        }
        if events.diagnostic() {
            tabs.dump_thumbnails(scene, offscreen, session);
        }
        *events = platform::Events::default();
        // A new window shows once this first full frame (its tab included) is up.
        window.reveal();
        Ok(())
    }
    /// Lay out, retitle and draw the active tab's visible splits.
    fn draw(&mut self, session: Session<'_>) -> Result<(), ()> {
        let Self {
            window,
            scene,
            tabs,
            dispatches,
            builds,
            changed,
            events,
            ..
        } = self;
        events.merge(window.events());
        let arguments = diagnostic_arguments(*events);
        let diagnostic = diagnostic_path(&arguments);
        // Another monitor's DPI (WM_DPICHANGED): every surface measures its
        // cells again and the window lays out anew (ADR 0020).
        if window.dpi() != scene.dpi {
            tabs.rescale(scene, window.dpi());
            *changed = true;
        }
        if events.notice_hidden() {
            super::hide_notice(if tabs.host_notice {
                v7_core::app_state::CONSOLE_HOST_NOTICE
            } else {
                v7_core::app_state::SOFTWARE_NOTICE
            });
        }
        if diagnostic.is_some() && events.surface() {
            let surface = tabs.surface_mut().ok_or(())?;
            diagnostic_write(&mut surface.terminal, &arguments)?;
            capture_diagnostic(&mut surface.input, &arguments);
            *changed = true;
        }
        tabs.alerts(window, scene);
        tabs.titles(scene, window);
        let layout = tabs.layout(window, scene)?;
        if tabs.capture {
            tabs.rebuild(window, scene, session)?;
        }
        let surface = tabs.surface_mut().ok_or(())?;
        if window.inspector_open() {
            scene.refresh_inspector(window, &surface.terminal, &mut surface.input);
        }
        let size = window.client_size().map_err(|_| ())?;
        if size.0 > 0 && size.1 > 0 && !window.sizing() {
            *builds +=
                tabs.present(window, scene, session, *changed || layout, events.exposed())?;
            if super::gpu_notice(window, &scene.renderer, &scene.settings) {
                tabs.host_notice = false;
            }
            window.gpu_retry_timer(scene.renderer.recovering() || window.graphics_recovering());
            *changed = false;
        }
        // One find bar per window: it shows and edits the focused split's
        // search, as its pass above left it.
        if let Some(surface) = tabs.surface_mut() {
            window.search_bar(surface.search.view());
        }
        window.caret(tabs.caret(scene), size);
        scene.pointer_origin = tabs.focused_origin();
        if events.diagnostic() && arguments.iter().any(|a| a == "--gpu-loss-on-diagnostic") {
            scene.renderer.inject_after.set(Some(0));
            scene.paint()?;
            if super::gpu_notice(window, &scene.renderer, &scene.settings) {
                tabs.host_notice = false;
            }
        }
        if events.diagnostic()
            && let Some(path) = &diagnostic
        {
            scene.snapshot(path, *dispatches, *builds)?;
            let surface = tabs.surface_mut().ok_or(())?;
            scene.snapshot_grid(path, &surface.terminal, &arguments)?;
        }
        Ok(())
    }
}
/// The command line for a pass with a test harness's diagnostic event, else
/// nothing: an ordinary pass neither reads nor allocates it.
fn diagnostic_arguments(events: platform::Events) -> Vec<String> {
    if events.surface() || events.diagnostic() {
        platform::arguments()
    } else {
        Vec::new()
    }
}
/// The first window's program could not start (its window is already gone):
/// say why on the console that started Voyager7, or in a dialog when there
/// is none, as F3's `launch_error` does; the process then exits 1. Windows 7
/// starts its console agent first and the program fails after that, so this
/// is not reached there.
fn first_launch_failed(session: Session<'_>) {
    let text =
        v7_core::launch::first_failure_text(session.shell, session.directory.or(session.cwd));
    platform::debug(&text);
    if platform::cli::output(&text, true).is_err() {
        platform::cli::error_dialog(text.trim_end());
    }
}
#[allow(clippy::too_many_lines)] // Application dispatch and bounded surface creation transaction.
pub(super) fn run(
    window: platform::Window,
    terminal: v7_vt::Terminal,
    scene: Presentation,
    session: Session<'_>,
    restore: Option<&v7_core::session::Session>,
) -> Result<(), ()> {
    use v7_core::bindings::Action;
    let mut quit_last = scene.settings.quit_last;
    let mut ipc = platform::ipc::Server::open(&scene.settings.class).map_err(|_| ())?;
    // Later Surfaces start with the default profile (ADR 0013); the first
    // one had the launch options, `initial-command` or that profile.
    let mut shared = scene.settings.clone();
    let mut base = crate::profiles::Launch::default_for(&shared);
    let Ok(first) = LiveWindow::new(window, terminal, scene, session) else {
        first_launch_failed(session);
        return Err(());
    };
    let mut windows = vec![first];
    // `global:` keybinds (ADR 0021); a first window opened as the quick
    // terminal (`--v7-quick-terminal`) slides in now.
    let mut global = quick_terminal::Global::new(&shared);
    for w in &windows {
        if let Some(quick) = w.window.quick() {
            quick.show(&shared.quick_terminal);
        }
    }
    // A received console belongs to the first surface only (ADR 0014).
    let template = Session {
        handoff: None,
        ..session
    };
    // `window-save-state`: the saved windows come back around the first.
    if let Some(saved) = restore {
        session_state::apply(&mut windows, saved, template);
    }
    session_state::started(&shared);
    let mut snapshot_at = 0_u64;
    let mut undo = undo::Undo::default();
    // A window carrying a dragged tab, the client point under the pointer
    // and, for a torn-off tab, where it came from.
    let mut drag: Option<tab_drag::Drag> = None;
    // Windows' app mode as last followed (a light/dark `theme`, ADR 0016).
    let mut mode = platform::theme::mode_changes();
    // Written once the first window shows, then after reloads that change it.
    let mut jump_list = crate::jump_list::JumpList::default();
    let mut jump_list_due = true;
    loop {
        let session = base.session(template);
        let mut reloaded = false;
        for batch in 0..256 {
            if batch > 0 && windows.first().is_some_and(|w| !w.window.pending()) {
                break;
            }
            let Some(message) = platform::Message::next().map_err(|_| failed("message"))? else {
                session_state::quitting(&windows, &shared);
                return Ok(());
            };
            let hotkey = global.action(&message);
            let mut toggle_quick = hotkey == Some(Action::ToggleQuickTerminal);
            // Parsed once: the reply says whether these options parsed.
            let mut parsed = None;
            let mut request = ipc
                .poll(|args| {
                    parsed =
                        crate::instances::Options::parse(args.get(1..).unwrap_or_default()).ok();
                    parsed.is_some()
                })
                .zip(parsed);
            let mut new_window = false;
            let mut window_launch = None;
            let mut inherited_window = None;
            let mut inherited_font = None;
            let mut reload = false;
            let mut flush_tab_selection = false;
            let mut moved = None;
            if let Some(index) = windows.iter().position(|w| w.window.owns_message(&message)) {
                let mut delivery = windows
                    .get_mut(index)
                    .ok_or(())?
                    .window
                    .dispatch_begin(&message);
                // A menu, move or message box this message opens keeps every
                // window reading and drawing its output meanwhile.
                let mut ticked = Ok(());
                delivery.deliver(&mut || {
                    if ticked.is_ok() {
                        ticked = modal_tick(&mut windows, session);
                    }
                });
                ticked.inspect_err(|()| failed("modal tick"))?;
                let w = windows.get_mut(index).ok_or(())?;
                let _dpi = w.window.dpi_scope();
                if let Some(event) = w
                    .window
                    .dispatch_end(delivery)
                    .map_err(|_| failed("message dispatch"))?
                {
                    w.events.merge(event);
                    w.dispatches += 1;
                    let (tabs, scene, window) = (&w.tabs, &w.scene, &w.window);
                    let marking = tabs
                        .tab()
                        .and_then(Tab::surface)
                        .is_some_and(|s| s.mouse.selection.mark);
                    let (skip, action) = bound_action(
                        window,
                        &scene.settings.bindings,
                        &mut w.consumed,
                        marking,
                        |action| tabs.performable(action) && creatable(&scene.settings, action),
                    );
                    // A new tab, split or window starts its profile; an
                    // elevated one opens in an Administrator window.
                    let created =
                        action.and_then(|a| crate::profiles::creating(&w.scene.settings, a));
                    let (action, launch) = match created {
                        Some((launch, _)) if launch.elsewhere() => {
                            let cwd = w.tabs.tab().and_then(Tab::surface).and_then(Surface::cwd);
                            launch.run_elevated(
                                Some(&w.window),
                                &w.scene.settings.class,
                                cwd.as_deref(),
                            );
                            (None, None)
                        }
                        Some((launch, plain)) => (Some(plain), Some(launch)),
                        None => (action, None),
                    };
                    let binding = (skip, action);
                    let session = launch.as_ref().map_or(session, |l| l.session(session));
                    flush_tab_selection = w.window.tab_menu_pending() && action.is_some();
                    reload = action == Some(Action::Reload);
                    if let Some((index, grab, copy)) = w.window.take_tear() {
                        let handle = w.window.handle();
                        if copy {
                            // Ctrl: the tab stays; the strip reports the drag.
                            drag = Some(tab_drag::Drag::Copy {
                                window: handle,
                                index,
                                grab,
                            });
                        } else if w.tabs.items.len() > 1 {
                            // The new window opens with the pointer on its tab.
                            let (x, y) = platform::cursor();
                            platform::place_next_window(x - grab.0, y - grab.1);
                            moved = move_out(w, index, session);
                            if let Some(m) = &mut moved {
                                // The new window may be on a monitor at another scale.
                                let grab = (
                                    v7_core::dpi::rescale(grab.0, w.scene.dpi, m.scene.dpi),
                                    v7_core::dpi::rescale(grab.1, w.scene.dpi, m.scene.dpi),
                                );
                                m.window.carry(grab);
                                drag = Some(tab_drag::Drag::Carry {
                                    window: m.window.handle(),
                                    grab,
                                    home: Some((handle, index)),
                                    caption: false,
                                });
                            }
                            w.changed = true;
                        } else {
                            w.window.carry(grab);
                            drag = Some(tab_drag::Drag::Carry {
                                window: handle,
                                grab,
                                home: None,
                                caption: false,
                            });
                        }
                    }
                    // A one-tab window's title-bar move reached another
                    // window's tabs: it carries on as a tab drag.
                    if let Some(grab) = w.window.take_caption_drag() {
                        w.window.carry(grab);
                        drag = Some(tab_drag::Drag::Carry {
                            window: w.window.handle(),
                            grab,
                            home: None,
                            caption: true,
                        });
                    }
                    if let Some((source, at)) = w.window.take_copy() {
                        tab_drag::copy_in_place(w, source, at, session);
                    }
                    match action {
                        // `confirm-close-surface` may ask first; the answer
                        // comes back through `closing::answered`.
                        Some(Action::Quit) => {
                            if !closing::ask_all(&windows, index, Action::Quit) {
                                session_state::quitting(&windows, &shared);
                                return Ok(());
                            }
                        }
                        Some(Action::ToggleQuickTerminal) => toggle_quick = true,
                        Some(Action::CloseWindow) => {
                            if !closing::ask(w, Action::CloseWindow) {
                                let closed = windows.remove(index);
                                undo.window(closed, &windows, shared.window.undo_timeout_ms);
                            }
                        }
                        Some(Action::CloseAllWindows) => {
                            if !closing::ask_all(&windows, index, Action::CloseAllWindows) {
                                close_all(&mut windows, &mut undo, &shared);
                            }
                        }
                        Some(Action::Undo) => {
                            if !undo.undo(&mut windows, session) {
                                platform::debug("Voyager7: nothing to undo\n");
                            }
                        }
                        Some(close) if closing::ask(w, close) => {}
                        Some(Action::GotoWindow(next)) => {
                            // A hidden quick terminal is not a window to go to.
                            let shown: Vec<usize> = (0..windows.len())
                                .filter(|&i| {
                                    i == index
                                        || windows
                                            .get(i)
                                            .is_some_and(|w| !quick_terminal::hidden(w))
                                })
                                .collect();
                            if let Some(other) = shown
                                .iter()
                                .position(|&i| i == index)
                                .and_then(|at| {
                                    v7_core::surface_actions::window_target(next, at, shown.len())
                                })
                                .and_then(|target| shown.get(target))
                                .and_then(|&target| windows.get(target))
                            {
                                other.window.activate();
                            }
                        }
                        Some(Action::MoveTabToNewWindow) => {
                            // Ghostty: a lone tab already is a window of its own.
                            if w.tabs.items.len() > 1 {
                                let active = w.tabs.active;
                                moved = move_out(w, active, session);
                            }
                            w.changed |= dispatch(
                                &mut w.tabs,
                                &mut w.window,
                                &mut w.scene,
                                session,
                                binding,
                            )
                            .inspect_err(|()| failed("action"))?;
                        }
                        Some(Action::NewWindow) => {
                            let focused = w.tabs.tab().and_then(Tab::surface);
                            if w.scene.settings.window_inherit {
                                inherited_window = focused.and_then(Surface::cwd);
                            }
                            inherited_font = focused.map(|s| s.font_size);
                            window_launch.clone_from(&launch);
                            w.changed |= dispatch(
                                &mut w.tabs,
                                &mut w.window,
                                &mut w.scene,
                                session,
                                binding,
                            )
                            .inspect_err(|()| failed("action"))?;
                            new_window = true;
                        }
                        _ => {
                            w.changed |= dispatch(
                                &mut w.tabs,
                                &mut w.window,
                                &mut w.scene,
                                session,
                                binding,
                            )
                            .inspect_err(|()| failed("action"))?;
                        }
                    }
                }
            } else if hotkey.is_none() {
                message.dispatch();
            }
            // A `global:` key: the application's actions here, any other in
            // the focused window (ADR 0021).
            match hotkey {
                None | Some(Action::ToggleQuickTerminal) => {}
                Some(Action::Quit) => {
                    let at = quick_terminal::focused(&windows).unwrap_or(0);
                    if !closing::ask_all(&windows, at, Action::Quit) {
                        session_state::quitting(&windows, &shared);
                        return Ok(());
                    }
                }
                Some(Action::NewWindow) => new_window = true,
                Some(Action::CloseAllWindows) => {
                    let at = quick_terminal::focused(&windows).unwrap_or(0);
                    if !closing::ask_all(&windows, at, Action::CloseAllWindows) {
                        close_all(&mut windows, &mut undo, &shared);
                    }
                }
                Some(Action::Reload) => {
                    reload = true;
                    if let Some(w) = windows.first_mut() {
                        let surface = w.tabs.surface_mut().ok_or(())?;
                        w.scene.action(
                            Action::Reload,
                            &mut w.window,
                            &mut surface.terminal,
                            &mut surface.input,
                            &mut surface.mouse,
                            session,
                        );
                        w.tabs.reload(&w.window, &w.scene, session)?;
                        w.changed = true;
                    }
                }
                Some(Action::CloseWindow) => {
                    if let Some(index) = quick_terminal::focused(&windows) {
                        windows.remove(index);
                    }
                }
                Some(action) => {
                    if let Some(w) =
                        quick_terminal::focused(&windows).and_then(|i| windows.get_mut(i))
                    {
                        w.changed |= dispatch(
                            &mut w.tabs,
                            &mut w.window,
                            &mut w.scene,
                            session,
                            (false, Some(action)),
                        )
                        .inspect_err(|()| failed("action"))?;
                    }
                }
            }
            if reload {
                for (i, w) in windows.iter_mut().enumerate() {
                    // The window whose key it was reloaded itself (a global
                    // key's reload, the first window above).
                    if w.window.owns_message(&message) || (hotkey.is_some() && i == 0) {
                        continue;
                    }
                    let surface = w.tabs.surface_mut().ok_or(())?;
                    w.scene.action(
                        Action::Reload,
                        &mut w.window,
                        &mut surface.terminal,
                        &mut surface.input,
                        &mut surface.mouse,
                        session,
                    );
                    w.tabs.reload(&w.window, &w.scene, session)?;
                    w.changed = true;
                }
            }
            // Windows' app mode changed: a light/dark theme reloads the
            // configuration with its other side, without a notice (Ghostty).
            if mode != platform::theme::mode_changes() {
                mode = platform::theme::mode_changes();
                if follows_mode(&shared) {
                    for w in &mut windows {
                        let surface = w.tabs.surface_mut().ok_or(())?;
                        if let Err(error) = w.scene.reload(
                            &mut w.window,
                            &mut surface.terminal,
                            &mut surface.input,
                            &mut surface.mouse,
                            session,
                        ) {
                            platform::debug(&alloc::format!("Voyager7: theme: {error}\n"));
                        }
                        w.tabs.reload(&w.window, &w.scene, session)?;
                        w.changed = true;
                    }
                    reload = true;
                }
            }
            if reload && let Some(settings) = windows.first().map(|w| w.scene.settings.clone()) {
                quit_last = settings.quit_last;
                for w in &mut windows {
                    w.scene.settings = settings.clone();
                }
                shared = settings;
                reloaded = true;
                global.register(&shared);
                quick_terminal::configure(&windows, &shared);
            }
            if answer_closes(&mut windows, &mut undo, &shared, session)
                .inspect_err(|()| failed("close answer"))?
            {
                session_state::quitting(&windows, &shared);
                return Ok(());
            }
            undo.collect(&mut windows, shared.window.undo_timeout_ms);
            if let Some(window) = moved {
                windows.push(window);
            }
            windows.retain(|w| !w.window.closed() && !w.tabs.items.is_empty());
            if let Some(dragged) = drag {
                drag = tab_drag::follow(&mut windows, dragged, session);
                windows.retain(|w| !w.tabs.items.is_empty());
            }
            // `+toggle-quick-terminal` from another process.
            if request.as_ref().is_some_and(|(args, _)| {
                args.first().is_some_and(|a| a == "+toggle-quick-terminal")
            }) {
                request = None;
                toggle_quick = true;
            }
            let options = request.as_ref().map(|(_, options)| options);
            // Another process's request names its own launch; a new window
            // from this one starts its profile.
            let requested = options.map(|o| crate::profiles::requested(&shared, o));
            // A console Windows hands over never moves to another window.
            if let Some(launch) = requested
                .as_ref()
                .filter(|l| l.elsewhere() && options.is_none_or(|o| o.handoff.is_none()))
            {
                let owner = windows
                    .iter()
                    .find(|w| w.window.focused())
                    .map(|w| &w.window);
                launch.run_elevated(owner, &shared.class, options.and_then(|o| o.cwd.as_deref()));
                request = None;
            }
            let options = request.as_ref().map(|(_, options)| options);
            let create_session =
                requested
                    .as_ref()
                    .or(window_launch.as_ref())
                    .map_or(session, |launch| Session {
                        cwd: options.and_then(|o| o.cwd.as_deref()).or(session.cwd),
                        handoff: options.and_then(|o| o.handoff.as_deref()),
                        ..launch.session(session)
                    });
            // Ghostty: the window of `--surface-id`'s surface, else the
            // focused one (an unknown id falls back too), else the newest
            // window other than the quick terminal.
            let holds = |w: &LiveWindow, id| {
                w.tabs
                    .items
                    .iter()
                    .any(|t| t.surfaces.iter().any(|s| s.id == id))
            };
            if request
                .as_ref()
                .is_some_and(|(args, _)| args.first().is_some_and(|a| a == "+new-tab"))
                && let Some(index) = options
                    .and_then(|o| o.surface)
                    .and_then(|id| windows.iter().position(|w| holds(w, id)))
                    .or_else(|| windows.iter().position(|w| w.window.focused()))
                    .or_else(|| windows.iter().rposition(|w| w.window.quick().is_none()))
            {
                let w = windows.get_mut(index).ok_or(())?;
                if w.tabs
                    .action(
                        Action::NewTab,
                        &w.window,
                        &mut w.scene,
                        create_session,
                        options.is_none_or(|o| o.cwd.is_none()),
                    )
                    .is_ok()
                {
                    w.tabs.capture = true;
                    w.changed = true;
                } else {
                    platform::debug("Voyager7: new tab could not be created\n");
                }
            } else if request.is_some() {
                new_window = true;
                // From another process: the focused (else newest) window's size.
                inherited_font = windows
                    .iter()
                    .find(|w| w.window.focused())
                    .or(windows.last())
                    .and_then(|w| w.tabs.tab())
                    .and_then(Tab::surface)
                    .map(|s| s.font_size);
            }
            if new_window {
                let shared = windows.first().map(|w| w.scene.settings.clone());
                let font_size = shared.as_ref().map(|settings| {
                    FontSize::inherit(inherited_font, settings.font_inherit, settings.font.size)
                });
                match open_window(
                    Session {
                        cwd: inherited_window.as_deref().or(create_session.cwd),
                        ..create_session
                    },
                    shared,
                    font_size,
                    None,
                ) {
                    Ok(window) => windows.push(window),
                    Err(()) => platform::debug("Voyager7: new window could not be created\n"),
                }
            }
            if toggle_quick {
                quick_terminal::toggle(&mut windows, create_session, &shared);
            }
            if windows.is_empty() && quit_last {
                session_state::quitting(&windows, &shared);
                return Ok(());
            }
            if flush_tab_selection {
                break;
            }
        }
        for w in &mut windows {
            w.present(session).inspect_err(|()| failed("present"))?;
        }
        snapshot_at = session_state::pass(&windows, &shared, snapshot_at);
        undo.expire();
        global.warn(&windows);
        if reloaded {
            base = crate::profiles::Launch::default_for(&shared);
        }
        if reloaded || jump_list_due {
            jump_list.refresh(&shared);
            jump_list_due = false;
        }
    }
}

/// Name the window loop's step that failed in `voyager7.log`, before the app
/// stops after an internal error (F14).
fn failed(step: &str) {
    platform::trace(format_args!("window loop: {step} failed"));
}

/// `close_all_windows`: each window can come back with `undo`.
fn close_all(
    windows: &mut Vec<LiveWindow>,
    undo: &mut undo::Undo,
    settings: &crate::settings::Settings,
) {
    while let Some(closed) = windows.pop() {
        undo.window(closed, windows, settings.window.undo_timeout_ms);
    }
}

/// Run the closes whose confirmation was answered Close since the last
/// message; true to quit.
fn answer_closes(
    windows: &mut Vec<LiveWindow>,
    undo: &mut undo::Undo,
    settings: &crate::settings::Settings,
    session: Session<'_>,
) -> Result<bool, ()> {
    use v7_core::bindings::Action;
    let mut index = windows.len();
    while index > 0 {
        index -= 1;
        let Some(action) = windows.get(index).and_then(closing::answered) else {
            continue;
        };
        match action {
            Action::Quit => return Ok(true),
            Action::CloseAllWindows => {
                close_all(windows, undo, settings);
                break;
            }
            Action::CloseWindow => {
                let closed = windows.remove(index);
                undo.window(closed, windows, settings.window.undo_timeout_ms);
            }
            _ => {
                let w = windows.get_mut(index).ok_or(())?;
                w.changed |= w
                    .tabs
                    .action(action, &w.window, &mut w.scene, session, true)?;
            }
        }
    }
    Ok(false)
}

/// A pass of the loop with no message, from inside a modal loop
/// (`Dispatch::deliver`): every window reads its programs' output and
/// presents. Exits wait until the loop ends, as a closed tab's window
/// closes only then.
fn modal_tick(windows: &mut [LiveWindow], session: Session<'_>) -> Result<(), ()> {
    for w in windows {
        if w.window.closed() || w.tabs.items.is_empty() {
            continue;
        }
        let _dpi = w.window.dpi_scope();
        let events = w.window.idle();
        w.events.merge(events);
        w.changed |= dispatch(
            &mut w.tabs,
            &mut w.window,
            &mut w.scene,
            session,
            (false, None),
        )?;
        if !w.tabs.items.is_empty() {
            w.present(session)?;
        }
    }
    Ok(())
}

/// Whether a creating action has a profile to start: `v7_new_tab_profile:N`
/// needs an Nth visible profile, so without one its key reaches the program.
fn creatable(settings: &crate::settings::Settings, action: v7_core::bindings::Action) -> bool {
    use v7_core::bindings::Action;
    match action {
        Action::NewTabProfile(n) | Action::NewSplitProfile(n) | Action::NewWindowProfile(n) => {
            settings.profiles().nth(n).is_some()
        }
        Action::ProfileMenu => settings.profiles().enabled,
        _ => true,
    }
}

/// Whether the configuration's or a profile's theme is a light/dark pair
/// whose side differs from Windows' app mode now (ADR 0016).
fn follows_mode(settings: &crate::settings::Settings) -> bool {
    if platform::theme::system_dark() == settings.dark {
        return false;
    }
    let conditional = |entries: &[(String, String)]| {
        crate::themes::configured(entries).is_some_and(|t| t.conditional())
    };
    settings
        .theme
        .as_ref()
        .is_some_and(v7_core::themes::Theme::conditional)
        || settings
            .profiles()
            .list
            .iter()
            .any(|p| conditional(&p.appearance))
}

fn open_window(
    session: Session<'_>,
    shared: Option<alloc::rc::Rc<crate::settings::Settings>>,
    font_size: Option<FontSize>,
    output: Option<&[u8]>,
) -> Result<LiveWindow, ()> {
    let shared = if let Some(shared) = shared {
        shared
    } else {
        alloc::rc::Rc::new(crate::settings::Settings::load(&platform::arguments()).map_err(|_| ())?)
    };
    let (columns, rows) = shared.window.initial_grid().unwrap_or((80, 24));
    let mut terminal = v7_vt::Terminal::new(columns, rows).map_err(|_| ())?;
    terminal
        .set_colors(session.colors.unwrap_or(&shared.colors))
        .map_err(|_| ())?;
    if let Some(output) = output {
        crate::session_files::show_output(&mut terminal, output);
    }
    let (window, scene) = super::prepare(
        &mut terminal,
        "",
        None,
        platform::arguments().iter().any(|arg| arg == "--warp"),
        false,
        platform::fonts::ticks(),
        session,
        Some(shared),
        font_size,
    )?
    .ok_or(())?;
    LiveWindow::new(window, terminal, scene, session)
}

/// `move_tab_to_new_window`: a new window that takes over the tab with every
/// split, its terminals and programs, its focus and zoom. A tab without
/// splits gets a window sized for its grid at its font size; a split tab
/// keeps the terminal area it had (`size`). The tab comes back when no
/// window could be made.
fn adopt_window(
    mut tab: Tab,
    session: Session<'_>,
    shared: alloc::rc::Rc<crate::settings::Settings>,
    size: Option<((u32, u32), u16)>,
) -> Result<LiveWindow, alloc::boxed::Box<Tab>> {
    let split = tab.tree.is_split();
    let focused = tab.focused;
    let Some(surface) = tab.surfaces.iter_mut().find(|s| s.id == focused) else {
        return Err(alloc::boxed::Box::new(tab));
    };
    let prepared = super::prepare(
        &mut surface.terminal,
        "",
        None,
        platform::arguments().iter().any(|arg| arg == "--warp"),
        false,
        platform::fonts::ticks(),
        session,
        Some(shared),
        Some(surface.font_size),
    );
    let Ok(Some((window, scene))) = prepared else {
        return Err(alloc::boxed::Box::new(tab));
    };
    // `size` was measured at the DPI given with it: the same logical size
    // at the new window's.
    let size = size.map(|((width, height), dpi)| {
        let rescale = |v| v7_core::dpi::rescale_size(v, dpi, scene.dpi);
        (rescale(width), rescale(height))
    });
    if split
        && let Some((width, height)) = size.filter(|s| s.0 > 0 && s.1 > 0)
        && window.set_client_size(width, height).is_err()
    {
        platform::debug("Voyager7: the moved tab's window size could not be kept\n");
    }
    rehome(&mut tab, &window, &scene, session);
    Ok(LiveWindow {
        window,
        scene,
        tabs: Tabs {
            placed: Vec::new(),
            items: vec![tab],
            active: 0,
            capture: true,
            window_title: None,
            prompt: None,
            pointer: None,
            drag: None,
            host_notice: false,
            closed: Vec::new(),
            keep: None,
            launch_failure: None,
        },
        consumed: v7_core::bindings::Presses::default(),
        dispatches: 0,
        builds: 1,
        changed: true,
        events: platform::Events::default(),
        offscreen: super::thumbnails::Offscreen::default(),
        pending_close: core::cell::Cell::new(None),
    })
}

/// Give `tab` to `window`: output wakes, clipboard requests and their
/// notices now belong to it; the Inspector does not travel.
fn rehome(tab: &mut Tab, window: &platform::Window, scene: &Presentation, session: Session<'_>) {
    for surface in &mut tab.surfaces {
        if let Some(backend) = &mut surface.input.backend {
            backend.set_window(window.handle());
        }
        let installed = install_clipboard(
            &mut surface.terminal,
            window,
            Session {
                interaction: &scene.settings.interaction,
                ..session
            },
            scene.settings.notifications,
        );
        if installed.is_err() {
            platform::debug("Voyager7: the moved tab's clipboard could not be set up\n");
        }
        surface.input.inspector = None;
        surface.viewport = None;
        surface.view = None;
    }
    tab.laid_out = None;
}

/// Move tab `index` of `w` into a new window; the tab stays when no window
/// could be made.
fn move_out(w: &mut LiveWindow, index: usize, session: Session<'_>) -> Option<LiveWindow> {
    let size = tab_splits::layout_size(&w.window, &w.scene)
        .ok()
        .map(|size| (size, w.scene.dpi));
    let tab = w.tabs.take(index)?;
    match adopt_window(tab, session, w.scene.settings.clone(), size) {
        Ok(window) => Some(window),
        Err(tab) => {
            platform::debug("Voyager7: tab could not be moved\n");
            w.tabs.items.insert(index, *tab);
            w.tabs.active = index;
            None
        }
    }
}

fn dispatch(
    tabs: &mut Tabs,
    window: &mut platform::Window,
    scene: &mut Presentation,
    session: Session<'_>,
    binding: (bool, Option<v7_core::bindings::Action>),
) -> Result<bool, ()> {
    let (skip, action) = binding;
    let mut changed = false;
    if let Some(action) = action
        && (tabs.title_action(action, window, &scene.settings)
            || tabs.search_action(action, &scene.settings))
    {
        changed = true;
    } else if let Some(action) = action {
        changed = tabs.action(action, window, scene, session, true)?;
        if tabs.items.is_empty() {
            return Ok(true);
        }
        let surface = tabs.surface_mut().ok_or(())?;
        if surface.font_size.apply(action) {
            // New cell size: rebuild geometry, frame and glyph atlas now; the
            // next layout reflows the grid and resizes the PTY to fill its pane.
            surface.viewport = None;
            scene.capture(surface, session)?;
            changed = true;
        } else if !changed {
            scene.action(
                action,
                window,
                &mut surface.terminal,
                &mut surface.input,
                &mut surface.mouse,
                session,
            );
        }
        if action == v7_core::bindings::Action::Reload {
            tabs.reload(window, scene, session)?;
        }
    }
    // Files or text dropped from another program.
    changed |= tabs.drop_in(window, scene)?;
    // Splits: a divider drag, or a mouse event for another split.
    changed |= tabs.route_pointer(window, scene)?;
    if tabs.capture {
        // Another tab or a new split layout: draw it before more input.
        tabs.rebuild(window, scene, session)?;
    }
    let surface = tabs.surface_mut().ok_or(())?;
    if let Some(needle) = window.search_text() {
        surface.search.set_needle(&mut surface.terminal, &needle);
        changed = true;
    }
    surface.input.inspector_visibility(window.inspector_open());
    if let Some(inspector) = &mut surface.input.inspector {
        inspector.matched = action.map_or_else(String::new, v7_core::bindings::Action::label);
    }
    let (updated, exited) = scene.input(
        &mut surface.mouse,
        window,
        &mut surface.terminal,
        &mut surface.input,
        skip,
    )?;
    scene.paste_failed(window, &mut surface.mouse);
    changed |= updated || action.is_some();
    Ok(tabs.finish_output(window, scene, exited)? || changed)
}
impl Presentation {
    /// Show a surface: its screen, at its font size, with a fresh frame and
    /// atlas, and its search highlights.
    fn capture(&mut self, surface: &mut Surface, session: Session<'_>) -> Result<(), ()> {
        let (terminal, mouse) = (&mut surface.terminal, &surface.mouse);
        self.font_size = surface.font_size;
        self.shown_font.clone_from(&surface.font);
        self.use_shown_font()?;
        self.state = v7_vt::render::RenderState::new().map_err(|_| ())?;
        self.state.update(terminal).map_err(|_| ())?;
        self.screen = Screen::capture(&mut self.state)?;
        self.geometry = geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            pixels(self.font_size),
            super::Place::new(
                &self.settings,
                (self.frame.width, self.frame.height),
                self.dpi,
            ),
        )?;
        if super::cell_pixels(terminal, self.geometry)? {
            self.state.update(terminal).map_err(|_| ())?;
            self.screen = Screen::capture(&mut self.state)?;
        }
        super::sync_images(&mut self.renderer, &self.screen, terminal);
        // The rebuilt frame keeps these highlights if they fit its grid.
        self.frame.highlights.clear();
        self.frame
            .highlights
            .extend_from_slice(surface.search.cells());
        self.renderer.select(self.layer).map_err(|_| ())?;
        self.rebuild(
            (self.frame.width, self.frame.height),
            session.sprites,
            mouse.selection,
        )
        .map_err(|_| ())
    }
}

/// `window-step-resize`: sizing follows the focused surface's cells.
fn step_resize(window: &platform::Window, scene: &Presentation) {
    let step = if scene.settings.window.step_resize {
        let padding = super::padding(&scene.settings, scene.dpi);
        super::cell_size(scene.geometry)
            .ok()
            .map(|cell| (cell, (padding.horizontal(), padding.vertical())))
    } else {
        None
    };
    window.step_resize(step, scene.top);
}

fn next_id() -> u64 {
    static NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, core::sync::atomic::Ordering::Relaxed)
}
