//! Where a terminal window goes: Ghostty's `window-position-x`/`-y` and
//! `window-width`/`-height` clamped to a monitor, the placement saved
//! window state keeps (`window-save-state`), `window-decoration = none`,
//! and `window-step-resize`'s whole-cell sizing.
use core::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetPropW, GetWindowPlacement, GetWindowRect, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SWP_NOACTIVATE,
    SWP_NOZORDER, SetPropW, SetWindowPlacement, SetWindowPos, WINDOWPLACEMENT,
};
use windows_sys::core::w;

/// `window-decoration = none` for windows opened from now on.
static UNDECORATED: AtomicBool = AtomicBool::new(false);

/// Open later windows without a title bar or borders (`none`), or with
/// them.
pub fn decorate(decorated: bool) {
    UNDECORATED.store(!decorated, Ordering::Relaxed);
}
/// Whether windows open without decorations.
pub(crate) fn undecorated() -> bool {
    UNDECORATED.load(Ordering::Relaxed)
}
/// The window styles of a new terminal window.
pub(crate) fn style() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WS_CLIPCHILDREN, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU,
    };
    if undecorated() {
        // No caption and no sizing border; the taskbar button and Alt+Space
        // still minimize, maximize, move and close it.
        WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPCHILDREN
    } else {
        WS_OVERLAPPEDWINDOW
    }
}

/// A window's restored rectangle (screen pixels) and whether it was
/// maximized, as `GetWindowPlacement` keeps them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub rect: [i32; 4],
    pub maximized: bool,
}

/// The work area of the monitor nearest `rect`.
fn work_area(rect: &RECT) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: u32::try_from(core::mem::size_of::<MONITORINFO>()).ok()?,
        ..MONITORINFO::default()
    };
    // SAFETY: The monitor handle comes from the system; info is sized.
    unsafe {
        let monitor = MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() || GetMonitorInfoW(monitor, &raw mut info) == 0 {
            return None;
        }
    }
    Some(info.rcWork)
}
/// `rect` moved, then shrunk if it must be, onto its nearest monitor's
/// work area (Ghostty: sizes larger than the screen are clamped; invalid
/// positions go to the nearest valid one).
#[must_use]
pub fn clamped(rect: [i32; 4], area: [i32; 4]) -> [i32; 4] {
    let [left, top, right, bottom] = rect;
    let [area_left, area_top, area_right, area_bottom] = area;
    let width = (right - left).clamp(1, (area_right - area_left).max(1));
    let height = (bottom - top).clamp(1, (area_bottom - area_top).max(1));
    let x = left.clamp(area_left, area_right - width);
    let y = top.clamp(area_top, area_bottom - height);
    [x, y, x + width, y + height]
}
fn set_rect(window: HWND, rect: [i32; 4]) {
    let [left, top, right, bottom] = rect;
    // SAFETY: Moves a live top-level window owned by this thread.
    unsafe {
        SetWindowPos(
            window,
            core::ptr::null_mut(),
            left,
            top,
            right - left,
            bottom - top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

impl crate::Window {
    /// Put a new window at `position` (its top-left, relative to the
    /// primary monitor's), or leave it where Windows put it, and keep it on
    /// a monitor: a window larger than the work area shrinks to fit.
    pub fn place(&self, position: Option<(i32, i32)>) {
        let window = self.handle();
        let mut rect = RECT::default();
        // SAFETY: Reads the live window's rectangle.
        if unsafe { GetWindowRect(window, &raw mut rect) } == 0 {
            return;
        }
        if let Some((x, y)) = position {
            rect = RECT {
                left: x,
                top: y,
                right: x + (rect.right - rect.left),
                bottom: y + (rect.bottom - rect.top),
            };
        }
        let Some(area) = work_area(&rect) else {
            return;
        };
        let wanted = [rect.left, rect.top, rect.right, rect.bottom];
        let placed = clamped(wanted, [area.left, area.top, area.right, area.bottom]);
        if position.is_some() || placed != wanted {
            set_rect(window, placed);
        }
    }
    /// The window's restored rectangle and maximized state.
    #[must_use]
    pub fn placement(&self) -> Option<Placement> {
        let mut placement = WINDOWPLACEMENT {
            length: u32::try_from(core::mem::size_of::<WINDOWPLACEMENT>()).ok()?,
            ..WINDOWPLACEMENT::default()
        };
        // SAFETY: The placement is sized and writable; the HWND is live.
        if unsafe { GetWindowPlacement(self.handle(), &raw mut placement) } == 0 {
            return None;
        }
        let r = placement.rcNormalPosition;
        Some(Placement {
            rect: [r.left, r.top, r.right, r.bottom],
            maximized: placement.showCmd == u32::try_from(SW_SHOWMAXIMIZED).unwrap_or(3)
                || placement.flags & 2 != 0,
        })
    }
    /// Give the window a saved placement, kept on a monitor that exists now.
    pub fn restore_placement(&self, saved: Placement) {
        let [left, top, right, bottom] = saved.rect;
        if right <= left || bottom <= top {
            return;
        }
        let rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        let Some(area) = work_area(&rect) else {
            return;
        };
        let [l, t, r, b] = clamped(saved.rect, [area.left, area.top, area.right, area.bottom]);
        let placement = WINDOWPLACEMENT {
            length: u32::try_from(core::mem::size_of::<WINDOWPLACEMENT>()).unwrap_or(44),
            flags: 0,
            showCmd: u32::try_from(if saved.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            })
            .unwrap_or(1),
            rcNormalPosition: RECT {
                left: l,
                top: t,
                right: r,
                bottom: b,
            },
            ..WINDOWPLACEMENT::default()
        };
        // SAFETY: The placement is fully initialized; the HWND is live.
        unsafe {
            SetWindowPlacement(self.handle(), &raw const placement);
        }
    }
    /// `window-step-resize`: sizing snaps the terminal area (the client
    /// below `top` rows) to whole cells of `cell` pixels past `padding`
    /// (horizontal, vertical); None sizes freely.
    pub fn step_resize(&self, step: Option<((u32, u32), (u32, u32))>, top: u32) {
        let pack = |(a, b): (u32, u32)| {
            (usize::try_from(a.min(0xffff)).unwrap_or(0) << 16)
                | usize::try_from(b.min(0xffff)).unwrap_or(0)
        };
        let (cell, padding) = step.map_or((0, 0), |(c, p)| (pack(c), pack(p)));
        // SAFETY: Scalar properties on this thread's live window.
        unsafe {
            SetPropW(self.handle(), w!("V7StepCell"), cell as _);
            SetPropW(self.handle(), w!("V7StepPad"), padding as _);
            SetPropW(
                self.handle(),
                w!("V7StepTop"),
                usize::try_from(top).unwrap_or(0) as _,
            );
        }
    }
}

/// `WM_SIZING` with step resizing on: snap the dragged rectangle so the
/// terminal area (the client below `top`) holds whole cells, moving the
/// dragged edges only.
/// # Safety
/// `rect` must be the message's writable `RECT`.
pub(crate) unsafe fn sizing(window: HWND, edge: usize, rect: *mut RECT) -> bool {
    // SAFETY: Scalar property reads; the caller passes the message's RECT.
    unsafe {
        let half =
            |packed: usize, shift: u32| u32::try_from((packed >> shift) & 0xffff).unwrap_or(0);
        let top = u32::try_from(GetPropW(window, w!("V7StepTop")) as usize).unwrap_or(0);
        let cell = GetPropW(window, w!("V7StepCell")) as usize;
        let padding = GetPropW(window, w!("V7StepPad")) as usize;
        let cell = (half(cell, 16), half(cell, 0));
        if cell.0 == 0 || cell.1 == 0 || rect.is_null() {
            return false;
        }
        let padding = (half(padding, 16), half(padding, 0));
        let mut outer = RECT::default();
        let mut client = RECT::default();
        if GetWindowRect(window, &raw mut outer) == 0
            || windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(window, &raw mut client)
                == 0
        {
            return false;
        }
        // The frame and the strip stay; only the terminal area snaps.
        let chrome_x = (outer.right - outer.left) - (client.right - client.left);
        let chrome_y = (outer.bottom - outer.top) - (client.bottom - client.top)
            + i32::try_from(top).unwrap_or(0);
        let r = &mut *rect;
        let area = (
            u32::try_from((r.right - r.left - chrome_x).max(0)).unwrap_or(0),
            u32::try_from((r.bottom - r.top - chrome_y).max(0)).unwrap_or(0),
        );
        let padding = v7_core::window_config::Padding {
            left: padding.0,
            right: 0,
            top: padding.1,
            bottom: 0,
        };
        let (width, height) = v7_core::window_config::step(area, cell, padding);
        let width = i32::try_from(width).unwrap_or(i32::MAX / 2) + chrome_x;
        let height = i32::try_from(height).unwrap_or(i32::MAX / 2) + chrome_y;
        // WMSZ_LEFT 1, TOPLEFT 4, BOTTOMLEFT 7 move the left edge.
        if matches!(edge, 1 | 4 | 7) {
            r.left = r.right - width;
        } else {
            r.right = r.left + width;
        }
        // WMSZ_TOP 3, TOPLEFT 4, TOPRIGHT 5 move the top edge.
        if matches!(edge, 3..=5) {
            r.top = r.bottom - height;
        } else {
            r.bottom = r.top + height;
        }
        true
    }
}
