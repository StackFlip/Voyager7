//! The quick terminal's window (ADR 0018): which monitor, the slide in and
//! out, focus, autohide, and the `global:` hotkeys. The window itself is an
//! ordinary `Window` opened after `open_next`; `Window::quick` hands out a
//! [`Quick`] for it.
use alloc::{format, string::String, vec::Vec};
use core::cell::Cell;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use v7_core::quick_terminal::{Interactivity, QuickTerminal, Rect, Screen, Slide};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST, IsWindow, IsWindowVisible, KillTimer,
    SW_HIDE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE,
};

/// The slide's window timer (ids 0x5743.. belong to `window`).
pub(crate) const TIMER: usize = 0x5753;
/// A step every 10 ms; Windows rounds it to its timer tick (15.6 ms).
const STEP_MS: u32 = 10;
/// A gap between steps longer than this is a stall, not motion.
const STALL_MS: u64 = 50;
/// The most monitors looked at for a slide crossing a neighbour.
const MONITORS_MAX: usize = 16;

static NEXT: AtomicBool = AtomicBool::new(false);
/// Open the next window as the quick terminal: a hidden, borderless,
/// top-most tool window that `Quick::show` places and slides in.
pub fn open_next() {
    NEXT.store(true, Ordering::Relaxed);
}
/// Whether the window being opened is the quick terminal (once); the
/// application clears it this way when no window could be opened.
pub fn take_next() -> bool {
    NEXT.swap(false, Ordering::Relaxed)
}

/// A quick terminal window's state, inside its `WindowState`.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// This window is the quick terminal.
    pub(crate) on: Cell<bool>,
    config: Cell<QuickTerminal>,
    /// Shown or sliding in; false once a hide starts.
    shown: Cell<bool>,
    slide: Cell<Option<Slide>>,
    /// The clock at the slide's last step (0 before its first).
    stepped: Cell<u64>,
    /// The window in front before it showed, to give the foreground back.
    previous: Cell<usize>,
    /// Its size when last placed: a new size needs a frame before it shows.
    size: Cell<(i32, i32)>,
}

/// The quick terminal's controls (`Window::quick`).
#[derive(Debug, Clone, Copy)]
pub struct Quick<'a> {
    pub(crate) window: HWND,
    pub(crate) state: &'a State,
}
impl Quick<'_> {
    /// Shown, or sliding in.
    #[must_use]
    pub fn visible(&self) -> bool {
        self.state.shown.get()
    }
    /// Show it if hidden (or hiding), else hide it.
    pub fn toggle(&self, config: &QuickTerminal) {
        if self.visible() {
            self.hide();
        } else {
            self.show(config);
        }
    }
    /// Show it with the configuration it last had.
    pub fn show_configured(&self) {
        self.show(&self.state.config.get());
    }
    /// Take a reloaded configuration; a shown quick terminal moves to its
    /// new place at once.
    pub fn configure(&self, config: &QuickTerminal) {
        self.state.config.set(*config);
        if self.visible() && self.state.slide.get().is_none() {
            self.settle();
        }
    }
    /// Slide in on the configured monitor, and take the keyboard unless
    /// `quick-terminal-keyboard-interactivity = none`.
    pub fn show(&self, config: &QuickTerminal) {
        self.state.config.set(*config);
        if self.visible() {
            return;
        }
        let Some((monitor, area)) = work_area(config.screen) else {
            return;
        };
        // Sized for the monitor it shows on (ADR 0020, ADR 0021).
        let dpi = crate::dpi::for_monitor(monitor);
        let (rest, start) = config.place(area, dpi);
        let animate = config.duration_ms > 0
            && motion()
            && rest != start
            && !crosses_neighbour(start.union(&rest), monitor);
        // A hide still under way turns around where it is.
        let from = if self.state.slide.get().is_some() {
            current(self.window).unwrap_or(start)
        } else {
            start
        };
        let from = if animate { from } else { rest };
        self.remember_foreground();
        self.state.shown.set(true);
        let size = (rest.right - rest.left, rest.bottom - rest.top);
        let resized = self.state.size.replace(size) != size;
        // SAFETY: Style and placement changes of our own live window.
        unsafe {
            let ex = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let none = isize::try_from(WS_EX_NOACTIVATE).unwrap_or(0);
            let wanted = if config.interactivity == Interactivity::None {
                ex | none
            } else {
                ex & !none
            };
            if wanted != ex {
                SetWindowLongPtrW(self.window, GWL_EXSTYLE, wanted);
            }
            // A new size is laid out and presented unseen where DWM can
            // cloak (`Window::reveal` uncloaks after the next frame).
            if resized && crate::caption::cloak(self.window, true) {
                crate::window::cloaked(self.window);
            }
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                from.left,
                from.top,
                size.0,
                size.1,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if config.interactivity != Interactivity::None {
                SetForegroundWindow(self.window);
            }
        }
        // A hidden window moved to another monitor may get no WM_DPICHANGED.
        crate::window::quick_dpi(self.window, dpi);
        self.slide(from, rest, animate);
    }
    /// Give the foreground back and slide out, then hide.
    pub fn hide(&self) {
        if !self.visible() {
            return;
        }
        self.state.shown.set(false);
        self.give_back_foreground();
        let config = self.state.config.get();
        let Some((monitor, area)) = work_area_of(self.window) else {
            self.finish_hide();
            return;
        };
        let (rest, start) = config.place(area, crate::dpi::of(self.window));
        let from = current(self.window).unwrap_or(rest);
        let animate = config.duration_ms > 0
            && motion()
            && rest != start
            && !crosses_neighbour(start.union(&from), monitor);
        if animate {
            self.slide(from, start, true);
        } else {
            self.finish_hide();
        }
    }
    fn slide(&self, from: Rect, to: Rect, animate: bool) {
        let duration_ms = if animate {
            self.state.config.get().duration_ms
        } else {
            0
        };
        // The clock starts at the first step: a new window's first frame (or a
        // busy moment) delays it, and the slide still plays whole.
        self.state.slide.set(Some(Slide {
            from,
            to,
            start_ms: 0,
            duration_ms,
        }));
        self.state.stepped.set(0);
        // SAFETY: A timer on our own live window, killed when the slide ends.
        unsafe {
            SetTimer(self.window, TIMER, STEP_MS, None);
        }
        if !animate {
            step(self.window, self.state);
        }
    }
    fn finish_hide(&self) {
        self.state.slide.set(None);
        // SAFETY: Our own live window and its timer.
        unsafe {
            KillTimer(self.window, TIMER);
            ShowWindow(self.window, SW_HIDE);
        }
    }
    /// Put a shown quick terminal where its configuration says, at once.
    fn settle(&self) {
        let config = self.state.config.get();
        let Some((monitor, area)) = work_area(config.screen) else {
            return;
        };
        let dpi = crate::dpi::for_monitor(monitor);
        let (rest, _) = config.place(area, dpi);
        self.state
            .size
            .set((rest.right - rest.left, rest.bottom - rest.top));
        // SAFETY: Placement of our own live window.
        unsafe {
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                rest.left,
                rest.top,
                rest.right - rest.left,
                rest.bottom - rest.top,
                SWP_NOACTIVATE,
            );
        }
        crate::window::quick_dpi(self.window, dpi);
    }
    fn remember_foreground(&self) {
        // SAFETY: Read-only window queries.
        let front = unsafe { GetForegroundWindow() };
        if !front.is_null() && !ours(front) {
            self.state.previous.set(front as usize);
        }
    }
    /// macOS gives the previous application the focus back; Voyager7 gives
    /// it to the window that was in front, while the quick terminal (or a
    /// window it owns) still has it.
    fn give_back_foreground(&self) {
        let previous = self.state.previous.replace(0) as HWND;
        // SAFETY: Read-only window queries; SetForegroundWindow on a window
        // that exists, while this process holds the foreground.
        unsafe {
            let front = GetForegroundWindow();
            if previous.is_null() || !belongs(front, self.window) {
                return;
            }
            if IsWindow(previous) != 0 && IsWindowVisible(previous) != 0 {
                SetForegroundWindow(previous);
            }
        }
    }
}

/// `WM_TIMER`: one step of the slide; true when the window moved.
pub(crate) fn step(window: HWND, state: &State) -> bool {
    let Some(mut slide) = state.slide.get() else {
        // SAFETY: Our own window's timer.
        unsafe {
            KillTimer(window, TIMER);
        }
        return false;
    };
    // The clock runs while the window can move: it starts at the first step,
    // and a stall (a new window's first frame on a slow machine) pauses it,
    // so the slide plays whole instead of jumping.
    let now = now_ms();
    let last = state.stepped.replace(now);
    if slide.start_ms == 0 {
        slide.start_ms = now;
    } else if now.saturating_sub(last) > STALL_MS {
        slide.start_ms += now - last - u64::from(STEP_MS);
    }
    state.slide.set(Some(slide));
    let (rect, done) = slide.at(now);
    // SAFETY: A move of our own live window, without activation.
    unsafe {
        SetWindowPos(
            window,
            ptr::null_mut(),
            rect.left,
            rect.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if done {
            state.slide.set(None);
            KillTimer(window, TIMER);
            if !state.shown.get() {
                ShowWindow(window, SW_HIDE);
            }
        }
    }
    true
}
/// `WM_ACTIVATE`: with `quick-terminal-autohide`, another program's window
/// (or one of our others) taking the foreground hides it. Windows it owns
/// (Settings, the palette) do not.
pub(crate) fn activated(window: HWND, state: &State, word: usize, long: LPARAM) {
    // WA_INACTIVE in the low word.
    let inactive = u16::try_from(word & 0xffff).is_ok_and(|state| state == 0);
    if !inactive || !state.shown.get() || !state.config.get().autohide {
        return;
    }
    let other = long as HWND;
    if !other.is_null() && belongs(other, window) {
        return;
    }
    Quick { window, state }.hide();
}
/// The display or work area changed: a shown quick terminal moves to its
/// place on the new layout.
pub(crate) fn displays_changed(window: HWND, state: &State) {
    if state.shown.get() && state.slide.get().is_none() {
        Quick { window, state }.settle();
    }
}

/// Whether `window` is `owner` or a window it owns (its dialogs and tools).
fn belongs(window: HWND, owner: HWND) -> bool {
    // SAFETY: Read-only window queries, bounded by the owner chain depth.
    unsafe {
        let mut current = GetAncestor(window, GA_ROOT);
        for _ in 0..8 {
            if current.is_null() {
                return false;
            }
            if current == owner {
                return true;
            }
            current = GetWindow(current, GW_OWNER);
        }
    }
    false
}
/// Whether `window` belongs to this process.
fn ours(window: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: Read-only window and process queries.
    unsafe {
        GetWindowThreadProcessId(window, &raw mut pid);
        pid == windows_sys::Win32::System::Threading::GetCurrentProcessId()
    }
}
fn now_ms() -> u64 {
    // SAFETY: Scalar clock query.
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}
/// Windows' "Show animations in Windows" (`SPI_GETCLIENTAREAANIMATION`).
fn motion() -> bool {
    let mut enabled = 1_i32;
    // SAFETY: SPI writes one BOOL on this thread.
    let ok = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x1042,
            0,
            (&raw mut enabled).cast(),
            0,
        )
    };
    ok != 0 && enabled != 0
}
fn current(window: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: Writes one RECT for our own window.
    (unsafe { GetWindowRect(window, &raw mut rect) } != 0).then_some(Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}
fn from_rect(rect: RECT) -> Rect {
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}
/// The monitor `quick-terminal-screen` names and its work area.
fn work_area(screen: Screen) -> Option<(HMONITOR, Rect)> {
    // SAFETY: Scalar monitor queries.
    let monitor = unsafe {
        match screen {
            Screen::Mouse => {
                let (x, y) = crate::cursor();
                MonitorFromPoint(
                    windows_sys::Win32::Foundation::POINT { x, y },
                    MONITOR_DEFAULTTONEAREST,
                )
            }
            Screen::Main | Screen::MenuBar => MonitorFromPoint(
                windows_sys::Win32::Foundation::POINT { x: 0, y: 0 },
                MONITOR_DEFAULTTOPRIMARY,
            ),
        }
    };
    info(monitor).map(|(work, _)| (monitor, work))
}
/// The work area of the monitor `window` is on (a hide slides out there).
fn work_area_of(window: HWND) -> Option<(HMONITOR, Rect)> {
    // SAFETY: Scalar monitor query for our own window.
    let monitor = unsafe {
        windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
    };
    info(monitor).map(|(work, _)| (monitor, work))
}
/// A monitor's work area and full rectangle.
fn info(monitor: HMONITOR) -> Option<(Rect, Rect)> {
    if monitor.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: u32::try_from(core::mem::size_of::<MONITORINFO>()).unwrap_or(0),
        ..MONITORINFO::default()
    };
    // SAFETY: A correctly sized MONITORINFO.
    (unsafe { GetMonitorInfoW(monitor, &raw mut info) } != 0)
        .then(|| (from_rect(info.rcWork), from_rect(info.rcMonitor)))
}
/// Whether `path` reaches a monitor other than `target`: a slide across a
/// neighbour would show there, so it appears in place instead.
fn crosses_neighbour(path: Rect, target: HMONITOR) -> bool {
    struct Search {
        path: Rect,
        target: HMONITOR,
        seen: usize,
        found: bool,
    }
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _: HDC,
        rect: *mut RECT,
        data: LPARAM,
    ) -> windows_sys::core::BOOL {
        // SAFETY: `data` is the Search below, alive for the enumeration;
        // `rect` is the monitor's rectangle Windows passes.
        unsafe {
            let search = &mut *(data as *mut Search);
            search.seen += 1;
            if monitor != search.target && from_rect(*rect).intersects(&search.path) {
                search.found = true;
            }
            i32::from(!search.found && search.seen < MONITORS_MAX)
        }
    }
    let mut search = Search {
        path,
        target,
        seen: 0,
        found: false,
    };
    // SAFETY: The callback only touches `search`, which outlives the call.
    unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(each),
            (&raw mut search) as LPARAM,
        );
    }
    search.found
}

/// The registered `global:` keybinds (ADR 0018). Dropping it unregisters
/// them; Windows also releases a dead process's hotkeys.
#[derive(Debug, Default)]
pub struct Hotkeys {
    /// Hotkey id and its action.
    registered: Vec<(i32, v7_core::bindings::Action)>,
    /// Triggers already warned about, so a reload does not repeat them.
    warned: Vec<String>,
}
/// At most this many `global:` keybinds (the binding table holds 256).
const HOTKEYS_MAX: usize = 64;
impl Hotkeys {
    /// Register `bindings`' `global:` keybinds in place of the current ones.
    /// Returns a warning for each key that could not be registered and was
    /// not warned about before.
    pub fn register(&mut self, bindings: &v7_core::bindings::Bindings) -> Vec<String> {
        self.clear();
        let mut warnings = Vec::new();
        for (key, mods, action, written) in bindings.globals().take(HOTKEYS_MAX) {
            let id = i32::try_from(self.registered.len() + 1).unwrap_or(i32::MAX);
            let problem = if let Some(vk) = virtual_key(key) {
                // SAFETY: A thread hotkey (no window), unregistered in `clear`.
                let registered = unsafe {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey(
                        ptr::null_mut(),
                        id,
                        modifiers(mods),
                        u32::from(vk),
                    )
                } != 0;
                if registered {
                    self.registered.push((id, action));
                    None
                } else {
                    Some(registration_error())
                }
            } else {
                Some(String::from("no such key on this keyboard layout"))
            };
            if let Some(problem) = problem
                && !self.warned.iter().any(|w| w == written)
                && self.warned.len() < HOTKEYS_MAX
            {
                self.warned.push(String::from(written));
                warnings.push(format!("keybind {written}: {problem}"));
            }
        }
        warnings
    }
    /// The action of a `WM_HOTKEY` thread message, if it is one of ours.
    #[must_use]
    pub fn action(&self, message: &crate::Message) -> Option<v7_core::bindings::Action> {
        let raw = message.raw();
        if raw.message != windows_sys::Win32::UI::WindowsAndMessaging::WM_HOTKEY
            || !raw.hwnd.is_null()
        {
            return None;
        }
        let id = i32::try_from(raw.wParam).ok()?;
        self.registered
            .iter()
            .find(|(registered, _)| *registered == id)
            .map(|(_, action)| *action)
    }
    /// Unregister every hotkey.
    pub fn clear(&mut self) {
        for (id, _) in self.registered.drain(..) {
            // SAFETY: Releases a hotkey this thread registered.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey(
                    ptr::null_mut(),
                    id,
                );
            }
        }
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.clear();
    }
}
fn registration_error() -> String {
    // SAFETY: Reads the failed call's error.
    match unsafe { windows_sys::Win32::Foundation::GetLastError() } {
        1409 => String::from("another program already uses this key"),
        error => format!("cannot be registered (error {error})"),
    }
}
/// Ghostty's modifier bits (shift 1, ctrl 2, alt 4, super 8) as
/// `RegisterHotKey`'s, without auto-repeat.
fn modifiers(mods: u16) -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    };
    let mut bits = MOD_NOREPEAT;
    for (bit, flag) in [(1, MOD_SHIFT), (2, MOD_CONTROL), (4, MOD_ALT), (8, MOD_WIN)] {
        if mods & bit != 0 {
            bits |= flag;
        }
    }
    bits
}
/// The virtual key on the current layout for a global binding's key.
fn virtual_key(key: v7_core::bindings::GlobalKey) -> Option<u16> {
    use v7_core::bindings::GlobalKey;
    use v7_core::input::Win32Key;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, VkKeyScanW};
    match key {
        GlobalKey::Physical(key) => match v7_core::input::win32_key(key)? {
            Win32Key::Virtual(vk) => Some(vk),
            Win32Key::Scan(scan, extended) => {
                let code = u32::from(scan) | if extended { 0xe000 } else { 0 };
                // SAFETY: Scalar layout query (MAPVK_VSC_TO_VK_EX).
                let vk = unsafe { MapVirtualKeyW(code, 3) };
                u16::try_from(vk).ok().filter(|vk| *vk != 0)
            }
        },
        GlobalKey::Unicode(c) => {
            let unit = u16::try_from(u32::from(c)).ok()?;
            // SAFETY: Scalar layout query.
            let found = unsafe { VkKeyScanW(unit) };
            let vk = u16::try_from(found & 0xff).ok()?;
            (found != -1 && vk != 0xff).then_some(vk)
        }
    }
}
