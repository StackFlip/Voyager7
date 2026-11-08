//! Replaceable client-area tab strip. Native controls supply system colors and feedback.
use alloc::{string::String, vec::Vec};
use core::ptr;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CreateWindowExW, DestroyWindow, SendMessageW, WS_CHILD, WS_VISIBLE,
    },
};
#[derive(Debug, Default)]
pub(crate) struct Strip {
    controls: Vec<HWND>,
    model: Vec<(String, bool)>,
    width: u32,
    pub height: u32,
}
impl Strip {
    pub fn update(&mut self, owner: HWND, tabs: &[(String, bool)], mode: &str, width: u32) {
        let height = if mode == "always" || (mode == "auto" && tabs.len() >= 2) {
            u32::from(crate::system_dpi()) * 28 / 96
        } else {
            0
        };
        if self.model == tabs && self.width == width && self.height == height {
            return;
        }
        // SAFETY: Controls are children of the live owner, used only on its UI thread.
        unsafe {
            for child in self.controls.drain(..) {
                DestroyWindow(child);
            }
        }
        self.model = tabs.to_vec();
        self.width = width;
        self.height = height;
        if height == 0 {
            return;
        }
        let count = i32::try_from(tabs.len()).unwrap_or(1);
        let width = i32::try_from(width).unwrap_or(800);
        let height = i32::try_from(height).unwrap_or(28);
        let tab_width = ((width - height) / count).clamp(height + 12, height * 8);
        for (i, (title, active)) in tabs.iter().enumerate() {
            let i = i32::try_from(i).unwrap_or(0);
            let label = if *active {
                alloc::format!("● {title}")
            } else {
                title.clone()
            };
            self.button(
                owner,
                &label,
                (i * tab_width, tab_width - height, height),
                0x2000 + i * 2,
            );
            self.button(
                owner,
                "×",
                (i * tab_width + tab_width - height, height, height),
                0x2001 + i * 2,
            );
        }
        self.button(owner, "+", (count * tab_width, height, height), 0x3000);
    }
    fn button(&mut self, owner: HWND, text: &str, rect: (i32, i32, i32), id: i32) {
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: Strings live through creation. The HWND owns the copied label.
        unsafe {
            let control = CreateWindowExW(
                0,
                windows_sys::w!("BUTTON"),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                rect.0,
                0,
                rect.1,
                rect.2,
                owner,
                id as _,
                ptr::null_mut(),
                ptr::null(),
            );
            SendMessageW(
                control,
                0x30,
                windows_sys::Win32::Graphics::Gdi::GetStockObject(17) as usize,
                1,
            );
            if text.first() == Some(&0x25cf) {
                SendMessageW(control, 0xf3, 1, 0);
            }
            self.controls.push(control);
        }
    }
    pub fn command(&self, hwnd: HWND, middle: bool) -> Option<v7_core::bindings::Action> {
        let index = self.controls.iter().position(|h| *h == hwnd)?;
        if index == self.controls.len().checked_sub(1)? {
            return Some(v7_core::bindings::Action::NewTab);
        }
        if middle || index % 2 == 1 {
            Some(v7_core::bindings::Action::CloseIndex(
                u16::try_from(index / 2).ok()?,
            ))
        } else {
            Some(v7_core::bindings::Action::GotoTab(
                u16::try_from(index / 2 + 1).ok()?,
            ))
        }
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
