//! Windows 7 Basic and Classic: the ☰ in the native title bar while the strip is
//! hidden, next to the caption icon, as `WordPad` places its Quick Access Toolbar,
//! and the administrator shield before the title whenever the process runs
//! elevated, strip hidden or shown (docs/history/w70-2026-11-09.txt).
//!
//! The frame stays native. `DefWindowProc` paints, sizes and hit-tests it: the
//! icon (system menu on click), caption buttons, drag, double-click, snap and
//! resize edges. After each native caption paint we redraw only the span from
//! the icon to the caption buttons: the native caption background (which hides
//! the native title there), the ☰ (strip hidden), the administrator shield
//! (elevated), and the title text right of them. A window with neither keeps
//! the native caption untouched.
//! - Basic: the background is the visual style's own `WP_CAPTION` part
//!   (`DrawThemeBackground`, clipped to the span), the ☰ the strip's glossy
//!   application button and the text `DrawThemeText` in the theme's caption font.
//! - Classic and High Contrast: the system caption colours, as the gradient
//!   Windows draws when gradient captions are on, a push-button ☰ and the
//!   caption font.
//!
//! Two documented shortcuts were measured on Windows 7 Basic and rejected:
//! `SetWindowThemeAttribute(WTNCA_NODRAWCAPTION)` and `DrawCaption` on the
//! window both make the visual style stop drawing the frame (it falls back to
//! the unthemed frame and loses its rounded window region).
//!
//! Painting (measured pixel for pixel against Notepad, docs/history/w66-2026-11-09.txt):
//! - `WM_NCPAINT` gets the update region without our span, so the native title
//!   never reaches the screen there; the span runs from just after the icon to
//!   the first caption button and down to the caption's last row, and is drawn
//!   from memory. The span cut out is the one measured after the previous
//!   native paint (`painted`): inside `WM_NCPAINT`, before the native paint,
//!   the title bar information puts the caption buttons one caption button
//!   width to the right, and a span measured then cut the minimize button out
//!   of the paint (owner feedback 2026-11-29, build/fixes/caption-artifacts).
//!   The first paint after a size or theme change keeps the native region.
//! - `WM_NCACTIVATE` runs natively (hiding it loses the caption-button and frame
//!   state), with the overlay prepared beforehand so one blit follows it.
//! - `WM_SETTEXT` and `WM_SETICON` run with drawing locked out, then the frame
//!   repaints.
//!
//! State changes (hover, press, keyboard focus) repaint the frame through
//! `WM_NCPAINT`. Aero is not painted here: a composited frame ignores nonclient
//! GDI (docs/history/w57-2026-11-08.txt), so under composition `aero7` gives the window
//! a DWM custom frame and draws the same caption on the glass, with this
//! module's ☰ plate, shield and state (docs/history/w72-2026-11-10.txt).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
use core::{ptr, sync::atomic::AtomicUsize, sync::atomic::Ordering};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        CreateFontIndirectW, DFC_BUTTON, DFCS_BUTTONPUSH, DFCS_PUSHED, DIB_RGB_COLORS,
        DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject,
        DrawFocusRect, DrawFrameControl, DrawTextW, GRADIENT_FILL_RECT_H, GRADIENT_RECT, GdiFlush,
        GdiGradientFill, GetSysColor, GetWindowDC, HDC, HGDIOBJ, RDW_FRAME, RDW_INVALIDATE,
        RDW_UPDATENOW, RedrawWindow, ReleaseDC, SRCCOPY, SelectObject, SetBkMode, SetTextColor,
        TRANSPARENT, TRIVERTEX,
    },
    UI::WindowsAndMessaging::{
        DefWindowProcW, GetPropW, GetWindowRect, GetWindowTextW, IsZoomed, NONCLIENTMETRICSW,
        RemovePropW, SPI_GETNONCLIENTMETRICS, SendMessageW, SetPropW, SystemParametersInfoW,
        TITLEBARINFOEX, WM_GETTITLEBARINFOEX,
    },
};
use windows_sys::w;

/// Nonclient hit code of the ☰ (`v7_core::caption::HIT_MENU`, `HTOBJECT`).
pub const HIT: usize = v7_core::caption::HIT_MENU as usize;

/// Windows 7 with DWM composition (Aero). Its native frame ignores nonclient
/// GDI; `aero7` replaces it with a custom frame (docs/history/w72-2026-11-10.txt).
pub fn aero() -> bool {
    if !crate::caption::legacy() {
        return false;
    }
    // SAFETY: Documented dwmapi export, resolved dynamically; the DLL stays loaded.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dwm = LoadLibraryW(w!("dwmapi.dll"));
        if dwm.is_null() {
            return false;
        }
        let mut enabled = 0_i32;
        if let Some(address) = GetProcAddress(dwm, c"DwmIsCompositionEnabled".as_ptr().cast()) {
            let query: unsafe extern "system" fn(*mut i32) -> i32 = core::mem::transmute(address);
            if query(&raw mut enabled) < 0 {
                enabled = 0;
            }
        }
        windows_sys::Win32::Foundation::FreeLibrary(dwm);
        enabled != 0
    }
}
/// Whether this window shows the ☰ in its native title bar.
pub fn active(window: HWND) -> bool {
    // SAFETY: Read-only scalar property on a live HWND.
    unsafe { !GetPropW(window, w!("V7TitleMenu")).is_null() }
}
/// Whether we paint the title span at all: the ☰ is in it, or the shield.
fn owned(window: HWND) -> bool {
    // SAFETY: Read-only scalar property on a live HWND.
    unsafe { !GetPropW(window, w!("V7TitleSpan")).is_null() }
}
/// Set what the title bar holds; called by the strip host when its visibility
/// or the chrome changes. `menu`: the ☰ (strip hidden). `shield`: the
/// administrator shield (elevated). Aero composition is passed neither.
pub fn set(window: HWND, menu: bool, shield: bool) {
    let own = menu || shield;
    if active(window) == menu && owned(window) == own {
        return;
    }
    // SAFETY: Scalar properties on the live owner.
    unsafe {
        if own && !owned(window) {
            SetPropW(window, w!("V7TitleSpan"), 1_usize as _);
            // The first frame paint is a full native one, so the caption
            // buttons and the caption are painted in one state.
            SetPropW(window, w!("V7TitleFull"), 1_usize as _);
        } else if !own {
            RemovePropW(window, w!("V7TitleSpan"));
        }
        if menu {
            SetPropW(window, w!("V7TitleMenu"), 1_usize as _);
        } else {
            RemovePropW(window, w!("V7TitleMenu"));
            RemovePropW(window, w!("V7TitleHover"));
        }
    }
    refresh(window);
}
/// Schedule one full native frame repaint (then the overlay), as after a
/// size change: a dragged tab's window moving off this caption leaves the
/// frame uncovered strip by strip (build/fixes/tab-tearoff, round 3). The
/// minimize button those strips lost came from the span cut out of their
/// paint (`outside`, build/fixes/caption-artifacts).
pub fn scrub(window: HWND) {
    // SAFETY: A scalar property and a deferred frame invalidation of our window.
    unsafe {
        if owned(window) {
            SetPropW(window, w!("V7TitleFull"), 1_usize as _);
        }
        RedrawWindow(
            window,
            ptr::null(),
            ptr::null_mut(),
            RDW_FRAME | RDW_INVALIDATE,
        );
    }
}
/// Repaint the frame so the overlay is redrawn over a fresh native caption;
/// under the Aero custom frame, repaint the glass caption band.
pub fn refresh(window: HWND) {
    if crate::aero7::on(window) {
        crate::aero7::refresh(window);
        return;
    }
    // SAFETY: Synchronous frame invalidation of our own window.
    unsafe {
        RedrawWindow(
            window,
            ptr::null(),
            ptr::null_mut(),
            RDW_FRAME | RDW_INVALIDATE | RDW_UPDATENOW,
        );
    }
}

/// Caption parts in window coordinates.
#[derive(Clone, Copy)]
struct Geometry {
    /// The caption background rows across the frame, inside the side borders.
    caption: RECT,
    /// The title bar rectangle (after the icon, to the right border).
    bar: RECT,
    /// Visible caption buttons.
    buttons: i32,
    /// The ☰, while the strip is hidden.
    button: Option<RECT>,
    text: RECT,
    /// The administrator shield, when elevated: after the ☰ or the icon,
    /// before the title.
    shield: Option<RECT>,
    /// The repainted span: from the icon to the caption buttons.
    area: RECT,
}
/// Where the caption icon's artwork ends, in window x (docs/history/w71-2026-11-09.txt).
/// A visual style draws it 2 px into the title bar rectangle (W66). Classic and
/// High Contrast centre the small icon, one pixel in, in a caption-button-wide
/// slot after the frame: measured at 96 DPI it ends at the title bar (Classic,
/// 18 px slot) and 1 px before it (High Contrast, 20 px slot).
fn icon_edge(window: HWND, bar: i32, border: i32) -> i32 {
    if crate::glass::chrome(window) == v7_tab_strip::Chrome::Basic {
        return bar + (2 * i32::from(crate::dpi::current()) + 48) / 96;
    }
    // SAFETY: Scalar system metrics.
    let (slot, small) = unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXSIZE, SM_CXSMICON,
        };
        (GetSystemMetrics(SM_CXSIZE), GetSystemMetrics(SM_CXSMICON))
    };
    (border + 1 + (slot - small) / 2 + small).min(bar + 2)
}
fn geometry(window: HWND) -> Option<Geometry> {
    // SAFETY: Sized output structures for synchronous queries on our live HWND.
    unsafe {
        let mut info: TITLEBARINFOEX = core::mem::zeroed();
        info.cbSize = core::mem::size_of::<TITLEBARINFOEX>() as u32;
        let mut frame = RECT::default();
        GetWindowRect(window, &raw mut frame);
        SendMessageW(window, WM_GETTITLEBARINFOEX, 0, (&raw mut info) as isize);
        let bar = info.rcTitleBar;
        if bar.right <= bar.left || bar.bottom <= bar.top {
            return None;
        }
        let shift = |r: RECT| RECT {
            left: r.left - frame.left,
            top: r.top - frame.top,
            right: r.right - frame.left,
            bottom: r.bottom - frame.top,
        };
        let bar = shift(bar);
        // Leftmost visible caption button (minimize, maximize, help, close).
        let mut right = bar.right;
        let mut buttons = 0;
        for (state, rect) in info.rgstate.iter().zip(info.rgrect.iter()).skip(2) {
            if state & 0x8000 == 0 && rect.right > rect.left {
                right = right.min(rect.left - frame.left);
                buttons += 1;
            }
        }
        // The client's left offset is the frame width in every chrome, and its
        // top is the caption's bottom edge.
        let mut origin = POINT::default();
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &raw mut origin);
        let border = (origin.x - frame.left).max(0);
        let client_top = origin.y - frame.top;
        // The last caption background row: a visual style's caption part runs
        // to the client top, one row below the title bar rectangle; Classic
        // draws the caption one row short of it, over a 3D-face separator.
        let caption_bottom = if crate::glass::chrome(window) == v7_tab_strip::Chrome::Basic {
            client_top.max(bar.bottom)
        } else {
            bar.bottom - 1
        };
        let icon = icon_edge(window, bar.left, border);
        let menu = v7_core::caption::title_menu(
            [bar.left, bar.top, bar.right, bar.bottom],
            icon,
            right,
            caption_bottom,
            crate::dpi::current(),
            active(window),
            crate::elevation::shield(),
        );
        let rect = |[left, top, right, bottom]: [i32; 4]| RECT {
            left,
            top,
            right,
            bottom,
        };
        Some(Geometry {
            caption: RECT {
                left: border,
                top: bar.top,
                right: frame.right - frame.left - border,
                bottom: caption_bottom,
            },
            bar,
            buttons,
            button: menu.button.map(rect),
            text: rect(menu.text),
            shield: menu.shield.map(rect),
            area: rect(menu.area),
        })
    }
}
/// The ☰ in client coordinates, for the accessible button and menu anchor.
pub fn button_client(window: HWND) -> Option<RECT> {
    if crate::aero7::on(window) {
        return crate::aero7::button_client(window);
    }
    let button = geometry(window)?.button?;
    let mut origin = POINT::default();
    let mut frame = RECT::default();
    // SAFETY: Read-only coordinate queries on our live HWND.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &raw mut origin);
        GetWindowRect(window, &raw mut frame);
    }
    let (dx, dy) = (frame.left - origin.x, frame.top - origin.y);
    Some(RECT {
        left: button.left + dx,
        top: button.top + dy,
        right: button.right + dx,
        bottom: button.bottom + dy,
    })
}
/// Called when the app menu closes with the left button down at `point`
/// (screen): a press on the ☰ itself only closes the menu.
pub fn dismissing(window: HWND, point: POINT) {
    if !active(window) {
        return;
    }
    let long = ((point.x & 0xffff) | ((point.y & 0xffff) << 16)) as isize;
    if over(window, long) {
        // SAFETY: Scalar property on our live HWND.
        unsafe {
            let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
            SetPropW(window, w!("V7TitleDismiss"), now.max(1) as usize as _);
        }
    }
}
/// Nonclient hit test inside the ☰, given a screen point.
fn over(window: HWND, long: isize) -> bool {
    if crate::aero7::on(window) {
        return crate::aero7::over(window, long);
    }
    let Some(g) = geometry(window) else {
        return false;
    };
    let Some(button) = g.button else {
        return false;
    };
    let mut frame = RECT::default();
    // SAFETY: Read-only window rectangle of our live HWND.
    unsafe {
        GetWindowRect(window, &raw mut frame);
    }
    let x = i32::from(long as i16) - frame.left;
    let y = i32::from((long >> 16) as i16) - frame.top;
    x >= button.left && x < button.right && y >= g.area.top && y < g.area.bottom
}

/// Nonclient messages while we own the title span (the ☰ or the shield is
/// shown); None keeps native handling. Without the ☰ nothing is ours to hit.
pub fn message(window: HWND, message: u32, word: usize, long: isize) -> Option<isize> {
    // The Aero custom frame (aero7) sees the window's messages first; it has
    // no native caption to paint over.
    if let Some(result) = crate::aero7::message(window, message, word, long) {
        return Some(result);
    }
    if !owned(window) || crate::aero7::on(window) {
        return None;
    }
    // Nor under composition (aero7::composited).
    if matches!(message, 0x0085 | 0x0086 | 0x000c | 0x0080) && crate::aero7::composited() {
        return None;
    }
    // SAFETY: Called from the window procedure with its live HWND and arguments.
    unsafe {
        match message {
            // WM_NCPAINT: the native frame outside our span, then the span from
            // memory. The native title never reaches the screen there, so no
            // frame shows it between the native paint and the overlay.
            0x0085 => Some(nonclient_paint(window, word, long)),
            // WM_NCACTIVATE: native, then the overlay (see activate).
            0x0086 => Some(activate(window, word, long)),
            // WM_SETTEXT, WM_SETICON: DefWindowProc repaints the whole caption
            // itself; let it change the text or icon with drawing locked out,
            // then repaint the frame through WM_NCPAINT above.
            0x000c | 0x0080 => Some(unpainted(window, message, word, long)),
            // WM_SIZE, and theme, metric and composition changes: the next
            // frame paint is a full native one (see nonclient_paint), which
            // measures the span again.
            0x0005 | 0x001a | 0x031a | 0x031e | 0x02e0 => {
                SetPropW(window, w!("V7TitleFull"), 1_usize as _);
                None
            }
            0x0084 => {
                let native = DefWindowProcW(window, message, word, long);
                Some(if native == 2 && over(window, long) {
                    HIT as isize
                } else {
                    native
                })
            }
            // WM_MOVE: a move copies the frame without repainting it.
            0x0003 => {
                if let Some(g) = geometry(window) {
                    publish(window, &g);
                }
                None
            }
            _ => pointer(window, message, word),
        }
    }
}
/// Nonclient pointer messages for the ☰ (`HIT`), shared with the Aero custom
/// frame: hover, leave, and the press that opens the menu.
pub(crate) fn pointer(window: HWND, message: u32, word: usize) -> Option<isize> {
    // SAFETY: Scalar properties and a synchronous command on our live HWND.
    unsafe {
        match message {
            // WM_NCMOUSEMOVE: hover; the native caption buttons keep their tracking.
            0x00a0 => {
                hover(window, word == HIT);
                None
            }
            0x02a2 => {
                hover(window, false);
                None
            }
            // Press opens the menu, as a menu bar does; the dispatcher owns it.
            0x00a1 | 0x00a3 if word == HIT => {
                // The press that just dismissed the menu closes it, as on the strip.
                let latch = RemovePropW(window, w!("V7TitleDismiss")) as usize as u32;
                let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
                if latch == 0 || now.wrapping_sub(latch) > 500 {
                    SendMessageW(window, 0x0111, crate::app_focus::ID, 0);
                }
                Some(0)
            }
            0x00a2 | 0x00a4 | 0x00a5 | 0x00a6 if word == HIT => Some(0),
            _ => None,
        }
    }
}
/// `WM_NCPAINT` with our span excluded from the native paint, then the overlay.
///
/// The first paint after a size or theme change keeps the native region: the
/// span is only known once the frame has painted (`outside`). The overlay
/// follows at once, as for every paint, and records the span it covered for
/// the next paint's hole.
fn nonclient_paint(window: HWND, word: usize, long: isize) -> isize {
    // SAFETY: Scalar property on our live HWND.
    let full = unsafe { !RemovePropW(window, w!("V7TitleFull")).is_null() };
    let outside = if full {
        ptr::null_mut()
    } else {
        outside(window, word)
    };
    // SAFETY: Default processing with our own region, deleted afterwards.
    let result = unsafe {
        let result = DefWindowProcW(
            window,
            0x0085,
            if outside.is_null() {
                word
            } else {
                outside as usize
            },
            long,
        );
        if !outside.is_null() {
            DeleteObject(outside);
        }
        result
    };
    // Drawn after the native paint: the title bar geometry is only current
    // once the frame has painted.
    if let Some(overlay) = Overlay::render(window, None) {
        remember(window, overlay.geometry.area);
        overlay.present(window);
    }
    result
}
/// The span the overlay covered after a native frame paint, in window
/// coordinates, for the next paint's hole (`painted`).
fn remember(window: HWND, area: RECT) {
    // SAFETY: Scalar properties on our live HWND.
    unsafe {
        for (name, value) in SPAN
            .into_iter()
            .zip([area.left, area.top, area.right, area.bottom])
        {
            SetPropW(window, name, (value + 32768).max(1) as usize as _);
        }
    }
}
/// The span `remember` recorded; None before the first paint.
fn painted(window: HWND) -> Option<[i32; 4]> {
    let mut span = [0; 4];
    for (value, name) in span.iter_mut().zip(SPAN) {
        // SAFETY: Read-only scalar property on our live HWND.
        let raw = unsafe { GetPropW(window, name) } as usize;
        if raw == 0 {
            return None;
        }
        *value = i32::try_from(raw).ok()? - 32768;
    }
    Some(span)
}
const SPAN: [windows_sys::core::PCWSTR; 4] = [
    w!("V7TitleSpanLeft"),
    w!("V7TitleSpanTop"),
    w!("V7TitleSpanRight"),
    w!("V7TitleSpanBottom"),
];
/// `WM_NCACTIVATE`: native processing (it paints the whole caption in the new
/// state), with the overlay prepared beforehand so only one blit follows.
///
/// W64 ran it with `WS_VISIBLE` cleared to hide the native title. Measured on
/// Windows 7 (docs/history/w66-2026-11-09.txt), with activation taken by another
/// process: the visual style then never updates its caption buttons and frame
/// edge to the inactive look, and Classic keeps the active caption colours.
/// Hiding the paint with `LockWindowUpdate` loses the same button state, and
/// Classic's lParam -1 (no repaint) leaves its icon area in the old colour.
/// Native windows paint here, so do we.
fn activate(window: HWND, word: usize, long: isize) -> isize {
    // SAFETY: Default processing and a scalar property on our live HWND.
    unsafe {
        SetPropW(
            window,
            w!("V7TitleActive"),
            (usize::from(word != 0) + 1) as _,
        );
        let overlay = Overlay::render(window, Some(word != 0));
        let result = DefWindowProcW(window, 0x0086, word, long);
        if let Some(overlay) = overlay {
            overlay.present(window);
        }
        result
    }
}
/// `WM_SETTEXT` and `WM_SETICON`: default processing with drawing locked out of
/// the window (`LockWindowUpdate`), so the text or icon changes, the taskbar
/// and accessibility notifications fire and the native title never reaches the
/// screen; then one frame repaint through `WM_NCPAINT`.
///
/// W64 cleared `WS_VISIBLE` for the call instead. Measured on Windows 7 Basic:
/// a title change while the window is active then leaves the visual style's
/// caption in the inactive look outside our span. One lock exists system-wide;
/// when another window holds it, the native paint runs and the overlay follows
/// at once.
fn unpainted(window: HWND, message: u32, word: usize, long: isize) -> isize {
    use windows_sys::Win32::Graphics::Gdi::LockWindowUpdate;
    // SAFETY: Our own lock, released before return.
    unsafe {
        if LockWindowUpdate(window) == 0 {
            let result = DefWindowProcW(window, message, word, long);
            paint(window, None);
            return result;
        }
        let result = DefWindowProcW(window, message, word, long);
        LockWindowUpdate(ptr::null_mut());
        refresh(window);
        result
    }
}
/// The `WM_NCPAINT` update region without the span `paint` redraws, in screen
/// coordinates; null keeps the native region (the overlay follows at once).
///
/// The span is the one measured after the previous native paint
/// (`v7_core::caption::title_paint_hole`). Measured now, before this paint,
/// Windows 7 Basic puts the caption buttons `SM_CXSIZE` to the right, and that
/// span covers the minimize button and two columns of maximize: the native
/// paint then never repainted them, so they kept what the screen showed there
/// before (the desktop, a window that moved off them, an earlier state).
fn outside(window: HWND, word: usize) -> windows_sys::Win32::Graphics::Gdi::HRGN {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, RGN_DIFF, RGN_ERROR};
    if crate::glass::mode(window) == 0 {
        return ptr::null_mut();
    }
    let Some(g) = geometry(window) else {
        return ptr::null_mut();
    };
    let Some([left, top, right, bottom]) =
        v7_core::caption::title_paint_hole(painted(window), g.area.right)
    else {
        return ptr::null_mut();
    };
    let mut frame = RECT::default();
    // SAFETY: Regions we create are ours; the caller's region is only read.
    unsafe {
        GetWindowRect(window, &raw mut frame);
        let region = if word == 1 {
            CreateRectRgn(frame.left, frame.top, frame.right, frame.bottom)
        } else {
            let copy = CreateRectRgn(0, 0, 0, 0);
            if !copy.is_null() && CombineRgn(copy, word as _, ptr::null_mut(), 5) == RGN_ERROR {
                DeleteObject(copy);
                return ptr::null_mut();
            }
            copy
        };
        let span = CreateRectRgn(
            frame.left + left,
            frame.top + top,
            frame.left + right,
            frame.top + bottom,
        );
        if region.is_null()
            || span.is_null()
            || CombineRgn(region, region, span, RGN_DIFF) == RGN_ERROR
        {
            if !region.is_null() {
                DeleteObject(region);
            }
            if !span.is_null() {
                DeleteObject(span);
            }
            return ptr::null_mut();
        }
        DeleteObject(span);
        region
    }
}
fn hover(window: HWND, on: bool) {
    // SAFETY: Scalar property and leave tracking on our live HWND.
    unsafe {
        if GetPropW(window, w!("V7TitleHover")).is_null() != on {
            return;
        }
        if on {
            SetPropW(window, w!("V7TitleHover"), 1_usize as _);
            let mut track = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: core::mem::size_of::<
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT,
                >() as u32,
                dwFlags: 0x12, // TME_LEAVE | TME_NONCLIENT
                hwndTrack: window,
                dwHoverTime: 0,
            };
            windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&raw mut track);
        } else {
            RemovePropW(window, w!("V7TitleHover"));
        }
    }
    refresh(window);
}

/// Draw the ☰ and the moved title over the native caption.
fn paint(window: HWND, activation: Option<bool>) {
    if let Some(overlay) = Overlay::render(window, activation) {
        overlay.present(window);
    }
}
/// The owned span, drawn in memory and copied to the window in one blit.
struct Overlay {
    memory: Memory,
    geometry: Geometry,
}
impl Overlay {
    /// Everything in the span is drawn here (the background is opaque), so it
    /// can be prepared before the native caption paints.
    fn render(window: HWND, activation: Option<bool>) -> Option<Self> {
        // Before the first glass refresh the chrome is unknown; the strip host
        // refreshes the frame once it is.
        if crate::glass::mode(window) == 0 {
            return None;
        }
        let g = geometry(window)?;
        // SAFETY: Window DC released before return; the DIB is owned by Memory.
        unsafe {
            // The frame's own active state (the last WM_NCACTIVATE), which the
            // native caption also paints.
            let focused = activation.unwrap_or_else(|| {
                match GetPropW(window, w!("V7TitleActive")) as usize {
                    0 => {
                        let mut info: windows_sys::Win32::UI::WindowsAndMessaging::WINDOWINFO =
                            core::mem::zeroed();
                        info.cbSize = core::mem::size_of_val(&info) as u32;
                        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowInfo(
                            window,
                            &raw mut info,
                        ) != 0
                            && info.dwWindowStatus & 1 != 0 // WS_ACTIVECAPTION
                    }
                    state => state == 2,
                }
            });
            let dc = GetWindowDC(window);
            if dc.is_null() {
                return None;
            }
            // The whole caption row in memory, so both backgrounds are drawn
            // over the native caption rectangle; only `area` is copied back.
            let row = RECT {
                left: 0,
                top: g.area.top,
                right: g.caption.right + g.caption.left,
                bottom: g.area.bottom,
            };
            let memory = Memory::new(dc, &row);
            ReleaseDC(window, dc);
            let memory = memory?;
            let local = |r: RECT| RECT {
                left: r.left,
                top: r.top - row.top,
                right: r.right,
                bottom: r.bottom - row.top,
            };
            let themed = crate::glass::chrome(window) == v7_tab_strip::Chrome::Basic;
            background(&memory, window, &g, row.top, themed, focused);
            // GDI fills first, then direct pixel blends.
            GdiFlush();
            if let Some(r) = g.button {
                button(&memory, local(r), themed, state(window));
            }
            if let Some(r) = g.shield {
                shield(&memory, local(r), focused);
            }
            title(window, memory.dc, local(g.text), themed, focused);
            GdiFlush();
            Some(Self {
                memory,
                geometry: g,
            })
        }
    }
    fn present(&self, window: HWND) {
        let area = self.geometry.area;
        // SAFETY: Window DC released before return; our memory DC is live.
        unsafe {
            let dc = GetWindowDC(window);
            if dc.is_null() {
                return;
            }
            BitBlt(
                dc,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                self.memory.dc,
                area.left,
                0,
                SRCCOPY,
            );
            ReleaseDC(window, dc);
        }
        publish(window, &self.geometry);
    }
}
/// The native caption background under `area`, measured pixel for pixel
/// against the native frame on Windows 7 Basic and Classic (docs/w66).
/// `DrawCaption` is never used: on a themed window it drops the visual style.
fn background(memory: &Memory, window: HWND, g: &Geometry, top: i32, themed: bool, focused: bool) {
    let local = |r: RECT| RECT {
        left: r.left,
        top: r.top - top,
        right: r.right,
        bottom: r.bottom - top,
    };
    let (caption, area) = (local(g.caption), local(g.area));
    // SAFETY: Drawing into our memory DC; the theme handle is closed before return.
    unsafe {
        let api = theme();
        if themed
            && let (Some(open), Some(close), Some(fill)) = (api.open, api.close, api.background)
        {
            let handle = open(ptr::null_mut(), w!("WINDOW"));
            if !handle.is_null() {
                let zoomed = IsZoomed(window) != 0;
                // WP_CAPTION spans the frame's top edge and every caption row,
                // down to the client top; WP_MAXCAPTION only the caption rows.
                let part = if zoomed {
                    caption
                } else {
                    RECT {
                        left: 0,
                        top: -top,
                        right: caption.right + caption.left,
                        bottom: caption.bottom,
                    }
                };
                fill(
                    handle,
                    memory.dc,
                    if zoomed { 5 } else { 1 },
                    if focused { 1 } else { 2 },
                    &raw const part,
                    &raw const area,
                );
                close(handle);
                return;
            }
        }
    }
    gradient(memory, g, caption, area, focused);
}
/// Classic and High Contrast: the caption colour, and when gradient captions
/// are on, Windows' horizontal gradient. It runs from the title bar's left
/// (after the icon) to the caption's right less one caption button width per
/// button; the start colour fills left of it and the end colour right of it.
fn gradient(memory: &Memory, g: &Geometry, caption: RECT, area: RECT, focused: bool) {
    // SAFETY: Drawing into our memory DC with system colours and metrics.
    unsafe {
        let mut gradient = 0_i32;
        SystemParametersInfoW(0x1008, 0, (&raw mut gradient).cast(), 0);
        let from = sys(if focused { 2 } else { 3 });
        let to = if gradient != 0 {
            sys(if focused { 27 } else { 28 })
        } else {
            from
        };
        let size = windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSIZE,
        );
        let start = g.bar.left;
        let end = (caption.right - size * g.buttons).max(start);
        let rows = |left: i32, right: i32| RECT {
            left: left.max(area.left),
            top: caption.top,
            right: right.min(area.right),
            bottom: caption.bottom,
        };
        for (r, color) in [
            (rows(caption.left, start), from),
            (rows(end, caption.right), to),
        ] {
            if r.right > r.left {
                for y in r.top..r.bottom {
                    for x in r.left..r.right {
                        memory.blend(x, y, bgr(color), 1.0);
                    }
                }
            }
        }
        if end <= start {
            return;
        }
        let vertex = |x: i32, y: i32, c: u32| TRIVERTEX {
            x,
            y,
            Red: ((c & 0xff) << 8) as u16,
            Green: (c & 0xff00) as u16,
            Blue: ((c >> 8) & 0xff00) as u16,
            Alpha: 0,
        };
        let vertices = [
            vertex(start, caption.top, from),
            vertex(end, caption.bottom, to),
        ];
        let mesh = GRADIENT_RECT {
            UpperLeft: 0,
            LowerRight: 1,
        };
        GdiGradientFill(
            memory.dc,
            vertices.as_ptr(),
            2,
            (&raw const mesh).cast(),
            1,
            GRADIENT_FILL_RECT_H,
        );
    }
}
/// Hover, pressed (menu open) and keyboard focus.
pub(crate) fn state(window: HWND) -> (bool, bool, bool) {
    // SAFETY: Read-only scalar properties on our live HWND.
    unsafe {
        (
            !GetPropW(window, w!("V7TitleHover")).is_null(),
            !GetPropW(window, w!("V7AppMenuPressed")).is_null(),
            !GetPropW(window, w!("V7AppFocus")).is_null(),
        )
    }
}
/// Screen rectangles of the ☰, the title and the shield for acceptance probes
/// (offset by 32768).
fn publish(window: HWND, g: &Geometry) {
    let mut frame = RECT::default();
    // SAFETY: Scalar properties on our live HWND.
    unsafe {
        GetWindowRect(window, &raw mut frame);
        SetPropW(
            window,
            w!("V7TitleTextLeft"),
            (g.text.left + frame.left + 32768) as usize as _,
        );
        let menu = [
            w!("V7TitleMenuLeft"),
            w!("V7TitleMenuTop"),
            w!("V7TitleMenuRight"),
            w!("V7TitleMenuBottom"),
        ];
        match g.button {
            Some(r) => {
                for (name, value) in menu.into_iter().zip([
                    r.left + frame.left,
                    r.top + frame.top,
                    r.right + frame.left,
                    r.bottom + frame.top,
                ]) {
                    SetPropW(window, name, (value + 32768) as usize as _);
                }
            }
            None => {
                for name in menu {
                    RemovePropW(window, name);
                }
            }
        }
        if let Some(r) = g.shield {
            for (name, value) in [
                (w!("V7TitleShieldLeft"), r.left + frame.left),
                (w!("V7TitleShieldTop"), r.top + frame.top),
                (w!("V7TitleShieldRight"), r.right + frame.left),
                (w!("V7TitleShieldBottom"), r.bottom + frame.top),
            ] {
                SetPropW(window, name, (value + 32768) as usize as _);
            }
        }
    }
}

/// A top-down 32-bit DIB, starting with the current screen pixels of `area`
/// (`new`), or transparent for the Aero glass caption (`glass`), whose blends
/// keep premultiplied alpha for the DWM redirection surface.
pub(crate) struct Memory {
    pub(crate) dc: HDC,
    bitmap: HGDIOBJ,
    previous: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
    glass: bool,
}
impl Memory {
    unsafe fn new(source: HDC, area: &RECT) -> Option<Self> {
        // SAFETY: Forwarded to the shared constructor with the caller's DC.
        unsafe { Self::create(source, area, false) }
    }
    /// A transparent (all zero) DIB for drawing on glass.
    pub(crate) fn glass(width: i32, height: i32) -> Option<Self> {
        let area = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        // SAFETY: No source DC: the DIB section starts zeroed.
        unsafe { Self::create(ptr::null_mut(), &area, true) }
    }
    unsafe fn create(source: HDC, area: &RECT, glass: bool) -> Option<Self> {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width <= 0 || height <= 0 || width > 8192 || height > 512 {
            return None;
        }
        // SAFETY: Bounded dimensions; every object is released by Drop.
        unsafe {
            let dc = CreateCompatibleDC(source);
            let mut info: BITMAPINFO = core::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..core::mem::zeroed()
            };
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                ptr::null_mut(),
                0,
            );
            if dc.is_null() || bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if !glass {
                // Basic: the native background, without text, just painted.
                BitBlt(
                    dc, 0, 0, width, height, source, area.left, area.top, SRCCOPY,
                );
            }
            GdiFlush();
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
                glass,
            })
        }
    }
    /// Blend `color` (0x00RRGGBB) into one pixel with `coverage`. On glass the
    /// pixel is premultiplied and its alpha grows with the coverage.
    pub(crate) fn blend(&self, x: i32, y: i32, color: u32, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || coverage <= 0.0 {
            return;
        }
        let coverage = coverage.min(1.0);
        // SAFETY: Bounds checked against the DIB dimensions above.
        unsafe {
            let pixel = self.bits.add((y * self.width + x) as usize);
            let under = *pixel;
            let mut out = 0;
            for shift in [0, 8, 16] {
                let a = ((under >> shift) & 0xff) as f32;
                let b = ((color >> shift) & 0xff) as f32;
                out |= ((a + (b - a) * coverage + 0.5) as u32 & 0xff) << shift;
            }
            if self.glass {
                let a = (under >> 24) as f32;
                out |= ((a + (255.0 - a) * coverage + 0.5) as u32).min(255) << 24;
            }
            *pixel = out;
        }
    }
}
impl Memory {
    /// The premultiplied BGRA pixel at (x, y), 0 outside.
    pub(crate) fn pixel(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return 0;
        }
        // SAFETY: Bounds checked against the DIB dimensions above.
        unsafe { *self.bits.add((y * self.width + x) as usize) }
    }
    pub(crate) fn set(&self, x: i32, y: i32, value: u32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        // SAFETY: Bounds checked against the DIB dimensions above.
        unsafe {
            *self.bits.add((y * self.width + x) as usize) = value;
        }
    }
    /// `DrawFocusRect`'s dotted ring drawn by hand: on glass a raster XOR could
    /// reach the alpha byte. Every other pixel of the outline is inverted, on
    /// the same checkerboard as the system's focus brush.
    fn dotted(&self, r: RECT) {
        for y in r.top..r.bottom {
            for x in r.left..r.right {
                let edge = x == r.left || x == r.right - 1 || y == r.top || y == r.bottom - 1;
                if edge && (x + y) & 1 == 0 {
                    // Premultiplied: each channel c becomes alpha - c.
                    let p = self.pixel(x, y);
                    let alpha = p >> 24;
                    let mut out = p & 0xff00_0000;
                    for shift in [0, 8, 16] {
                        out |= alpha.saturating_sub((p >> shift) & 0xff) << shift;
                    }
                    self.set(x, y, out);
                }
            }
        }
    }
}
impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: Restore the selection before freeing our own objects.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// The ☰ button: Basic uses the strip's blue `WordPad` gloss at caption size;
/// Classic and High Contrast use a native push button, like the caption buttons.
pub(crate) fn button(
    memory: &Memory,
    r: RECT,
    themed: bool,
    (hot, pressed, focused): (bool, bool, bool),
) {
    let dpi = f32::from(crate::dpi::current()) / 96.0;
    let mut shift = 0;
    let ink;
    if themed {
        gloss(memory, r, hot || focused, pressed, dpi);
        ink = 0x00ff_ffff;
    } else {
        let mut face = r;
        // SAFETY: System-drawn push button face into our memory DC.
        unsafe {
            DrawFrameControl(
                memory.dc,
                &raw mut face,
                DFC_BUTTON,
                DFCS_BUTTONPUSH | if pressed { DFCS_PUSHED } else { 0 },
            );
        }
        shift = i32::from(pressed);
        ink = bgr(sys(18)); // COLOR_BTNTEXT
    }
    // Three bars, 10 x 2 at 96 DPI with a 4 px step.
    let bar = libm::roundf(10.0 * dpi) as i32;
    let thick = libm::roundf(2.0 * dpi).max(1.0) as i32;
    let step = thick * 2;
    let left = r.left + (r.right - r.left - bar) / 2 + shift;
    let top = r.top + (r.bottom - r.top - (step * 2 + thick)) / 2 + shift;
    for n in 0..3 {
        for y in 0..thick {
            for x in 0..bar {
                if themed {
                    memory.blend(left + x, top + n * step + y + 1, 0x0000_1030, 0.38);
                }
                memory.blend(left + x, top + n * step + y, ink, 1.0);
            }
        }
    }
    if focused {
        let ring = RECT {
            left: r.left + 3,
            top: r.top + 3,
            right: r.right - 3,
            bottom: r.bottom - 3,
        };
        if memory.glass {
            memory.dotted(ring);
        } else {
            // SAFETY: Native dotted focus rectangle in our memory DC.
            unsafe {
                DrawFocusRect(memory.dc, &raw const ring);
            }
        }
    }
}
/// The administrator shield (`v7_core::shield`): blue and gold quarters, or in
/// High Contrast the caption text colour. Like the ☰ plate and the caption
/// icon it keeps its colours when the window is inactive.
pub(crate) fn shield(memory: &Memory, r: RECT, focused: bool) {
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let stroke = v7_core::shield::size(v7_core::caption::SHIELD_W7, crate::dpi::current()).2;
    let text = crate::caption::high_contrast().then(|| {
        let c = sys(if focused { 9 } else { 19 }); // COLOR_(INACTIVE)CAPTIONTEXT
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    });
    for y in 0..height {
        for x in 0..width {
            let p = v7_core::shield::pixel(x, y, width, height, stroke);
            let [red, green, blue, alpha] = match text {
                Some(color) => v7_core::shield::contrast(p, color),
                None => v7_core::shield::colour(p, y, height),
            };
            if alpha <= 0.0 {
                continue;
            }
            // Unpremultiply for the coverage blend.
            let channel = |v: f32| (v / alpha * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
            let color = channel(red) << 16 | channel(green) << 8 | channel(blue);
            memory.blend(r.left + x, r.top + y, color, alpha);
        }
    }
}
/// The strip's four-stop blue gloss, anti-aliased at the rounded corners.
fn gloss(memory: &Memory, rect: RECT, hot: bool, pressed: bool, dpi: f32) {
    let adjust = |c: [u8; 3]| {
        c.map(|v| {
            let v = f32::from(v);
            (if pressed {
                v * 0.78
            } else if hot {
                v * 1.22 + 14.0
            } else {
                v
            })
            .min(255.0) as u8
        })
    };
    let border = [[52, 94, 172], [30, 66, 134], [26, 60, 126], [52, 100, 182]].map(adjust);
    let inner = [
        [158, 198, 236],
        [86, 146, 204],
        [34, 76, 148],
        [96, 178, 226],
    ]
    .map(adjust);
    let body = [
        [108, 166, 220],
        [56, 116, 188],
        [22, 60, 130],
        [68, 158, 212],
    ]
    .map(adjust);
    let (width, height) = (
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    );
    let radius = 3.0 * dpi;
    for y in 0..(rect.bottom - rect.top) {
        let along = (y as f32 + 0.5) / height;
        for x in 0..(rect.right - rect.left) {
            let distance = crate::look::rounded_distance(
                x as f32 + 0.5,
                y as f32 + 0.5,
                width,
                height,
                radius,
            );
            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            let stops = if distance > -1.0 {
                border
            } else if distance > -2.0 {
                inner
            } else {
                body
            };
            let [red, green, blue] = four_stop(along, stops);
            let color = u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue);
            memory.blend(rect.left + x, rect.top + y, color, coverage);
        }
    }
}
fn four_stop(along: f32, stops: [[u8; 3]; 4]) -> [u8; 3] {
    let mix = |a: [u8; 3], b: [u8; 3], t: f32| {
        let mut out = [0_u8; 3];
        for ((o, a), b) in out.iter_mut().zip(a).zip(b) {
            let (a, b) = (f32::from(a), f32::from(b));
            *o = libm::roundf(a + (b - a) * t).clamp(0.0, 255.0) as u8;
        }
        out
    };
    let [top, split, low, bottom] = stops;
    if along < 0.5 {
        mix(top, split, along * 2.0)
    } else {
        let lower = (along - 0.5) * 2.0;
        mix(low, bottom, lower * lower)
    }
}
pub(crate) fn sys(index: i32) -> u32 {
    // SAFETY: Read-only system colour.
    unsafe { GetSysColor(index) }
}
/// COLORREF (0x00BBGGRR) to a DIB pixel (0x00RRGGBB).
fn bgr(color: u32) -> u32 {
    (color & 0xff) << 16 | (color & 0xff00) | (color >> 16) & 0xff
}
/// The window title, in the caption font and colour of the active chrome.
fn title(window: HWND, dc: HDC, mut r: RECT, themed: bool, focused: bool) {
    let mut text = [0_u16; 512];
    // SAFETY: Bounded buffer; GDI objects are restored and freed before return.
    unsafe {
        let length = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
        if length <= 0 {
            return;
        }
        let flags = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
        let api = theme();
        if themed && let (Some(open), Some(close)) = (api.open, api.close) {
            // No window: a theme opened for our HWND would replace (and on close,
            // release) the handle the visual style uses for this frame.
            let handle = open(ptr::null_mut(), w!("WINDOW"));
            if !handle.is_null() {
                let mut font: windows_sys::Win32::Graphics::Gdi::LOGFONTW = core::mem::zeroed();
                let have = api.font.is_some_and(|f| f(handle, 801, &raw mut font) >= 0);
                let font = if have {
                    CreateFontIndirectW(&raw const font)
                } else {
                    caption_font()
                };
                let previous = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT as i32);
                // WP_CAPTION / WP_MAXCAPTION; active or inactive state.
                let part = if IsZoomed(window) != 0 { 5 } else { 1 };
                let state = if focused { 1 } else { 2 };
                // The native caption draws its title in the caption text system
                // colour of the state; DrawThemeText alone keeps the active one,
                // so an inactive title came out black over the inactive caption
                // (measured against Notepad on Windows 7 Basic, docs/w70). The
                // state's colour goes in through DTT_TEXTCOLOR.
                let options = TextOptions {
                    size: core::mem::size_of::<TextOptions>() as u32,
                    flags: 1, // DTT_TEXTCOLOR
                    text: sys(if focused { 9 } else { 19 }),
                    ..TextOptions::default()
                };
                if let Some(draw) = api.draw_ex {
                    draw(
                        handle,
                        dc,
                        part,
                        state,
                        text.as_ptr(),
                        length,
                        flags,
                        &raw mut r,
                        &raw const options,
                    );
                } else if let Some(draw) = api.draw {
                    draw(
                        handle,
                        dc,
                        part,
                        state,
                        text.as_ptr(),
                        length,
                        flags,
                        0,
                        &raw const r,
                    );
                }
                SelectObject(dc, previous);
                DeleteObject(font);
                close(handle);
                return;
            }
        }
        let font = caption_font();
        let previous = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, sys(if focused { 9 } else { 19 }));
        DrawTextW(dc, text.as_ptr(), length, &raw mut r, flags);
        SelectObject(dc, previous);
        DeleteObject(font);
    }
}
pub(crate) fn caption_font() -> windows_sys::Win32::Graphics::Gdi::HFONT {
    // SAFETY: NONCLIENTMETRICSW is plain data with its size set before the query.
    unsafe {
        let mut metrics: NONCLIENTMETRICSW = core::mem::zeroed();
        metrics.cbSize = core::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&raw mut metrics).cast(),
            0,
        );
        CreateFontIndirectW(&raw const metrics.lfCaptionFont)
    }
}
pub(crate) type Open = unsafe extern "system" fn(HWND, *const u16) -> *mut core::ffi::c_void;
pub(crate) type Close = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
pub(crate) type Draw = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    HDC,
    i32,
    i32,
    *const u16,
    i32,
    u32,
    u32,
    *const RECT,
) -> i32;
pub(crate) type DrawEx = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    HDC,
    i32,
    i32,
    *const u16,
    i32,
    u32,
    *mut RECT,
    *const TextOptions,
) -> i32;
/// `DTTOPTS` (uxtheme, Vista and later).
#[repr(C)]
#[derive(Default)]
pub(crate) struct TextOptions {
    pub(crate) size: u32,
    pub(crate) flags: u32,
    pub(crate) text: u32,
    pub(crate) border: u32,
    pub(crate) shadow: u32,
    pub(crate) shadow_type: i32,
    pub(crate) shadow_offset: POINT,
    pub(crate) border_size: i32,
    pub(crate) font_property: i32,
    pub(crate) color_property: i32,
    pub(crate) state: i32,
    pub(crate) apply_overlay: i32,
    pub(crate) glow_size: i32,
    pub(crate) callback: usize,
    pub(crate) parameter: isize,
}
// DTTOPTS is 72 bytes on x64: 56 bytes of 32-bit fields, then the callback
// pointer and LPARAM.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<TextOptions>() == 72);
pub(crate) type Font = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    i32,
    *mut windows_sys::Win32::Graphics::Gdi::LOGFONTW,
) -> i32;
pub(crate) type Background = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    HDC,
    i32,
    i32,
    *const RECT,
    *const RECT,
) -> i32;
/// uxtheme entry points, resolved once. uxtheme stays loaded by comctl32.
#[derive(Clone, Copy)]
pub(crate) struct Theme {
    pub(crate) open: Option<Open>,
    pub(crate) close: Option<Close>,
    pub(crate) draw: Option<Draw>,
    pub(crate) draw_ex: Option<DrawEx>,
    pub(crate) font: Option<Font>,
    pub(crate) background: Option<Background>,
}
pub(crate) fn theme() -> Theme {
    static ADDRESSES: [AtomicUsize; 7] = [const { AtomicUsize::new(0) }; 7];
    let [loaded, open, close, draw, draw_ex, font, attribute] = &ADDRESSES;
    if loaded.load(Ordering::Relaxed) == 0 {
        // SAFETY: Documented exports of the system uxtheme.dll (Vista and later).
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let module = LoadLibraryW(w!("uxtheme.dll"));
            for (slot, name) in [
                (open, c"OpenThemeData"),
                (close, c"CloseThemeData"),
                (draw, c"DrawThemeText"),
                (draw_ex, c"DrawThemeTextEx"),
                (font, c"GetThemeSysFont"),
                (attribute, c"DrawThemeBackground"),
            ] {
                if !module.is_null()
                    && let Some(address) = GetProcAddress(module, name.as_ptr().cast())
                {
                    slot.store(address as usize, Ordering::Relaxed);
                }
            }
        }
        loaded.store(1, Ordering::Relaxed);
    }
    let get = |slot: &AtomicUsize| {
        let address = slot.load(Ordering::Relaxed);
        // SAFETY: Each slot holds zero or the export with the matching signature.
        (address != 0)
            .then(|| unsafe { core::mem::transmute::<usize, unsafe extern "system" fn()>(address) })
    };
    // SAFETY: Function pointers are reinterpreted to their documented signatures.
    unsafe {
        Theme {
            open: get(open).map(|f| core::mem::transmute::<_, Open>(f)),
            close: get(close).map(|f| core::mem::transmute::<_, Close>(f)),
            draw: get(draw).map(|f| core::mem::transmute::<_, Draw>(f)),
            draw_ex: get(draw_ex).map(|f| core::mem::transmute::<_, DrawEx>(f)),
            font: get(font).map(|f| core::mem::transmute::<_, Font>(f)),
            background: get(attribute).map(|f| core::mem::transmute::<_, Background>(f)),
        }
    }
}
