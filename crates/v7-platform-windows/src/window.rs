use alloc::boxed::Box;
use core::{
    ptr,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HBRUSH, HDC, PAINTSTRUCT, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    IDC_ARROW, LoadCursorW, MSG, SIZE_MINIMIZED, SW_SHOW, SetTimer, ShowWindow, TranslateMessage,
    WM_CHAR, WM_DESTROY, WM_DWMCOMPOSITIONCHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_IME_CHAR,
    WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_KILLFOCUS, WM_PAINT, WM_SETFOCUS, WM_SIZE,
    WM_TIMER, WM_UNICHAR, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows_sys::core::w;

// The stable allocation is borrowed by WndProc until DestroyWindow returns.
// Shared references and atomics permit synchronous/reentrant Win32 messages.
#[derive(Debug, Default)]
struct WindowState {
    custom_frame: AtomicBool,
    closed: AtomicBool,
    config_command: AtomicU32,
    damage: AtomicU32,
    sizing: AtomicBool,
    smoke: AtomicBool,
    minimized: AtomicBool,
    text_input: crate::text_input::TextInput,
    /// The cursor cell in client pixels; the hidden caret and IME windows go there.
    caret: core::cell::Cell<Option<[i32; 4]>>,
    /// The size of the caret this window created, while it has focus.
    caret_size: core::cell::Cell<Option<(i32, i32)>>,
    /// A tab thumbnail's command (`taskbar_tabs::WM_PROXY`): tab id and kind.
    proxy: core::cell::Cell<Option<(usize, isize)>>,
    /// `WM_CAPTURECHANGED` arrived (a carried tab's capture may be gone).
    capture_lost: AtomicBool,
    /// A one-tab window's title-bar move reached another window's tabs: the
    /// client point under the pointer (`tab_drag::moving`).
    merge: core::cell::Cell<Option<(i32, i32)>>,
    /// The window rectangle after its last move (`tab_drag::scrub_under`).
    placed: core::cell::Cell<Option<[i32; 4]>>,
    /// The window as it minimized, for tab previews until it is shown again.
    restored: core::cell::RefCell<Option<crate::taskbar_tabs::Restored>>,
    /// Command-finish notifications (`notify::Tray`).
    tray: crate::notify::Tray,
    /// The theme background (COLORREF) that erases the client instead of
    /// the class's white (`erase`).
    background: AtomicU32,
    /// DWM-cloaked from `Window::open` until `Window::reveal`.
    cloaked: AtomicBool,
    /// The first frame was presented (`Window::presented`).
    presented: AtomicBool,
    /// A modal loop dispatched this window's backend wake: the tick it runs
    /// acknowledges it (`Window::idle`).
    modal_wake: AtomicBool,
    /// The quick terminal's state; `quick.on` only in that window (ADR 0021).
    quick: crate::quick::State,
    /// A float-on-top toggle Windows 7 refused in the background, applied
    /// once the window has the foreground (`v7_core::float_on_top`).
    float: core::cell::Cell<v7_core::float_on_top::FloatOnTop>,
}
/// The window a dropped tab looks through (`Window::window_below`); it and
/// its children answer hit tests with HTTRANSPARENT meanwhile.
static PROBED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Whether `window` (or its top-level window) is being looked through.
pub(crate) fn probing(window: HWND) -> bool {
    let probed = PROBED.load(Ordering::Relaxed);
    // SAFETY: Read-only ancestry query on the owning UI thread.
    probed != 0
        && (window as usize == probed
            || unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetAncestor(window, 2) as usize
            } == probed)
}
/// Where the next window's client origin goes (`place_next_window`);
/// `i32::MIN` leaves it to Windows.
static NEXT_X: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(i32::MIN);
static NEXT_Y: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);
/// Open the next window with its client origin at screen `(x, y)`, as a
/// tab torn out of a strip needs, instead of where Windows would put it.
pub fn place_next_window(x: i32, y: i32) {
    NEXT_Y.store(y, Ordering::Relaxed);
    NEXT_X.store(x, Ordering::Relaxed);
}
/// Whether the next window already has a place (`place_next_window`).
#[must_use]
pub fn next_window_placed() -> bool {
    NEXT_X.load(Ordering::Relaxed) != i32::MIN
}
/// The top-level window under screen `(x, y)`, looking through `through`
/// (null: none) and its children, which answer hit tests transparently.
pub fn window_through(through: HWND, x: i32, y: i32) -> HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};
    PROBED.store(through as usize, Ordering::Relaxed);
    // SAFETY: A hit test on this thread; our own windows answer it.
    let hit = unsafe {
        GetAncestor(
            WindowFromPoint(windows_sys::Win32::Foundation::POINT { x, y }),
            GA_ROOT,
        )
    };
    PROBED.store(0, Ordering::Relaxed);
    hit
}
/// Put `window`'s client origin at screen `(x, y)`.
pub(crate) fn place_client(window: HWND, x: i32, y: i32) {
    let mut origin = windows_sys::Win32::Foundation::POINT::default();
    let mut frame = windows_sys::Win32::Foundation::RECT::default();
    // SAFETY: Scalar queries and a move of a live window on this thread.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &raw mut origin);
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window, &raw mut frame);
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
            window,
            ptr::null_mut(),
            x - (origin.x - frame.left),
            y - (origin.y - frame.top),
            0,
            0,
            0x0001 | 0x0004 | 0x0010, // No size, z-order or activation change.
        );
    }
}
/// `window` (ours) was just DWM-cloaked: `Window::reveal` uncloaks it after
/// its next frame, the fallback timer if none comes.
pub(crate) fn cloaked(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWLP_USERDATA, GetWindowLongPtrW};
    // SAFETY: Our window's state pointer, set at WM_NCCREATE and live while
    // the window is; only atomics are touched.
    unsafe {
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *const WindowState;
        if let Some(state) = data.as_ref() {
            state.cloaked.store(true, Ordering::Relaxed);
            SetTimer(window, REVEAL_TIMER, REVEAL_FALLBACK_MS, None);
        }
    }
}
/// The pointer in screen coordinates.
#[must_use]
pub fn cursor() -> (i32, i32) {
    let mut point = windows_sys::Win32::Foundation::POINT::default();
    // SAFETY: Writes one POINT owned by this frame.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&raw mut point);
    }
    (point.x, point.y)
}
/// Applies the caret placement once the cursor has settled (`place_caret`).
const CARET_TIMER: usize = 0x5743;
const CARET_SETTLE_MS: u32 = 80;
/// `Window::wake`: a pass of the message loop with nothing else to do.
pub(crate) const WM_WAKE: u32 = 0x8062;
const WAKE_TIMER: usize = 0x5751;
/// Uncloaks a window whose first frame never came (`Window::reveal`).
const REVEAL_TIMER: usize = 0x5752;
const REVEAL_FALLBACK_MS: u32 = 2000;
/// Program progress: bounce frames and the report timeout.
const PROGRESS_TIMER: usize = 0x5750;
const EXPOSED: u32 = 1;
const COMPOSITION: u32 = 2;
const DIAGNOSTIC: u32 = 4;
const SURFACE: u32 = 8;
const CLIENT_RESIZE: u32 = 16;
const FOCUS: u32 = 32;
const BACKEND_WAKE: u32 = 64;
const NOTICE_HIDDEN: u32 = 128;
/// A tab thumbnail wants a bitmap, or a changed one may be refreshed.
const ICONIC: u32 = 256;
/// Nobody asked for a tab thumbnail for a while.
const ICONIC_IDLE: u32 = 512;
/// The taskbar (re)created this window's button.
const TASKBAR_CREATED: u32 = 1024;
/// `WM_DPICHANGED` moved the window to another DPI (`dpi::of`).
const DPI_CHANGED: u32 = 2048;
#[derive(Clone, Copy, Debug, Default)]
pub struct Events(u32);
impl Events {
    /// Merge damage from a bounded message batch, including sent modal messages.
    pub fn merge(&mut self, other: Self) {
        self.0 |= other.0;
    }
    #[must_use]
    pub fn backend_wake(&self) -> bool {
        self.0 & BACKEND_WAKE != 0
    }
    #[must_use]
    pub fn exposed(&self) -> bool {
        self.0 & EXPOSED != 0
    }
    #[must_use]
    pub fn composition(&self) -> bool {
        self.0 & COMPOSITION != 0
    }
    #[must_use]
    pub fn diagnostic(&self) -> bool {
        self.0 & DIAGNOSTIC != 0
    }
    #[must_use]
    pub fn client_resize(&self) -> bool {
        self.0 & CLIENT_RESIZE != 0
    }
    #[must_use]
    pub fn focus_change(&self) -> bool {
        self.0 & FOCUS != 0
    }
    #[must_use]
    pub fn surface(&self) -> bool {
        self.0 & SURFACE != 0
    }
    /// "Don't show again" was chosen on a notice offering it.
    #[must_use]
    pub fn notice_hidden(&self) -> bool {
        self.0 & NOTICE_HIDDEN != 0
    }
    /// Windows asked for tab thumbnails (`Window::iconic_requests`).
    #[must_use]
    pub fn iconic(&self) -> bool {
        self.0 & ICONIC != 0
    }
    /// The window's DPI changed (`Window::dpi`): fonts, cells and chrome
    /// are measured again.
    #[must_use]
    pub fn dpi_changed(&self) -> bool {
        self.0 & DPI_CHANGED != 0
    }
    /// No tab thumbnail was asked for in a while: free what draws them.
    #[must_use]
    pub fn iconic_idle(&self) -> bool {
        self.0 & ICONIC_IDLE != 0
    }
}
/// Cursor cell, surface top and client size.
type CaretKey = (v7_core::PhysicalRect, u32, (u32, u32));
/// The application's profiles, read when a menu opens.
#[derive(Clone)]
struct ProfileSource(alloc::rc::Rc<dyn Fn() -> v7_core::profiles::Profiles>);
impl core::fmt::Debug for ProfileSource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ProfileSource")
    }
}
#[derive(Debug)]
pub struct Window {
    surface: HWND,
    strip: crate::tab_strip::Strip,
    carry: crate::tab_drag::State,
    state: Box<WindowState>,
    handle: HWND,
    input: crate::input::Input,
    backend_wake: bool,
    command: Option<v7_core::bindings::Action>,
    notice: HWND,
    settings: HWND,
    inspector: HWND,
    palette: HWND,
    /// The open title prompt, and where its answer lands.
    title_prompt: HWND,
    title_reply: crate::title_ui::Reply,
    /// The close confirmation and its answer (`confirm_ui`).
    pub(crate) confirm: crate::confirm_ui::Confirm,
    menu_bindings: core::cell::RefCell<v7_core::bindings::Bindings>,
    /// Where menus get the profiles (`profile_source`).
    profile_source: core::cell::RefCell<Option<ProfileSource>>,
    pub mouse: Option<crate::Mouse>,
    /// Where the last mouse message put the pointer, in `mouse` coordinates;
    /// None once it leaves the window.
    pointer: Option<(i32, i32)>,
    hover: crate::inspector_model::Hover,
    /// The last `caret` input: the placement is recomputed only when it changes.
    caret_key: core::cell::Cell<Option<CaretKey>>,
    /// While fullscreen: the style and placement to restore.
    fullscreen: core::cell::Cell<Option<Restore>>,
    /// The progress timer's current interval.
    progress_delay: core::cell::Cell<Option<u32>>,
    /// The taskbar button's progress state and value.
    taskbar: core::cell::Cell<(u32, u8)>,
    /// The progress bar over the surface's top edge.
    bar: crate::progress_bar::Bar,
    /// One taskbar thumbnail per tab (`v7-taskbar-tabs`).
    taskbar_tabs: crate::taskbar_tabs::Tabs,
    /// Ghostty's find bar for the active surface.
    find: crate::search_ui::Bar,
    /// Ghostty's resize overlay, one label per resized surface.
    resize: crate::resize_ui::Labels,
    /// Ghostty's link preview (`link-previews`): the hovered link's target.
    link_label: core::cell::RefCell<crate::resize_ui::Labels>,
    /// A menu the application asked for, opened by the next delivery
    /// (`MODAL_MENU`).
    menu_request: core::cell::RefCell<Option<MenuRequest>>,
}
/// Posted to open `Window::menu_request` from a delivery (`Dispatch`).
const MODAL_MENU: u32 = 0x8070;
/// A ☰, context or ▾ menu as asked for, opened later by `Dispatch::deliver`.
#[derive(Debug)]
struct MenuRequest {
    bindings: v7_core::bindings::Bindings,
    selection: bool,
    popup: crate::menu_ui::Popup,
    profiles: Option<v7_core::profiles::Profiles>,
    top: u32,
    ink: crate::app_ui::Ink,
    /// The ☰'s own menu: its button shows pressed until the menu closes.
    app: bool,
}
/// One message between [`Window::dispatch_begin`] and
/// [`Window::dispatch_end`]. [`Dispatch::deliver`] hands it to Windows
/// without borrowing the window, so a menu or move/size loop it starts can
/// run the application's tick meanwhile.
#[must_use]
pub struct Dispatch {
    step: Step,
    /// The message's key, pointer and wake, parked while it is delivered:
    /// a tick in between must not act on them a second time.
    input: crate::input::Input,
    mouse: Option<crate::Mouse>,
    wake: bool,
}
enum Step {
    Done(Option<Events>),
    Message(HWND, MSG),
    /// Alt+Space: the system menu.
    SystemMenu(HWND),
    Menu(HWND, MenuRequest),
    Tab(HWND, crate::tab_strip::TabMenu),
}
impl core::fmt::Debug for Dispatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self.step {
            Step::Done(_) => "Dispatch::Done",
            Step::Message(..) => "Dispatch::Message",
            Step::SystemMenu(_) => "Dispatch::SystemMenu",
            Step::Menu(..) => "Dispatch::Menu",
            Step::Tab(..) => "Dispatch::Tab",
        })
    }
}
impl Dispatch {
    fn done(events: Option<Events>) -> Self {
        Self {
            step: Step::Done(events),
            input: crate::input::Input::default(),
            mouse: None,
            wake: false,
        }
    }
    /// Hand the message to Windows. A modal loop it starts runs `tick` on
    /// each wake it dispatches to one of this thread's windows.
    pub fn deliver(&mut self, tick: &mut dyn FnMut()) {
        let (window, message) = match &self.step {
            Step::Done(_) => return,
            Step::Message(window, message) => (*window, message.message),
            Step::SystemMenu(window) => (*window, 0x0112),
            Step::Menu(window, _) | Step::Tab(window, _) => (*window, MODAL_MENU),
        };
        let step = &self.step;
        crate::modal::with_tick(window as usize, message, tick, || {
            // A menu or message box this opens is measured at its window's
            // DPI (ADR 0020); a tick's own scopes nest inside.
            let _dpi = crate::dpi::Scope::enter(window);
            // SAFETY: Each arm dispatches on this UI thread to its live window;
            // the menus own their data for the modal call.
            unsafe {
                match step {
                    Step::Done(_) => {}
                    Step::Message(_, message) => {
                        DispatchMessageW(message);
                    }
                    Step::SystemMenu(window) => {
                        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                            *window, 0x0112, 0xf100, 32,
                        );
                    }
                    Step::Menu(window, request) => crate::menu_ui::menu(
                        *window,
                        &request.bindings,
                        request.selection,
                        request.popup,
                        request.profiles.as_ref(),
                        request.top,
                        request.ink,
                    ),
                    Step::Tab(window, menu) => menu.run(*window),
                }
            }
        });
    }
}
/// The window style and placement a fullscreen window returns to.
#[derive(Clone, Copy)]
struct Restore(
    isize,
    windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT,
);
impl core::fmt::Debug for Restore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("Restore")
            .field(&self.0)
            .finish_non_exhaustive()
    }
}
impl Window {
    /// Reserve the legacy strip before sizing the first terminal frame.
    pub fn reserve_tab_bar(&mut self, mode: &str) -> u32 {
        // A window starts with one tab: `auto` hides the row except under Aero
        // without the custom frame (aero7).
        let aero = crate::title7::aero() && !crate::aero7::on(self.handle);
        if crate::caption::legacy() && v7_core::caption::strip_visible(mode, 1, false, aero) {
            self.strip.height = crate::tab_strip::row_height();
        }
        self.strip.band = crate::aero7::band(self.handle);
        self.top()
    }
    /// The client rows above the terminal: the Aero custom frame's caption
    /// band (aero7) and the strip.
    fn top(&self) -> u32 {
        self.strip.top()
    }
    /// Update the independently rendered client-area widget.
    /// # Errors
    /// Returns a native font or GPU initialization failure.
    pub fn tabs(
        &mut self,
        tabs: &[v7_tab_strip::Model],
        mode: &str,
        colors: &v7_core::colors::Colors,
        animations: bool,
    ) -> Result<u32, u32> {
        self.state
            .background
            .store(colorref(colors.background), Ordering::Relaxed);
        let previous_height = self.strip.height;
        let previous_top = self.top();
        let width = self.client_size().map_or(800, |s| s.0);
        self.strip
            .update(self.handle, tabs, mode, width, colors, animations)?;
        let size = self.client_size().unwrap_or((800, 600));
        // SAFETY: The render child belongs to this window and does not take focus.
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOZORDER, SetWindowPos};
            let mut rect = windows_sys::Win32::Foundation::RECT::default();
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(self.surface, &raw mut rect);
            if previous_top == self.top()
                && u32::try_from(rect.right).ok() == Some(size.0)
                && u32::try_from(rect.bottom).ok() == Some(size.1)
            {
                return Ok(self.top());
            }
            SetWindowPos(
                self.surface,
                ptr::null_mut(),
                0,
                i32::try_from(self.top()).unwrap_or(0),
                i32::try_from(size.0).unwrap_or(800),
                i32::try_from(size.1).unwrap_or(600),
                SWP_NOZORDER | 0x10,
            );
        }
        self.bar.follow(self.handle, self.top(), size.0);
        self.find.follow(self.handle, self.top());
        if (previous_height != self.strip.height || previous_top != self.top())
            && crate::caption::legacy()
        {
            crate::config_ui::follow_at(self.handle, self.notice);
        }
        Ok(self.top())
    }
    #[must_use]
    pub fn render_handle(&self) -> HWND {
        self.surface
    }
    /// The pointer over a split divider: `Some(true)` resizes left-right,
    /// `Some(false)` up-down, None is the terminal's own pointer.
    pub fn split_pointer(&self, divider: Option<bool>) {
        self.pointer_shape(match divider {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        });
    }
    /// The hand pointer over a link (Ghostty's `pointer` mouse shape), or
    /// back to the terminal's own pointer when it showed the hand.
    pub fn link_pointer(&self, over: bool) {
        if over || self.pointer_kind() == 3 {
            self.pointer_shape(if over { 3 } else { 0 });
        }
    }
    /// `mouse-hide-while-typing`: hide the pointer while it is over the
    /// terminal, until the mouse moves (`show_pointer`).
    pub fn hide_pointer(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetCursor, SetPropW, WindowFromPoint};
        let (x, y) = cursor();
        let point = windows_sys::Win32::Foundation::POINT { x, y };
        // SAFETY: Reads the window under the pointer; the property is a plain
        // integer of this window's live child on this thread.
        unsafe {
            if WindowFromPoint(point) != self.surface {
                return;
            }
            SetPropW(self.surface, windows_sys::w!("V7PointerHidden"), 1 as _);
            SetCursor(ptr::null_mut());
        }
    }
    /// The pointer back after `hide_pointer`, as the mouse moved.
    pub fn show_pointer(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetPropW, RemovePropW};
        // SAFETY: A plain integer property of this window's live child.
        let hidden = unsafe {
            let hidden = !GetPropW(self.surface, windows_sys::w!("V7PointerHidden")).is_null();
            if hidden {
                RemovePropW(self.surface, windows_sys::w!("V7PointerHidden"));
            }
            hidden
        };
        if hidden {
            let kind = self.pointer_kind();
            // SAFETY: As in `pointer_shape`: this window's live child.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SetPropW(
                    self.surface,
                    windows_sys::w!("V7SplitPointer"),
                    usize::MAX as _,
                );
            }
            self.pointer_shape(kind);
        }
    }
    /// The pointer kind `pointer_shape` last set.
    #[must_use]
    pub fn pointer_kind(&self) -> usize {
        // SAFETY: Reads a plain integer property of the live child.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(
                self.surface,
                windows_sys::w!("V7SplitPointer"),
            ) as usize
        }
    }
    fn pointer_shape(&self, kind: usize) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IDC_ARROW, IDC_HAND, IDC_SIZENS, IDC_SIZEWE, SetCursor, SetPropW,
        };
        if self.pointer_kind() == kind {
            return;
        }
        // SAFETY: The surface is this window's live child; the property is a
        // plain integer read by its window procedure on this thread.
        unsafe {
            SetPropW(self.surface, windows_sys::w!("V7SplitPointer"), kind as _);
            let cursor = match kind {
                1 => IDC_SIZEWE,
                2 => IDC_SIZENS,
                3 => IDC_HAND,
                _ => IDC_ARROW,
            };
            SetCursor(LoadCursorW(ptr::null_mut(), cursor));
        }
    }

    /// The window text for the active tab's title: "Administrator: " first
    /// when elevated (`v7_core::surface_title::window_title`).
    pub fn title(&self, title: &str) {
        let title = v7_core::surface_title::window_title(title, crate::elevation::shield());
        let title: alloc::vec::Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        // SAFETY: The window is live and SetWindowText copies the terminated text.
        unsafe {
            // An unchanged title would still repaint the native caption.
            let mut current = [0_u16; 512];
            let length = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                self.handle,
                current.as_mut_ptr(),
                512,
            );
            let length = usize::try_from(length).unwrap_or(0);
            if title.len() < 512 && current.get(..=length) == Some(title.as_slice()) {
                return;
            }
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                self.handle,
                title.as_ptr(),
            );
        }
    }

    #[must_use]
    pub fn backend_wake(&self) -> bool {
        self.backend_wake
    }

    #[must_use]
    pub fn input(&self) -> Option<v7_core::input::WindowsKey<'_>> {
        self.input.event()
    }

    /// Native window handle; valid for the lifetime of this Window.
    #[must_use]
    pub fn handle(&self) -> HWND {
        self.handle
    }
    /// A tab dragged out of the strip: its index and the client point the
    /// pointer should hold in the tab's new window.
    pub fn take_tear(&mut self) -> Option<(usize, (i32, i32), bool)> {
        self.strip.tear.take()
    }
    /// This window's title-bar move reached another window's tabs; the
    /// client point the pointer holds. The system move loop has ended.
    pub fn take_caption_drag(&self) -> Option<(i32, i32)> {
        self.state.merge.take()
    }
    /// Stop carrying and hand the move to the system move loop (Aero Snap,
    /// drag to maximize), as a title-bar drag; returns when it ends.
    pub fn system_move(&mut self, grab: (i32, i32)) {
        self.carry.release();
        crate::tab_drag::system_move(self.handle, grab);
    }
    /// Take up a copy drag of tab `index` from this window's strip again;
    /// false without a strip.
    pub fn resume_copy(&mut self, index: usize) -> bool {
        let (x, y) = cursor();
        self.strip.resume(
            self.handle,
            index,
            windows_sys::Win32::Foundation::POINT { x, y },
        )
    }
    /// Carry this window with the pointer, client point `grab` under it,
    /// until the button comes up ([`Window::take_carry`]).
    pub fn carry(&mut self, grab: (i32, i32)) {
        self.carry.start(self.handle, grab);
        self.state.capture_lost.store(false, Ordering::Relaxed);
    }
    /// What the carried tab did since the last call.
    pub fn take_carry(&mut self) -> Option<crate::Carry> {
        let lost = self.state.capture_lost.swap(false, Ordering::Relaxed);
        self.carry
            .take(self.handle, lost)
            .or_else(|| self.strip.ghost.take())
    }
    /// Park a carried window off screen while its tab hovers a strip.
    pub fn carry_park(&mut self, parked: bool) {
        self.carry.park(self.handle, parked);
    }
    /// Stop carrying without an event.
    pub fn carry_stop(&mut self) {
        self.carry.release();
    }
    /// Whether this window shows its tab strip.
    #[must_use]
    pub fn strip_shown(&self) -> bool {
        self.strip.height > 0
    }
    /// Put a carried window back where the drag found it.
    pub fn carry_back(&self) {
        self.carry.back(self.handle);
    }
    /// A tab Ctrl-dragged along the strip: its index and where its copy goes.
    pub fn take_copy(&mut self) -> Option<(usize, usize)> {
        self.strip.copy.take()
    }
    /// The top-level window under screen `(x, y)`, looking through this one.
    #[must_use]
    pub fn window_below(&self, x: i32, y: i32) -> HWND {
        window_through(self.handle, x, y)
    }
    /// A carried tab over screen `(x, y)`, or gone (None). Over the strip or
    /// the caption the strip opens the tab's slot, showing itself if hidden,
    /// and the slot is returned (past the end while no strip shows).
    pub fn tab_hover(&mut self, point: Option<(i32, i32)>) -> Option<usize> {
        let slot = point.and_then(|(x, y)| {
            let mut point = windows_sys::Win32::Foundation::POINT { x, y };
            // SAFETY: Coordinate conversion for this live window.
            unsafe {
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(self.handle, &raw mut point);
            }
            (point.y < i32::try_from(self.top()).unwrap_or(0)).then_some(point.x)
        });
        self.strip.incoming = slot;
        slot.map(|x| self.strip.slot(x))
    }

    /// Current physical client size; minimized windows return zero dimensions.
    /// # Errors
    /// Returns a Win32 query failure.
    pub fn client_size(&self) -> Result<(u32, u32), u32> {
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: Querying minimization does not mutate the live window.
        if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(self.handle) } != 0 {
            return Ok((0, 0));
        }
        // SAFETY: The handle is live and rect is writable on this window's thread.
        unsafe {
            if windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(
                self.handle,
                &raw mut rect,
            ) == 0
            {
                return Err(8);
            }
        }
        Ok((
            u32::try_from(rect.right).map_err(|_| 8_u32)?,
            u32::try_from(rect.bottom)
                .map_err(|_| 8_u32)?
                .saturating_sub(self.top()),
        ))
    }
    /// The mouse pointer as the last mouse message over the terminal left
    /// it, in [`crate::Mouse`] coordinates, as Ghostty keeps its surface's
    /// cursor position from motion events. None before any, or after the
    /// pointer left a window that tracks leaving.
    #[must_use]
    pub fn pointer(&self) -> Option<(i32, i32)> {
        self.pointer
    }
    /// Fit a column-mode change inside the monitor work area, retaining the current height.
    /// # Errors
    /// Returns a Win32 geometry query or positioning error.
    pub fn resize_columns(&self, columns: u16, cell_width: u32, padding: u32) -> Result<(), u32> {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, IsIconic, IsZoomed, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
        };
        let mut rect = RECT::default();
        let mut monitor = MONITORINFO {
            cbSize: u32::try_from(core::mem::size_of::<MONITORINFO>()).unwrap_or(0),
            ..MONITORINFO::default()
        };
        // SAFETY: Queries use the live HWND and writable, correctly sized outputs.
        unsafe {
            if self.sizing()
                || IsIconic(self.handle) != 0
                || IsZoomed(self.handle) != 0
                || self.is_fullscreen()
                || self.state.quick.on.get()
            {
                return Ok(());
            }
            if GetWindowRect(self.handle, &raw mut rect) == 0
                || GetMonitorInfoW(
                    MonitorFromWindow(self.handle, MONITOR_DEFAULTTONEAREST),
                    &raw mut monitor,
                ) == 0
            {
                return Err(8);
            }
        }
        let work = monitor.rcWork;
        let outer = rect.right - rect.left;
        let client = i32::try_from(self.client_size()?.0).map_err(|_| 8_u32)?;
        let frame = (outer - client).max(0);
        // Snap layouts align the frame with the work-area edges. Allow for the
        // invisible resize borders included in GetWindowRect.
        let tolerance = u32::try_from(frame).unwrap_or(0).max(2);
        let top = rect.top.abs_diff(work.top) <= tolerance;
        let bottom = rect.bottom.abs_diff(work.bottom) <= tolerance;
        let side = rect.left.abs_diff(work.left) <= tolerance
            || rect.right.abs_diff(work.right) <= tolerance;
        let half_height =
            (rect.bottom - rect.top).abs_diff((work.bottom - work.top) / 2) <= tolerance * 2;
        if (top && bottom) || ((top || bottom) && side && half_height) {
            return Ok(());
        }
        let available = u32::try_from(work.right - work.left - frame).unwrap_or(0);
        let Some(width) =
            v7_core::column_resize::window_width(columns, cell_width, padding, available)
        else {
            return Ok(());
        };
        let width = i32::try_from(width).map_err(|_| 8_u32)? + frame;
        if width == outer {
            return Ok(());
        }
        let left = rect.left.clamp(work.left, work.right - width);
        // SAFETY: This thread owns the window. Width fits the work area and height is unchanged.
        if unsafe {
            SetWindowPos(
                self.handle,
                ptr::null_mut(),
                left,
                rect.top,
                width,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        } == 0
        {
            return Err(7);
        }
        Ok(())
    }

    /// Keep the hidden system caret and the IME composition and candidate
    /// windows at the terminal cursor: `cell` in render-surface pixels, `size`
    /// the client size from `client_size`. The Win+. emoji panel opens there.
    /// Nothing happens while the cell and layout are unchanged; a change is
    /// applied once the cursor has been still for `CARET_SETTLE_MS`, so
    /// streaming output costs one timer reset per moved frame.
    pub fn caret(&self, cell: Option<v7_core::PhysicalRect>, size: (u32, u32)) {
        let Some(cell) = cell else {
            return;
        };
        let key = Some((cell, self.top(), size));
        if self.caret_key.get() == key {
            return;
        }
        self.caret_key.set(key);
        let mut surface = windows_sys::Win32::Foundation::RECT::default();
        let mut origin = windows_sys::Win32::Foundation::POINT::default();
        // SAFETY: Both windows are live on this thread; the out-structs are writable.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(
                self.surface,
                &raw mut surface,
            );
            windows_sys::Win32::Graphics::Gdi::MapWindowPoints(
                self.surface,
                self.handle,
                &raw mut origin,
                1,
            );
        }
        let rect = v7_core::caret::client_rect(
            cell,
            (
                u32::try_from(surface.right).unwrap_or(0),
                u32::try_from(surface.bottom).unwrap_or(0),
            ),
            (origin.x, origin.y),
        );
        if rect.is_some() && self.state.caret.replace(rect) != rect {
            // SAFETY: The timer belongs to this live window; destruction cancels it.
            unsafe { SetTimer(self.handle, CARET_TIMER, CARET_SETTLE_MS, None) };
        }
    }

    /// The DPI this window is drawn at (`dpi::of`): its monitor's, or
    /// `--diag-dpi`'s.
    #[must_use]
    pub fn dpi(&self) -> u16 {
        crate::dpi::of(self.handle)
    }
    /// Until it drops, drawing code without a window at hand works at this
    /// window's DPI (`dpi::current`).
    pub fn dpi_scope(&self) -> crate::DpiScope {
        crate::dpi::Scope::enter(self.handle)
    }
    /// Whether this window owns keyboard focus.
    #[must_use]
    pub fn focused(&self) -> bool {
        // SAFETY: GetFocus reads this thread's window state.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == self.handle }
    }
    /// Give a minimized window's restored placement this outer size,
    /// keeping its position, without showing or activating it.
    fn set_restored_size(&self, width: i32, height: i32) -> Result<(), u32> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowPlacement, SW_SHOWMINNOACTIVE, SetWindowPlacement, WINDOWPLACEMENT,
        };
        let mut placement = WINDOWPLACEMENT {
            length: u32::try_from(core::mem::size_of::<WINDOWPLACEMENT>()).map_err(|_| 7_u32)?,
            ..WINDOWPLACEMENT::default()
        };
        // SAFETY: The placement is correctly sized and writable; the HWND is live.
        unsafe {
            if GetWindowPlacement(self.handle, &raw mut placement) == 0 {
                return Err(7);
            }
            let normal = &mut placement.rcNormalPosition;
            normal.right = normal.left + width;
            normal.bottom = normal.top + height;
            placement.showCmd = u32::try_from(SW_SHOWMINNOACTIVE).map_err(|_| 7_u32)?;
            placement.flags = 0;
            if SetWindowPlacement(self.handle, &raw const placement) == 0 {
                return Err(7);
            }
        }
        Ok(())
    }
    /// Set the initial client area to the physical grid dimensions.
    /// # Errors
    /// Returns the Win32 failure stage or an invalid size.
    pub fn set_client_size(&self, width: u32, height: u32) -> Result<(), u32> {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SM_CXPADDEDBORDER, SM_CYCAPTION, SM_CYSIZEFRAME, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
        };
        // The quick terminal's size is its configuration's (ADR 0021).
        if self.state.quick.on.get() {
            return Ok(());
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: i32::try_from(width).map_err(|_| 6_u32)?,
            bottom: i32::try_from(
                height
                    .checked_add(
                        if crate::caption::legacy() || crate::placement::undecorated() {
                            self.strip.height
                        } else {
                            0
                        },
                    )
                    .ok_or(6_u32)?,
            )
            .map_err(|_| 6_u32)?,
        };
        // SAFETY: RECT is initialized; this thread owns the live HWND.
        unsafe {
            // The frame is Windows' own, at the DPI Windows gives the window.
            if !crate::dpi::adjust_rect(self.handle, &mut rect, crate::placement::style(), 0) {
                return Err(6);
            }
            let width = rect.right - rect.left;
            let height = rect.bottom
                - rect.top
                - if crate::caption::enabled(self.handle) {
                    crate::dpi::metric(self.handle, SM_CYCAPTION)
                        + crate::dpi::metric(self.handle, SM_CYSIZEFRAME)
                        + crate::dpi::metric(self.handle, SM_CXPADDEDBORDER)
                        - crate::caption::height_at(crate::dpi::of(self.handle))
                } else {
                    0
                };
            // Started minimized ("Run: Minimized"), SetWindowPos would move
            // the icon: the size goes to the placement the restore uses.
            if windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(self.handle) != 0 {
                self.set_restored_size(width, height)?;
            } else if SetWindowPos(
                self.handle,
                ptr::null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER,
            ) == 0
            {
                return Err(7);
            }
        }
        // SAFETY: The child is live and must match the initial swap-chain dimensions.
        unsafe {
            SetWindowPos(
                self.surface,
                ptr::null_mut(),
                0,
                i32::try_from(self.top()).unwrap_or(0),
                i32::try_from(width).map_err(|_| 6_u32)?,
                i32::try_from(height).map_err(|_| 6_u32)?,
                SWP_NOZORDER | 0x10,
            );
        }
        Ok(())
    }
    /// A window whose client erases to `background` (the theme's), never to
    /// white. From Windows 8 it stays DWM-cloaked until `reveal`, after its
    /// first complete frame, as Windows Terminal does.
    /// # Errors
    /// Returns the failed window setup stage.
    #[allow(clippy::too_many_lines)] // One native terminal-window creation transaction.
    pub fn open(smoke: bool, background: v7_core::colors::Rgb) -> Result<Self, u32> {
        // SAFETY: Class strings are static; the callback follows the Win32 ABI. Window
        // ownership and message dispatch stay on this thread for the entire lifetime.
        unsafe {
            let state = Box::new(WindowState::default());
            state.smoke.store(smoke, Ordering::Relaxed);
            // The quick terminal: a borderless top-most tool window, hidden
            // until `quick::Quick::show` places it (ADR 0021).
            let quick = crate::quick::take_next();
            state.quick.on.set(quick);
            state
                .background
                .store(colorref(background), Ordering::Relaxed);
            state.custom_frame.store(
                crate::caption::supported() && !crate::placement::undecorated() && !quick,
                Ordering::Relaxed,
            );
            let instance = GetModuleHandleW(ptr::null());
            if instance.is_null() {
                return Err(1);
            }
            let class = WNDCLASSW {
                style: 0x0008,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: w!("Voyager7Window"),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                // No class brush: `erase` paints the theme background.
                hbrBackground: ptr::null_mut(),
                ..core::mem::zeroed()
            };
            if crate::look::register(&class) == 0
                && windows_sys::Win32::Foundation::GetLastError() != 1410
            {
                return Err(2);
            }
            let (ex_style, style, origin) = if quick {
                (
                    windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW
                        | windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST,
                    windows_sys::Win32::UI::WindowsAndMessaging::WS_POPUP,
                    0,
                )
            } else {
                (0, crate::placement::style(), CW_USEDEFAULT)
            };
            let window = CreateWindowExW(
                ex_style,
                class.lpszClassName,
                if crate::elevation::shield() {
                    w!("Administrator: Voyager7")
                } else {
                    w!("Voyager7")
                },
                style,
                origin,
                origin,
                800,
                600,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                core::ptr::from_ref(state.as_ref()).cast(),
            );
            if window.is_null() {
                return Err(3);
            }
            let next = NEXT_X.swap(i32::MIN, Ordering::Relaxed);
            if next != i32::MIN {
                place_client(window, next, NEXT_Y.load(Ordering::Relaxed));
            }
            crate::taskbar_tabs::allow(window, crate::taskbar_tabs::taskbar_created_message());
            if crate::caption::enabled(window) {
                crate::caption::frame(window);
            }
            // The Aero custom frame's band is glass from the first paint.
            if crate::aero7::on(window) {
                crate::glass::refresh(window, 0);
            }
            // Shown cloaked, the window sizes, lays out and presents its first
            // frame unseen (Windows 8+; Windows 7 relies on `erase`).
            if !smoke && !quick && crate::caption::cloak(window, true) {
                state.cloaked.store(true, Ordering::Relaxed);
                SetTimer(window, REVEAL_TIMER, REVEAL_FALLBACK_MS, None);
            }
            if !quick {
                ShowWindow(window, SW_SHOW);
                UpdateWindow(window);
            }
            if smoke && SetTimer(window, 1, 50, None) == 0 {
                DestroyWindow(window);
                return Err(4);
            }
            let surface = crate::tab_strip::surface(window);
            if surface.is_null() {
                DestroyWindow(window);
                return Err(9);
            }
            Ok(Self {
                surface,
                strip: crate::tab_strip::Strip::default(),
                carry: crate::tab_drag::State::default(),
                state,
                handle: window,
                input: crate::input::Input::default(),
                backend_wake: false,
                command: None,
                notice: ptr::null_mut(),
                settings: ptr::null_mut(),
                inspector: ptr::null_mut(),
                palette: ptr::null_mut(),
                title_prompt: ptr::null_mut(),
                title_reply: alloc::rc::Rc::default(),
                confirm: crate::confirm_ui::Confirm::default(),
                menu_bindings: core::cell::RefCell::default(),
                profile_source: core::cell::RefCell::default(),
                mouse: None,
                pointer: None,
                hover: crate::inspector_model::Hover::default(),
                caret_key: core::cell::Cell::new(None),
                fullscreen: core::cell::Cell::new(None),
                progress_delay: core::cell::Cell::new(None),
                taskbar: core::cell::Cell::new((0, 0)),
                bar: crate::progress_bar::Bar::default(),
                taskbar_tabs: crate::taskbar_tabs::Tabs::default(),
                find: crate::search_ui::Bar::default(),
                resize: crate::resize_ui::Labels::default(),
                link_label: core::cell::RefCell::default(),
                menu_request: core::cell::RefCell::new(None),
            })
        }
    }

    pub fn graphics_software_notice(&self) -> bool {
        self.strip.software_notice()
    }
    pub fn graphics_software_reset(&self) -> bool {
        self.strip.software_reset()
    }
    pub fn graphics_recovering(&self) -> bool {
        self.strip.recovering()
    }
    pub fn software_rendering(&mut self) {
        self.strip.software_rendering();
    }
    pub fn gpu_retry_timer(&self, enabled: bool) {
        // SAFETY: Timer belongs to this live window; destruction cancels it.
        unsafe {
            if enabled {
                SetTimer(self.handle, 3, 1000, None);
            } else {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.handle, 3);
            }
        }
    }
    /// Wake the loop at the synchronized-output safety deadline, without idle polling.
    pub fn render_hold_timer(&self, enabled: bool) {
        // SAFETY: Timer belongs to this live window and is canceled on destruction.
        unsafe {
            if enabled {
                SetTimer(self.handle, 2, 1000, None);
            } else {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.handle, 2);
            }
        }
    }
    /// Dispatch one message; None signals that the application loop has finished.
    /// # Errors
    /// Returns an error when `GetMessage` fails.
    /// # Panics
    /// Panics if the owned window handle has been corrupted.
    pub fn dispatch(&mut self) -> Result<Option<Events>, u32> {
        self.dispatch_next()
    }
    /// The initial frame covers pending exposure accumulated during window setup.
    pub fn presented(&self) {
        // SAFETY: The owned window has just been successfully painted.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::ValidateRect(self.handle, ptr::null());
            windows_sys::Win32::Graphics::Gdi::ValidateRect(self.surface, ptr::null());
            // Child paints during setup may already have queued an exposure notification.
            // The first completed present covers those notifications as well as update rects.
            let mut message = MSG::default();
            for _ in 0..256 {
                if windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                    &raw mut message,
                    self.handle,
                    0x8005,
                    0x8005,
                    windows_sys::Win32::UI::WindowsAndMessaging::PM_REMOVE,
                ) == 0
                {
                    break;
                }
            }
        }
        self.state.damage.fetch_and(!EXPOSED, Ordering::Relaxed);
        // Drops are accepted once the window shows a terminal to paste into.
        if !self.state.presented.swap(true, Ordering::Relaxed)
            && !self.state.smoke.load(Ordering::Relaxed)
        {
            crate::drop_target::register(self.handle);
        }
    }
    /// What was dropped on this window since the last call, at a point in
    /// `mouse` coordinates (`drop_target`).
    #[must_use]
    pub fn take_drop(&self) -> Option<crate::Dropped> {
        let mut dropped = crate::drop_target::take(self.handle)?;
        dropped.point.1 -= i32::try_from(self.strip.top()).unwrap_or(0);
        Some(dropped)
    }
    /// Uncloak a window `open` cloaked, once a complete frame (terminal and
    /// strip) is presented: it never shows a frame of anything else. Cheap
    /// to call after every present.
    pub fn reveal(&self) {
        if !self.state.cloaked.swap(false, Ordering::Relaxed) {
            return;
        }
        // SAFETY: Scalar paint and DWM calls on this thread's live windows.
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::{
                MapWindowPoints, RDW_ALLCHILDREN, RDW_UPDATENOW, RedrawWindow, ValidateRect,
            };
            // Paint what GDI still owes (the strip, the DWM border row) first,
            // but never erase over the terminal the swap chain just presented.
            let mut rect = windows_sys::Win32::Foundation::RECT::default();
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(self.surface, &raw mut rect);
            MapWindowPoints(ptr::null_mut(), self.handle, (&raw mut rect).cast(), 2);
            ValidateRect(self.handle, &raw const rect);
            RedrawWindow(
                self.handle,
                ptr::null(),
                ptr::null_mut(),
                RDW_UPDATENOW | RDW_ALLCHILDREN,
            );
            windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.handle, REVEAL_TIMER);
            windows_sys::Win32::Graphics::Gdi::GdiFlush();
            crate::caption::cloak(self.handle, false);
        }
    }
    /// Whether another queued message can be drained without blocking.
    #[must_use]
    pub fn pending(&self) -> bool {
        let mut message = MSG::default();
        // SAFETY: This only peeks at the owning thread's queue.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                &raw mut message,
                ptr::null_mut(),
                0,
                0,
                0,
            ) != 0
        }
    }
    /// Consume damage recorded by both queued and synchronous window messages.
    #[must_use]
    pub fn events(&self) -> Events {
        self.pending_float();
        let flags = self.state.damage.swap(0, Ordering::Relaxed);
        if flags & COMPOSITION != 0 {
            self.taskbar_tabs.composition_changed();
        }
        if flags & TASKBAR_CREATED != 0 {
            self.taskbar_tabs.taskbar_created(self.handle);
            if self.taskbar.get() != (0, 0) {
                self.taskbar_progress_again();
            }
        }
        Events(flags)
    }
    #[must_use]
    pub fn sizing(&self) -> bool {
        self.state.sizing.load(Ordering::Relaxed)
    }
    #[must_use]
    pub fn command(&self) -> Option<v7_core::bindings::Action> {
        self.command
    }
    /// Flush selection before a modal tab menu blocks the presentation loop.
    #[must_use]
    pub fn tab_menu_pending(&self) -> bool {
        self.strip.menu_pending()
    }
    /// # Errors
    /// Returns configuration loading or Settings creation failures.
    pub fn open_settings(
        &mut self,
        loader: crate::settings_ui::Loader,
        validate: crate::settings_ui::Validator,
        open_file: fn() -> Result<(), alloc::string::String>,
        profiles: fn() -> Result<
            (v7_core::profiles::Profiles, alloc::string::String),
            alloc::string::String,
        >,
    ) -> Result<(), alloc::string::String> {
        self.settings = crate::settings_ui::open(
            self.handle,
            self.settings,
            loader,
            open_file,
            validate,
            profiles,
        )?;
        Ok(())
    }
    /// Ghostty's title prompt over this window, prefilled with `initial`.
    /// The answer arrives through [`Window::title_answer`]. While one is
    /// open it is brought forward instead.
    pub fn prompt_title(&mut self, heading: &str, initial: &str) {
        if self.title_prompt_open() {
            // SAFETY: The prompt is a live window on this thread.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.title_prompt);
            }
            return;
        }
        self.title_reply.borrow_mut().take();
        self.title_prompt = crate::title_ui::open(self.handle, heading, initial, &self.title_reply);
    }
    #[must_use]
    pub fn title_prompt_open(&self) -> bool {
        // SAFETY: Read-only handle validity check on this thread.
        !self.title_prompt.is_null()
            && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(self.title_prompt) }
                != 0
    }
    /// The title prompt's answer after OK, once; empty clears the title.
    pub fn title_answer(&self) -> Option<alloc::string::String> {
        self.title_reply.borrow_mut().take()
    }
    /// Toggle the one terminal-owned Inspector.
    /// # Errors
    /// Returns native window creation failures.
    pub fn toggle_inspector(&mut self) -> Result<(), alloc::string::String> {
        self.inspector = crate::inspector_ui::toggle(self.handle, self.inspector)?;
        self.hover = crate::inspector_model::Hover::default();
        Ok(())
    }
    #[must_use]
    pub fn inspector_open(&self) -> bool {
        crate::inspector_ui::visible(self.inspector)
    }
    #[must_use]
    pub fn inspector_controls(&self) -> (usize, bool, isize) {
        crate::inspector_ui::controls(self.inspector)
    }
    #[must_use]
    pub fn inspector_pointer(
        &self,
        geometry: v7_core::Geometry,
    ) -> (
        alloc::string::String,
        alloc::string::String,
        alloc::string::String,
    ) {
        let (grid, point) = self.hover.point.map_or_else(
            || {
                (
                    alloc::string::String::from("Not over terminal"),
                    alloc::string::String::from("Not over terminal"),
                )
            },
            |(x, y)| {
                let cell = geometry.hit_test(v7_core::PhysicalPoint {
                    x: v7_core::PhysicalPx(x),
                    y: v7_core::PhysicalPx(y),
                });
                (
                    cell.map_or_else(
                        || alloc::string::String::from("Outside grid"),
                        |c| alloc::format!("row {}, column {}", c.row.0, c.column.0),
                    ),
                    alloc::format!("{x}, {y} px"),
                )
            },
        );
        let buttons = match self.hover.buttons {
            1 => "Left button pressed",
            2 => "Right button pressed",
            16 => "Middle button pressed",
            3 => "Left and right buttons pressed",
            17 => "Left and middle buttons pressed",
            18 => "Right and middle buttons pressed",
            19 => "Left, right and middle buttons pressed",
            _ => "No buttons pressed",
        };
        (grid, point, alloc::string::String::from(buttons))
    }
    /// Observe only messages delivered to this terminal, while Inspector is open.
    fn inspector_mouse(&mut self, message: &MSG) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
        };
        if !self.inspector_open() || (message.message == 0x02a3 && message.wParam != 0x5637) {
            return;
        }
        let bytes = message.lParam.to_le_bytes();
        let x = i32::from(i16::from_le_bytes([bytes[0], bytes[1]]));
        let y = i32::from(i16::from_le_bytes([bytes[2], bytes[3]]))
            - i32::try_from(self.top()).unwrap_or(0);
        let mut client = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: The terminal owns the client and leave-tracking registration.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(
                self.handle,
                &raw mut client,
            );
            if message.message == 0x0200 && self.hover.point.is_none() {
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: u32::try_from(core::mem::size_of::<TRACKMOUSEEVENT>()).unwrap_or(0),
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.surface,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&raw mut tracking);
            }
        }
        self.hover.event(
            message.message,
            message.wParam,
            ((x & 0xffff) | ((y & 0xffff) << 16)) as isize,
            x >= 0
                && y >= 0
                && x < client.right
                && y < client.bottom - i32::try_from(self.top()).unwrap_or(0),
        );
    }

    #[must_use]
    pub fn inspector_window_size(&self) -> (i32, i32) {
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: Read-only query of this live window on its UI thread.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(self.handle, &raw mut rect);
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    }
    pub fn inspector_update(&self, text: &str) {
        crate::inspector_ui::update(self.inspector, text);
    }
    /// Open About or toggle the command palette.
    /// # Errors
    /// Returns a native tool window creation failure.
    pub fn app_tool(
        &mut self,
        palette: bool,
        selection: bool,
    ) -> Result<(), alloc::string::String> {
        if palette && !self.palette.is_null() {
            // SAFETY: The handle is validated before closing the owned palette.
            unsafe {
                if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(self.palette) != 0 {
                    DestroyWindow(self.palette);
                    self.palette = ptr::null_mut();
                    return Ok(());
                }
            }
        }
        let window = crate::app_ui::open(
            self.handle,
            palette,
            &self.menu_bindings.borrow(),
            selection,
            if palette { self.profiles() } else { None },
            self.strip.ink,
            i32::try_from(self.top()).unwrap_or(0),
        )?;
        if palette {
            self.palette = window;
        }
        Ok(())
    }
    /// Keyboard focus on the visible ☰ (the bindable focus action); false when none is shown.
    pub fn focus_app_menu(&mut self) -> bool {
        crate::app_focus::focus(self.handle)
    }
    /// The ☰ menu. Like every menu the application opens, it opens from
    /// the next delivery (`request_menu`).
    pub fn app_menu(
        &mut self,
        bindings: &v7_core::bindings::Bindings,
        selection: bool,
        context: bool,
    ) {
        self.strip.app_pressed(self.handle, true);
        if crate::title7::active(self.handle) {
            crate::title7::refresh(self.handle);
        }
        self.request_menu(MenuRequest {
            bindings: bindings.clone(),
            selection,
            popup: if context {
                crate::menu_ui::Popup::Context(false)
            } else {
                crate::menu_ui::Popup::App
            },
            profiles: None,
            top: self.top(),
            ink: self.strip.ink,
            app: true,
        });
    }
    fn app_menu_closed(&mut self) {
        crate::app_focus::release(self.handle);
        self.strip.app_pressed(self.handle, false);
        if crate::title7::active(self.handle) {
            crate::title7::refresh(self.handle);
        }
    }
    /// Open `request` from the next delivery of this window's messages: the
    /// caller may hold the terminal the menu's modal loop must keep reading
    /// and drawing (`Dispatch::deliver`). A press opens it before its release.
    fn request_menu(&self, request: MenuRequest) {
        *self.menu_request.borrow_mut() = Some(request);
        // SAFETY: Posting a scalar message to this live window.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                self.handle,
                MODAL_MENU,
                0,
                0,
            );
        }
    }
    /// The terminal context menu; `notify_next` checks its "Notify on Next
    /// Command Finish".
    pub fn context_menu(&self, selection: bool, notify_next: bool) {
        self.request_menu(MenuRequest {
            bindings: self.menu_bindings.borrow().clone(),
            selection,
            popup: crate::menu_ui::Popup::Context(notify_next),
            profiles: self.profiles(),
            top: self.top(),
            ink: self.strip.ink,
            app: false,
        });
    }
    /// The profiles' menu rows come from the application, which detects
    /// installed shells on first use (ADR 0013). Set at creation and reload.
    pub fn profile_source(&self, source: alloc::rc::Rc<dyn Fn() -> v7_core::profiles::Profiles>) {
        *self.profile_source.borrow_mut() = Some(ProfileSource(source));
    }
    fn profiles(&self) -> Option<v7_core::profiles::Profiles> {
        let source = self.profile_source.borrow().clone()?;
        Some((source.0)())
    }
    /// The ▾ new-tab dropdown (ADR 0013), below `anchor` (client pixels,
    /// the button's bottom left), else below the tab row's left edge.
    /// # Errors
    /// When the application gave the window no profiles.
    pub fn profile_menu(&self, anchor: Option<(i32, i32)>) -> Result<(), alloc::string::String> {
        let Some(profiles) = self.profiles() else {
            return Err(alloc::string::String::from("No profiles"));
        };
        let bindings = self.menu_bindings.borrow().clone();
        let (x, y) = anchor
            .or_else(|| self.strip.dropdown_anchor())
            .unwrap_or((0, i32::try_from(self.top()).unwrap_or(0)));
        let mut point = windows_sys::Win32::Foundation::POINT { x, y };
        // SAFETY: This live window converts its own client point.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(self.handle, &raw mut point);
        }
        self.request_menu(MenuRequest {
            bindings,
            selection: false,
            popup: crate::menu_ui::Popup::Profiles(point.x, point.y),
            profiles: Some(profiles),
            top: self.top(),
            ink: self.strip.ink,
            app: false,
        });
        Ok(())
    }
    pub fn config_menu(&self, bindings: &v7_core::bindings::Bindings) {
        *self.menu_bindings.borrow_mut() = bindings.clone();
        crate::config_ui::menu(self.handle, bindings);
        // SAFETY: The system menu belongs to this live window.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::CheckMenuItem(
                windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMenu(self.handle, 0),
                0x1030,
                if self.inspector_open() { 8 } else { 0 },
            );
        }
    }
    /// The ▾ profile dropdown, and each tab's profile icon and tab colour
    /// by tab index (ADR 0013).
    pub fn tab_profiles(
        &mut self,
        dropdown: bool,
        tabs: &[(Option<&v7_core::profiles::Icon>, Option<[u8; 3]>)],
    ) {
        let size = crate::app_ui::px(16);
        let looks = &mut self.strip.profiles.1;
        self.strip.profiles.0 = dropdown;
        looks.clear();
        for (icon, color) in tabs {
            looks.push(v7_tab_strip::TabProfile {
                icon: icon.and_then(|icon| crate::profiles::icon_pixels(icon, size)),
                color: *color,
            });
        }
    }
    /// Progress marks for the background tabs, by tab index.
    pub fn tab_marks(&mut self, marks: &[Option<v7_tab_strip::Mark>]) {
        self.strip.marks.clear();
        self.strip.marks.extend_from_slice(marks);
    }
    /// Wake the loop after `delay` milliseconds for progress animation or
    /// expiry; None cancels the wakeup.
    pub fn progress_timer(&self, delay: Option<u32>) {
        if self.progress_delay.get() == delay {
            return;
        }
        self.progress_delay.set(delay);
        // SAFETY: Timer belongs to this live window; destruction cancels it.
        unsafe {
            if let Some(delay) = delay {
                SetTimer(self.handle, PROGRESS_TIMER, delay.max(10), None);
            } else {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.handle, PROGRESS_TIMER);
            }
        }
    }
    /// Mirror progress on the taskbar button: `ITaskbarList3` `TBPF_*` flags
    /// and a percentage. Unchanged states make no call.
    pub fn taskbar_progress(&self, flags: u32, value: u8) {
        if self.taskbar.get() == (flags, value) {
            return;
        }
        self.taskbar.set((flags, value));
        crate::taskbar::set(self.handle, flags, value.min(100));
    }
    /// One taskbar thumbnail per tab: bring the taskbar to `tabs` (in tab
    /// order) with `active` selected. `option` is `v7-taskbar-tabs`; nothing
    /// shows without desktop composition. Unchanged tabs make no call.
    pub fn taskbar_tabs(
        &self,
        option: bool,
        tabs: &[v7_core::taskbar_tabs::Tab<'_>],
        active: Option<u64>,
    ) {
        // A quick terminal's tabs stay out of the taskbar (ADR 0021).
        let option = option && !self.state.quick.on.get();
        if self.taskbar_tabs.sync(self.handle, option, tabs, active) {
            self.taskbar_progress_again();
        }
    }
    /// Tell the taskbar the window button's progress again: its button came
    /// back from tab thumbnails, or Explorer made a new one.
    fn taskbar_progress_again(&self) {
        let (flags, value) = self.taskbar.get();
        crate::taskbar::set(self.handle, flags, value.min(100));
    }
    /// Whether `taskbar_tabs` has anything to do for `option`; without
    /// desktop composition nothing does, so callers skip building the list.
    #[must_use]
    pub fn taskbar_tabs_wanted(&self, option: bool) -> bool {
        self.taskbar_tabs
            .wanted(option && !self.state.quick.on.get())
    }
    /// The tab's content changed; its thumbnail refreshes if Windows shows it.
    pub fn taskbar_tab_dirty(&self, id: u64) {
        self.taskbar_tabs.dirty(id);
    }
    /// Every tab's thumbnail is stale (a resize or new configuration).
    pub fn taskbar_tabs_dirty(&self) {
        self.taskbar_tabs.all_dirty();
    }
    /// The thumbnails and previews Windows asked for since the last call.
    #[must_use]
    pub fn iconic_requests(&self) -> alloc::vec::Vec<(u64, crate::taskbar_tabs::Iconic)> {
        self.taskbar_tabs.requests()
    }
    /// Answer a thumbnail request with packed top-down BGRA of `size`.
    pub fn iconic_thumbnail(&self, id: u64, pixels: &[u8], size: (u32, u32)) {
        self.taskbar_tabs.thumbnail(id, pixels, size);
        crate::taskbar_tabs::idle_timer(self.handle);
    }
    /// Answer a preview request with the tab's terminal: packed top-down
    /// BGRA of `size`, drawn below the tab strip.
    pub fn iconic_preview(&self, id: u64, pixels: &[u8], size: (u32, u32)) {
        let restored = self.state.restored.try_borrow().ok();
        let restored = restored.as_ref().and_then(|r| r.as_ref());
        self.taskbar_tabs
            .preview(self.handle, (self.top(), restored), id, pixels, size);
        crate::taskbar_tabs::idle_timer(self.handle);
    }
    /// Show or hide the progress bar along the top of the terminal.
    pub fn progress_bar(&mut self, bar: Option<crate::ProgressBar>) {
        let width = self.client_size().map_or(0, |s| s.0);
        self.bar.update(self.handle, bar, self.top(), width);
    }
    /// Show surface `id`'s resize overlay; its pane is in terminal-area
    /// pixels (below the tab strip).
    pub fn resize_label(&mut self, id: u64, mut label: crate::ResizeLabel<'_>) {
        let top = i32::try_from(self.top()).unwrap_or(0);
        label.pane[1] += top;
        label.pane[3] += top;
        self.resize.show(self.handle, id, &label, self.strip.ink);
    }
    /// Show the hovered link's target over the bottom of `pane` (terminal-area
    /// pixels), at its left unless `right`, as Ghostty's link preview does;
    /// None hides it.
    pub fn link_preview(&self, preview: Option<([i32; 4], &str, bool)>) {
        let Ok(mut labels) = self.link_label.try_borrow_mut() else {
            return;
        };
        let Some((mut pane, text, right)) = preview else {
            labels.hide();
            return;
        };
        let top = i32::try_from(self.top()).unwrap_or(0);
        pane[1] += top;
        pane[3] += top;
        let label = crate::ResizeLabel {
            pane,
            text,
            align: (if right { 2 } else { 0 }, 2),
            // Shown until the pointer leaves the link.
            duration_ms: 0x7fff_ffff,
        };
        labels.show(self.handle, 0, &label, self.strip.ink);
    }
    /// The resize overlays belong to tab `id`'s surfaces; another tab's
    /// are hidden.
    pub fn resize_labels_tab(&mut self, id: u64) {
        self.resize.tab(id);
    }
    /// Show the find bar for the active surface's search, or hide it (None).
    pub fn search_bar(&mut self, view: Option<crate::SearchView<'_>>) {
        self.find
            .update(self.handle, self.top(), self.strip.ink, view);
    }
    /// The find field's text after the user edited it, once per edit.
    #[must_use]
    pub fn search_text(&self) -> Option<alloc::string::String> {
        self.find.take_text()
    }
    /// Wake the message loop for another pass now (0) or after `delay_ms`,
    /// as a search in progress or a deferred search refresh needs. Nothing
    /// repeats unless that pass asks again.
    pub fn wake(&self, delay_ms: u32) {
        // SAFETY: A private message or a one-shot timer for this live window.
        unsafe {
            if delay_ms == 0 {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.handle,
                    WM_WAKE,
                    0,
                    0,
                );
            } else {
                SetTimer(self.handle, WAKE_TIMER, delay_ms.max(10), None);
            }
        }
    }
    /// Show Ghostty's in-app toast (`app-notifications`) over this window.
    pub fn toast(&self, text: &str) {
        crate::toast::show(self.handle, text);
    }
    /// Replace the configuration notice; None dismisses it.
    pub fn config_notice(&mut self, notice: Option<&crate::Notice<'_>>) {
        // SAFETY: This window owns its diagnostic window, on this thread.
        unsafe {
            if !self.notice.is_null()
                && windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(self.notice) != 0
            {
                DestroyWindow(self.notice);
            }
        }
        self.notice = notice.map_or(ptr::null_mut(), |notice| {
            crate::config_ui::notice(self.handle, notice)
        });
    }
    /// Input for a tab this window carries (`tab_drag`); nothing else sees it.
    fn dispatch_carry(&mut self, message: &MSG) -> bool {
        if !self.carry.message(self.handle, message) {
            return false;
        }
        self.input.resolve(&MSG::default(), &self.state.text_input);
        self.mouse = None;
        self.command = None;
        true
    }
    /// Captured caption-button releases belong to `WndProc`, not the tab widget.
    fn caption_pressed(&self) -> bool {
        // SAFETY: Read-only scalar property on this owned window.
        unsafe {
            !windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(
                self.handle,
                w!("V7CaptionPressed"),
            )
            .is_null()
        }
    }
    fn dispatch_strip(&mut self, message: &MSG) -> bool {
        if message.hwnd != self.handle {
            return false;
        }
        if self.caption_pressed() {
            return false;
        }
        let event = if message.message == 0x804a {
            Some(Some(v7_core::bindings::Action::MoveTab(
                if message.wParam == 0 { -1 } else { 1 },
            )))
        } else {
            self.strip.event(self.handle, message)
        };
        let Some(action) = event else {
            return false;
        };
        self.input.resolve(&MSG::default(), &self.state.text_input);
        self.mouse = None;
        if action.is_some() {
            self.state.text_input.clear();
        }
        self.command = action;
        // SAFETY: Focus returns to the live terminal after a strip action.
        if action.is_some() || matches!(message.message, 0x0201..=0x0209) {
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(self.handle);
            }
        }
        true
    }
    fn dispatch_next(&mut self) -> Result<Option<Events>, u32> {
        assert!(!self.handle.is_null());
        if self.state.closed.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let Some(message) = Message::next()? else {
            return Ok(None);
        };
        self.dispatch_message(&message)
    }
    /// Whether a queued message belongs to this window or one of its tools.
    #[must_use]
    pub fn owns_message(&self, message: &Message) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GA_ROOT, GW_OWNER, GetAncestor, GetWindow,
        };
        // SAFETY: Read-only HWND ancestry query on the owning UI thread.
        unsafe {
            let root = GetAncestor(message.0.hwnd, GA_ROOT);
            root == self.handle || GetWindow(root, GW_OWNER) == self.handle
        }
    }
    /// Dispatch a message selected by the application coordinator.
    /// # Errors
    /// Returns a native dispatch failure.
    pub fn dispatch_message(&mut self, message: &Message) -> Result<Option<Events>, u32> {
        let mut dispatch = self.dispatch_begin(message);
        dispatch.deliver(&mut || {});
        self.dispatch_end(dispatch)
    }
    /// Route `message` (as [`Window::dispatch_message`]) up to the point
    /// where Windows takes it: [`Dispatch::deliver`], then
    /// [`Window::dispatch_end`].
    pub fn dispatch_begin(&mut self, message: &Message) -> Dispatch {
        if self.closed() {
            return Dispatch::done(None);
        }
        let mut message = message.0;
        if matches!(message.message, 0x0100 | 0x0102 | 0x8003) {
            crate::desktop::trace_mark(0);
        }
        if self.dispatch_carry(&message) || self.dispatch_find(&message) {
            return Dispatch::done(Some(self.events()));
        }
        let dialog = self.dialog(&message);
        if self.state.closed.load(Ordering::Relaxed) {
            return Dispatch::done(None);
        }
        if dialog || self.focus_route(&mut message) {
            self.input.resolve(&MSG::default(), &self.state.text_input);
            self.mouse = None;
            self.command = (!dialog).then_some(v7_core::bindings::Action::AppMenu);
            return Dispatch::done(Some(self.events()));
        }
        if let Some(step) = self.menu_step(&message) {
            return self.deliver_alone(step);
        }
        if self.dispatch_strip(&message) {
            return Dispatch::done(Some(self.events()));
        }
        if (crate::caption::enabled(self.handle) || crate::caption::legacy())
            && message.message == 0x0104
            && message.wParam == 32
        {
            // Input translation normally consumes WM_SYSCHAR. Preserve the native
            // Alt+Space system-menu gesture before terminal encoding does so.
            return self.deliver_alone(Step::SystemMenu(self.handle));
        }
        let message = translate_message(self.handle, message);
        self.backend_wake = message.hwnd == self.handle && message.message == 0x8001;
        if self.backend_wake {
            self.state.damage.fetch_or(BACKEND_WAKE, Ordering::Relaxed);
        }
        if message.hwnd == self.handle && !crate::caption::pressed(self.handle) {
            self.input.resolve(&message, &self.state.text_input);
            self.mouse = crate::mouse::resolve(&message);
            if let Some(mouse) = &mut self.mouse {
                mouse.y -= i32::try_from(self.strip.top()).unwrap_or(0);
                self.pointer = Some((mouse.x, mouse.y));
            }
            if message.message == 0x02a3 {
                self.pointer = None;
            }
            if matches!(message.message, 0x0200..=0x0208 | 0x02a3 | 0x0215) {
                self.inspector_mouse(&message);
            }
        } else {
            self.input.resolve(&MSG::default(), &self.state.text_input);
            self.mouse = None;
        }
        // Parked until `dispatch_end`, out of reach of a tick meanwhile.
        Dispatch {
            step: Step::Message(message.hwnd, message),
            input: core::mem::take(&mut self.input),
            mouse: self.mouse.take(),
            wake: core::mem::take(&mut self.backend_wake),
        }
    }
    /// A menu the application asked for, or a right-clicked tab's.
    fn menu_step(&mut self, message: &MSG) -> Option<Step> {
        if message.hwnd != self.handle {
            return None;
        }
        match message.message {
            MODAL_MENU => self
                .menu_request
                .borrow_mut()
                .take()
                .map(|request| Step::Menu(self.handle, request)),
            0x8049 if !self.caption_pressed() => self
                .strip
                .tab_menu(self.handle)
                .map(|menu| Step::Tab(self.handle, menu)),
            _ => None,
        }
    }
    /// A delivery that carries no key or pointer input of its own.
    fn deliver_alone(&mut self, step: Step) -> Dispatch {
        self.input.resolve(&MSG::default(), &self.state.text_input);
        self.mouse = None;
        self.command = None;
        Dispatch {
            step,
            ..Dispatch::done(None)
        }
    }
    /// Finish a message after [`Dispatch::deliver`]: its input and events.
    /// None once the window closed.
    /// # Errors
    /// Reserved for native dispatch failures.
    pub fn dispatch_end(&mut self, dispatch: Dispatch) -> Result<Option<Events>, u32> {
        let Dispatch {
            step,
            input,
            mouse,
            wake,
        } = dispatch;
        match step {
            Step::Done(events) => return Ok(events),
            Step::Message(..) => {
                self.input = input;
                self.mouse = mouse;
                self.backend_wake = wake;
            }
            Step::Menu(_, request) => {
                if request.app {
                    self.app_menu_closed();
                }
            }
            Step::SystemMenu(_) | Step::Tab(..) => {}
        }
        if self.state.closed.load(Ordering::Relaxed) {
            return Ok(None);
        }
        self.command = self.queued_command();
        Ok(Some(self.events()))
    }
    /// A pass with no message, for a tick while a modal loop runs: nothing
    /// typed or pointed, a backend wake if the loop dispatched one here.
    pub fn idle(&mut self) -> Events {
        self.input.resolve(&MSG::default(), &self.state.text_input);
        self.mouse = None;
        self.command = None;
        self.backend_wake = self.state.modal_wake.load(Ordering::Relaxed);
        self.events()
    }
    /// Keys for the find bar while it has focus; true when it took the
    /// message. A click in the terminal takes focus back from the bar.
    fn dispatch_find(&mut self, message: &MSG) -> bool {
        let (found, action) = self.find.route(message, &self.menu_bindings.borrow());
        if found {
            self.input.resolve(&MSG::default(), &self.state.text_input);
            self.mouse = None;
            self.command = action;
            return true;
        }
        if message.hwnd == self.handle
            && matches!(message.message, 0x0201 | 0x0204 | 0x0207)
            && self.find.has_focus()
        {
            // SAFETY: Focus moves to this live window on its own thread.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(self.handle);
            }
        }
        false
    }
    #[must_use]
    pub fn closed(&self) -> bool {
        self.state.closed.load(Ordering::Relaxed)
    }
    /// Keyboard navigation for this window's tools and dialogs; true when one
    /// took the message.
    fn dialog(&self, message: &MSG) -> bool {
        crate::app_ui::dialog(self.palette, message)
            || crate::app_ui::dialog(crate::app_ui::about(), message)
            || crate::settings_ui::dialog(self.settings, message)
            || crate::title_ui::dialog(self.title_prompt, message)
            || crate::confirm_ui::dialog(self.confirm.window.get(), message)
            || crate::inspector_ui::dialog(self.inspector, message)
    }
    /// The action a menu, a notice or a tab thumbnail chose during dispatch.
    fn queued_command(&self) -> Option<v7_core::bindings::Action> {
        let command = self.state.config_command.swap(0, Ordering::Relaxed);
        crate::config_ui::COMMANDS
            .iter()
            .find(|(id, _, _)| u32::try_from(*id) == Ok(command))
            .map(|(_, a, _)| *a)
            .or_else(|| crate::app_ui::action(command))
            .or_else(|| tab_command(command))
            .or_else(|| self.proxy_command())
            .or_else(|| self.find.take_command())
    }
    /// A clicked or closed tab thumbnail, as a tab action.
    fn proxy_command(&self) -> Option<v7_core::bindings::Action> {
        let (id, kind) = self.state.proxy.take()?;
        let index = self.taskbar_tabs.index(u64::try_from(id).ok()?)?;
        match kind {
            crate::taskbar_tabs::ACTIVATE => Some(v7_core::bindings::Action::GotoTab(
                u16::try_from(index + 1).ok()?,
            )),
            crate::taskbar_tabs::CLOSE => Some(v7_core::bindings::Action::CloseIndex(
                u16::try_from(index).ok()?,
            )),
            _ => None,
        }
    }
    /// While the ☰ holds keyboard focus: a click returns focus to the terminal;
    /// keys follow `app_focus::key`. True when the key opens the menu.
    fn focus_route(&self, message: &mut MSG) -> bool {
        if !crate::app_focus::focused(self.handle) {
            return false;
        }
        if message.hwnd == self.handle
            && matches!(
                message.message,
                0x0201 | 0x0204 | 0x0207 | 0x00a1 | 0x00a4 | 0x00a7
            )
        {
            crate::app_focus::release(self.handle);
            return false;
        }
        if message.hwnd == self.handle || !(0x0100..=0x0109).contains(&message.message) {
            return false;
        }
        let route = crate::app_focus::key(self.handle, message.message, message.wParam);
        if route.is_none() {
            message.hwnd = self.handle;
        }
        route == Some(true)
    }
}
fn translate_message(window: HWND, mut message: MSG) -> MSG {
    // Queued text keeps its position. The window procedure forwards sent text.
    if message.hwnd == window {
        message.message = match message.message {
            WM_UNICHAR if message.wParam != 0xffff => crate::input::COMMITTED_SCALAR,
            WM_IME_CHAR => WM_CHAR,
            kind => kind,
        };
    }
    // SAFETY: The caller retrieved this message on the owning UI thread.
    unsafe { TranslateMessage(&raw const message) };
    message
}
/// One thread-queue message, routed once by the application.
pub struct Message(MSG);
impl core::fmt::Debug for Message {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("Message").field(&self.0.message).finish()
    }
}
impl Message {
    /// # Errors
    /// Returns a native message retrieval failure.
    pub fn next() -> Result<Option<Self>, u32> {
        let mut message = MSG::default();
        // SAFETY: Writable stack MSG on this UI thread.
        match unsafe { GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) } {
            -1 => Err(5),
            0 => Ok(None),
            _ => Ok(Some(Self(message))),
        }
    }
    pub(crate) fn raw(&self) -> &MSG {
        &self.0
    }
    pub fn dispatch(&self) {
        // SAFETY: Retrieved message is dispatched exactly once on its UI thread.
        unsafe {
            TranslateMessage(&raw const self.0);
            DispatchMessageW(&raw const self.0);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Drop runs on the creating thread, before state is released.
        // DestroyWindow also destroys owned Settings/Inspector/notice windows.
        unsafe {
            // Thumbnails go first, so the window's own button returns cleanly.
            self.taskbar_tabs.clear();
            if !self.state.closed.load(Ordering::Relaxed) {
                DestroyWindow(self.handle);
            }
        }
    }
}

#[allow(clippy::too_many_lines)] // Ordered routing ahead of the per-chrome handlers.
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 supplies a valid window and message arguments. The paint struct
    // is initialized by BeginPaint and passed back unchanged to EndPaint.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CREATESTRUCTW, GWLP_USERDATA, GetWindowLongPtrW, SetWindowLongPtrW, WM_NCCREATE,
            WM_NCDESTROY,
        };
        if message == WM_NCCREATE {
            let create = &*(long as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            crate::dpi::non_client_scaling(window);
            crate::dpi::init(window);
        }
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *const WindowState;
        if data.is_null() {
            return DefWindowProcW(window, message, word, long);
        }
        // The new DPI applies to the whole of WM_DPICHANGED, chrome included.
        if message == crate::dpi::WM_DPICHANGED {
            crate::dpi::set(
                window,
                u16::try_from(word & 0xffff).unwrap_or(crate::dpi::BASE),
            );
        }
        // Everything this message draws or measures is at this window's DPI.
        let _dpi = crate::dpi::Scope::enter(window);
        if message == 0x0215 {
            (*data).capture_lost.store(true, Ordering::Relaxed);
        }
        if message == 0x0084 && probing(window) {
            return -1; // HTTRANSPARENT: WindowFromPoint looks below.
        }
        if message == WM_NCCREATE
            && (*data).custom_frame.load(Ordering::Relaxed)
            && !crate::caption::high_contrast()
        {
            windows_sys::Win32::UI::WindowsAndMessaging::SetPropW(
                window,
                w!("V7Caption"),
                1_usize as _,
            );
            crate::caption::frame(window);
        }
        // Windows 10+ caption: the hidden "Application menu" button (app_focus)
        // asks its parent to erase into its own off-screen buffer whenever it
        // takes focus (Alt, or the menu closing back to the ☰). The class brush
        // is white, and that buffer reaches client row 0, the exposed DWM frame
        // line the strip leaves to the parent. Only the parent's own DC erases.
        if message == 0x0014
            && crate::caption::enabled(window)
            && windows_sys::Win32::Graphics::Gdi::WindowFromDC(word as _) != window
        {
            return 1;
        }
        if crate::caption::legacy() {
            // The strip DIB and terminal child paint the complete client
            // (`erase`); nonclient frame painting belongs entirely to Windows.
            if message == 0x0014 {
                return erase(&*data, window, word as HDC);
            }
            if (*data).quick.on.get() && matches!(message, 0x0006 | 0x0086) {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, 0x804b, 0, 0);
            }
        }
        // The quick terminal has no caption for the Windows 7 chrome.
        if crate::caption::legacy() && !(*data).quick.on.get() {
            if let Some(result) = crate::title7::message(window, message, word, long) {
                return result;
            }
            if let Some(result) = crate::glass::message(window, message, word, long) {
                return result;
            }
            if matches!(message, 0x0006 | 0x0086) {
                // Activation changes the strip's focused/unfocused chrome.
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, 0x804b, 0, 0);
            }
            if matches!(message, 0x031a | 0x031e | 0x0015) {
                let height = u32::try_from(windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(
                    window,
                    w!("V7TabHeight"),
                ) as usize)
                .unwrap_or(0);
                crate::glass::refresh(window, height);
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, 0x804b, 0, 0);
            }
            if message == 0x0084 {
                let native = DefWindowProcW(window, message, word, long);
                if native == 1 {
                    return crate::glass::hit(window, long);
                }
                return native;
            }
        }
        if let Some(result) = crate::caption::message(window, message, word, long) {
            return result;
        }
        // The owning Box outlives the HWND, including its final callbacks.
        let state = &*data;
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            return DefWindowProcW(window, message, word, long);
        }
        let result = window_message(state, window, message, word, long);
        if crate::modal::wakes(message, word, &[2, 3, WAKE_TIMER, PROGRESS_TIMER]) {
            // A modal loop dispatched this wake: the application's tick reads
            // and presents now, as its own loop would (`modal`).
            let wake = message == 0x8001;
            state.modal_wake.store(wake, Ordering::Relaxed);
            crate::modal::nested(window as usize, message);
            state.modal_wake.store(false, Ordering::Relaxed);
        }
        result
    }
}

#[allow(clippy::too_many_lines)] // Native message routing is one bounded match.
unsafe fn window_message(
    state: &WindowState,
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    // SAFETY: Called only by WndProc with its live HWND and owned state.
    unsafe {
        if let Some(result) = crate::menu_ui::menu_message(message, word, long) {
            return result;
        }
        if state.quick.on.get() {
            match message {
                WM_TIMER if word == crate::quick::TIMER => {
                    // Without composition the band a step uncovers needs a
                    // frame now; DWM keeps the whole window.
                    if crate::quick::step(window, &state.quick) && !crate::aero7::composited() {
                        state.damage.fetch_or(EXPOSED, Ordering::Relaxed);
                    }
                    return 0;
                }
                0x0006 => crate::quick::activated(window, &state.quick, word, long),
                // WM_DISPLAYCHANGE, and WM_SETTINGCHANGE for SPI_SETWORKAREA.
                0x007e => crate::quick::displays_changed(window, &state.quick),
                0x001a if word == 0x002f => crate::quick::displays_changed(window, &state.quick),
                _ => {}
            }
        }
        if message == 0x0003 || message == WM_SIZE {
            crate::config_ui::follow(window); // Keep the notice pinned (WM_MOVE, WM_SIZE).
            crate::toast::follow(window);
        }
        // Minimizing (SC_MINIMIZE, or the first position change of a window
        // already marked iconic): it is still shown, so record it for tab
        // previews. A minimized window has nothing to copy or measure.
        if ((message == 0x0112 && word & 0xfff0 == 0xf020)
            || (message == 0x0046
                && windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(window) != 0
                && !state.minimized.load(Ordering::Relaxed)))
            && let Ok(mut restored) = state.restored.try_borrow_mut()
            && restored.is_none()
        {
            let strip =
                windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(window, w!("V7TabHeight"))
                    as usize;
            let top = u32::try_from(strip).unwrap_or(0) + crate::aero7::band(window);
            *restored = Some(crate::taskbar_tabs::restored(window, top));
        }
        if message == 0x001a {
            crate::theme::setting_changed(word, long);
            crate::environment::setting_changed(long);
        }
        if message == crate::theme::changed_message() {
            // The tab strip takes the new theme at its next update.
            state
                .damage
                .fetch_or(CLIENT_RESIZE | EXPOSED, Ordering::Relaxed);
            return 0;
        }
        if message == 0x001a && state.custom_frame.load(Ordering::Relaxed) {
            let enabled = !crate::caption::high_contrast();
            if enabled != crate::caption::enabled(window) {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    RemovePropW, SetPropW, SetWindowPos,
                };
                if enabled {
                    SetPropW(window, w!("V7Caption"), 1_usize as _);
                    crate::caption::frame(window);
                } else {
                    RemovePropW(window, w!("V7Caption"));
                }
                SetWindowPos(window, ptr::null_mut(), 0, 0, 0, 0, 0x37);
                state
                    .damage
                    .fetch_or(CLIENT_RESIZE | EXPOSED, Ordering::Relaxed);
            }
        }
        match message {
            // Alt alone: keyboard focus on the ☰, as on a menu bar. Native
            // menu mode remains where no ☰ is shown.
            0x0112 if word & 0xfff0 == 0xf100 && long == 0 && crate::app_focus::toggle(window) => 0,
            // F10 belongs to the key bindings (v7_focus_app_menu when bound) or
            // the terminal; it never starts native menu mode.
            0x0104 | 0x0105 if word == 0x79 => 0,
            // The release of the Alt that chose a split in the ▾ dropdown.
            0x0105 if word == 0x12 && crate::menu_ui::take_alt_release() => 0,
            0x0112
                if crate::config_ui::COMMANDS
                    .iter()
                    .any(|(id, _, _)| *id == word & 0xfff0) =>
            {
                state
                    .config_command
                    .store(u32::try_from(word & 0xfff0).unwrap_or(0), Ordering::Relaxed);
                0
            }
            0x0111
                if v7_core::command_ids::routed(word)
                    || (0x2000..=0x2080).contains(&(word & 0xffff))
                    || word == 0x3000
                    || word == TAB_TITLE_COMMAND =>
            {
                state
                    .config_command
                    .store(u32::try_from(word & 0xffff).unwrap_or(0), Ordering::Relaxed);
                windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(window);
                0
            }
            crate::dpi::WM_DPICHANGED => dpi_changed(state, window, long),
            crate::dpi::DIAG_CHANGE if crate::dpi::diagnostic() => {
                crate::dpi::fake_change(window, u16::try_from(word).unwrap_or(0));
                0
            }
            // WM_CLOSE (the close box, Alt+F4, the taskbar) is Close Window,
            // which confirm-close-surface may ask about first.
            0x0010 if !state.smoke.load(Ordering::Relaxed) => {
                state.config_command.store(
                    v7_core::command_ids::command(v7_core::bindings::Action::CloseWindow)
                        .and_then(|id| u32::try_from(id).ok())
                        .unwrap_or(0),
                    Ordering::Relaxed,
                );
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, WM_WAKE, 0, 0);
                0
            }
            // WM_QUERYENDSESSION, WM_ENDSESSION (`window-save-state`).
            0x0011 => crate::session_end::query(window),
            0x0016 => {
                crate::session_end::end(word != 0);
                0
            }
            WM_PAINT => {
                #[cfg(feature = "crash-test")]
                crate::crash::test::paint();
                paint_damage(state, window)
            }
            0x0014 => erase(state, window, word as HDC),
            WM_SIZE => {
                let minimized = word == SIZE_MINIMIZED as usize;
                if !minimized && let Ok(mut record) = state.restored.try_borrow_mut() {
                    *record = None;
                }
                let restored = state.minimized.swap(minimized, Ordering::Relaxed) && !minimized;
                state.damage.fetch_or(
                    CLIENT_RESIZE | if restored { EXPOSED } else { 0 },
                    Ordering::Relaxed,
                );
                DefWindowProcW(window, message, word, long)
            }
            WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION => {
                if message == WM_IME_STARTCOMPOSITION {
                    place_ime(state, window);
                }
                state
                    .text_input
                    .composition(message == WM_IME_STARTCOMPOSITION);
                DefWindowProcW(window, message, word, long)
            }
            WM_IME_CHAR => {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    window, WM_CHAR, word, long,
                );
                0
            }
            WM_UNICHAR if word == 0xffff => 1,
            WM_UNICHAR => {
                // SendMessage can call WndProc outside the queue. Forward the
                // whole scalar to the same input path as queued keyboard input.
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    window,
                    crate::input::COMMITTED_SCALAR,
                    word,
                    long,
                );
                0
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                state.text_input.composition(false);
                state.damage.fetch_or(FOCUS, Ordering::Relaxed);
                if message == WM_SETFOCUS {
                    place_caret(state, window, false);
                } else if state.caret_size.take().is_some() {
                    windows_sys::Win32::UI::WindowsAndMessaging::DestroyCaret();
                }
                DefWindowProcW(window, message, word, long)
            }
            // WM_WINDOWPOSCHANGED on Windows 7 without composition: what this
            // window uncovered of our other title bars repaints whole.
            0x0047 if crate::caption::legacy() && !crate::aero7::composited() => {
                let mut now = windows_sys::Win32::Foundation::RECT::default();
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window, &raw mut now);
                let rect = [now.left, now.top, now.right, now.bottom];
                // SWP_HIDEWINDOW: a hidden (or closing) window uncovers it all.
                let hidden = (*(long
                    as *const windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPOS))
                    .flags
                    & 0x80
                    != 0;
                if let Some([left, top, right, bottom]) = state.placed.replace(Some(rect))
                    && (hidden || (left, top) != (now.left, now.top))
                {
                    let old = windows_sys::Win32::Foundation::RECT {
                        left,
                        top,
                        right,
                        bottom,
                    };
                    crate::tab_drag::scrub_under(window, old);
                }
                DefWindowProcW(window, message, word, long)
            }
            // WM_SIZING under `window-step-resize`: whole cells only.
            0x0214
                if crate::placement::sizing(
                    window,
                    word,
                    long as *mut windows_sys::Win32::Foundation::RECT,
                ) =>
            {
                1
            }
            // WM_MOVING: a one-tab window's title-bar move may become a tab drag.
            0x0216 => {
                crate::tab_drag::moving(window, &state.merge);
                DefWindowProcW(window, message, word, long)
            }
            // Only a resize holds layout and frames back until it ends; a
            // move keeps drawing what arrives (`modal`).
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
                state.sizing.store(false, Ordering::Relaxed);
                0
            }
            0x0214 => {
                state.sizing.store(true, Ordering::Relaxed);
                DefWindowProcW(window, message, word, long)
            }
            WM_DWMCOMPOSITIONCHANGED => {
                state
                    .damage
                    .fetch_or(COMPOSITION | EXPOSED, Ordering::Relaxed);
                0
            }
            0x8005 => {
                state.damage.fetch_or(EXPOSED, Ordering::Relaxed);
                0
            }
            WM_WAKE => 0,
            0x8004 => {
                crate::desktop::trace_arm();
                0
            }
            0x8002 => {
                state.damage.fetch_or(DIAGNOSTIC, Ordering::Relaxed);
                0
            }
            0x8003 => {
                state.damage.fetch_or(SURFACE, Ordering::Relaxed);
                0
            }
            crate::config_ui::WM_NOTICE_HIDDEN => {
                state.damage.fetch_or(NOTICE_HIDDEN, Ordering::Relaxed);
                0
            }
            crate::taskbar_tabs::WM_ICONIC => {
                state.damage.fetch_or(ICONIC, Ordering::Relaxed);
                0
            }
            crate::taskbar_tabs::WM_PROXY => {
                state.proxy.set(Some((word, long)));
                0
            }
            WM_TIMER if word == crate::taskbar_tabs::REFRESH_TIMER => {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(window, word);
                state.damage.fetch_or(ICONIC, Ordering::Relaxed);
                0
            }
            WM_TIMER if word == crate::taskbar_tabs::IDLE_TIMER => {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(window, word);
                state.damage.fetch_or(ICONIC_IDLE, Ordering::Relaxed);
                0
            }
            WM_TIMER if word == REVEAL_TIMER => {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(window, REVEAL_TIMER);
                if state.cloaked.swap(false, Ordering::Relaxed) {
                    crate::caption::cloak(window, false);
                }
                0
            }
            WM_TIMER if word == WAKE_TIMER => {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(window, WAKE_TIMER);
                0
            }
            WM_TIMER if word == CARET_TIMER => {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(window, CARET_TIMER);
                place_caret(state, window, true);
                0
            }
            WM_TIMER if word == 1 && state.smoke.load(Ordering::Relaxed) => {
                DestroyWindow(window);
                0
            }
            WM_DESTROY => {
                crate::drop_target::revoke(window);
                state.tray.withdraw(window, None);
                state.tray.close_sound(window);
                state.closed.store(true, Ordering::Relaxed);
                0
            }
            crate::notify::WM_TRAY => {
                state.tray.message(window, long);
                0
            }
            // Files from Explorer on an elevated window (`drop_target`).
            0x0233 => {
                crate::drop_target::dropped_files(
                    window,
                    word as windows_sys::Win32::UI::Shell::HDROP,
                );
                0
            }
            WM_TIMER if word == crate::notify::EXPIRE_TIMER => {
                state.tray.expire(window);
                0
            }
            WM_TIMER if word == crate::notify::QUEUE_TIMER => {
                state.tray.queue_timeout(window);
                0
            }
            _ if message == crate::notify::taskbar_created_message() => {
                state.tray.taskbar_created(window);
                0
            }
            _ if message == crate::taskbar_tabs::taskbar_created_message() => {
                state.damage.fetch_or(TASKBAR_CREATED, Ordering::Relaxed);
                0
            }
            _ => DefWindowProcW(window, message, word, long),
        }
    }
}

/// Move this thread's caret (created hidden, never shown) and the IME windows
/// to `state.caret` while `window` has keyboard focus. Without them the Win+.
/// emoji panel opens at a screen corner and its search text at (0,0).
///
/// `moved`: the cursor moved while focused. The Win10 emoji panel reads the
/// position through the TSF bridge for IMM windows (CUAS) only when the
/// window's input context gains focus, so later opens would reuse the first
/// position. Re-associating the same context announces the move; it is
/// skipped during a composition, which it would cancel.
unsafe fn place_caret(state: &WindowState, window: HWND, moved: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateCaret, SetCaretPos};
    let Some([left, top, right, bottom]) = state.caret.get() else {
        return;
    };
    // SAFETY: Caret and focus state belong to this window's thread.
    unsafe {
        if windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() != window {
            return;
        }
        let size = (right - left, bottom - top);
        if state.caret_size.get() != Some(size) {
            // Replaces any previous caret of this thread; a new caret is hidden.
            if CreateCaret(window, ptr::null_mut(), size.0, size.1) == 0 {
                return;
            }
            state.caret_size.set(Some(size));
        }
        SetCaretPos(left, top);
        place_ime(state, window);
        if moved && !state.text_input.composing() {
            use windows_sys::Win32::UI::Input::Ime::ImmAssociateContext;
            let context = ImmAssociateContext(window, ptr::null_mut());
            if !context.is_null() {
                ImmAssociateContext(window, context);
            }
        }
    }
}

/// Point the IME composition window at the cursor cell and keep candidate
/// lists clear of it (IMM32, present on Windows 7).
unsafe fn place_ime(state: &WindowState, window: HWND) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::Input::Ime::{
        CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext,
        ImmSetCandidateWindow, ImmSetCompositionWindow,
    };
    let Some([left, top, right, bottom]) = state.caret.get() else {
        return;
    };
    // SAFETY: The context is released on this thread before returning.
    unsafe {
        let context = ImmGetContext(window);
        if context.is_null() {
            return;
        }
        let area = RECT {
            left,
            top,
            right,
            bottom,
        };
        let composition = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT { x: left, y: top },
            rcArea: area,
        };
        let candidate = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x: left, y: bottom },
            rcArea: area,
        };
        ImmSetCompositionWindow(context, &raw const composition);
        ImmSetCandidateWindow(context, &raw const candidate);
        ImmReleaseContext(window, context);
    }
}

/// `WM_DPICHANGED`: record the new DPI, take the rectangle Windows suggests
/// (the same logical size on the new monitor) and have the app measure its
/// fonts, cells and chrome again (`Events::dpi_changed`).
/// `window_proc` has recorded the DPI already.
unsafe fn dpi_changed(state: &WindowState, window: HWND, long: LPARAM) -> LRESULT {
    state
        .damage
        .fetch_or(DPI_CHANGED | CLIENT_RESIZE | EXPOSED, Ordering::Relaxed);
    // The quick terminal keeps the place and size it chose for its monitor
    // at this DPI (ADR 0021).
    if long != 0 && !state.quick.on.get() {
        // SAFETY: WM_DPICHANGED carries the suggested RECT for this call.
        let rect = unsafe { *(long as *const windows_sys::Win32::Foundation::RECT) };
        // SAFETY: Moves this thread's live window; WM_SIZE follows.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                window,
                ptr::null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                0x0014, // SWP_NOZORDER | SWP_NOACTIVATE
            );
        }
    }
    0
}

/// The quick terminal now shows on a monitor at `dpi` but Windows sent no
/// `WM_DPICHANGED` (it was hidden): record it as one, without moving it.
pub(crate) fn quick_dpi(window: HWND, dpi: u16) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWLP_USERDATA, GetWindowLongPtrW};
    if crate::dpi::of(window) == dpi {
        return;
    }
    crate::dpi::set(window, dpi);
    // SAFETY: Our window's state pointer, set at WM_NCCREATE and live while
    // the window is; only atomics are touched.
    unsafe {
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *const WindowState;
        if let Some(state) = data.as_ref() {
            state
                .damage
                .fetch_or(DPI_CHANGED | CLIENT_RESIZE | EXPOSED, Ordering::Relaxed);
        }
    }
}
/// `0x00RRGGBB` order for GDI: COLORREF is `0x00BBGGRR`.
fn colorref([red, green, blue]: v7_core::colors::Rgb) -> u32 {
    u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16
}
/// `WM_ERASEBKGND`: the client in the theme background, never the white a
/// class brush would show before the first frame or while a resize waits
/// for the next one. Windows 7's strip and terminal paint the whole client
/// once presented, so it erases only the terminal rows, and only until then
/// (an erase during its native resize would flicker under them).
unsafe fn erase(state: &WindowState, window: HWND, dc: HDC) -> LRESULT {
    // SAFETY: WndProc supplies the live HWND and the DC of its erase request.
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{
            BLACK_BRUSH, DC_BRUSH, FillRect, GetStockObject, SetDCBrushColor,
        };
        let mut client = windows_sys::Win32::Foundation::RECT::default();
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(window, &raw mut client);
        if crate::caption::legacy() {
            if state.presented.load(Ordering::Relaxed) {
                return 1;
            }
            // The Aero band (glass) and the strip paint themselves.
            let strip =
                windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(window, w!("V7TabHeight"))
                    as usize;
            client.top = i32::try_from(strip).unwrap_or(0)
                + i32::try_from(crate::aero7::band(window)).unwrap_or(0);
        } else if crate::caption::enabled(window) {
            // The exposed DWM border row stays black (`paint_damage`).
            let border = windows_sys::Win32::Foundation::RECT {
                bottom: client.top + 1,
                ..client
            };
            FillRect(dc, &raw const border, GetStockObject(BLACK_BRUSH) as HBRUSH);
            client.top += 1;
        }
        SetDCBrushColor(dc, state.background.load(Ordering::Relaxed));
        FillRect(dc, &raw const client, GetStockObject(DC_BRUSH) as HBRUSH);
    }
    1
}
unsafe fn paint_damage(state: &WindowState, window: HWND) -> LRESULT {
    // SAFETY: WndProc supplies the live HWND; BeginPaint initializes the struct.
    unsafe {
        let mut paint: PAINTSTRUCT = core::mem::zeroed();
        let dc = BeginPaint(window, &raw mut paint);
        if crate::caption::legacy() {
            crate::aero7::paint(window, dc);
            crate::glass::repaint(window, dc);
        }
        if crate::caption::enabled(window) && paint.rcPaint.top == 0 {
            use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, FillRect, GetStockObject};
            let mut top = paint.rcPaint;
            top.bottom = top.bottom.min(1);
            FillRect(dc, &raw const top, GetStockObject(BLACK_BRUSH) as HBRUSH);
        }
        EndPaint(window, &raw const paint);
        // The legacy terminal child repaints its own invalid region synchronously.
        // Counting the parent's region as well would present the same exposure twice.
        if !crate::caption::legacy()
            && paint.rcPaint.right > paint.rcPaint.left
            && paint.rcPaint.bottom > paint.rcPaint.top
        {
            state.damage.fetch_or(EXPOSED, Ordering::Relaxed);
        }
    }
    0
}

/// Exercise actual HWND ownership on both guest versions in --smoke.
pub(crate) fn smoke_check() -> Result<(), u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PeekMessageW, SendMessageW, WM_QUIT};
    let background = v7_core::colors::Colors::default().background;
    let first = Window::open(false, background)?;
    let second = Window::open(false, background)?;
    let _ = first.events();
    let _ = second.events();
    // SAFETY: Both windows belong to this thread and remain alive throughout.
    unsafe {
        SendMessageW(first.handle, 0x8003, 0, 0);
        SendMessageW(first.handle, WM_ENTERSIZEMOVE, 0, 0);
        assert!(first.events().surface());
        assert!(!second.events().surface());
        // A move is not a resize; the first WM_SIZING makes one.
        assert!(!first.sizing());
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(first.handle, &raw mut rect);
        SendMessageW(first.handle, 0x0214, 8, (&raw mut rect) as isize);
        assert!(first.sizing());
        assert!(!second.sizing());
        DestroyWindow(first.handle);
        assert!(first.state.closed.load(Ordering::Relaxed));
        assert!(!second.state.closed.load(Ordering::Relaxed));
        let mut message = MSG::default();
        assert_eq!(
            PeekMessageW(&raw mut message, ptr::null_mut(), WM_QUIT, WM_QUIT, 0),
            0
        );
    }
    // Drop destroys the second HWND before freeing its callback state.
    Ok(())
}

/// The system DPI (`dpi::system`): Windows 7's for every window, the
/// primary monitor's at sign-in later. Per-window code uses `dpi::of`.
#[must_use]
pub fn system_dpi() -> u16 {
    crate::dpi::system()
}

/// The tab menu's "Change Title…": Ghostty's `prompt_tab_title` for the
/// tab it opened on, which its right-click made active.
pub(crate) const TAB_TITLE_COMMAND: usize = 0x3001;
fn tab_command(command: u32) -> Option<v7_core::bindings::Action> {
    use v7_core::bindings::Action;
    if command == 0x3000 {
        return Some(Action::NewTab);
    }
    if usize::try_from(command) == Ok(TAB_TITLE_COMMAND) {
        return Some(Action::PromptTitle(v7_core::manual_title::TitleTarget::Tab));
    }
    if !(0x2000..0x2080).contains(&command) {
        return None;
    }
    let index = u16::try_from((command - 0x2000) / 2).ok()?;
    Some(if command.is_multiple_of(2) {
        Action::GotoTab(index + 1)
    } else {
        Action::CloseIndex(index)
    })
}

/// Whether `window` has `WS_EX_TOPMOST`.
fn topmost(window: HWND) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_TOPMOST,
    };
    // SAFETY: Style read of our live top-level HWND.
    unsafe {
        GetWindowLongPtrW(window, GWL_EXSTYLE) & isize::try_from(WS_EX_TOPMOST).unwrap_or(0) != 0
    }
}
/// Whether `window`, or a window it owns, has the foreground.
fn foreground(window: HWND) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GA_ROOTOWNER, GetAncestor, GetForegroundWindow,
    };
    // SAFETY: Read-only window queries; a null foreground window has no ancestor.
    unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) == window }
}
/// Make `window` topmost or not, without moving or activating it.
fn set_topmost(window: HWND, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    // SAFETY: Z-order change of our live top-level HWND.
    unsafe {
        SetWindowPos(
            window,
            if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Window-state actions: `toggle_maximize`, `toggle_fullscreen`,
/// `toggle_window_float_on_top` and focusing for `goto_window`.
impl Window {
    pub fn toggle_maximize(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsZoomed, SW_MAXIMIZE, SW_RESTORE, ShowWindow,
        };
        if self.is_fullscreen() || self.state.quick.on.get() {
            return;
        }
        // SAFETY: Live top-level HWND owned by this Window.
        unsafe {
            let show = if IsZoomed(self.handle) != 0 {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            };
            ShowWindow(self.handle, show);
        }
    }
    #[must_use]
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen.get().is_some()
    }
    /// The quick terminal's controls; None for any other window (ADR 0021).
    #[must_use]
    pub fn quick(&self) -> Option<crate::quick::Quick<'_>> {
        self.state.quick.on.get().then_some(crate::quick::Quick {
            window: self.handle,
            state: &self.state.quick,
        })
    }
    /// Fill the monitor without the frame, or restore the frame and the
    /// previous placement (maximized or not).
    /// # Errors
    /// Returns a Win32 error from the placement or monitor query.
    pub fn toggle_fullscreen(&self) -> Result<(), u32> {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, GetWindowPlacement, HWND_TOP, SWP_FRAMECHANGED,
            SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
            SetWindowPlacement, SetWindowPos, WINDOWPLACEMENT,
        };
        let frame = isize::try_from(WS_OVERLAPPEDWINDOW).unwrap_or(0);
        // SAFETY: Live top-level HWND; outputs are writable and sized.
        unsafe {
            if let Some(Restore(style, placement)) = self.fullscreen.take() {
                SetWindowLongPtrW(self.handle, GWL_STYLE, style);
                SetWindowPlacement(self.handle, &raw const placement);
                SetWindowPos(
                    self.handle,
                    ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                );
                return Ok(());
            }
            let style = GetWindowLongPtrW(self.handle, GWL_STYLE);
            let mut placement = WINDOWPLACEMENT {
                length: u32::try_from(core::mem::size_of::<WINDOWPLACEMENT>()).unwrap_or(0),
                ..WINDOWPLACEMENT::default()
            };
            let mut monitor = MONITORINFO {
                cbSize: u32::try_from(core::mem::size_of::<MONITORINFO>()).unwrap_or(0),
                ..MONITORINFO::default()
            };
            if GetWindowPlacement(self.handle, &raw mut placement) == 0
                || GetMonitorInfoW(
                    MonitorFromWindow(self.handle, MONITOR_DEFAULTTONEAREST),
                    &raw mut monitor,
                ) == 0
            {
                return Err(GetLastError());
            }
            self.fullscreen.set(Some(Restore(style, placement)));
            SetWindowLongPtrW(self.handle, GWL_STYLE, style & !frame);
            let area = monitor.rcMonitor;
            SetWindowPos(
                self.handle,
                HWND_TOP,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        }
        Ok(())
    }
    /// Keep the window above others, or stop doing so. Windows 7 refuses it
    /// while another program has the foreground; it then applies once the
    /// window has the foreground (`v7_core::float_on_top`).
    pub fn toggle_float_on_top(&self) {
        let mut float = self.state.float.get();
        let on = float.toggle(topmost(self.handle));
        set_topmost(self.handle, on);
        float.applied(on, topmost(self.handle), foreground(self.handle));
        self.state.float.set(float);
    }
    /// A refused float-on-top toggle, applied when the window gains the foreground.
    fn pending_float(&self) {
        let mut float = self.state.float.get();
        if float.pending().is_none() {
            return;
        }
        let now = foreground(self.handle);
        if let Some(on) = float.tick(now) {
            set_topmost(self.handle, on);
            float.applied(on, topmost(self.handle), now);
        }
        self.state.float.set(float);
    }
    /// Bring the window to the front with keyboard focus, restoring it if
    /// minimized.
    /// Show a command-finish notification for `surface` (Ghostty's
    /// `notify` action); `focused`: it has the focus, so it expires soon.
    pub fn notify(&self, surface: u64, title: &str, body: &str, focused: bool) {
        self.state
            .tray
            .show(self.handle, surface, title, body, focused);
    }
    /// `surface` got the focus or closed: withdraw its notifications.
    pub fn withdraw_notification(&self, surface: u64) {
        self.state.tray.withdraw(self.handle, Some(surface));
    }
    /// Withdraw the notifications of surfaces that left this window (closed
    /// or moved to another); `live` says which are still here.
    pub fn retain_notifications(&self, live: impl Fn(u64) -> bool) {
        if self.state.tray.any() {
            self.state.tray.withdraw_if(self.handle, live);
        }
    }
    /// The surface whose notification the user clicked since the last call.
    #[must_use]
    pub fn notification_clicked(&self) -> Option<u64> {
        self.state.tray.take_clicked()
    }
    /// The bell's `audio`: play `bell-audio-path` (resolved; a leading `?`
    /// marks it optional) at `volume` thousandths.
    pub fn bell_audio(&self, path: &str, volume: u32) {
        self.state.tray.play(self.handle, path, volume);
    }
    /// The bell's `attention`: flash the taskbar button while inactive.
    pub fn attention(&self) {
        crate::notify::attention(self.handle);
    }
    pub fn activate(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
        };
        // A hidden quick terminal slides in (a notification click).
        if let Some(quick) = self.quick() {
            quick.show_configured();
        }
        // SAFETY: Live top-level HWND owned by this Window.
        unsafe {
            if IsIconic(self.handle) != 0 {
                ShowWindow(self.handle, SW_RESTORE);
            }
            SetForegroundWindow(self.handle);
        }
    }
}
