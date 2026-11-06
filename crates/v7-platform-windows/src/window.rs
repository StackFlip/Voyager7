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

pub(crate) fn run(smoke: bool) -> u32 {
    // SAFETY: Class strings are static; the callback follows the Win32 ABI. Window
    // ownership and message dispatch stay on this thread for the entire lifetime.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        if instance.is_null() {
            return 1;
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
            return 2;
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
            return 3;
        }
        ShowWindow(window, SW_SHOW);
        UpdateWindow(window);
        if smoke && SetTimer(window, 1, 50, None) == 0 {
            DestroyWindow(window);
            return 4;
        }
        message_loop(window)
    }
}

unsafe fn message_loop(window: HWND) -> u32 {
    // SAFETY: MSG is a plain Win32 output struct and the window is live on this thread.
    unsafe {
        let mut message: MSG = core::mem::zeroed();
        loop {
            assert!(!window.is_null());
            match GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) {
                -1 => return 5,
                0 => return 0,
                _ => {
                    TranslateMessage(&raw const message);
                    DispatchMessageW(&raw const message);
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
