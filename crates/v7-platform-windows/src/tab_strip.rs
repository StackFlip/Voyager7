//! Windows host for the portable widget; the terminal has a separate swap chain.
// Native scalar coordinates are bounded by the HWND client and widget limits.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use alloc::vec::Vec;
use core::ptr;
use v7_core::{bindings::Action, tab_strip::Rect};
use v7_tab_strip::{Hit, Model, Theme, Widget};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::UI::Accessibility::HIGHCONTRASTW;
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, SetPropW};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        AppendMenuW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DestroyMenu, GetParent,
        KillTimer, MSG, PostMessageW, RegisterClassW, SW_HIDE, SW_SHOW, SWP_NOZORDER, SetTimer,
        SetWindowPos, ShowWindow, SystemParametersInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenu, WNDCLASSW, WS_CHILD, WS_VISIBLE,
    },
};
#[derive(Debug, Default, PartialEq, Eq)]
enum Graphics {
    #[default]
    Hardware,
    Software,
}
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // Independent host states, one flag each.
pub(crate) struct Strip {
    pub height: u32,
    /// The Aero custom frame's caption band above the strip (`aero7::band`).
    pub band: u32,
    handle: HWND,
    widget: Option<Widget>,
    engine: Option<v7_text::Engine>,
    renderer: Option<v7_gpu_d3d11::Renderer>,
    size: (u32, u32),
    graphics: Graphics,
    clock: i64,
    animations: bool,
    animating: bool,
    menu: Option<usize>,
    tooltip: HWND,
    tooltip_text: Vec<u16>,
    tooltip_tab: Option<u64>,
    frames: usize,
    caption_glyphs: Option<crate::caption::Glyphs>,
    caption_label: Option<crate::caption::Label>,
    /// The UI unit the caption glyphs and label were rasterized at; 0
    /// before the first try. A DPI change rasterizes them again.
    caption_unit: f32,
    /// The engine's faces beyond Segoe UI, mapped when a title needs them.
    fonts: Option<crate::strip_fonts::Fonts>,
    glass_surface: Option<crate::glass::Surface>,
    glass_bitmap: Vec<u8>,
    /// Windows 7 application button state: hovered, pressed.
    app: (bool, bool),
    /// Terminal background and foreground for surfaces that float over it.
    pub ink: crate::app_ui::Ink,
    /// Background tabs' progress marks, applied at the next update.
    pub marks: Vec<Option<v7_tab_strip::Mark>>,
    /// The ▾ profile dropdown and each tab's profile icon and colour (ADR
    /// 0013), applied at the next update.
    pub profiles: (bool, Vec<v7_tab_strip::TabProfile>),
    /// A tab dragged out of the strip: its index, the client point the
    /// pointer holds (`Widget::leaving`) and whether Ctrl makes it a copy
    /// (nothing moves; `ghost` reports the drag).
    pub tear: Option<(usize, (i32, i32), bool)>,
    /// A copy drag outside the strip, in screen coordinates.
    pub ghost: Option<crate::Carry>,
    ghosting: bool,
    /// The client x of a tab carried over this window from another one.
    pub incoming: Option<i32>,
    /// A tab Ctrl-dragged along the strip: its index and its copy's index.
    pub copy: Option<(usize, usize)>,
}
impl Strip {
    /// A started drag's pointer moved, or Ctrl changed, at screen `point`.
    /// Outside the strip, Ctrl keeps it a copy drag (nothing moves; the app
    /// follows it through `ghost`), else the tab tears off into its own
    /// window; true then, as the drag left this strip.
    fn drag_step(&mut self, copy: bool, point: windows_sys::Win32::Foundation::POINT) -> bool {
        let width = self.size.0 as f32;
        let band = self.band as i32;
        let Some(widget) = self.widget.as_mut() else {
            return false;
        };
        widget.set_copy(copy);
        let leaving = widget.leaving(width);
        if leaving.is_some() || widget.gap().is_some() {
            crate::tab_drag::cursor(copy);
        }
        match leaving {
            Some((index, grab)) if !copy => {
                widget.cancel();
                self.ghosting = false;
                self.tear = Some((index, (grab.0 as i32, grab.1 as i32 + band), false));
                // SAFETY: The tab drag's own capture; the window move takes over.
                unsafe {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                }
                return true;
            }
            Some((index, grab)) if !self.ghosting => {
                self.ghosting = true;
                self.tear = Some((index, (grab.0 as i32, grab.1 as i32 + band), true));
            }
            _ => {}
        }
        if self.ghosting {
            self.ghost = Some(crate::Carry::Move {
                x: point.x,
                y: point.y,
                copy,
            });
        }
        false
    }
    /// Take up a copy drag of tab `index` again, the pointer at screen `point`
    /// (a torn-off tab put back by Ctrl). False without a strip.
    pub fn resume(
        &mut self,
        owner: HWND,
        index: usize,
        point: windows_sys::Win32::Foundation::POINT,
    ) -> bool {
        let band = self.band as f32;
        let Some(widget) = self.widget.as_mut().filter(|_| self.height > 0) else {
            return false;
        };
        let mut client = point;
        // SAFETY: Coordinate conversion and a capture of our live owner.
        unsafe {
            ScreenToClient(owner, &raw mut client);
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(owner);
        }
        widget.resume(index, client.x as f32, client.y as f32 - band);
        self.ghosting = true;
        crate::tab_drag::cursor(true);
        true
    }
    /// The insertion index for a tab dropped at client `x`; past the end
    /// when no strip shows.
    pub fn slot(&self, x: i32) -> usize {
        self.widget
            .as_ref()
            .filter(|_| self.height > 0)
            .map_or(usize::MAX, |w| w.slot_at(x as f32))
    }
    pub fn software_notice(&self) -> bool {
        self.renderer
            .as_ref()
            .is_some_and(|r| r.software_notice.replace(false))
    }
    /// The strip's device was lost at some point, rather than never being hardware.
    pub fn software_reset(&self) -> bool {
        self.renderer.as_ref().is_some_and(|r| r.reset.get())
    }
    pub fn recovering(&self) -> bool {
        self.renderer
            .as_ref()
            .is_some_and(v7_gpu_d3d11::Renderer::recovering)
    }
    pub fn software_rendering(&mut self) {
        self.graphics = Graphics::Software;
        if self.renderer.as_ref().is_some_and(|r| !r.warp.get()) {
            self.renderer = None;
            self.size = (0, 0);
        }
    }

    pub fn app_pressed(&mut self, owner: HWND, pressed: bool) {
        self.app = (pressed, pressed);
        if let Some(widget) = &mut self.widget {
            if let Some(app) = &mut widget.app {
                app.hot = pressed;
                app.pressed = pressed;
            }
            widget.dirty = true;
        }
        // SAFETY: Scalar state on this live owner, used by the caption draw pass.
        unsafe {
            SetPropW(
                owner,
                windows_sys::w!("V7AppMenuPressed"),
                usize::from(pressed) as _,
            );
        }
        let _ = self.paint(owner);
    }

    /// The client rows above the terminal: the caption band and the strip.
    pub fn top(&self) -> u32 {
        self.band + self.height
    }
    /// Where the ▾ dropdown opens, in client pixels: below ▾.
    pub fn dropdown_anchor(&self) -> Option<(i32, i32)> {
        let (x, y) = self.widget.as_ref()?.dropdown_anchor()?;
        Some((x as i32, y as i32 + self.band as i32))
    }
    pub fn menu_pending(&self) -> bool {
        self.menu.is_some()
    }

    #[allow(clippy::too_many_lines)] // Host resources and layout update transaction.
    pub fn update(
        &mut self,
        owner: HWND,
        tabs: &[Model],
        mode: &str,
        width: u32,
        colors: &v7_core::colors::Colors,
        animations: bool,
    ) -> Result<(), u32> {
        let previous_height = self.height;
        self.ink = Some((colors.background, colors.foreground));
        let unit = f32::from(crate::dpi::current()) / 8.0;
        let legacy = crate::caption::legacy();
        // Windows 7: `auto` hides the row with one tab; the ☰ then moves into
        // the title bar: Basic and Classic paint it over the native caption
        // (title7), Aero draws it in the custom frame's glass caption (aero7).
        // Only Aero without the custom frame keeps the row.
        let aero = legacy
            && !crate::aero7::on(owner)
            && match crate::glass::mode(owner) {
                0 => crate::title7::aero(),
                mode => mode == 1,
            };
        self.band = crate::aero7::band(owner);
        // A carried tab shows a hidden strip, as libadwaita's tab bars do.
        self.height = if v7_core::caption::strip_visible(
            mode,
            tabs.len() + usize::from(self.incoming.is_some()),
            crate::caption::enabled(owner),
            aero,
        ) {
            row_height()
        } else {
            0
        };

        // Publish the computed height even when hiding returns before painting.
        self.diagnostics(owner, tabs);
        // The glass must reach the strip's bottom. The strip's height is
        // reserved before the window exists, so an unchanged height does not
        // mean the glass covers it: a first extension made before the Aero
        // caption band was known leaves the strip black until a theme change
        // extends it again.
        // SAFETY: Read-only scalar property on the live owner.
        let margin = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(
                owner,
                windows_sys::w!("V7GlassMargin"),
            )
        } as usize as u32;
        let short =
            crate::glass::mode(owner) == 1 && margin != crate::aero7::band(owner) + self.height;
        if legacy && (previous_height != self.height || crate::glass::mode(owner) == 0 || short) {
            crate::glass::refresh(owner, self.height);
        }
        // After the glass refresh, so the caption overlay knows its chrome.
        if legacy {
            crate::title7::set(
                owner,
                self.height == 0 && !aero,
                crate::elevation::shield() && !aero,
            );
        }
        // SAFETY: Visibility only affects our strip child.
        if !self.handle.is_null() && (previous_height == 0) != (self.height == 0) {
            unsafe {
                ShowWindow(
                    self.handle,
                    if self.height == 0 || legacy {
                        SW_HIDE
                    } else {
                        SW_SHOW
                    },
                );
            }
        }
        if self.height == 0 {
            self.tooltip_tab = None;
            // SAFETY: Only this host's one-shot tooltip timer and popup are affected.
            unsafe {
                KillTimer(owner, 50);
                SendMessageW(self.tooltip, 0x041c, 0, 0);
            }
            self.animating = false;
            Self::timer(owner, false);
            return Ok(());
        }
        if self.widget.is_none() {
            crate::grid::load_common_controls();
            let (fonts, engine) = crate::strip_fonts::Fonts::load()?;
            self.fonts = Some(fonts);
            self.engine = Some(engine);
            self.widget = Some(Widget::new(Theme::terminal(colors)));
            self.handle = strip_surface(owner);
            if legacy {
                // SAFETY: Legacy frame is painted directly on the parent DWM surface.
                unsafe {
                    ShowWindow(self.handle, SW_HIDE);
                }
            }
            self.clock = crate::fonts::ticks();
        }
        let mut enabled = 1_i32;
        // SAFETY: SPI writes a BOOL on this thread; failure conservatively disables motion.
        unsafe {
            if SystemParametersInfoW(0x1042, 0, (&raw mut enabled).cast(), 0) == 0 {
                enabled = 0;
            }
        }
        self.animations = animations && enabled != 0;
        let mut theme = system_theme(colors);
        let caption = crate::caption::enabled(owner);
        if caption {
            // SAFETY: Read-only foreground query for this window's independent state.
            if unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() != owner
            } {
                let dim = |color: [u8; 3]| {
                    core::array::from_fn(|i| {
                        u8::midpoint(
                            *color.get(i).unwrap_or(&0),
                            *theme.background.get(i).unwrap_or(&0),
                        )
                    })
                };
                theme.foreground = dim(theme.foreground);
                theme.active_foreground = dim(theme.active_foreground);
            }
        }
        let widget = self.widget.as_mut().ok_or(8_u32)?;
        if widget.theme != theme {
            widget.theme = theme;
            widget.dirty = true;
        }
        let chrome = if legacy {
            crate::glass::chrome(owner)
        } else {
            v7_tab_strip::Chrome::Flat
        };
        // SAFETY: Read-only foreground query for this window's chrome state.
        let focused =
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == owner };
        let palette = crate::glass::palette(focused);
        let app = (chrome != v7_tab_strip::Chrome::Flat).then(|| v7_tab_strip::App {
            rect: crate::glass::app_rect(self.height, unit),
            hot: self.app.0,
            pressed: self.app.0 && self.app.1,
            focused: app_focus(owner),
        });
        // Basic, Classic and the Aero custom frame show the shield in the
        // caption (title7, aero7).
        let shield = crate::glass::strip_shield(owner, chrome)
            .then(|| crate::glass::shield_rect(self.height, unit))
            .flatten();
        widget.dirty |= widget.chrome != chrome
            || widget.palette != palette
            || widget.focused != focused
            || widget.app != app
            || widget.shield != shield;
        widget.shield = shield;
        widget.chrome = chrome;
        widget.palette = palette;
        widget.focused = focused;
        widget.app = app;
        widget.host = if caption || legacy {
            v7_core::tab_strip::Host::Caption
        } else {
            v7_core::tab_strip::Host::Client
        };
        widget.dirty |= self
            .renderer
            .as_ref()
            .is_some_and(v7_gpu_d3d11::Renderer::recovering);
        let was_pressed = widget.pressed();
        let mut row = Rect::new(0.0, 0.0, width as f32, self.height as f32);
        if caption {
            let button = crate::caption::button() as f32;
            row.x = button;
            // The three-unit end margin stays empty: it drags the window and
            // holds the administrator shield (v7_core::caption::shield_slot).
            row.width = (row.width - button * 4.0 - unit * 3.0).max(0.0);
            // Cancel the widget's restored inset when maximized: tabs touch y=0.
            if crate::caption::layout(owner).maximized {
                row.y = -v7_core::tab_strip::pixels(unit / 3.0);
                row.height -= row.y;
            }
        }
        if legacy {
            row.x = crate::glass::slot(owner, chrome) as f32;
            row.width = (row.width - row.x).max(0.0);
        }
        let engine = self.engine.as_mut().ok_or(8_u32)?;
        if widget.model.as_slice() != tabs
            && let Some(fonts) = &mut self.fonts
        {
            fonts.prepare(engine, tabs);
        }
        widget.set_incoming(self.incoming.map(|x| x as f32));
        widget.set_profiles(self.profiles.0, &self.profiles.1);
        // Windows 10+: the caption is the title bar and stays; with one tab
        // under `auto` (or always under `never`) it shows that tab's title,
        // centred, instead of the tabs, as Windows 7 shows it in its native
        // caption. A tab carried over the window counts, so its slot opens.
        let titled = caption
            && !legacy
            && v7_core::caption::title_bar(mode, tabs.len() + usize::from(self.incoming.is_some()));
        widget.set_title_bar(titled.then_some(width as f32));
        let mut atlas_changed = widget.update(tabs, row, unit, engine);
        // The ▾ centre in client pixels, read by acceptance probes.
        let slot = widget.dropdown_bounds();
        let centre = (slot.width > 0.0).then(|| {
            let x = (slot.x + slot.width * 0.5) as usize;
            let y = (slot.y + slot.height * 0.5) as usize + self.band as usize;
            x | (y << 16)
        });
        // SAFETY: A scalar property on this live owner.
        unsafe {
            SetPropW(
                owner,
                windows_sys::w!("V7DropdownCentre"),
                centre.unwrap_or(0) as _,
            );
        }
        widget.set_marks(&self.marks);
        #[allow(clippy::float_cmp)] // The unit is recomputed exactly from the DPI.
        if caption && self.caption_unit != unit {
            self.caption_unit = unit;
            self.caption_label = None;
            self.caption_glyphs = crate::caption::Glyphs::load();
            // The elevated status label (docs/history/w71-2026-11-09.txt).
            if crate::elevation::shield()
                && let Some(engine) = self.engine.as_mut()
            {
                self.caption_label = crate::caption::Label::load(engine, unit);
            }
            atlas_changed = true;
        }
        if atlas_changed && let Some(glyphs) = &self.caption_glyphs {
            glyphs.atlas(&mut widget.atlas);
        }
        if atlas_changed && let Some(label) = &self.caption_label {
            label.atlas(&mut widget.atlas);
        }
        if was_pressed && !widget.pressed() {
            // SAFETY: A model change cancelled this host's drag, never a terminal selection.
            unsafe {
                if windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture() == owner {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                }
            }
        }
        let size = (width.max(1), self.height);
        let recreated = self.size != size;
        if recreated {
            // A strip-only swap chain leaves the terminal surface untouched.
            self.renderer = Some(
                v7_gpu_d3d11::Renderer::new(
                    if legacy { None } else { Some(self.handle) },
                    size.0,
                    size.1,
                    self.graphics == Graphics::Software
                        || self.renderer.as_ref().is_some_and(|r| r.warp.get()),
                )
                .map_err(|_| 8_u32)?,
            );
            if let Some(renderer) = &mut self.renderer {
                renderer.log = Some(crate::debug);
            }
            // SAFETY: Child strip is owned by this host and never takes focus.
            unsafe {
                SetWindowPos(
                    self.handle,
                    ptr::null_mut(),
                    0,
                    0,
                    size.0 as i32,
                    size.1 as i32,
                    SWP_NOZORDER | 0x10,
                );
            }
            if legacy {
                self.glass_surface = Some(crate::glass::Surface::new(size.0, size.1)?);
                self.glass_bitmap
                    .resize(54 + size.0 as usize * size.1 as usize * 4, 0);
            }
            self.size = size;
            widget.dirty = true;
        }
        if crate::caption::supported() {
            crate::caption::clip_strip(owner, self.handle, size.0, size.1, recreated);
        }
        if atlas_changed || recreated {
            self.renderer
                .as_mut()
                .ok_or(8_u32)?
                .configure(&widget.atlas, &widget.colors, &[])
                .map_err(|_| 8_u32)?;
        }
        self.diagnostics(owner, tabs);
        self.paint(owner)?;
        self.tooltip();
        Ok(())
    }
    fn timer(owner: HWND, moving: bool) {
        // SAFETY: This host owns timer 49, distinct from backend/diagnostic timers.
        unsafe {
            if moving {
                SetTimer(owner, 49, 16, None);
            } else {
                KillTimer(owner, 49);
            }
        }
    }
    fn paint(&mut self, owner: HWND) -> Result<(), u32> {
        // A hidden strip never presents. Its widget, renderer and glass surface
        // outlive the last layout that showed it; presenting them (as opening
        // the menu from the Windows 7 title-bar ☰ did, through app_pressed)
        // blits that old row over the terminal for a frame.
        let dt = if self.animating {
            crate::fonts::elapsed_us(self.clock) as f32 / 1_000_000.0
        } else {
            1.0 / 60.0
        };
        self.clock = crate::fonts::ticks();
        let Some(widget) = self.widget.as_mut().filter(|_| self.height > 0) else {
            return Ok(());
        };
        sync_app_focus(widget, owner);
        if !widget.dirty {
            return Ok(());
        }
        let moving = widget.frame(dt, self.animations);
        self.animating = moving;
        if crate::caption::enabled(owner) {
            crate::caption::regions(owner, widget);
            let art = (self.caption_glyphs.as_ref(), self.caption_label.as_ref());
            crate::caption::draw(owner, widget, art, self.app.0);
        }
        if crate::glass::mode(owner) != 0 {
            crate::caption::regions(owner, widget);
        }
        // Convert shared physical-pixel geometry to the renderer's NDC ABI.
        for instance in &mut widget.instances {
            instance.rect[0] = instance.rect[0] * 2.0 / self.size.0 as f32 - 1.0;
            instance.rect[2] = instance.rect[2] * 2.0 / self.size.0 as f32 - 1.0;
            instance.rect[1] = 1.0 - instance.rect[1] * 2.0 / self.size.1 as f32;
            instance.rect[3] = 1.0 - instance.rect[3] * 2.0 / self.size.1 as f32;
        }
        let renderer = self.renderer.as_mut().ok_or(8_u32)?;
        renderer
            .update_instances(&widget.instances)
            .map_err(|_| 8_u32)?;
        if let Some(surface) = &self.glass_surface {
            renderer.paint_alpha(0.0).map_err(|_| 8_u32)?;
            renderer
                .bitmap_into(&mut self.glass_bitmap)
                .map_err(|_| 8_u32)?;
            surface.present(owner, &self.glass_bitmap)?;
        } else {
            renderer.paint().map_err(|_| 8_u32)?;
        }
        self.frames += 1;
        // SAFETY: Scalar diagnostics identify the model actually painted, including settlement.
        unsafe {
            if let Some(rect) = widget
                .model
                .iter()
                .position(|t| t.2)
                .and_then(|i| widget.tab_bounds(i))
            {
                SetPropW(
                    owner,
                    windows_sys::w!("V7TabActiveLeft"),
                    (v7_core::tab_strip::pixels(rect.x) + 32768.0) as usize as _,
                );
            }
            SetPropW(
                owner,
                windows_sys::w!("V7TabReadyCount"),
                widget.model.len() as _,
            );
            SetPropW(
                owner,
                windows_sys::w!("V7TabMoving"),
                usize::from(moving) as _,
            );
        }
        Self::timer(owner, moving);
        Ok(())
    }
    #[allow(clippy::too_many_lines)] // Native input to portable widget dispatch.
    #[allow(clippy::option_option)] // None means pass through; Some(None) consumes widget-only input.
    pub fn event(&mut self, owner: HWND, message: &MSG) -> Option<Option<Action>> {
        if message.message == 0x0113 && message.wParam == 50 {
            self.show_tooltip(owner);
            return Some(None);
        }
        // SAFETY: Scalar dismissal latch belongs to this live host.
        if message.message == 0x0202
            && unsafe {
                !windows_sys::Win32::UI::WindowsAndMessaging::RemovePropW(
                    owner,
                    windows_sys::w!("V7AppMenuDismissLatch"),
                )
                .is_null()
            }
        {
            return Some(None);
        }
        let widget = self.widget.as_mut()?;
        if self.height == 0 {
            return None;
        }
        let x = f32::from(message.lParam as i16);
        // Strip coordinates: below the Aero custom frame's caption band.
        let y = f32::from((message.lParam >> 16) as i16) - self.band as f32;
        if message.message == 0x0100 && message.wParam == 27 && widget.pressed() {
            widget.cancel();
            if core::mem::take(&mut self.ghosting) {
                self.ghost = Some(crate::Carry::Cancel);
            }
            // SAFETY: Esc cancels capture owned by the tab host.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            }
            return Some(None);
        }
        if matches!(message.message, 0x0100 | 0x0101) && message.wParam == 0x11 && widget.pressed()
        {
            // Ctrl turns a drag into a copy and back, live.
            let mut point = windows_sys::Win32::Foundation::POINT::default();
            // SAFETY: Writes one POINT owned by this frame.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&raw mut point);
            }
            self.drag_step(message.message == 0x0100, point);
            return Some(None);
        }
        if message.message == 0x0215 && widget.pressed() {
            widget.cancel();
            if core::mem::take(&mut self.ghosting) {
                self.ghost = Some(crate::Carry::Cancel);
            }
            return None;
        }
        if message.message == 0x804b
            || matches!(message.message, 0x031a | 0x031e | 0x0015)
            || (message.message == 0x000f && !crate::caption::legacy())
            || (crate::caption::enabled(owner) && message.message == 0x0006)
        {
            widget.dirty = true;
            return None;
        }
        if message.message == 0x0113 && message.wParam == 49 {
            widget.dirty = true;
            return Some(None);
        }
        // `Window` opened the menu (`tab_menu`) where it had one to open.
        if message.message == 0x8049 {
            return Some(None);
        }
        if message.message == 0x020a {
            let mut point = windows_sys::Win32::Foundation::POINT {
                x: x as i32,
                y: y as i32,
            };
            // SAFETY: Read-only coordinate conversion for this live owner.
            unsafe {
                ScreenToClient(owner, &raw mut point);
            }
            point.y -= self.band as i32;
            if point.y < 0 || point.y >= self.height as i32 {
                return None;
            }
            widget.wheel(f32::from((message.wParam >> 16) as i16) / 120.0);
            return Some(None);
        }
        if matches!(message.message, 0x02a3 | 0x804c) {
            // Capture transfers input from the child to its owner. That child
            // leave must not overwrite the captured drag's actual pointer.
            if !widget.pressed() {
                widget.pointer(-1.0, -1.0);
            }
            widget.down = false;
            if self.app != (false, false) {
                self.app = (false, false);
                widget.dirty = true;
            }
            // The terminal child forwards the same leave notification. Caption
            // hosts must let Inspector clear its terminal hover as well.
            return if message.message == 0x02a3 {
                None
            } else {
                Some(None)
            };
        }
        if message.message == 0x0200 && y >= 0.0 && y < self.height as f32 {
            let mut track = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: core::mem::size_of::<
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT,
                >() as u32,
                dwFlags: 2,
                hwndTrack: if crate::caption::legacy() {
                    owner
                } else {
                    self.handle
                },
                dwHoverTime: 0,
            };
            // SAFETY: Track leave notifications only for our live strip child.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&raw mut track);
            }
        }
        if !(0x0200..=0x0209).contains(&message.message) {
            return None;
        }
        // Capture keeps the drag alive outside the strip, but drops there cancel.
        // SAFETY: Read-only query of capture on this UI thread.
        let captured =
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture() == owner };
        // A terminal selection also captures the owner. Its release must reach
        // the terminal even when the pointer crosses the widget.
        if captured && !widget.pressed() {
            return None;
        }
        let down = widget.down;
        if matches!(message.message, 0x0201 | 0x0203) {
            widget.down = true;
        } else if message.message == 0x0202 || message.wParam & 1 == 0 {
            widget.down = false;
        }
        // The new-tab "+" shows its pressed plate while the button is held.
        widget.dirty |= widget.down != down && matches!(widget.hover, Hit::New | Hit::Profiles);
        if (crate::caption::legacy() || crate::caption::enabled(owner)) && !widget.pressed() {
            // Application slot input is shared by the caption and legacy hosts.
            let (left, right) = crate::caption::app_span();
            let inside = x >= left as f32 && x < right as f32 && y >= 0.0 && y < self.height as f32;
            let app = (inside, inside && widget.down);
            if app != self.app {
                self.app = app;
                widget.dirty = true;
                // SAFETY: Queued strip-only repaint on this live owner.
                unsafe {
                    PostMessageW(owner, 0x804b, 0, 0);
                }
            }
            if inside {
                widget.pointer(-1.0, -1.0);
                return Some(if message.message == 0x0202 {
                    Some(Action::AppMenu)
                } else {
                    None
                });
            }
        }
        if !captured && !widget.layout.row.contains(x, y) {
            widget.pointer(-1.0, -1.0);
            return None;
        }
        widget.pointer(x, y);
        let copy = message.wParam & 8 != 0;
        if captured
            && widget.pressed()
            && matches!(message.message, 0x0200 | 0x0202)
            && self.drag_step(copy, message.pt)
        {
            return Some(None);
        }
        let widget = self.widget.as_mut()?;
        let hit = widget.hit(x, y);
        // SAFETY: Bounded scalar input diagnostics, read only by acceptance probes.
        unsafe {
            SetPropW(
                owner,
                windows_sys::w!("V7TabLastMessage"),
                message.message as usize as _,
            );
            SetPropW(owner, windows_sys::w!("V7TabLastX"), x as usize as _);
        }
        let action = match message.message {
            0x0201 => match hit {
                Hit::Close(i) => Some(Action::CloseIndex(i as u16)),
                Hit::Tab(i) => {
                    widget.press(i, x, y);
                    // SAFETY: Capture belongs to this live window until release/cancel.
                    unsafe {
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(owner);
                    }
                    Some(Action::GotoTab(i as u16 + 1))
                }
                Hit::New => Some(Action::NewTab),
                Hit::Profiles => Some(Action::ProfileMenu),
                Hit::Left => {
                    widget.wheel(1.0);
                    None
                }
                Hit::Right => {
                    widget.wheel(-1.0);
                    None
                }
                Hit::Empty => None,
            },
            0x0202 => {
                // Ctrl drops a copy (File Pilot's "Copy tab"), else a move.
                let action = match widget.release() {
                    Some((source, slot, true)) => {
                        self.copy = Some((source, slot));
                        None
                    }
                    Some((source, slot, false)) if slot != source => Some(Action::MoveTab(
                        i16::try_from(slot).unwrap_or(0) - i16::try_from(source).unwrap_or(0),
                    )),
                    _ => None,
                };
                // A copy dragged outside: dropped where the pointer is (made
                // by the app), or back in this strip (made above).
                if core::mem::take(&mut self.ghosting) {
                    self.ghost = Some(if self.copy.is_some() {
                        crate::Carry::Cancel
                    } else {
                        crate::Carry::Drop {
                            x: message.pt.x,
                            y: message.pt.y,
                            copy,
                        }
                    });
                }
                // SAFETY: Release only our capture.
                if captured {
                    unsafe {
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                    }
                }
                action
            }
            0x0203 if hit == Hit::Empty && widget.host.new_tab_on_double_click() => {
                Some(Action::NewTab)
            }
            0x0204 => {
                if let Hit::Tab(i) | Hit::Close(i) = hit {
                    self.menu = Some(i);
                    Some(Action::GotoTab(i as u16 + 1))
                } else {
                    None
                }
            }
            0x0205 if self.menu.is_some() => {
                // SAFETY: Defer until after release so the opening click cannot choose an item.
                unsafe {
                    PostMessageW(owner, 0x8049, 0, 0);
                }
                None
            }
            0x0207 => {
                if let Hit::Tab(i) | Hit::Close(i) = hit {
                    Some(Action::CloseIndex(i as u16))
                } else {
                    None
                }
            }
            _ => None,
        };
        Some(action)
    }
    /// The tab menu's "Change Title…" item, apart from the numbered commands.
    const RENAME: i32 = 16;
    /// The right-clicked tab's menu, once its press is released (0x8049),
    /// for `Window` to open with [`TabMenu::run`].
    pub fn tab_menu(&mut self, owner: HWND) -> Option<TabMenu> {
        let widget = self.widget.as_ref()?;
        if self.height == 0 {
            return None;
        }
        let index = self.menu.take()?;
        let count = widget.model.len();
        let rect = widget.tab_bounds(index).unwrap_or_default();
        let mut point = windows_sys::Win32::Foundation::POINT {
            x: rect.x as i32,
            y: (rect.y + rect.height + 2.0) as i32 + self.band as i32,
        };
        // SAFETY: Coordinate conversion for this live owner.
        unsafe {
            ClientToScreen(owner, &raw mut point);
        }
        Some(TabMenu {
            index,
            count,
            point: (point.x, point.y),
        })
    }
}
/// A tab's right-click menu, below the tab, for `count` tabs.
#[derive(Debug)]
pub struct TabMenu {
    index: usize,
    count: usize,
    point: (i32, i32),
}
impl TabMenu {
    /// Track the menu (modal) and post its choice to `owner`.
    pub fn run(&self, owner: HWND) {
        let Self {
            index,
            count,
            point,
        } = *self;
        // SAFETY: Menu, labels and scalar commands live for this modal UI call.
        unsafe {
            let menu = tab_menu(Strip::RENAME);
            let choice = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.0,
                point.1,
                0,
                owner,
                ptr::null(),
            );

            DestroyMenu(menu);
            match choice {
                Strip::RENAME => {
                    PostMessageW(owner, 0x0111, crate::window::TAB_TITLE_COMMAND, 0);
                }
                1 => {
                    PostMessageW(owner, 0x0111, 0x2001 + index * 2, 0);
                }
                2 | 3 => {
                    for i in (0..count).rev() {
                        if i != index && (choice == 2 || i > index) {
                            PostMessageW(owner, 0x0111, 0x2001 + i * 2, 0);
                        }
                    }
                }
                4 => {
                    PostMessageW(owner, 0x0111, 0x3000, 0);
                }
                5 | 6 => {
                    PostMessageW(owner, 0x804a, usize::from(choice == 6), 0);
                }
                _ => {}
            }
        }
    }
}
/// The tab's right-click menu. Ghostty's holds only "Change Tab Title…";
/// here it leads, set apart from the numbered tab commands.
fn tab_menu(rename: i32) -> windows_sys::Win32::UI::WindowsAndMessaging::HMENU {
    // SAFETY: A new menu; labels are copied before each call returns.
    unsafe {
        let menu = CreatePopupMenu();
        let label: Vec<u16> = "Change Title…".encode_utf16().chain(Some(0)).collect();
        AppendMenuW(
            menu,
            0,
            usize::try_from(rename).unwrap_or(0),
            label.as_ptr(),
        );
        AppendMenuW(
            menu,
            windows_sys::Win32::UI::WindowsAndMessaging::MF_SEPARATOR,
            0,
            ptr::null(),
        );
        for (i, label) in [
            "Close",
            "Close Others",
            "Close Tabs to the Right",
            "New Tab",
            "Move Left",
            "Move Right",
        ]
        .iter()
        .enumerate()
        {
            let wide: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
            AppendMenuW(menu, 0, i + 1, wide.as_ptr());
        }
        menu
    }
}
fn sync_app_focus(widget: &mut Widget, owner: HWND) {
    if let Some(app) = &mut widget.app
        && app.focused != app_focus(owner)
    {
        app.focused = !app.focused;
        widget.dirty = true;
    }
}
/// Keyboard focus on the ☰ (Alt or F10), drawn by the Windows 7 app button.
fn app_focus(owner: HWND) -> bool {
    // SAFETY: Read-only scalar property on the live owner.
    unsafe {
        !windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(owner, windows_sys::w!("V7AppFocus"))
            .is_null()
    }
}
fn system_theme(colors: &v7_core::colors::Colors) -> Theme {
    let mut theme = Theme::terminal(colors);
    // The strip takes the terminal's colours (as Ghostty's `ghostty` window
    // theme does) unless `window-theme` asks for the other brightness: then
    // Windows' own neutral light or dark title-bar colours.
    let dark = crate::theme::dark();
    if !crate::caption::legacy()
        && dark == v7_core::window_theme::light_background(colors.background)
    {
        theme = if dark {
            Theme {
                background: [32, 32, 32],
                foreground: [255, 255, 255],
                active: [45, 45, 45],
                active_foreground: [255, 255, 255],
                hover: [40, 40, 40],
                hover_foreground: [255, 255, 255],
            }
        } else {
            Theme {
                background: [238, 238, 238],
                foreground: [0, 0, 0],
                active: [250, 250, 250],
                active_foreground: [0, 0, 0],
                hover: [228, 228, 228],
                hover_foreground: [0, 0, 0],
            }
        };
    }
    // SAFETY: HIGHCONTRASTW has the expected size; system colors are scalar values.
    unsafe {
        let mut contrast = HIGHCONTRASTW {
            cbSize: core::mem::size_of::<HIGHCONTRASTW>() as u32,
            ..core::mem::zeroed()
        };
        if SystemParametersInfoW(0x0042, contrast.cbSize, (&raw mut contrast).cast(), 0) != 0
            && contrast.dwFlags & 1 != 0
        {
            let rgb = |id| {
                let value = windows_sys::Win32::Graphics::Gdi::GetSysColor(id);
                [value as u8, (value >> 8) as u8, (value >> 16) as u8]
            };
            theme = Theme {
                background: rgb(5),
                foreground: rgb(8),
                active: rgb(13),
                active_foreground: rgb(14),
                hover: rgb(13),
                hover_foreground: rgb(14),
            };
        }
    }
    theme
}
impl Strip {
    fn diagnostics(&self, owner: HWND, tabs: &[Model]) {
        // SAFETY: Scalar HWND properties expose read-only automation diagnostics.
        unsafe {
            for (name, value) in [
                (windows_sys::w!("V7TabCount"), tabs.len()),
                (
                    windows_sys::w!("V7TabActive"),
                    tabs.iter().position(|t| t.2).unwrap_or(0) + 1,
                ),
                (windows_sys::w!("V7TabHeight"), self.height as usize),
                (
                    windows_sys::w!("V7TabPitch"),
                    self.widget
                        .as_ref()
                        .map_or(0, |w| w.layout.pitch() as usize),
                ),
                (windows_sys::w!("V7TabFrames"), self.frames),
                // The title bar's title left edge plus one; zero with tabs.
                (
                    windows_sys::w!("V7TitleLeft"),
                    self.widget
                        .as_ref()
                        .and_then(Widget::title_at)
                        .filter(|_| self.height > 0)
                        .map_or(0, |(_, x)| (x as i32 + 1).max(1) as usize),
                ),
            ] {
                SetPropW(owner, name, value as _);
            }
        }
    }
    fn tooltip_target(&self) -> HWND {
        if crate::caption::legacy() {
            // SAFETY: The strip is an owned child, hidden for parent-frame GDI.
            // Native tooltips require a visible registered target HWND.
            unsafe { GetParent(self.handle) }
        } else {
            self.handle
        }
    }
    fn show_tooltip(&mut self, owner: HWND) {
        // SAFETY: A tooltip request is a one-shot. It cannot retain an idle timer.
        unsafe {
            KillTimer(owner, 50);
        }
        let Some(widget) = &self.widget else {
            return;
        };
        if widget.pressed() || self.height == 0 {
            return;
        }
        let mut point = windows_sys::Win32::Foundation::POINT::default();
        // SAFETY: Writable scalar cursor point; read-only foreground query.
        unsafe {
            if windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() != owner {
                return;
            }
            windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&raw mut point);
            ScreenToClient(self.handle, &raw mut point);
        }
        point.y -= self.band as i32;
        let (Hit::Tab(index) | Hit::Close(index)) = widget.hit(point.x as f32, point.y as f32)
        else {
            return;
        };
        if widget.model.get(index).map(|tab| tab.0) != self.tooltip_tab {
            return;
        }
        tooltip_relay(self.tooltip, self.tooltip_target());
        // Explicit popup avoids the Win7 automatic-hover cancellation after
        // forwarded child messages. Text, wrapping and accessibility stay native.
        // SAFETY: The tooltip belongs to this host and its retained tool is live.
        unsafe {
            SendMessageW(self.tooltip, 0x0422, 0, 0);
        }
    }

    #[allow(clippy::too_many_lines)] // Native tool registration and retained text update transaction.
    fn tooltip(&mut self) {
        use windows_sys::Win32::UI::Controls::{TTF_IDISHWND, TTF_SUBCLASS, TTTOOLINFOW};
        let Some(widget) = &self.widget else {
            return;
        };
        // SAFETY: Read-only ownership and foreground queries on this UI thread.
        let owner = unsafe { GetParent(self.handle) };
        let focused =
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == owner };
        let index = if widget.pressed() || !focused {
            None
        } else {
            match widget.hover {
                Hit::Tab(i) | Hit::Close(i) => Some(i),
                _ => None,
            }
        };
        let key = index.and_then(|i| widget.model.get(i)).map(|tab| tab.0);
        if key != self.tooltip_tab {
            self.tooltip_tab = key;
            // SAFETY: This timer is disjoint from animation and backend timers.
            unsafe {
                KillTimer(owner, 50);
                SendMessageW(self.tooltip, 0x041c, 0, 0);
                if key.is_some() {
                    SetTimer(owner, 50, 750, None);
                }
            }
        }
        let title = if widget.pressed() || !focused {
            ""
        } else {
            match widget.hover {
                Hit::Tab(i) | Hit::Close(i) => widget.model.get(i).map_or("", |t| t.1.as_str()),
                _ => "",
            }
        };
        if self
            .tooltip_text
            .iter()
            .copied()
            .eq(title.encode_utf16().chain(Some(0)))
        {
            return;
        }
        let previous = core::mem::replace(
            &mut self.tooltip_text,
            title.encode_utf16().chain(Some(0)).collect(),
        );
        // SAFETY: The tool subclasses our visible UI target. Text lives until replacement.
        unsafe {
            let owner = GetParent(self.handle);
            let mut info = TTTOOLINFOW {
                cbSize: core::mem::size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd: owner,
                uId: self.tooltip_target() as usize,
                lpszText: self.tooltip_text.as_mut_ptr(),
                ..core::mem::zeroed()
            };
            if self.tooltip.is_null() {
                self.tooltip = CreateWindowExW(
                    8,
                    windows_sys::w!("tooltips_class32"),
                    ptr::null(),
                    0x8000_0002,
                    0,
                    0,
                    0,
                    0,
                    owner,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null(),
                );
                SendMessageW(self.tooltip, 0x0432, 0, (&raw mut info) as isize);
                SendMessageW(self.tooltip, 0x0403, 3, 750);
                SendMessageW(self.tooltip, 0x0403, 1, 750);
                SendMessageW(
                    self.tooltip,
                    0x0418,
                    0,
                    (widget.layout.unit * 10.0) as isize,
                );
            } else {
                SendMessageW(self.tooltip, 0x0439, 0, (&raw mut info) as isize);
            }
        }
        tooltip_relay(self.tooltip, self.tooltip_target());
        drop(previous);
    }
}
pub(crate) fn surface(owner: HWND) -> HWND {
    // SAFETY: The child and its callback remain on the window's UI thread.
    unsafe {
        let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null());
        let class = windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSW {
            lpfnWndProc: Some(surface_proc),
            hInstance: instance,
            lpszClassName: windows_sys::w!("Voyager7Surface"),
            ..core::mem::zeroed()
        };
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassW(&raw const class);
        // Clipping siblings keeps swap-chain presents off the progress bar.
        CreateWindowExW(
            0,
            class.lpszClassName,
            ptr::null(),
            WS_CHILD | WS_VISIBLE | windows_sys::Win32::UI::WindowsAndMessaging::WS_CLIPSIBLINGS,
            0,
            0,
            800,
            600,
            owner,
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    }
}
unsafe extern "system" fn surface_proc(
    window: HWND,
    message: u32,
    word: usize,
    long: isize,
) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, GetParent, PostMessageW};
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: Win32 provides the live child. Only scalar input messages cross to its owner.
    unsafe {
        let owner = GetParent(window);
        match message {
            0x0084 if crate::window::probing(window) => -1,
            0x0200..=0x0209 => {
                let bytes = long.to_le_bytes();
                let mut point = windows_sys::Win32::Foundation::POINT {
                    x: i32::from(i16::from_le_bytes([bytes[0], bytes[1]])),
                    y: i32::from(i16::from_le_bytes([bytes[2], bytes[3]])),
                };
                windows_sys::Win32::Graphics::Gdi::MapWindowPoints(
                    window,
                    owner,
                    &raw mut point,
                    1,
                );
                let coordinates = (point.x & 0xffff) | ((point.y & 0xffff) << 16);
                PostMessageW(owner, message, word, coordinates as isize);
                0
            }
            // A split divider's resize pointer (`Window::split_pointer`).
            0x0020 if long & 0xffff == 1 => {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    GetPropW, IDC_HAND, IDC_SIZENS, IDC_SIZEWE, LoadCursorW, SetCursor,
                };
                let cursor = match GetPropW(window, windows_sys::w!("V7SplitPointer")) as usize {
                    1 => IDC_SIZEWE,
                    2 => IDC_SIZENS,
                    3 => IDC_HAND,
                    _ => return DefWindowProcW(window, message, word, long),
                };
                SetCursor(LoadCursorW(ptr::null_mut(), cursor));
                1
            }
            0x0082 => {
                windows_sys::Win32::UI::WindowsAndMessaging::RemovePropW(
                    window,
                    windows_sys::w!("V7SplitPointer"),
                );
                DefWindowProcW(window, message, word, long)
            }
            0x020a | 0x02a3 => {
                // Distinguish the terminal child's leave from legacy strip tracking on its owner.
                PostMessageW(
                    owner,
                    message,
                    if message == 0x02a3 { 0x5637 } else { word },
                    long,
                );
                0
            }
            0x000f => {
                use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
                let mut paint: PAINTSTRUCT = core::mem::zeroed();
                BeginPaint(window, &raw mut paint);
                let damaged = paint.rcPaint.right > paint.rcPaint.left
                    && paint.rcPaint.bottom > paint.rcPaint.top;
                // Native move loops can dispatch this without returning to our
                // coordinator. Reuse GPU uploads immediately on noncomposited Win7.
                let copied =
                    damaged && crate::caption::legacy() && v7_gpu_d3d11::Renderer::repaint(window);
                EndPaint(window, &raw const paint);
                if damaged && !copied {
                    PostMessageW(owner, 0x8005, 0, 0);
                }
                0
            }
            _ => DefWindowProcW(window, message, word, long),
        }
    }
}

fn strip_surface(owner: HWND) -> HWND {
    // SAFETY: This child and callback stay on the owning window thread.
    unsafe {
        let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null());
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(strip_proc),
            hInstance: instance,
            lpszClassName: windows_sys::w!("Voyager7TabStrip"),
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const class);
        CreateWindowExW(
            0,
            class.lpszClassName,
            ptr::null(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            1,
            1,
            owner,
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    }
}
unsafe extern "system" fn strip_proc(
    window: HWND,
    message: u32,
    word: usize,
    long: isize,
) -> isize {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: Win32 supplies the live child; painting never invalidates terminal damage.
    unsafe {
        if message == 0x02a3 && crate::caption::enabled(GetParent(window)) {
            PostMessageW(GetParent(window), 0x804c, 0, 0);
            return 0;
        }
        if message == 0x0084
            && crate::caption::enabled(GetParent(window))
            && crate::caption::hit(GetParent(window), long) != 1
        {
            return -1;
        }
        if message == 0x000f {
            windows_sys::Win32::Graphics::Gdi::ValidateRect(window, ptr::null());
            PostMessageW(GetParent(window), 0x804b, 0, 0);
            0
        } else {
            surface_proc(window, message, word, long)
        }
    }
}

fn tooltip_relay(tooltip: HWND, child: HWND) {
    // SAFETY: Scalar mouse information is relayed after updating the retained
    // tooltip title; no pointer escapes this synchronous native message.
    unsafe {
        let mut point = windows_sys::Win32::Foundation::POINT::default();
        windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&raw mut point);
        let screen = point;
        ScreenToClient(child, &raw mut point);
        let message = MSG {
            hwnd: child,
            message: 0x0200,
            lParam: ((point.x & 0xffff) | ((point.y & 0xffff) << 16)) as isize,
            pt: screen,
            time: windows_sys::Win32::UI::WindowsAndMessaging::GetMessageTime() as u32,
            ..MSG::default()
        };
        SendMessageW(tooltip, 0x0407, 0, (&raw const message) as isize);
    }
}

/// Rounded physical height shared by initial reservation and live layout.
pub(crate) fn row_height() -> u32 {
    (u32::from(crate::dpi::current()) * 27 + 40) / 80
}
