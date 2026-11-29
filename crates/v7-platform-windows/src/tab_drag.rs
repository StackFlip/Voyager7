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
            cursor = LoadCursorW(ole, 3 as _);
            COPY.store(cursor, Ordering::Relaxed);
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
        let Some(grab) = self.grab.filter(|_| self.parked != parked) else {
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
        let Some(grab) = self.grab else {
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
