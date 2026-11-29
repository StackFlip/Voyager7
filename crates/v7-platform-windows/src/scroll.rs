//! Voyager7's own vertical scroll bar for list boxes and multi-line edits in
//! its tool windows. Windows 7 has no dark scroll bar and a control's native
//! bar cannot be recoloured, so these controls are created without
//! `WS_VSCROLL` and get this slim sibling bar instead, drawn in the theme's
//! colours on every Windows version. The control keeps its own scrolling
//! (keys, `LB_SETTOPINDEX`, `EM_LINESCROLL`); the bar reads its position
//! from the control, drags and pages it, and takes the wheel for it.
//!
//! `look::positions` gives the bar the right edge of its control's rectangle.
// Native HWND dimensions and pixel geometry use Win32 scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
use alloc::boxed::Box;
use core::{
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT},
    UI::{
        Input::KeyboardAndMouse::{
            ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
        },
        WindowsAndMessaging::{
            CREATESTRUCTW, CallWindowProcW, CreateWindowExW, DefWindowProcW, GWLP_USERDATA,
            GWLP_WNDPROC, GetClientRect, GetParent, GetPropW, GetWindowLongPtrW, IDC_ARROW,
            IsWindow, KillTimer, LoadCursorW, RemovePropW, SendMessageW, SetPropW, SetTimer,
            SetWindowLongPtrW, ShowWindow, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
            WM_SETFONT, WM_SHOWWINDOW, WM_TIMER, WNDCLASSW, WS_CHILD, WS_VISIBLE,
        },
    },
};

/// The bar's width at 96 DPI.
const WIDTH: i32 = 12;
/// Smallest thumb at 96 DPI.
const THUMB_MIN: i32 = 20;
/// Most list items summed for a variable-height list's visible count.
const VARIABLE_ITEMS_MAX: i32 = 4096;
const REPEAT: usize = 1;
/// Guards the control's subclass while the bar queries the control.
static BUSY: AtomicBool = AtomicBool::new(false);

struct Bar {
    target: HWND,
    list: bool,
    /// First visible line, line count, visible lines.
    state: (i32, i32, i32),
    hover: bool,
    /// Drag offset inside the thumb.
    drag: Option<i32>,
    /// Paging toward the cursor while the button is down.
    paging: bool,
    wheel: i32,
    line: i32,
}

pub(crate) fn width() -> i32 {
    crate::app_ui::px(WIDTH)
}
/// The bar attached to `target`, or null.
pub(crate) fn bar(target: HWND) -> HWND {
    // SAFETY: Read-only property of a live window.
    unsafe { GetPropW(target, windows_sys::core::w!("V7Bar")).cast() }
}
/// Give `target` (a list box or multi-line edit without `WS_VSCROLL`) a bar.
pub(crate) fn attach(target: HWND) -> HWND {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    if !bar(target).is_null() {
        return bar(target);
    }
    let list = class_is_list(target);
    let state = Box::new(Bar {
        target,
        list,
        state: (0, 0, 0),
        hover: false,
        drag: None,
        paging: false,
        wheel: 0,
        line: line_height(target),
    });
    // SAFETY: Class registration with static strings; the window takes the
    // boxed state, reclaimed at WM_NCDESTROY.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: windows_sys::core::w!("V7ScrollBar"),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassW(&raw const class);
        let raw = Box::into_raw(state);
        let handle = CreateWindowExW(
            0,
            class.lpszClassName,
            ptr::null(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            1,
            1,
            GetParent(target),
            ptr::null_mut(),
            class.hInstance,
            raw.cast(),
        );
        if handle.is_null() {
            drop(Box::from_raw(raw));
            return ptr::null_mut();
        }
        SetPropW(target, windows_sys::core::w!("V7Bar"), handle.cast());
        let previous = GetWindowLongPtrW(target, GWLP_WNDPROC);
        SetPropW(
            target,
            windows_sys::core::w!("V7BarProc"),
            previous as *mut core::ffi::c_void,
        );
        SetWindowLongPtrW(
            target,
            GWLP_WNDPROC,
            target_procedure as *const () as usize as isize,
        );
        handle
    }
}
fn class_is_list(window: HWND) -> bool {
    let mut buffer = [0_u16; 16];
    // SAFETY: The class name is copied into a live local buffer.
    let length = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(window, buffer.as_mut_ptr(), 16)
    };
    let name = alloc::string::String::from_utf16_lossy(
        buffer
            .get(..usize::try_from(length).unwrap_or(0))
            .unwrap_or_default(),
    );
    name.eq_ignore_ascii_case("ListBox")
}
/// Text height of the control's font.
pub(crate) fn line_height(target: HWND) -> i32 {
    use windows_sys::Win32::Graphics::Gdi::{
        GetDC, GetTextMetricsW, ReleaseDC, SelectObject, TEXTMETRICW,
    };
    // SAFETY: The control's DC is borrowed, restored and released here.
    unsafe {
        let font = SendMessageW(target, 0x0031, 0, 0);
        let dc = GetDC(target);
        let previous = SelectObject(dc, font as _);
        let mut metrics: TEXTMETRICW = core::mem::zeroed();
        GetTextMetricsW(dc, &raw mut metrics);
        SelectObject(dc, previous);
        ReleaseDC(target, dc);
        metrics.tmHeight.max(1)
    }
}
/// First visible line, line count and visible lines of the control.
fn measure(bar: &Bar) -> (i32, i32, i32) {
    use windows_sys::Win32::UI::{
        Controls::{EM_GETFIRSTVISIBLELINE, EM_GETLINECOUNT, EM_GETRECT},
        WindowsAndMessaging::{LB_GETCOUNT, LB_GETITEMHEIGHT, LB_GETTOPINDEX},
    };
    BUSY.store(true, Ordering::Relaxed);
    // SAFETY: Read-only queries of the live control into locals.
    let result = unsafe {
        let mut client = RECT::default();
        GetClientRect(bar.target, &raw mut client);
        let height = client.bottom - client.top;
        if bar.list {
            let first = SendMessageW(bar.target, LB_GETTOPINDEX, 0, 0) as i32;
            let count = SendMessageW(bar.target, LB_GETCOUNT, 0, 0).max(0) as i32;
            let style = GetWindowLongPtrW(
                bar.target,
                windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
            ) as u32;
            let visible = if style & 0x0020 != 0 {
                // LBS_OWNERDRAWVARIABLE: count the rows that fit from the top.
                let mut used = 0;
                let mut rows = 0;
                let mut index = first.max(0);
                while index < count && rows < VARIABLE_ITEMS_MAX {
                    let row = SendMessageW(bar.target, LB_GETITEMHEIGHT, index as usize, 0) as i32;
                    if used + row.max(1) > height {
                        break;
                    }
                    used += row.max(1);
                    rows += 1;
                    index += 1;
                }
                rows.max(1)
            } else {
                let row = SendMessageW(bar.target, LB_GETITEMHEIGHT, 0, 0).max(1) as i32;
                (height / row).max(1)
            };
            (first.max(0), count, visible)
        } else {
            let first = SendMessageW(bar.target, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
            let count = SendMessageW(bar.target, EM_GETLINECOUNT, 0, 0) as i32;
            let mut area = RECT::default();
            SendMessageW(bar.target, EM_GETRECT, 0, (&raw mut area) as isize);
            let visible = ((area.bottom - area.top) / bar.line).max(1);
            (first.max(0), count.max(1), visible)
        }
    };
    BUSY.store(false, Ordering::Relaxed);
    result
}
fn scroll_to(bar: &Bar, first: i32) {
    use windows_sys::Win32::UI::{Controls::EM_LINESCROLL, WindowsAndMessaging::LB_SETTOPINDEX};
    let (current, count, visible) = bar.state;
    let first = first.clamp(0, (count - visible).max(0));
    // SAFETY: Scrolling messages to the live control.
    unsafe {
        if bar.list {
            SendMessageW(bar.target, LB_SETTOPINDEX, first as usize, 0);
        } else if first != current {
            SendMessageW(bar.target, EM_LINESCROLL, 0, (first - current) as isize);
        }
    }
}
fn data(window: HWND) -> *mut Bar {
    // SAFETY: The pointer was installed at WM_NCCREATE and cleared at WM_NCDESTROY.
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Bar }
}
/// Re-read the control; repaint the bar when its position changed.
fn update(window: HWND) {
    let state = data(window);
    if state.is_null() {
        return;
    }
    // SAFETY: The state belongs to this live bar on this thread.
    let bar = unsafe { &mut *state };
    let now = measure(bar);
    if now != bar.state {
        bar.state = now;
        // SAFETY: Repaint request for the live bar.
        unsafe {
            InvalidateRect(window, ptr::null(), 0);
        }
    }
}
/// Track and thumb rectangles in bar client pixels; no thumb when it all fits.
fn geometry(window: HWND, bar: &Bar) -> (RECT, Option<RECT>) {
    let mut client = RECT::default();
    // SAFETY: Query of the live bar into a local.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    let inset = crate::app_ui::px(2);
    let track = RECT {
        left: client.left + inset + 1,
        top: client.top + inset,
        right: client.right - inset - 1,
        bottom: client.bottom - inset,
    };
    let (first, count, visible) = bar.state;
    if count <= visible || track.bottom <= track.top {
        return (track, None);
    }
    let length = track.bottom - track.top;
    let thumb = (length * visible / count)
        .max(crate::app_ui::px(THUMB_MIN))
        .min(length);
    let range = (count - visible).max(1);
    let top = track.top + (length - thumb) * first.min(range) / range;
    (
        track,
        Some(RECT {
            top,
            bottom: top + thumb,
            ..track
        }),
    )
}
fn paint(window: HWND, dc: HDC, bar: &Bar) {
    let p = crate::theme::palette();
    let mut client = RECT::default();
    // SAFETY: Query of the live bar into a local.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    let back = background(bar, dc).unwrap_or(if bar.list { p.well } else { p.input });
    crate::look::fill(dc, &client, back);
    if let (_, Some(thumb)) = geometry(window, bar) {
        let color = if bar.hover || bar.drag.is_some() {
            p.thumb_hot
        } else {
            p.thumb
        };
        let radius = (thumb.right - thumb.left) as f32 / 2.0;
        crate::look::rounded(dc, &thumb, radius, back, [color; 2], color, 0.0);
    }
}
/// The control's own background: the colour its parent answers to the
/// control's `WM_CTLCOLOR*` request, so the bar continues the control.
fn background(bar: &Bar, dc: HDC) -> Option<windows_sys::Win32::Foundation::COLORREF> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ES_READONLY, GWL_STYLE, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
    };
    // SAFETY: The colour request goes to the live parent with the bar's DC;
    // the DC's colours are restored after.
    unsafe {
        let style = GetWindowLongPtrW(bar.target, GWL_STYLE) as u32;
        let message = if bar.list {
            WM_CTLCOLORLISTBOX
        } else if style & ES_READONLY as u32 != 0 {
            WM_CTLCOLORSTATIC
        } else {
            WM_CTLCOLOREDIT
        };
        let saved = windows_sys::Win32::Graphics::Gdi::SaveDC(dc);
        let answer = SendMessageW(
            GetParent(bar.target),
            message,
            dc as usize,
            bar.target as isize,
        );
        let color = windows_sys::Win32::Graphics::Gdi::GetBkColor(dc);
        windows_sys::Win32::Graphics::Gdi::RestoreDC(dc, saved);
        (answer != 0).then_some(color)
    }
}
fn page(window: HWND, bar: &mut Bar, y: i32) {
    let (_, Some(thumb)) = geometry(window, bar) else {
        return;
    };
    let (first, _, visible) = bar.state;
    let step = (visible - 1).max(1);
    if y < thumb.top {
        scroll_to(bar, first - step);
    } else if y >= thumb.bottom {
        scroll_to(bar, first + step);
    }
    bar.state = measure(bar);
}
fn wheel(bar: &mut Bar, delta: i32) {
    let mut lines = 3_u32;
    // SAFETY: SPI writes a UINT into a live local.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x0068, // SPI_GETWHEELSCROLLLINES
            0,
            (&raw mut lines).cast(),
            0,
        );
    }
    bar.wheel += delta;
    let notches = bar.wheel / 120;
    if notches == 0 {
        return;
    }
    bar.wheel -= notches * 120;
    let step = if lines == u32::MAX {
        (bar.state.2 - 1).max(1)
    } else {
        lines.clamp(1, 100) as i32
    };
    let (first, ..) = measure(bar);
    bar.state.0 = first;
    scroll_to(bar, first - notches * step);
}
#[allow(clippy::too_many_lines)] // One bounded match over the bar's mouse messages.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: State is installed at WM_NCCREATE, used only on this thread and
    // reclaimed at WM_NCDESTROY.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(long as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let state = data(window);
        if state.is_null() {
            return DefWindowProcW(window, message, word, long);
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            let target = (*state).target;
            if IsWindow(target) != 0 {
                RemovePropW(target, windows_sys::core::w!("V7Bar"));
            }
            drop(Box::from_raw(state));
            return DefWindowProcW(window, message, word, long);
        }
        let bar = &mut *state;
        let y = i32::from((long >> 16) as i16);
        match message {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                bar.state = measure(bar);
                let mut ps: PAINTSTRUCT = core::mem::zeroed();
                let dc = BeginPaint(window, &raw mut ps);
                paint(window, dc, bar);
                EndPaint(window, &raw const ps);
                return 0;
            }
            WM_LBUTTONDOWN => {
                bar.state = measure(bar);
                if let (_, Some(thumb)) = geometry(window, bar) {
                    SetCapture(window);
                    if (thumb.top..thumb.bottom).contains(&y) {
                        bar.drag = Some(y - thumb.top);
                    } else {
                        bar.paging = true;
                        page(window, bar, y);
                        SetTimer(window, REPEAT, 400, None);
                    }
                    InvalidateRect(window, ptr::null(), 0);
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                if !bar.hover {
                    bar.hover = true;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&raw mut track);
                    InvalidateRect(window, ptr::null(), 0);
                }
                if let Some(grab) = bar.drag
                    && let (track, Some(thumb)) = geometry(window, bar)
                {
                    let (_, count, visible) = bar.state;
                    let room = (track.bottom - track.top) - (thumb.bottom - thumb.top);
                    if room > 0 {
                        let offset = (y - grab - track.top).clamp(0, room);
                        let first = (offset * (count - visible) + room / 2) / room;
                        scroll_to(bar, first);
                        update(window);
                    }
                }
                return 0;
            }
            0x02a3 => {
                // WM_MOUSELEAVE
                bar.hover = false;
                InvalidateRect(window, ptr::null(), 0);
                return 0;
            }
            WM_TIMER if word == REPEAT => {
                SetTimer(window, REPEAT, 60, None);
                if bar.paging {
                    let mut cursor = POINT::default();
                    windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&raw mut cursor);
                    windows_sys::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut cursor);
                    page(window, bar, cursor.y);
                    InvalidateRect(window, ptr::null(), 0);
                }
                return 0;
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                let was = bar.drag.is_some() || bar.paging;
                bar.drag = None;
                bar.paging = false;
                KillTimer(window, REPEAT);
                if message == WM_LBUTTONUP && was {
                    ReleaseCapture();
                }
                InvalidateRect(window, ptr::null(), 0);
                return 0;
            }
            WM_MOUSEWHEEL => {
                wheel(bar, i32::from((word >> 16) as i16));
                update(window);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(window, message, word, long)
    }
}
/// The control's subclass: the wheel scrolls through the bar, visibility
/// and font follow, and any other message that may have scrolled repaints
/// the bar when the position changed.
unsafe extern "system" fn target_procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: The property holds the control's original procedure; the bar
    // state is live while the bar property is set.
    unsafe {
        let previous = GetPropW(window, windows_sys::core::w!("V7BarProc"));
        let previous: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC =
            core::mem::transmute(previous);
        let handle = bar(window);
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(
                window,
                GWLP_WNDPROC,
                previous.map_or(0, |p| p as usize as isize),
            );
            RemovePropW(window, windows_sys::core::w!("V7BarProc"));
            RemovePropW(window, windows_sys::core::w!("V7Bar"));
            return CallWindowProcW(previous, window, message, word, long);
        }
        if handle.is_null() || BUSY.load(Ordering::Relaxed) {
            return CallWindowProcW(previous, window, message, word, long);
        }
        if message == WM_MOUSEWHEEL {
            let state = data(handle);
            if !state.is_null() {
                wheel(&mut *state, i32::from((word >> 16) as i16));
                update(handle);
            }
            return 0;
        }
        if message == WM_SHOWWINDOW {
            ShowWindow(handle, if word != 0 { 5 } else { 0 });
        }
        let result = CallWindowProcW(previous, window, message, word, long);
        if message == WM_SETFONT {
            let state = data(handle);
            if !state.is_null() {
                (*state).line = line_height(window);
            }
        }
        // Painting, hit tests and colour or text queries never scroll.
        if !matches!(
            message,
            0x000f | 0x0084 | 0x0020 | 0x0014 | 0x0085 | 0x0087 | 0x000d | 0x000e | 0x0133..=0x0138
        ) {
            update(handle);
        }
        result
    }
}
