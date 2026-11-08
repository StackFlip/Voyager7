//! Windows host for the portable widget; the terminal has a separate swap chain.
// Native scalar coordinates are bounded by the HWND client and widget limits.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use alloc::{vec, vec::Vec};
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
#[derive(Debug, Default)]
pub(crate) struct Strip {
    pub height: u32,
    handle: HWND,
    widget: Option<Widget>,
    engine: Option<v7_text::Engine>,
    renderer: Option<v7_gpu_d3d11::Renderer>,
    size: (u32, u32),
    clock: i64,
    animations: bool,
    animating: bool,
    menu: Option<usize>,
    tooltip: HWND,
    tooltip_text: Vec<u16>,
    tooltip_tab: Option<u64>,
    frames: usize,
    caption_glyphs: Option<crate::caption::Glyphs>,
    caption_font_tried: bool,
}
impl Strip {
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
        self.diagnostics(owner, tabs);
        let unit = f32::from(crate::system_dpi()) / 8.0;
        self.height = if crate::caption::enabled(owner)
            || mode == "always"
            || (mode == "auto" && tabs.len() >= 2)
        {
            v7_core::tab_strip::pixels(unit * 2.7) as u32
        } else {
            0
        };
        // SAFETY: Visibility only affects our strip child.
        if !self.handle.is_null() && (previous_height == 0) != (self.height == 0) {
            unsafe {
                ShowWindow(
                    self.handle,
                    if self.height == 0 { SW_HIDE } else { SW_SHOW },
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
            let font = crate::read_file(&alloc::format!(
                "{}\\Fonts\\segoeui.ttf",
                crate::fonts::environment("WINDIR")
            ))?;
            self.engine = Some(
                v7_text::Engine::new(&[&font], v7_text::Limits::default()).map_err(|_| 8_u32)?,
            );
            self.widget = Some(Widget::new(Theme::terminal(colors)));
            self.handle = strip_surface(owner);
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
        widget.host = if caption {
            v7_core::tab_strip::Host::Caption
        } else {
            v7_core::tab_strip::Host::Client
        };
        let was_pressed = widget.pressed();
        let mut row = Rect::new(0.0, 0.0, width as f32, self.height as f32);
        if caption {
            let button = crate::caption::button() as f32;
            row.x = button;
            row.width = (row.width - button * 4.0 - unit * 3.0).max(0.0);
            // Cancel the widget's restored inset when maximized: tabs touch y=0.
            if crate::caption::layout(owner).maximized {
                row.y = -v7_core::tab_strip::pixels(unit / 3.0);
                row.height -= row.y;
            }
        }
        let mut atlas_changed = widget.update(tabs, row, unit, self.engine.as_mut().ok_or(8_u32)?);
        if caption && !self.caption_font_tried {
            self.caption_font_tried = true;
            self.caption_glyphs = crate::caption::Glyphs::load();
            atlas_changed = true;
        }
        if atlas_changed && let Some(glyphs) = &self.caption_glyphs {
            glyphs.atlas(&mut widget.atlas);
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
                v7_gpu_d3d11::Renderer::new(Some(self.handle), size.0, size.1, false)
                    .map_err(|_| 8_u32)?,
            );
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
            self.size = size;
            widget.dirty = true;
        }
        if atlas_changed || recreated {
            self.renderer
                .as_mut()
                .ok_or(8_u32)?
                .configure(&widget.atlas, &vec![0; 256 * 256 * 4], &[])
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
        let dt = if self.animating {
            crate::fonts::elapsed_us(self.clock) as f32 / 1_000_000.0
        } else {
            1.0 / 60.0
        };
        self.clock = crate::fonts::ticks();
        let Some(widget) = &mut self.widget else {
            return Ok(());
        };
        if !widget.dirty {
            return Ok(());
        }
        let moving = widget.frame(dt, self.animations);
        self.animating = moving;
        if crate::caption::enabled(owner) {
            crate::caption::regions(owner, widget);
            crate::caption::draw(owner, widget, self.caption_glyphs.as_ref());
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
        renderer.paint().map_err(|_| 8_u32)?;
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
        let widget = self.widget.as_mut()?;
        if self.height == 0 {
            return None;
        }
        let x = f32::from(message.lParam as i16);
        let y = f32::from((message.lParam >> 16) as i16);
        if message.message == 0x0100 && message.wParam == 27 && widget.pressed() {
            widget.cancel();
            // SAFETY: Esc cancels capture owned by the tab host.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            }
            return Some(None);
        }
        if message.message == 0x0215 && widget.pressed() {
            widget.cancel();
            return None;
        }
        if message.message == 0x804b
            || message.message == 0x031a
            || (crate::caption::enabled(owner) && message.message == 0x0006)
        {
            widget.dirty = true;
            return None;
        }
        if message.message == 0x0113 && message.wParam == 49 {
            widget.dirty = true;
            return Some(None);
        }
        if message.message == 0x8049 {
            self.show_menu(owner);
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
            // The terminal child forwards the same leave notification. Caption
            // hosts must let Inspector clear its terminal hover as well.
            return if message.message == 0x02a3 && crate::caption::enabled(owner) {
                None
            } else {
                Some(None)
            };
        }
        if message.message == 0x0200 {
            let mut track = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: core::mem::size_of::<
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT,
                >() as u32,
                dwFlags: 2,
                hwndTrack: self.handle,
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
        if !captured && !widget.layout.row.contains(x, y) {
            widget.pointer(-1.0, -1.0);
            return None;
        }
        widget.pointer(x, y);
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
                let action = widget.release().filter(|n| *n != 0).map(Action::MoveTab);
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
    fn show_menu(&mut self, owner: HWND) {
        let Some(index) = self.menu.take() else {
            return;
        };
        let count = self.widget.as_ref().map_or(0, |w| w.model.len());
        // SAFETY: Menu, labels and scalar commands live for this modal UI call.
        unsafe {
            let menu = CreatePopupMenu();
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
            let rect = self
                .widget
                .as_ref()
                .and_then(|w| w.tab_bounds(index))
                .unwrap_or_default();
            let mut point = windows_sys::Win32::Foundation::POINT {
                x: rect.x as i32,
                y: (rect.y + rect.height + 2.0) as i32,
            };
            ClientToScreen(owner, &raw mut point);

            let choice = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                owner,
                ptr::null(),
            );

            DestroyMenu(menu);
            match choice {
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
fn system_theme(colors: &v7_core::colors::Colors) -> Theme {
    let mut theme = Theme::terminal(colors);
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
            ] {
                SetPropW(owner, name, value as _);
            }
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
        let (Hit::Tab(index) | Hit::Close(index)) = widget.hit(point.x as f32, point.y as f32)
        else {
            return;
        };
        if widget.model.get(index).map(|tab| tab.0) != self.tooltip_tab {
            return;
        }
        tooltip_relay(self.tooltip, self.handle);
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
        // SAFETY: The tool subclasses only our strip. The retained text lives until replacement.
        unsafe {
            let owner = GetParent(self.handle);
            let mut info = TTTOOLINFOW {
                cbSize: core::mem::size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd: owner,
                uId: self.handle as usize,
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
        tooltip_relay(self.tooltip, self.handle);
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
        CreateWindowExW(
            0,
            class.lpszClassName,
            ptr::null(),
            WS_CHILD | WS_VISIBLE,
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
    // SAFETY: Win32 provides the live child. Only scalar input messages cross to its owner.
    unsafe {
        let owner = GetParent(window);
        match message {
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
            0x020a | 0x02a3 => {
                PostMessageW(owner, message, word, long);
                0
            }
            0x000f => {
                windows_sys::Win32::Graphics::Gdi::ValidateRect(window, ptr::null());
                PostMessageW(owner, 0x8005, 0, 0);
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
