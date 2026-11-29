//! The program progress bar along the top of the terminal (OSC 9;4), as in
//! Ghostty: a thin child window over the render surface's top padding.
//!
//! It is drawn with GDI rather than in the terminal frame: a bounce step
//! repaints a strip two pixels tall instead of presenting the whole swap
//! chain, which on Windows 7 (no dirty-rectangle present, often WARP) costs
//! a full-surface copy per frame. The surface clips its siblings, so its
//! presents never cover the bar. The bar ignores the mouse: clicks pass to
//! the terminal below.
// Bounded physical pixel geometry.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use core::ptr;
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, EndPaint, PAINTSTRUCT, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, GetWindowLongPtrW, HWND_TOP, RegisterClassW, SW_HIDE,
            SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
            WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
        },
    },
    w,
};

/// What the bar shows, in surface pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressBar {
    pub color: [u8; 3],
    /// The terminal background, around the filled span.
    pub background: [u8; 3],
    pub x: u32,
    pub width: u32,
    pub thickness: u32,
}

/// The bar window of one terminal window and what it last showed.
#[derive(Debug, Default)]
pub(crate) struct Bar {
    window: HWND,
    /// Shown bar and its placement: surface top and width.
    shown: Option<(ProgressBar, u32, u32)>,
}
impl Bar {
    /// Show `bar` over the surface at `top`, `width` pixels wide, or hide it.
    pub fn update(&mut self, owner: HWND, bar: Option<ProgressBar>, top: u32, width: u32) {
        let next = bar.map(|b| (b, top, width));
        if self.shown == next {
            return;
        }
        let Some(bar) = bar else {
            self.shown = None;
            if !self.window.is_null() {
                // SAFETY: The bar is our live child, on this thread.
                unsafe {
                    ShowWindow(self.window, SW_HIDE);
                }
            }
            return;
        };
        if self.window.is_null() {
            self.window = create(owner);
            if self.window.is_null() {
                return;
            }
        }
        let placed = self.shown.is_some_and(|(_, t, w)| (t, w) == (top, width));
        self.shown = next;
        // SAFETY: The bar is our live child; the packed words are plain data
        // read back by its own WM_PAINT on this thread.
        unsafe {
            SetWindowLongPtrW(self.window, 0, pack(bar).0 as isize);
            SetWindowLongPtrW(self.window, 8, pack(bar).1 as isize);
            if !placed {
                SetWindowPos(
                    self.window,
                    HWND_TOP,
                    0,
                    top as i32,
                    width as i32,
                    bar.thickness as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            RedrawWindow(
                self.window,
                ptr::null(),
                ptr::null_mut(),
                RDW_INVALIDATE | RDW_UPDATENOW,
            );
        }
    }
}

impl Bar {
    /// Keep a shown bar on the surface's top edge after the surface moved.
    pub fn follow(&mut self, owner: HWND, top: u32, width: u32) {
        if let Some((bar, _, _)) = self.shown {
            self.update(owner, Some(bar), top, width);
        }
    }
}

/// Two window words: colours and thickness, then span.
fn pack(bar: ProgressBar) -> (u64, u64) {
    let rgb = |c: [u8; 3]| u64::from(c[0]) | u64::from(c[1]) << 8 | u64::from(c[2]) << 16;
    (
        rgb(bar.color) | rgb(bar.background) << 24 | u64::from(bar.thickness.min(255)) << 48,
        u64::from(bar.x) | u64::from(bar.width) << 32,
    )
}

fn create(owner: HWND) -> HWND {
    // SAFETY: Registration and creation on the owner's UI thread; the class
    // reserves the two words the bar stores.
    unsafe {
        let class = w!("Voyager7ProgressBar");
        let definition = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: class,
            cbWndExtra: 16,
            ..core::mem::zeroed()
        };
        // A second registration fails harmlessly with the class already present.
        RegisterClassW(&raw const definition);
        CreateWindowExW(
            0,
            class,
            w!("Progress"),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            1,
            1,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        )
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: Win32 supplies the live bar; painting uses only its own words.
    unsafe {
        match message {
            // HTTRANSPARENT: the terminal below takes the pointer.
            WM_NCHITTEST => -1,
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = core::mem::zeroed();
                let dc = BeginPaint(window, &raw mut paint);
                let first = GetWindowLongPtrW(window, 0) as u64;
                let span = GetWindowLongPtrW(window, 8) as u64;
                let color = (first & 0x00ff_ffff) as u32;
                let background = ((first >> 24) & 0x00ff_ffff) as u32;
                let height = ((first >> 48) & 0xff) as i32;
                let (x, width) = ((span & 0xffff_ffff) as i32, (span >> 32) as i32);
                let mut client = RECT::default();
                windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(window, &raw mut client);
                let band = |left: i32, right: i32| RECT {
                    left,
                    top: 0,
                    right,
                    bottom: height.max(client.bottom),
                };
                let end = x.saturating_add(width).min(client.right);
                crate::look::fill(dc, &band(0, x), background);
                crate::look::fill(dc, &band(x, end), color);
                crate::look::fill(dc, &band(end, client.right), background);
                EndPaint(window, &raw const paint);
                0
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}
