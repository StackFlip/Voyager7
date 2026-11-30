//! A tab carried between windows. The window holding it follows the pointer
//! under its own capture (not the modal system move loop), so every other
//! window keeps painting: a strip it hovers opens a slot, and a hidden strip
//! shows. Ctrl makes the drop a copy, with Windows' own drag-copy cursor.
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture},
        WindowsAndMessaging::{
            GetSystemMetrics, GetWindowRect, IDC_ARROW, IsZoomed, LoadCursorW, MSG, SetCursor,
            SetWindowPos, ShowWindow,
        },
    },
};

/// What the carried tab did, in screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    /// The pointer moved; `copy` while Ctrl is held.
    Move { x: i32, y: i32, copy: bool },
    /// The button came up here.
    Drop { x: i32, y: i32, copy: bool },
    /// Esc, or another window took the capture: the window is back.
    Cancel,
}

#[derive(Debug, Default)]
pub(crate) struct State {
    /// The client point under the pointer while carrying.
    grab: Option<(i32, i32)>,
    /// The window's origin and maximized state before the drag.
    start: (i32, i32, bool),
    event: Option<Carry>,
    /// Off screen while the tab hovers a strip, so the opened slot shows.
    parked: bool,
    /// The window's DPI `grab` is measured at: crossing to a monitor at
    /// another scale moves the grab with the tab (ADR 0020).
    dpi: u16,
}

fn copying() -> bool {
    // SAFETY: Scalar key state of this thread, as of the message just read.
    unsafe { GetKeyState(0x11) < 0 }
}

/// Windows' drag cursors: OLE's drag-copy cursor (ole32.dll group cursor 3,
/// the same on Windows 7 and 10), else the arrow.
pub(crate) fn cursor(copy: bool) {
    use core::sync::atomic::{AtomicPtr, Ordering};
    static COPY: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(core::ptr::null_mut());
    // SAFETY: Shared cursor resources; ole32 stays loaded for the process.
    unsafe {
        let mut cursor = if copy {
            COPY.load(Ordering::Relaxed)
        } else {
            core::ptr::null_mut()
        };
        if copy && cursor.is_null() {
            let ole = windows_sys::Win32::System::LibraryLoader::LoadLibraryW(
                windows_sys::core::w!("ole32.dll"),
            );
            if !ole.is_null() {
                cursor = LoadCursorW(ole, 3 as _);
                COPY.store(cursor, Ordering::Relaxed);
            }
        }
        if cursor.is_null() {
            cursor = LoadCursorW(core::ptr::null_mut(), IDC_ARROW);
        }
        SetCursor(cursor);
    }
}

impl State {
    /// Carry `window` with client point `grab` under the pointer until the
    /// button comes up; a maximized window is restored first.
    pub fn start(&mut self, window: HWND, grab: (i32, i32)) {
        self.dpi = crate::dpi::of(window);
        let mut rect = RECT::default();
        // SAFETY: Scalar queries, a restore and a capture of a live window.
        unsafe {
            GetWindowRect(window, &raw mut rect);
            let zoomed = IsZoomed(window) != 0;
            self.start = (rect.left, rect.top, zoomed);
            if zoomed {
                ShowWindow(window, 9); // SW_RESTORE
            }
            let (x, y) = crate::window::cursor();
            crate::window::place_client(window, x - grab.0, y - grab.1);
            // SM_SWAPBUTTON: the physical button behind the logical left one.
            let button = if GetSystemMetrics(23) == 0 { 1 } else { 2 };
            if GetAsyncKeyState(button) >= 0 {
                // Released already: a drop where the pointer is.
                self.event = Some(Carry::Drop {
                    x,
                    y,
                    copy: copying(),
                });
                return;
            }
            SetCapture(window);
        }
        self.grab = Some(grab);
        self.parked = false;
        cursor(copying());
    }
    /// Park the window off screen while its tab hovers another window's
    /// strip (it stays active and keeps the capture), or bring it back
    /// under the pointer.
    pub fn park(&mut self, window: HWND, parked: bool) {
        let Some(grab) = self.grab(window).filter(|_| self.parked != parked) else {
            return;
        };
        self.parked = parked;
        let (x, y) = if parked {
            (-32000, -32000)
        } else {
            let (x, y) = crate::window::cursor();
            (x - grab.0, y - grab.1)
        };
        crate::window::place_client(window, x, y);
    }
    /// The grab at the window's DPI now: a move onto a monitor at another
    /// scale resized the window around the same logical point.
    fn grab(&mut self, window: HWND) -> Option<(i32, i32)> {
        let grab = self.grab?;
        let dpi = crate::dpi::of(window);
        if dpi == self.dpi {
            return Some(grab);
        }
        let scaled = (
            v7_core::dpi::rescale(grab.0, self.dpi, dpi),
            v7_core::dpi::rescale(grab.1, self.dpi, dpi),
        );
        self.dpi = dpi;
        self.grab = Some(scaled);
        Some(scaled)
    }
    /// Stop carrying without an event (the system move loop takes over).
    pub fn release(&mut self) {
        if self.grab.is_some() {
            self.finish();
        }
    }
    fn finish(&mut self) {
        self.grab = None;
        // SAFETY: Releases only this thread's capture.
        unsafe {
            ReleaseCapture();
        }
    }
    /// Put the window back where (and as) the drag found it.
    pub fn back(&self, window: HWND) {
        let (x, y, zoomed) = self.start;
        // SAFETY: Moves a live window of this thread.
        unsafe {
            SetWindowPos(window, core::ptr::null_mut(), x, y, 0, 0, 0x0015);
            if zoomed {
                ShowWindow(window, 3); // SW_MAXIMIZE
            }
        }
    }
    /// Handle a message for the carrying window; false when not carrying.
    /// Other keys and buttons are swallowed while carrying.
    pub fn message(&mut self, window: HWND, message: &MSG) -> bool {
        let Some(grab) = self.grab(window) else {
            return false;
        };
        let (x, y) = (message.pt.x, message.pt.y);
        let copy = copying();
        match message.message {
            0x0200 => {
                if !self.parked {
                    crate::window::place_client(window, x - grab.0, y - grab.1);
                }
                self.event = Some(Carry::Move { x, y, copy });
                cursor(copy);
            }
            0x0202 => {
                self.finish();
                self.event = Some(Carry::Drop { x, y, copy });
            }
            0x0100 if message.wParam == 0x1b => {
                self.finish();
                self.back(window);
                self.event = Some(Carry::Cancel);
            }
            0x0100 | 0x0101 if message.wParam == 0x11 => {
                let (x, y) = crate::window::cursor();
                self.event = Some(Carry::Move { x, y, copy });
                cursor(copy);
            }
            0x0100..=0x0109 | 0x0201..=0x0209 => {}
            _ => return false,
        }
        true
    }
    /// The latest event; `lost` cancels a drag whose capture went elsewhere.
    pub fn take(&mut self, window: HWND, lost: bool) -> Option<Carry> {
        if lost && self.grab.is_some() {
            self.grab = None;
            self.back(window);
            return Some(Carry::Cancel);
        }
        self.event.take()
    }
}

/// Whether a Voyager7 window of this thread other than `moving` has its tabs
/// or title bar under screen `(x, y)`: a tab let go there joins it.
pub(crate) fn zone_below(moving: HWND, x: i32, y: i32) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetPropW, GetWindowThreadProcessId,
    };
    const CLASS: &[u16] = &[
        b'V' as u16,
        b'o' as u16,
        b'y' as u16,
        b'a' as u16,
        b'g' as u16,
        b'e' as u16,
        b'r' as u16,
        b'7' as u16,
        b'W' as u16,
        b'i' as u16,
        b'n' as u16,
        b'd' as u16,
        b'o' as u16,
        b'w' as u16,
    ];
    let below = crate::window::window_through(moving, x, y);
    if below.is_null() || below == moving {
        return false;
    }
    let mut class = [0_u16; 16];
    // SAFETY: Read-only queries of a window on this thread.
    unsafe {
        let length = GetClassNameW(below, class.as_mut_ptr(), 16);
        if GetWindowThreadProcessId(below, core::ptr::null_mut()) != GetCurrentThreadId()
            || class.get(..usize::try_from(length).unwrap_or(0)) != Some(CLASS)
        {
            return false;
        }
        let mut point = POINT { x, y };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(below, &raw mut point);
        let strip = GetPropW(below, windows_sys::w!("V7TabHeight")) as usize;
        point.y < i32::try_from(crate::aero7::band(below) as usize + strip).unwrap_or(0)
    }
}

/// `WM_MOVING` of a title-bar move: a one-tab window whose pointer reaches
/// another window's tabs or title bar leaves the system move loop; the app
/// carries it from there (`Window::take_caption_drag`), so that strip can
/// open the slot while the window is over it.
pub(crate) fn moving(window: HWND, merge: &core::cell::Cell<Option<(i32, i32)>>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetPropW;
    // SAFETY: Scalar property of our live window.
    let tabs = unsafe { GetPropW(window, windows_sys::w!("V7TabCount")) as usize };
    let (x, y) = crate::window::cursor();
    if tabs != 1 || merge.get().is_some() || !zone_below(window, x, y) {
        return;
    }
    let mut point = windows_sys::Win32::Foundation::POINT { x, y };
    // SAFETY: Coordinate conversion; the lost capture ends the move loop.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut point);
        ReleaseCapture();
    }
    merge.set(Some((point.x, point.y)));
}

/// The system move loop for `window` while the button is down (as a
/// title-bar drag: Aero Snap, drag to maximize), client point `grab` under
/// the pointer; returns when it ends.
pub(crate) fn system_move(window: HWND, grab: (i32, i32)) {
    // SAFETY: Scalar queries and a modal move of our live window.
    unsafe {
        let button = if GetSystemMetrics(23) == 0 { 1 } else { 2 };
        if GetAsyncKeyState(button) >= 0 {
            return;
        }
        // The loop measures from the last message's position, so the grab
        // point goes there (round 1, build/fixes/tab-tearoff/NOTES.md).
        let position = windows_sys::Win32::UI::WindowsAndMessaging::GetMessagePos();
        let from = (
            (position.cast_signed() << 16) >> 16,
            position.cast_signed() >> 16,
        );
        if IsZoomed(window) == 0 {
            crate::window::place_client(window, from.0 - grab.0, from.1 - grab.1);
        }
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
            window,
            0x00a1, // WM_NCLBUTTONDOWN on the caption.
            2,
            ((from.0 & 0xffff) | (from.1 << 16)) as isize,
        );
    }
}

fn rect(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: Writes one RECT owned by this frame.
    unsafe {
        GetWindowRect(window, &raw mut rect);
    }
    rect
}

/// After `carrier` (any window of ours) moved off `old` without composition:
/// every other window of this thread whose title band it covered repaints its
/// whole frame (`title7::scrub`), so nothing the move left there stays.
pub(crate) fn scrub_under(carrier: HWND, old: RECT) {
    use windows_sys::Win32::Foundation::{LPARAM, POINT};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, IsWindowVisible};
    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the live (carrier, old) pair below, for this call.
        unsafe {
            let (carrier, old) = &*(data as *const (HWND, RECT));
            if window == *carrier || IsWindowVisible(window) == 0 {
                return 1;
            }
            let frame = rect(window);
            let mut origin = POINT::default();
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &raw mut origin);
            // The title band: the frame's top down to the client's top.
            let band = (
                frame.left,
                frame.top,
                frame.right,
                origin.y.max(frame.top + 1),
            );
            if old.left < band.2 && band.0 < old.right && old.top < band.3 && band.1 < old.bottom {
                crate::title7::scrub(window);
            }
            1
        }
    }
    let data = (carrier, old);
    // SAFETY: The callback only reads `data` during this synchronous call.
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(each),
            (&raw const data) as LPARAM,
        );
    }
}
