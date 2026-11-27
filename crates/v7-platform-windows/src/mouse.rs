//! Queued client mouse input. Capture keeps drags alive outside the client.
use windows_sys::Win32::UI::WindowsAndMessaging::MSG;
#[derive(Debug, Clone, Copy)]
pub struct Mouse {
    pub x: i32,
    pub y: i32,
    pub action: u32,
    pub button: u32,
    pub pressed: bool,
    pub mods: u16,
    pub wheel: i32,
    pub time: u32,
}
pub fn resolve(message: &MSG) -> Option<Mouse> {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture},
        WindowsAndMessaging::{
            WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
            WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
        },
    };
    let (action, button) = match message.message {
        WM_LBUTTONDOWN => (0, 1),
        WM_LBUTTONUP => (1, 1),
        WM_RBUTTONDOWN => (0, 2),
        WM_RBUTTONUP => (1, 2),
        WM_MBUTTONDOWN => (0, 3),
        WM_MBUTTONUP => (1, 3),
        WM_MOUSEMOVE => (
            2,
            if message.wParam & 1 != 0 {
                1
            } else if message.wParam & 2 != 0 {
                2
            } else if message.wParam & 16 != 0 {
                3
            } else {
                0
            },
        ),
        WM_MOUSEWHEEL => (0, 0),
        _ => return None,
    };
    let bytes = message.lParam.to_le_bytes();
    let mut point = windows_sys::Win32::Foundation::POINT {
        x: i32::from(i16::from_le_bytes([bytes[0], bytes[1]])),
        y: i32::from(i16::from_le_bytes([bytes[2], bytes[3]])),
    };
    let wheel = message.message == WM_MOUSEWHEEL;
    // SAFETY: The message belongs to our live window; capture and key state are UI-thread APIs.
    let mods = unsafe {
        if wheel {
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(message.hwnd, &raw mut point);
        }
        if action == 0 && !wheel {
            SetCapture(message.hwnd);
        }
        if action == 1 && message.wParam & 0x13 == 0 {
            ReleaseCapture();
        }
        // Shift and Ctrl as the message carries them (MK_SHIFT, MK_CONTROL).
        u16::from(message.wParam & 4 != 0)
            | (u16::from(message.wParam & 8 != 0) << 1)
            | (u16::from(GetKeyState(0x12) < 0) << 2)
    };
    let word = message.wParam.to_le_bytes();
    Some(Mouse {
        x: point.x,
        y: point.y,
        action,
        button,
        mods,
        pressed: message.wParam & 0x13 != 0,
        wheel: if wheel {
            i32::from(i16::from_le_bytes([word[2], word[3]]))
        } else {
            0
        },
        time: message.time,
    })
}

/// System multi-click interval in milliseconds.
#[must_use]
pub fn double_click_time() -> u32 {
    // SAFETY: Read-only Windows 7 system setting query.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() }
}
