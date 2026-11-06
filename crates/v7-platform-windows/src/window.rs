use core::ptr;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_WINDOW, EndPaint, HBRUSH, PAINTSTRUCT, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SW_SHOW, SetTimer, ShowWindow,
    TranslateMessage, WM_DESTROY, WM_PAINT, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows_sys::core::w;

#[derive(Debug)]
pub struct Window {
    handle: HWND,
    input: crate::input::Input,
    backend_wake: bool,
}
impl Window {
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

    /// Current physical client size; minimized windows return zero dimensions.
    /// # Errors
    /// Returns a Win32 query failure.
    pub fn client_size(&self) -> Result<(u32, u32), u32> {
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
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
            u32::try_from(rect.bottom).map_err(|_| 8_u32)?,
        ))
    }
    /// Whether this window owns keyboard focus.
    #[must_use]
    pub fn focused(&self) -> bool {
        // SAFETY: GetFocus reads this thread's window state.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == self.handle }
    }
    /// Set the initial client area to the physical grid dimensions.
    /// # Errors
    /// Returns the Win32 failure stage or an invalid size.
    pub fn set_client_size(&self, width: u32, height: u32) -> Result<(), u32> {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AdjustWindowRect, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
        };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: i32::try_from(width).map_err(|_| 6_u32)?,
            bottom: i32::try_from(height).map_err(|_| 6_u32)?,
        };
        // SAFETY: RECT is initialized; this thread owns the live HWND.
        unsafe {
            if AdjustWindowRect(&raw mut rect, WS_OVERLAPPEDWINDOW, 0) == 0 {
                return Err(6);
            }
            if SetWindowPos(
                self.handle,
                ptr::null_mut(),
                0,
                0,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOMOVE | SWP_NOZORDER,
            ) == 0
            {
                return Err(7);
            }
        }
        Ok(())
    }
    /// # Errors
    /// Returns the failed window setup stage.
    pub fn open(smoke: bool) -> Result<Self, u32> {
        // SAFETY: Class strings are static; the callback follows the Win32 ABI. Window
        // ownership and message dispatch stay on this thread for the entire lifetime.
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            if instance.is_null() {
                return Err(1);
            }
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: w!("Voyager7Window"),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
                ..core::mem::zeroed()
            };
            if RegisterClassW(&raw const class) == 0 {
                return Err(2);
            }
            let window = CreateWindowExW(
                0,
                class.lpszClassName,
                w!("Voyager7"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                800,
                600,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if window.is_null() {
                return Err(3);
            }
            ShowWindow(window, SW_SHOW);
            UpdateWindow(window);
            if smoke && SetTimer(window, 1, 50, None) == 0 {
                DestroyWindow(window);
                return Err(4);
            }
            Ok(Self {
                handle: window,
                input: crate::input::Input::default(),
                backend_wake: false,
            })
        }
    }

    /// Dispatch one message; None signals that the application loop has finished.
    /// # Errors
    /// Returns an error when `GetMessage` fails.
    /// # Panics
    /// Panics if the owned window handle has been corrupted.
    pub fn dispatch(&mut self) -> Result<bool, u32> {
        assert!(!self.handle.is_null());
        // SAFETY: The window and message dispatch remain on their creating thread.
        unsafe {
            let mut message: MSG = core::mem::zeroed();
            match GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) {
                -1 => Err(5),
                0 => Ok(false),
                _ => {
                    TranslateMessage(&raw const message);
                    self.backend_wake = message.message == 0x8001;
                    self.input.resolve(&message);
                    DispatchMessageW(&raw const message);
                    Ok(true)
                }
            }
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 supplies a valid window and message arguments. The paint struct
    // is initialized by BeginPaint and passed back unchanged to EndPaint.
    unsafe {
        match message {
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = core::mem::zeroed();
                BeginPaint(window, &raw mut paint);
                EndPaint(window, &raw const paint);
                0
            }
            WM_TIMER => {
                DestroyWindow(window);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, message, word, long),
        }
    }
}

/// System DPI using only APIs present on Windows 7; no per-monitor DPI import.
#[must_use]
pub fn system_dpi() -> u16 {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC};
    // SAFETY: The desktop DC is released on this thread after the synchronous query.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        if dc.is_null() {
            return 96;
        }
        let dpi = GetDeviceCaps(dc, 90);
        ReleaseDC(ptr::null_mut(), dc);
        u16::try_from(dpi)
            .ok()
            .filter(|dpi| (48..=384).contains(dpi))
            .unwrap_or(96)
    }
}
