//! Ghostty's resize overlay (the GTK `ResizeOverlay`): a surface's grid size,
//! "80 x 24", in a small rounded label over the surface after its size
//! changed, hidden again `resize-overlay-duration` later.
//!
//! Each label is a child window over the render surface, as the progress
//! and find bars are: the surface clips its siblings, so terminal frames
//! never cover it. It ignores the mouse and never takes focus. Its own
//! one-shot timer hides it, so nothing runs while it is idle. It has the
//! Command Palette's colours (light on Windows 7, the terminal's on Windows
//! 10 and later, system colours in Classic and High Contrast), the message
//! font, and GTK's padding (4 by 8 px), radius (6 px) and hairline border.
// Bounded physical pixel geometry.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use crate::app_ui::{Ink, px};
use crate::look::{self, wide};
use alloc::vec::Vec;
use core::{
    ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, DT_CENTER, EndPaint, PAINTSTRUCT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, GetWindowTextW,
            HWND_TOP, IsWindowVisible, KillTimer, RegisterClassW, SW_HIDE, SWP_NOACTIVATE,
            SWP_SHOWWINDOW, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
            WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
        },
    },
    w,
};

/// One surface's label: its pane in client pixels (left, top, right,
/// bottom), its text, its alignment in the pane (0 start, 1 centre, 2 end,
/// across then down) and how long it stays.
#[derive(Clone, Copy, Debug)]
pub struct ResizeLabel<'a> {
    pub pane: [i32; 4],
    pub text: &'a str,
    pub align: (u8, u8),
    pub duration_ms: u32,
}
/// A window's labels, by surface; hidden ones are reused.
#[derive(Debug, Default)]
pub(crate) struct Labels {
    /// The tab whose surfaces the labels belong to.
    tab: u64,
    windows: Vec<(u64, HWND)>,
}
/// The longest label text drawn: a link preview's target, cut beyond this.
const TEXT_UNITS: usize = 1024;
/// The label font at each DPI in use (ADR 0020): a window on another
/// monitor draws its labels at its own scale. Kept for the process.
static FONTS: [(AtomicU32, AtomicPtr<core::ffi::c_void>); 4] = [
    (AtomicU32::new(0), AtomicPtr::new(ptr::null_mut())),
    (AtomicU32::new(0), AtomicPtr::new(ptr::null_mut())),
    (AtomicU32::new(0), AtomicPtr::new(ptr::null_mut())),
    (AtomicU32::new(0), AtomicPtr::new(ptr::null_mut())),
];
/// The label font at `crate::dpi::current()`.
fn font() -> windows_sys::Win32::Graphics::Gdi::HFONT {
    let dpi = u32::from(crate::dpi::current());
    if let Some((_, font)) = FONTS.iter().find(|(d, _)| d.load(Ordering::Relaxed) == dpi) {
        return font.load(Ordering::Relaxed);
    }
    let font = look::scaled_font(100, false);
    // A free slot, else the last one (its font stays alive for the windows
    // still using it).
    let slot = FONTS
        .iter()
        .find(|(d, _)| d.load(Ordering::Relaxed) == 0)
        .unwrap_or(&FONTS[3]);
    slot.1.store(font, Ordering::Relaxed);
    slot.0.store(dpi, Ordering::Relaxed);
    font
}

impl Labels {
    /// Show `label` for surface `id`, replacing what it showed.
    pub fn show(&mut self, owner: HWND, id: u64, label: &ResizeLabel<'_>, ink: Ink) {
        // SAFETY: Visibility query on this thread's own children.
        let hidden = |w: &HWND| unsafe { IsWindowVisible(*w) } == 0;
        let reused = self
            .windows
            .iter()
            .position(|(s, _)| *s == id)
            .or_else(|| self.windows.iter().position(|(_, w)| hidden(w)));
        let window = if let Some(slot) = reused.and_then(|i| self.windows.get_mut(i)) {
            slot.0 = id;
            slot.1
        } else {
            let window = create(owner);
            if window.is_null() {
                return;
            }
            self.windows.push((id, window));
            window
        };
        let font = font();
        let scheme = crate::app_ui::scheme(crate::app_ui::kind(owner, false), ink);
        let under = ink.map_or(scheme.surface, |(back, _)| look::rgb(back));
        let (text_width, line) = look::Look::extent(font, label.text);
        let [left, top, right, bottom] = label.pane;
        // A long link preview is cut with an ellipsis to fit its pane.
        let width = (text_width + px(16)).min((right - left - px(8)).max(px(24)));
        let height = line + px(8);
        let x = v7_core::resize_overlay::Position::place(left, right - left, width, label.align.0);
        let y = v7_core::resize_overlay::Position::place(top, bottom - top, height, label.align.1);
        let text = wide(label.text);
        // SAFETY: The label is our live child on this thread; the packed
        // words are plain data read back by its own WM_PAINT.
        unsafe {
            SetWindowLongPtrW(
                window,
                0,
                (u64::from(scheme.surface) | u64::from(scheme.border) << 32) as isize,
            );
            SetWindowLongPtrW(
                window,
                8,
                (u64::from(scheme.text) | u64::from(under) << 32) as isize,
            );
            SetWindowTextW(window, text.as_ptr());
            SetWindowPos(
                window,
                HWND_TOP,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, ptr::null(), 0);
            // A new timer with the same id replaces the running one.
            SetTimer(window, 1, label.duration_ms.max(1), None);
        }
    }
    /// Labels belong to `tab`'s surfaces; another tab hides them all.
    pub fn tab(&mut self, tab: u64) {
        if self.tab != tab {
            self.tab = tab;
            self.hide();
        }
    }
    /// Hide every label.
    pub fn hide(&self) {
        for (_, window) in &self.windows {
            // SAFETY: Our live children on this thread.
            unsafe {
                KillTimer(*window, 1);
                ShowWindow(*window, SW_HIDE);
            }
        }
    }
}

fn create(owner: HWND) -> HWND {
    // SAFETY: Registration and creation on the owner's UI thread; the class
    // reserves the two words the label stores.
    unsafe {
        let class = w!("Voyager7ResizeOverlay");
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
            w!(""),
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
    // SAFETY: Win32 supplies the live label; painting uses only its own
    // words and text.
    unsafe {
        match message {
            // HTTRANSPARENT: the terminal below takes the pointer.
            WM_NCHITTEST => -1,
            WM_ERASEBKGND => 1,
            WM_TIMER => {
                KillTimer(window, 1);
                ShowWindow(window, SW_HIDE);
                0
            }
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = core::mem::zeroed();
                let dc = BeginPaint(window, &raw mut paint);
                let [first, second] = [0, 8].map(|i| GetWindowLongPtrW(window, i) as u64);
                let mut units = [0_u16; TEXT_UNITS];
                let count =
                    GetWindowTextW(window, units.as_mut_ptr(), TEXT_UNITS as i32).max(0) as usize;
                let text =
                    alloc::string::String::from_utf16_lossy(units.get(..count).unwrap_or_default());
                let mut client = RECT::default();
                GetClientRect(window, &raw mut client);
                let k = crate::app_ui::scale();
                look::rounded(
                    dc,
                    &client,
                    6.0 * k,
                    (second >> 32) as u32,
                    [first as u32; 2],
                    (first >> 32) as u32,
                    k.max(1.0),
                );
                look::text(
                    dc,
                    font(),
                    second as u32,
                    &client,
                    &text,
                    look::LINE | DT_CENTER,
                );
                EndPaint(window, &raw const paint);
                0
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}
