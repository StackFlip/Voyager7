//! Windows 7 (and Vista) with DWM composition: a custom frame, so the ☰ and the
//! administrator shield sit in the glass caption as they do in Basic and
//! Classic (`title7`), with the strip hidden for one tab (docs/history/w72-2026-11-10.txt).
//!
//! A composited frame ignores nonclient GDI (docs/history/w57-2026-11-08.txt), so the
//! caption becomes client area:
//! - `WM_NCCALCSIZE` removes the top of the nonclient area and keeps the
//!   native side and bottom borders. The removed rows (the caption band) are
//!   the native frame's top: the caption plus the top border, less what a
//!   maximized window hides off-screen. The client below the band keeps the
//!   native client's size and place.
//! - The frame is extended over the band (and the strip, when shown) with
//!   `DwmExtendFrameIntoClientArea` (`glass::refresh`), so the glass, the
//!   caption buttons and the frame edges stay the compositor's own.
//! - `DwmDefWindowProc` sees every message first, for the caption buttons'
//!   hit tests and hot and pressed states.
//! - Our `WM_NCHITTEST` gives the top border (resize), the icon (system menu),
//!   the ☰ (`title7::HIT`) and the rest of the band (caption, so drag,
//!   double-click and snap stay native).
//! - The band is drawn into a premultiplied 32-bit DIB and copied into the
//!   client: the small icon, the ☰ plate, the shield and the title with
//!   `DrawThemeTextEx` and the composited caption glow, at the places
//!   measured on the native Aero caption (Notepad at 96 DPI): the icon at the
//!   client's left edge, centred in the band; the title 5 px after it,
//!   centred in the band. With the ☰ or the shield the order and spacing are
//!   Basic's (`v7_core::caption::title_menu`).
//!
//! `WM_DWMCOMPOSITIONCHANGED` and `WM_THEMECHANGED` switch the frame on and off
//! live (the user switching the Aero and Basic themes): the frame is
//! recalculated and the strip host lays the window out again from `band`.
//! Basic, Classic and High Contrast keep `title7`'s native frame overlay;
//! Windows 8 and later never get here (`caption::legacy`).
//!
//! Known limit (docs/history/w72-2026-11-10.txt, also in the W71 build): when an
//! application turns composition off without a theme change
//! (`DwmEnableComposition`), uxtheme draws the Aero style uncomposited, and
//! after `title7` has painted its overlay there the compositor no longer draws
//! the window's frame when composition comes back. `settle` then gives that
//! window the native frame back (the ☰ in the strip, as in W71).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
use core::{
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
        CreateFontIndirectW, DIB_RGB_COLORS, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
        DT_VCENTER, DeleteDC, DeleteObject, GdiFlush, HDC, InvalidateRect, SRCCOPY, ScreenToClient,
        SelectObject, SetBkMode, TRANSPARENT,
    },
    UI::WindowsAndMessaging::{
        DI_NORMAL, DefWindowProcW, DrawIconEx, GCLP_HICONSM, GetClassLongPtrW, GetClientRect,
        GetPropW, GetSystemMetrics, GetWindowRect, GetWindowTextW, HICON, IsZoomed,
        NCCALCSIZE_PARAMS, RemovePropW, SM_CXPADDEDBORDER, SM_CXSMICON, SM_CYCAPTION,
        SM_CYSIZEFRAME, SM_CYSMICON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SendMessageW, SetPropW, SetWindowPos,
    },
};
use windows_sys::w;

/// Whether the custom frame should be on: Windows 7 or Vista, composition
/// enabled, and no High Contrast theme (which turns composition off anyway).
fn wanted() -> bool {
    crate::caption::legacy() && !crate::caption::high_contrast() && crate::title7::aero()
}
/// Whether this window has the Aero custom frame.
pub fn on(window: HWND) -> bool {
    // SAFETY: Read-only scalar property on a live HWND.
    unsafe { !GetPropW(window, w!("V7AeroFrame")).is_null() }
}
/// The glass caption band at the client top, in physical pixels; 0 without
/// the custom frame. The strip (when shown) and the terminal sit below it.
pub fn band(window: HWND) -> u32 {
    if !on(window) {
        return 0;
    }
    // SAFETY: Read-only scalar property on a live HWND.
    unsafe { GetPropW(window, w!("V7AeroBand")) as usize as u32 }
}
fn create(window: HWND) {
    // `window-decoration = none` has no frame to draw.
    if wanted() && !crate::placement::undecorated() {
        // SAFETY: Scalar property on the window being created.
        unsafe {
            SetPropW(window, w!("V7AeroFrame"), 1_usize as _);
        }
    }
}

type DefProc = unsafe extern "system" fn(HWND, u32, usize, isize, *mut isize) -> i32;
type Enabled = unsafe extern "system" fn(*mut i32) -> i32;
type Attribute = unsafe extern "system" fn(HWND, u32, *mut core::ffi::c_void, u32) -> i32;
type ThemeInt = unsafe extern "system" fn(*mut core::ffi::c_void, i32, i32, i32, *mut i32) -> i32;
type ThemeColor = unsafe extern "system" fn(*mut core::ffi::c_void, i32, i32, i32, *mut u32) -> i32;
/// dwmapi and uxtheme entry points used only here.
#[derive(Clone, Copy)]
struct Api {
    def: Option<DefProc>,
    attribute: Option<Attribute>,
    enabled: Option<Enabled>,
    theme_int: Option<ThemeInt>,
    theme_color: Option<ThemeColor>,
}
/// Resolved once; both libraries stay loaded (dwmapi by the DWM frame,
/// uxtheme by comctl32).
fn api() -> Api {
    static SLOTS: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
    let [loaded, def, attribute, enabled, int, color] = &SLOTS;
    if loaded.load(Ordering::Relaxed) == 0 {
        // SAFETY: Documented exports of the system DLLs (Vista and later).
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let dwm = LoadLibraryW(w!("dwmapi.dll"));
            let theme = LoadLibraryW(w!("uxtheme.dll"));
            for (module, slot, name) in [
                (dwm, def, c"DwmDefWindowProc"),
                (dwm, attribute, c"DwmGetWindowAttribute"),
                (dwm, enabled, c"DwmIsCompositionEnabled"),
                (theme, int, c"GetThemeInt"),
                (theme, color, c"GetThemeColor"),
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
        (address != 0).then_some(address)
    };
    // SAFETY: Each slot holds zero or the export with the matching signature.
    unsafe {
        Api {
            def: get(def).map(|a| core::mem::transmute::<usize, DefProc>(a)),
            attribute: get(attribute).map(|a| core::mem::transmute::<usize, Attribute>(a)),
            enabled: get(enabled).map(|a| core::mem::transmute::<usize, Enabled>(a)),
            theme_int: get(int).map(|a| core::mem::transmute::<usize, ThemeInt>(a)),
            theme_color: get(color).map(|a| core::mem::transmute::<usize, ThemeColor>(a)),
        }
    }
}
/// Whether DWM composition is on now (the export is resolved once).
///
/// While it is, `title7` paints nothing over the nonclient caption: the
/// compositor draws that frame and ignores nonclient GDI, and an application
/// drawing there under composition loses the compositor's frame (DWM's
/// documented fallback). This covers the moments between composition coming
/// back and `WM_DWMCOMPOSITIONCHANGED` reaching us.
pub fn composited() -> bool {
    let Some(enabled) = api().enabled else {
        return false;
    };
    let mut on = 0;
    // SAFETY: Scalar output of a documented dwmapi export.
    unsafe { enabled(&raw mut on) >= 0 && on != 0 }
}
/// The top border a maximized window hides above the monitor.
fn hidden() -> i32 {
    // SAFETY: Scalar system metrics.
    unsafe { GetSystemMetrics(SM_CYSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER) }
}
fn px(value: i32) -> i32 {
    (value * i32::from(crate::dpi::current()) + 48) / 96
}

/// Messages while the custom frame is on (`WM_NCCREATE`, composition and
/// theme changes always); None continues with the window's own handling.
pub fn message(window: HWND, message: u32, word: usize, long: isize) -> Option<isize> {
    // WM_NCCREATE: choose the frame before the first WM_NCCALCSIZE.
    if message == 0x0081 {
        create(window);
        return None;
    }
    // WM_DWMCOMPOSITIONCHANGED, WM_THEMECHANGED: switch the frame live.
    if matches!(message, 0x031e | 0x031a) && crate::caption::legacy() {
        switch(window);
        return None;
    }
    if !on(window) {
        return None;
    }
    // SAFETY: Called from the window procedure with its live HWND and arguments.
    unsafe {
        if let Some(def) = api().def {
            let mut result = 0;
            if def(window, message, word, long, &raw mut result) != 0 {
                return Some(result);
            }
        }
        match message {
            0x0113 if word == SETTLE => {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(window, SETTLE);
                settle(window);
                Some(0)
            }
            0x0083 => Some(calculate(window, word, long)),
            0x0084 => hit(window, long),
            // WM_NCACTIVATE: default processing (the compositor redraws the
            // frame in the new state); the band follows.
            0x0086 => {
                SetPropW(
                    window,
                    w!("V7AeroActive"),
                    (usize::from(word != 0) + 1) as _,
                );
                let result = DefWindowProcW(window, message, word, long);
                refresh(window);
                // Activation changes the strip's focused/unfocused chrome.
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, 0x804b, 0, 0);
                Some(result)
            }
            // WM_SETTEXT, WM_SETICON: native, then the band shows the change.
            0x000c | 0x0080 => {
                let result = DefWindowProcW(window, message, word, long);
                refresh(window);
                Some(result)
            }
            // WM_SIZE: the title's room and the caption buttons move, and a
            // maximize or restore changes the band (the glass follows it).
            0x0005 => {
                let strip = GetPropW(window, w!("V7TabHeight")) as usize as u32;
                let margin = GetPropW(window, w!("V7GlassMargin")) as usize as u32;
                if margin != band(window) + strip {
                    crate::glass::refresh(window, strip);
                }
                invalidate(window);
                None
            }
            // The ☰: hover, leave and press, shared with title7.
            0x00a0..=0x00a6 | 0x02a2 => crate::title7::pointer(window, message, word),
            _ => None,
        }
    }
}
/// `WM_NCCALCSIZE`: no top nonclient rows; the side and bottom borders stay
/// native. The rows removed are the band (what a maximized window hides above
/// the monitor stays nonclient).
fn calculate(window: HWND, word: usize, long: isize) -> isize {
    // SAFETY: lParam is the documented NCCALCSIZE_PARAMS or RECT for this call.
    unsafe {
        let rect = if word != 0 {
            ptr::addr_of_mut!((*(long as *mut NCCALCSIZE_PARAMS)).rgrc[0])
        } else {
            long as *mut RECT
        };
        let top = (*rect).top;
        DefWindowProcW(window, 0x0083, word, long);
        let hide = if IsZoomed(window) != 0 { hidden() } else { 0 };
        let native = (*rect).top - top;
        (*rect).top = top + hide;
        SetPropW(
            window,
            w!("V7AeroBand"),
            (native - hide).max(0) as usize as _,
        );
        0
    }
}
/// Turn the frame on or off for the current composition state.
fn switch(window: HWND) {
    // SAFETY: Read-only scalar property on our live HWND.
    let refused = unsafe { !GetPropW(window, w!("V7AeroRefused")).is_null() };
    let want = wanted() && !refused;
    if want == on(window) {
        return;
    }
    // SAFETY: Scalar properties and a frame recalculation on our live HWND.
    unsafe {
        if want {
            SetPropW(window, w!("V7AeroFrame"), 1_usize as _);
            // See `settle`.
            windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(window, SETTLE, 500, None);
        } else {
            RemovePropW(window, w!("V7AeroFrame"));
            RemovePropW(window, w!("V7AeroBand"));
            // The native caption's first paint is a full one (title7).
            SetPropW(window, w!("V7TitleFull"), 1_usize as _);
        }
        SetWindowPos(
            window,
            ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        // Lay the strip and the terminal out again (strip host, 0x804b).
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, 0x804b, 0, 0);
    }
}

/// Timer id: `settle`, after a live switch to Aero.
const SETTLE: usize = 0x5737;
/// Half a second after a live switch to Aero: when the compositor will not
/// draw this window's frame (`DWMWA_NCRENDERING_ENABLED` false, the known
/// limit in the module notes), the custom frame would leave the window with no
/// caption buttons. The window then keeps the native frame for the rest of its
/// life, with the ☰ in the strip, as before the custom frame.
fn settle(window: HWND) {
    let Some(attribute) = api().attribute else {
        return;
    };
    let mut enabled = 1_i32;
    // SAFETY: A sized scalar output for a documented attribute on our HWND.
    let read = unsafe { attribute(window, 1, (&raw mut enabled).cast(), 4) };
    if read < 0 || enabled != 0 || !on(window) {
        return;
    }
    // SAFETY: Scalar property on our live HWND.
    unsafe {
        SetPropW(window, w!("V7AeroRefused"), 1_usize as _);
        RemovePropW(window, w!("V7AeroFrame"));
        RemovePropW(window, w!("V7AeroBand"));
        SetWindowPos(
            window,
            ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let strip = GetPropW(window, w!("V7TabHeight")) as usize as u32;
        crate::glass::refresh(window, strip);
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, 0x804b, 0, 0);
    }
}
/// The band's parts in client coordinates (`v7_core::caption::glass_caption`).
fn layout(window: HWND) -> Option<v7_core::caption::GlassCaption> {
    let band = band(window) as i32;
    if band <= 0 {
        return None;
    }
    let mut client = RECT::default();
    // SAFETY: Read-only queries on our live HWND.
    let (icon, caption, zoomed, corner) = unsafe {
        GetClientRect(window, &raw mut client);
        (
            (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)),
            GetSystemMetrics(SM_CYCAPTION),
            IsZoomed(window) != 0,
            GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSIZE),
        )
    };
    let width = client.right;
    let metrics = v7_core::caption::GlassMetrics {
        band,
        width,
        icon,
        caption,
        buttons: buttons_left(window).unwrap_or(width - px(105)),
        border: if zoomed { 0 } else { hidden().min(band) },
        corner,
        dpi: crate::dpi::current(),
    };
    Some(v7_core::caption::glass_caption(
        metrics,
        crate::title7::active(window),
        crate::elevation::shield(),
    ))
}
/// The caption buttons' left edge in client x, from the compositor.
fn buttons_left(window: HWND) -> Option<i32> {
    let attribute = api().attribute?;
    let mut bounds = RECT::default();
    let mut frame = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: Sized output for a documented attribute (DWMWA_CAPTION_BUTTON_BOUNDS).
    unsafe {
        if attribute(
            window,
            5,
            (&raw mut bounds).cast(),
            core::mem::size_of::<RECT>() as u32,
        ) < 0
            || bounds.right <= bounds.left
        {
            return None;
        }
        GetWindowRect(window, &raw mut frame);
        ClientToScreen(window, &raw mut origin);
    }
    // The bounds are relative to the window rectangle.
    Some(bounds.left + frame.left - origin.x)
}
/// `WM_NCHITTEST` inside the band; None below it (the strip host's).
fn hit(window: HWND, long: isize) -> Option<isize> {
    // SAFETY: Default processing and a coordinate conversion on our live HWND.
    unsafe {
        let native = DefWindowProcW(window, 0x0084, 0, long);
        // The side and bottom borders, and anything outside the window.
        if native != 1 {
            return Some(native);
        }
        let mut point = POINT {
            x: i32::from(long as i16),
            y: i32::from((long >> 16) as i16),
        };
        ScreenToClient(window, &raw mut point);
        layout(window)?
            .hit(point.x, point.y)
            .map(|code| code as isize)
    }
}
/// Whether a screen point is on the ☰.
pub fn over(window: HWND, long: isize) -> bool {
    let Some(g) = layout(window) else {
        return false;
    };
    let Some([left, _, right, _]) = g.menu.button else {
        return false;
    };
    let mut point = POINT {
        x: i32::from(long as i16),
        y: i32::from((long >> 16) as i16),
    };
    // SAFETY: Coordinate conversion on our live HWND.
    unsafe {
        ScreenToClient(window, &raw mut point);
    }
    point.x >= left && point.x < right && point.y >= g.metrics.border && point.y < g.metrics.band
}
/// The ☰ in client coordinates, for the accessible button and the menu anchor.
pub fn button_client(window: HWND) -> Option<RECT> {
    Some(rect(layout(window)?.menu.button?))
}
fn rect([left, top, right, bottom]: [i32; 4]) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

/// Repaint the band through `WM_PAINT` now.
pub fn refresh(window: HWND) {
    invalidate(window);
    // SAFETY: Synchronous paint of our own window's update region.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::UpdateWindow(window);
    }
}
fn invalidate(window: HWND) {
    let band = band(window) as i32;
    if band <= 0 {
        return;
    }
    let mut client = RECT::default();
    // SAFETY: Invalidation of our own client rows; no erase (legacy skips it).
    unsafe {
        GetClientRect(window, &raw mut client);
        client.bottom = band;
        InvalidateRect(window, &raw const client, 0);
    }
}
/// `WM_PAINT`: the band, drawn in memory and copied once.
pub fn paint(window: HWND, dc: HDC) {
    let Some(g) = layout(window) else {
        return;
    };
    let (width, band) = (g.metrics.width, g.metrics.band);
    let Some(memory) = crate::title7::Memory::glass(width.max(1), band) else {
        return;
    };
    let focused = focused(window);
    icon(window, &memory, rect(g.icon));
    if let Some(button) = g.menu.button {
        crate::title7::button(&memory, rect(button), true, crate::title7::state(window));
    }
    if let Some(shield) = g.menu.shield {
        crate::title7::shield(&memory, rect(shield), focused);
    }
    let [_, _, right, _] = g.menu.text;
    let left = g.text;
    // SAFETY: GDI flush before text drawing into the same DIB.
    unsafe {
        GdiFlush();
    }
    title(
        window,
        &memory,
        RECT {
            left,
            top: 0,
            right,
            bottom: band,
        },
        focused,
    );
    // SAFETY: Our memory DC into the caller's paint DC.
    unsafe {
        GdiFlush();
        BitBlt(dc, 0, 0, width, band, memory.dc, 0, 0, SRCCOPY);
    }
    publish(window, &g, left);
}
/// The frame's active state: the last `WM_NCACTIVATE`, else the window's.
fn focused(window: HWND) -> bool {
    // SAFETY: Read-only scalar property and window information.
    unsafe {
        match GetPropW(window, w!("V7AeroActive")) as usize {
            0 => {
                let mut info: windows_sys::Win32::UI::WindowsAndMessaging::WINDOWINFO =
                    core::mem::zeroed();
                info.cbSize = core::mem::size_of_val(&info) as u32;
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowInfo(window, &raw mut info)
                    != 0
                    && info.dwWindowStatus & 1 != 0
            }
            state => state == 2,
        }
    }
}
/// The window's small icon, as the native caption picks it.
fn small_icon(window: HWND) -> HICON {
    // SAFETY: Read-only icon queries on our live HWND.
    unsafe {
        for kind in [0_usize, 2] {
            // WM_GETICON: ICON_SMALL, then ICON_SMALL2 (derived from the big one).
            let icon = SendMessageW(window, 0x007f, kind, 0) as HICON;
            if !icon.is_null() {
                return icon;
            }
            if kind == 0 {
                let class = GetClassLongPtrW(window, GCLP_HICONSM) as HICON;
                if !class.is_null() {
                    return class;
                }
            }
        }
        ptr::null_mut()
    }
}
/// The icon on glass. It is drawn on opaque black and on opaque white; the
/// two results give each pixel's coverage and premultiplied colour exactly,
/// whatever blending the icon's format gets from `DrawIconEx`.
fn icon(window: HWND, memory: &crate::title7::Memory, r: RECT) {
    let icon = small_icon(window);
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    if icon.is_null() || width <= 0 || height <= 0 {
        return;
    }
    // SAFETY: Drawing a live icon handle into the scratch DC.
    let draw = |dc| unsafe {
        DrawIconEx(dc, 0, 0, icon, width, height, 0, ptr::null_mut(), DI_NORMAL);
    };
    let (Some(black), Some(white)) = (
        scratch(width, height, 0xff00_0000, draw),
        scratch(width, height, 0xffff_ffff, draw),
    ) else {
        return;
    };
    for y in 0..height {
        for x in 0..width {
            let i = (y * width + x) as usize;
            let (Some(&b), Some(&w)) = (black.get(i), white.get(i)) else {
                continue;
            };
            // Per channel: white - black = 255 * (1 - alpha).
            let mut gap = 0;
            for shift in [0, 8, 16] {
                gap += ((w >> shift) & 0xff).saturating_sub((b >> shift) & 0xff);
            }
            let alpha = 255 - (gap + 1) / 3;
            if alpha == 0 {
                continue;
            }
            let mut value = alpha << 24;
            for shift in [0, 8, 16] {
                value |= ((b >> shift) & 0xff).min(alpha) << shift;
            }
            memory.set(r.left + x, r.top + y, value);
        }
    }
}
/// `draw` into a `width` x `height` 32-bit DIB filled with `fill`; the pixels.
fn scratch(
    width: i32,
    height: i32,
    fill: u32,
    draw: impl FnOnce(HDC),
) -> Option<alloc::vec::Vec<u32>> {
    if width <= 0 || height <= 0 || width > 8192 || height > 512 {
        return None;
    }
    // SAFETY: A bounded DIB of our own, released before return.
    unsafe {
        let dc = CreateCompatibleDC(ptr::null_mut());
        let mut info: BITMAPINFO = core::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..core::mem::zeroed()
        };
        let mut bits: *mut core::ffi::c_void = ptr::null_mut();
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
        let pixels = core::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        pixels.fill(fill);
        draw(dc);
        GdiFlush();
        let copy = pixels.to_vec();
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        Some(copy)
    }
}
/// The title as the compositor draws native Aero captions: the theme's
/// caption font and text colour, on the composited caption glow, in
/// `ClearType` when the system smooths text with it (measured against Notepad:
/// DWM's caption title has `ClearType` colour fringes on Windows 7).
///
/// `DrawThemeTextEx` composites the glow with premultiplied alpha but only
/// draws greyscale text. So it draws the glow with white glyphs (which vanish
/// into the glow), and the glyphs are drawn again from a `ClearType` coverage
/// mask (`glyphs`).
fn title(window: HWND, memory: &crate::title7::Memory, r: RECT, focused: bool) {
    if r.right <= r.left {
        return;
    }
    let mut text = [0_u16; 512];
    // SAFETY: Bounded buffer; the theme handle and font are released before return.
    unsafe {
        let length = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
        let Some(text) = text.get(..usize::try_from(length).unwrap_or(0)) else {
            return;
        };
        let api = crate::title7::theme();
        let (Some(open), Some(close), false) = (api.open, api.close, text.is_empty()) else {
            return;
        };
        let handle = open(ptr::null_mut(), w!("CompositedWindow::Window"));
        if handle.is_null() {
            return;
        }
        let font = font(handle);
        // WP_CAPTION / WP_MAXCAPTION; CS_ACTIVE / CS_INACTIVE.
        let part = if IsZoomed(window) != 0 { 5 } else { 1 };
        let state = if focused { 1 } else { 2 };
        let Api {
            theme_int,
            theme_color,
            ..
        } = self::api();
        let mut glow = 0;
        // TMT_TEXTGLOWSIZE
        if theme_int.is_none_or(|int| int(handle, part, state, 2425, &raw mut glow) < 0)
            || glow <= 0
        {
            glow = px(10);
        }
        let mut ink = 0_u32;
        // TMT_TEXTCOLOR
        if theme_color.is_none_or(|color| color(handle, part, state, 3803, &raw mut ink) < 0) {
            ink = 0;
        }
        SetPropW(window, w!("V7AeroGlow"), glow as usize as _);
        if let Some(draw) = api.draw_ex {
            let options = crate::title7::TextOptions {
                size: core::mem::size_of::<crate::title7::TextOptions>() as u32,
                // DTT_TEXTCOLOR | DTT_COMPOSITED | DTT_GLOWSIZE
                flags: 0x0001 | 0x2000 | 0x0800,
                text: 0x00ff_ffff,
                glow_size: glow,
                ..crate::title7::TextOptions::default()
            };
            let previous = SelectObject(memory.dc, font);
            let mut glowing = r;
            draw(
                handle,
                memory.dc,
                part,
                state,
                text.as_ptr(),
                text.len() as i32,
                TEXT,
                &raw mut glowing,
                &raw const options,
            );
            SelectObject(memory.dc, previous);
            GdiFlush();
        }
        close(handle);
        glyphs(memory, font, text, r, ink);
        DeleteObject(font);
    }
}
/// The theme's caption font, in `ClearType`'s natural widths when the system
/// uses `ClearType`, as DWM lays its title out.
fn font(handle: *mut core::ffi::c_void) -> windows_sys::Win32::Graphics::Gdi::HFONT {
    // SAFETY: A sized LOGFONT output for a documented theme query.
    unsafe {
        let mut logfont: windows_sys::Win32::Graphics::Gdi::LOGFONTW = core::mem::zeroed();
        if crate::title7::theme()
            .font
            .is_some_and(|f| f(handle, 801, &raw mut logfont) >= 0)
        {
            if cleartype() {
                logfont.lfQuality = 6; // CLEARTYPE_NATURAL_QUALITY
            }
            CreateFontIndirectW(&raw const logfont)
        } else {
            crate::title7::caption_font()
        }
    }
}
/// Whether the system smooths text with `ClearType` (`SPI_GETFONTSMOOTHING`,
/// `SPI_GETFONTSMOOTHINGTYPE`); DWM's caption title follows it.
fn cleartype() -> bool {
    let (mut on, mut kind) = (0_i32, 0_u32);
    // SAFETY: Scalar outputs of documented system parameters.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x004a,
            0,
            (&raw mut on).cast(),
            0,
        );
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x200a,
            0,
            (&raw mut kind).cast(),
            0,
        );
    }
    on != 0 && kind == 2
}
const TEXT: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
/// The title's glyphs over the glow: drawn black on opaque white with the
/// system's text smoothing, which gives one coverage value per colour channel
/// (`ClearType`) or one for all three (greyscale), then `ink` blended over the
/// glow with that coverage.
///
/// Measured against Notepad's caption (docs/history/w72-2026-11-10.txt): DWM lays the
/// title out with `ClearType`'s natural widths (`cleartype`) and its strokes
/// are heavier than one GDI pass; the coverage applied twice matched best.
fn glyphs(
    memory: &crate::title7::Memory,
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
    text: &[u16],
    r: RECT,
    ink: u32,
) {
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    // SAFETY: Our font selected into the scratch DC and restored.
    let mask = scratch(width, height, 0x00ff_ffff, |dc| unsafe {
        let previous = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        windows_sys::Win32::Graphics::Gdi::SetTextColor(dc, 0);
        let mut local = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        windows_sys::Win32::Graphics::Gdi::DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &raw mut local,
            TEXT,
        );
        SelectObject(dc, previous);
    });
    let Some(mask) = mask else {
        return;
    };
    // COLORREF (0x00BBGGRR) to the DIB's channel order: blue, green, red.
    let tint = [(ink >> 16) & 0xff, (ink >> 8) & 0xff, ink & 0xff];
    for y in 0..height {
        for x in 0..width {
            let Some(&sample) = mask.get((y * width + x) as usize) else {
                continue;
            };
            if sample & 0x00ff_ffff == 0x00ff_ffff {
                continue;
            }
            let (column, row) = (r.left + x, r.top + y);
            let under = memory.pixel(column, row);
            let mut out = 0;
            let mut most = 0;
            for (channel, shift) in tint.iter().zip([0, 8, 16]) {
                // Struck twice: DWM's title is heavier than one GDI pass.
                let mut cover = 255 - ((sample >> shift) & 0xff);
                cover = 255 - (255 - cover) * (255 - cover) / 255;
                most = most.max(cover);
                let below = (under >> shift) & 0xff;
                out |= ((channel * cover + below * (255 - cover) + 127) / 255) << shift;
            }
            let alpha = under >> 24;
            out |= ((255 * most + alpha * (255 - most) + 127) / 255) << 24;
            memory.set(column, row, out);
        }
    }
}
/// Screen rectangles for acceptance probes (offset by 32768), as `title7`
/// publishes them.
fn publish(window: HWND, g: &v7_core::caption::GlassCaption, text: i32) {
    let mut origin = POINT::default();
    // SAFETY: Scalar properties on our live HWND.
    unsafe {
        ClientToScreen(window, &raw mut origin);
        let set = |name: *const u16, value: i32| {
            SetPropW(window, name, (value + 32768) as usize as _);
        };
        set(w!("V7TitleTextLeft"), text + origin.x);
        let menu = [
            w!("V7TitleMenuLeft"),
            w!("V7TitleMenuTop"),
            w!("V7TitleMenuRight"),
            w!("V7TitleMenuBottom"),
        ];
        match g.menu.button {
            Some([left, top, right, bottom]) => {
                for (name, value) in menu.into_iter().zip([
                    left + origin.x,
                    top + origin.y,
                    right + origin.x,
                    bottom + origin.y,
                ]) {
                    set(name, value);
                }
            }
            None => {
                for name in menu {
                    RemovePropW(window, name);
                }
            }
        }
        if let Some([left, top, right, bottom]) = g.menu.shield {
            set(w!("V7TitleShieldLeft"), left + origin.x);
            set(w!("V7TitleShieldTop"), top + origin.y);
            set(w!("V7TitleShieldRight"), right + origin.x);
            set(w!("V7TitleShieldBottom"), bottom + origin.y);
        }
        set(w!("V7AeroIconRight"), g.icon[2] + origin.x);
    }
}
