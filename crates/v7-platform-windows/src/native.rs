//! Windows' own controls for Settings in the light app UI theme (owner
//! request 2026-11-29: "Settings on Win7 look too Metro"). Text fields and
//! lists keep the system client edge, which the visual style draws (Aero's
//! border with its hover and focus glow on Windows 7, the flat border on
//! Windows 10), Windows' own scroll bars, and list rows selected the way
//! Explorer selects them. With visual styles off (Windows Classic, or
//! `SetWindowTheme(window, "", "")`) the same controls draw the classic 3D
//! look in the system colours, and the rows fall back to the system
//! highlight.
//!
//! The dark theme keeps Voyager7's own drawing (`crate::theme`), since
//! Windows 7 has no dark controls; on Windows 7 its selections take Aero's
//! rounded shape instead of a flat box. A window built for one look
//! rebuilds its controls when the theme switches to the other
//! (`settings_ui`), because a list's scroll bar and a field's edge are fixed
//! when the control is created.
// Native HWND dimensions, pixel geometry and packed colours use Win32 scalar
// types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
use crate::look;
use core::{
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, HDC,
        HFONT, InvalidateRect,
    },
    UI::WindowsAndMessaging::{
        CallWindowProcW, GWLP_WNDPROC, GetPropW, GetWindowLongPtrW, LB_GETITEMRECT, RemovePropW,
        SendMessageW, SetPropW, SetWindowLongPtrW, WM_MOUSEMOVE, WM_NCDESTROY, WS_EX_CLIENTEDGE,
        WS_VSCROLL,
    },
};

/// Windows' own controls are in use: the light theme (High Contrast too).
pub(crate) fn on() -> bool {
    !crate::theme::dark()
}

/// Create a text field, list or drop-down for Settings: in the light theme
/// with the system client edge and, when `scroll`, Windows' scroll bar; in
/// the dark theme with the frame its parent paints and Voyager7's bar.
pub(crate) fn field(
    parent: HWND,
    font: HFONT,
    class: &str,
    style: u32,
    id: i32,
    scroll: bool,
) -> HWND {
    let native = on();
    let combo = class.eq_ignore_ascii_case("COMBOBOX");
    let style = style | if native && scroll { WS_VSCROLL } else { 0 };
    let edge = if native && !combo {
        WS_EX_CLIENTEDGE
    } else {
        0
    };
    let control = look::control(parent, font, class, "", style, edge, id);
    if combo {
        crate::theme::subclass(control);
    } else if !native {
        crate::theme::field(control);
        if scroll {
            crate::scroll::attach(control);
        }
    }
    control
}

/// Make the drop-down `id` of `parent` as tall as the other controls of
/// its row (`height`): Windows sizes a closed drop-down from its entry's
/// height plus its frame (three pixels above and below).
pub(crate) fn fit_combo(parent: HWND, id: i32, height: i32) {
    // SAFETY: CB_SETITEMHEIGHT on a live child of this thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendDlgItemMessageW(
            parent,
            id,
            0x0153,
            usize::MAX,
            (height - 6).max(1) as isize,
        );
    }
}

type SetTheme = unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32;
/// uxtheme's `SetWindowTheme`, resolved once (Vista and later).
fn set_theme() -> Option<SetTheme> {
    static ADDRESS: AtomicUsize = AtomicUsize::new(1);
    let mut address = ADDRESS.load(Ordering::Relaxed);
    if address == 1 {
        // SAFETY: A documented export of the system uxtheme.dll.
        address = unsafe {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let module = LoadLibraryW(windows_sys::core::w!("uxtheme.dll"));
            if module.is_null() {
                0
            } else {
                GetProcAddress(module, c"SetWindowTheme".as_ptr().cast()).map_or(0, |f| f as usize)
            }
        };
        ADDRESS.store(address, Ordering::Relaxed);
    }
    // SAFETY: The slot holds zero or SetWindowTheme's address.
    (address != 0).then(|| unsafe { core::mem::transmute::<usize, SetTheme>(address) })
}
/// Windows Classic's look for `window` only, a check without changing the
/// system theme: its controls and its frame lose their visual style, and
/// DWM stops drawing its frame (`DWMWA_NCRENDERING_POLICY` disabled).
pub(crate) fn classic(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_CHILD, GW_HWNDNEXT, GetWindow, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowPos,
    };
    let Some(set) = set_theme() else {
        return;
    };
    let empty = [0_u16];
    // SAFETY: dwmapi's documented export with a live local; then a bounded
    // walk over this thread's live window and its children.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dwm = LoadLibraryW(windows_sys::core::w!("dwmapi.dll"));
        if !dwm.is_null()
            && let Some(address) = GetProcAddress(dwm, c"DwmSetWindowAttribute".as_ptr().cast())
        {
            let attribute: unsafe extern "system" fn(HWND, u32, *const i32, u32) -> i32 =
                core::mem::transmute(address);
            let disabled = 1_i32; // DWMNCRP_DISABLED
            attribute(window, 2, &raw const disabled, 4);
        }
        set(window, empty.as_ptr(), empty.as_ptr());
        SetWindowPos(
            window,
            ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let mut child = GetWindow(window, GW_CHILD);
        for _ in 0..1024 {
            if child.is_null() {
                break;
            }
            set(child, empty.as_ptr(), empty.as_ptr());
            child = GetWindow(child, GW_HWNDNEXT);
        }
    }
}

/// An opened visual-style class, closed on drop; None without visual styles.
pub(crate) struct Theme(*mut core::ffi::c_void);
impl Theme {
    pub(crate) fn open(window: HWND, class: &str) -> Option<Self> {
        let open = crate::title7::theme().open?;
        let class = look::wide(class);
        // SAFETY: A live window and a terminated class list.
        let handle = unsafe { open(window, class.as_ptr()) };
        (!handle.is_null()).then_some(Self(handle))
    }
    /// `DrawThemeBackground` of `part` in `state` over `rect`.
    pub(crate) fn draw(&self, dc: HDC, part: i32, state: i32, rect: &RECT) -> bool {
        let Some(draw) = crate::title7::theme().background else {
            return false;
        };
        // SAFETY: The theme handle is open and the DC is the caller's.
        unsafe { draw(self.0, dc, part, state, rect, ptr::null()) >= 0 }
    }
}
impl Drop for Theme {
    fn drop(&mut self) {
        if let Some(close) = crate::title7::theme().close {
            // SAFETY: The handle came from OpenThemeData and is closed once.
            unsafe {
                close(self.0);
            }
        }
    }
}

/// Paint the background of an owner-drawn list row and return its text
/// colour: Explorer's selection and hover in the light theme (the system
/// highlight without visual styles or under High Contrast); in the dark
/// theme the palette's, rounded like Aero's on Windows 7.
pub(crate) fn row(
    list: HWND,
    dc: HDC,
    rect: &RECT,
    selected: bool,
    focused: bool,
    hot: bool,
) -> COLORREF {
    let contrast = crate::caption::high_contrast();
    let background = if on() {
        look::system(COLOR_WINDOW)
    } else {
        crate::theme::palette().well
    };
    look::fill(dc, rect, background);
    // The highlight sits a step in from the list's sides (`row_inset`).
    let inset = row_inset();
    let rect = &RECT {
        left: rect.left + inset,
        right: rect.right - inset,
        ..*rect
    };
    if on() {
        if !selected && !hot {
            return look::system(COLOR_WINDOWTEXT);
        }
        // LVP_LISTITEM; LISS_HOT 2, LISS_SELECTED 3, LISS_SELECTEDNOTFOCUS
        // 5, LISS_HOTSELECTED 6.
        let state = match (selected, focused, hot) {
            (true, _, true) => 6,
            (true, true, false) => 3,
            (true, false, false) => 5,
            _ => 2,
        };
        if !contrast
            && let Some(theme) = Theme::open(list, "Explorer::ListView")
            && theme.draw(dc, 1, state, rect)
        {
            return look::system(COLOR_WINDOWTEXT);
        }
        if !selected {
            return look::system(COLOR_WINDOWTEXT);
        }
        if focused || contrast {
            look::fill(dc, rect, look::system(COLOR_HIGHLIGHT));
            return look::system(COLOR_HIGHLIGHTTEXT);
        }
        look::fill(dc, rect, look::system(COLOR_BTNFACE));
        return look::system(COLOR_WINDOWTEXT);
    }
    let p = crate::theme::palette();
    if !selected && !hot {
        return p.text;
    }
    let face = match (selected, focused) {
        (true, true) => p.selection,
        (true, false) => p.selection_idle,
        _ => look::blend(p.selection_idle, p.well, 60),
    };
    if aero_shapes() {
        // Aero's list selection: a rounded, softly lit box with a brighter
        // edge, in the dark palette.
        let inner = *rect;
        let edge = if selected {
            look::blend(p.accent, face, 45)
        } else {
            look::blend(p.thumb, face, 40)
        };
        let top = look::blend(0x00ff_ffff, face, 7);
        look::rounded(
            dc,
            &inner,
            look::space(look::RADIUS) as f32,
            p.well,
            [top, face],
            edge,
            1.0,
        );
    } else {
        look::fill(dc, rect, face);
    }
    p.text
}
/// How far a row's highlight stays from the list's sides: Explorer's small
/// step in the light theme; in the dark theme, with the list's place in its
/// frame (`theme::list_padding`), as far as the first row is from the top.
pub(crate) fn row_inset() -> i32 {
    if on() {
        crate::app_ui::px(2)
    } else {
        look::space(look::TIGHT) + 1 - crate::theme::list_padding().0
    }
}
/// Where a row's text starts and ends: a gap inside its highlight.
pub(crate) fn row_text(rect: &RECT) -> RECT {
    let pad = row_inset() + look::space(look::GAP);
    RECT {
        left: rect.left + pad,
        right: rect.right - pad,
        ..*rect
    }
}
/// The dark theme takes Aero's shapes (rounded selections and buttons)
/// where Windows itself draws them that way: Windows 7.
pub(crate) fn aero_shapes() -> bool {
    crate::caption::build() < 9200
}

/// Paint the frame of a composite list (a column header over a list box):
/// the visual style's list border, else the classic sunken edge. Returns
/// how far inside the frame its children go.
pub(crate) fn frame(window: HWND, dc: HDC, rect: &RECT) -> i32 {
    // EP_EDITBORDER_NOSCROLL (6), EPSN_NORMAL (1): the border Windows draws
    // around a themed list or edit.
    if let Some(theme) = Theme::open(window, "Edit")
        && theme.draw(dc, 6, 1, rect)
    {
        return 1;
    }
    let mut edge = *rect;
    // SAFETY: The DC is the caller's paint DC.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::DrawEdge(
            dc,
            &raw mut edge,
            windows_sys::Win32::Graphics::Gdi::EDGE_SUNKEN,
            windows_sys::Win32::Graphics::Gdi::BF_RECT
                | windows_sys::Win32::Graphics::Gdi::BF_MIDDLE,
        );
    }
    2
}
/// How far inside a composite frame (`frame`) its children go.
pub(crate) fn frame_inset(window: HWND) -> i32 {
    if !on() {
        return 1;
    }
    if Theme::open(window, "Edit").is_some() {
        1
    } else {
        2
    }
}

/// The width of a list's scroll bar: Windows' in the light theme,
/// Voyager7's in the dark one.
pub(crate) fn bar_width() -> i32 {
    if on() {
        // Windows' bar is at the system DPI; the window may be at another.
        // SAFETY: Reading a system metric has no preconditions.
        crate::dpi::from_system(unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                windows_sys::Win32::UI::WindowsAndMessaging::SM_CXVSCROLL,
            )
        })
    } else {
        crate::scroll::width()
    }
}

/// Track the row under the mouse of an owner-drawn list box (`hot`), as
/// Explorer's lists light the row under the pointer.
pub(crate) fn track(list: HWND) {
    // SAFETY: Replaces the procedure of a live control of this thread; the
    // previous one is kept in a property for chaining.
    unsafe {
        if !GetPropW(list, windows_sys::core::w!("V7HotProc")).is_null() {
            return;
        }
        let previous = GetWindowLongPtrW(list, GWLP_WNDPROC);
        SetPropW(
            list,
            windows_sys::core::w!("V7HotProc"),
            previous as *mut core::ffi::c_void,
        );
        SetWindowLongPtrW(
            list,
            GWLP_WNDPROC,
            hot_procedure as *const () as usize as isize,
        );
    }
}
/// The row under the mouse of a tracked list, if any.
pub(crate) fn hot(list: HWND) -> Option<u32> {
    // SAFETY: Read-only scalar property.
    let value = unsafe { GetPropW(list, windows_sys::core::w!("V7Hot")) } as usize;
    value.checked_sub(1).map(|v| v as u32)
}
fn set_hot(list: HWND, row: Option<u32>) {
    let old = hot(list);
    if old == row {
        return;
    }
    // SAFETY: A scalar property and repaints of the live list's rows.
    unsafe {
        SetPropW(
            list,
            windows_sys::core::w!("V7Hot"),
            row.map_or(0, |r| r as usize + 1) as *mut core::ffi::c_void,
        );
        for index in [old, row].into_iter().flatten() {
            let mut rect = RECT::default();
            if SendMessageW(
                list,
                LB_GETITEMRECT,
                index as usize,
                (&raw mut rect) as isize,
            ) != -1
            {
                InvalidateRect(list, &raw const rect, 0);
            }
        }
    }
}
unsafe extern "system" fn hot_procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: The property holds the control's original procedure.
    unsafe {
        let previous = GetPropW(window, windows_sys::core::w!("V7HotProc"));
        let previous: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC =
            core::mem::transmute(previous);
        match message {
            WM_NCDESTROY => {
                SetWindowLongPtrW(
                    window,
                    GWLP_WNDPROC,
                    previous.map_or(0, |p| p as usize as isize),
                );
                RemovePropW(window, windows_sys::core::w!("V7HotProc"));
                RemovePropW(window, windows_sys::core::w!("V7Hot"));
            }
            WM_MOUSEMOVE => {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
                };
                let point = POINT {
                    x: i32::from(long as i16),
                    y: i32::from((long >> 16) as i16),
                };
                // LB_ITEMFROMPOINT: the row in the low word, outside in the high.
                let found = SendMessageW(
                    window,
                    0x01a9,
                    0,
                    (point.x & 0xffff | (point.y & 0xffff) << 16) as isize,
                ) as usize;
                let row = (found >> 16 & 1 == 0).then_some((found & 0xffff) as u32);
                set_hot(window, row);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&raw mut track);
            }
            0x02a3 => set_hot(window, None), // WM_MOUSELEAVE
            _ => {}
        }
        CallWindowProcW(previous, window, message, word, long)
    }
}
