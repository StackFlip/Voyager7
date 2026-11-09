//! Windows 7 Basic and Classic: the ☰ in the native title bar while the strip is
//! hidden, next to the caption icon, as `WordPad` places its Quick Access Toolbar.
//!
//! The frame stays native. `DefWindowProc` paints, sizes and hit-tests it: the
//! icon (system menu on click), caption buttons, drag, double-click, snap and
//! resize edges. After each native caption paint we redraw only the span from
//! the icon to the caption buttons: the native caption background (which hides
//! the native title there), the ☰, and the title text right of the ☰.
//! - Basic: the background is the visual style's own `WP_CAPTION` part
//!   (`DrawThemeBackground`, clipped to the span) and the text `DrawThemeText`
//!   in the theme's caption font.
//! - Classic and High Contrast: the system caption colours, as the gradient
//!   Windows draws when gradient captions are on, and the caption font.
//!
//! Two documented shortcuts were measured on Windows 7 Basic and rejected:
//! `SetWindowThemeAttribute(WTNCA_NODRAWCAPTION)` and `DrawCaption` on the
//! window both make the visual style stop drawing the frame (it falls back to
//! the unthemed frame and loses its rounded window region).
//!
//! State changes (hover, press, keyboard focus) invalidate only the frame, so
//! every overlay is drawn over a fresh native paint. Aero is not handled here: a
//! composited frame ignores nonclient GDI (see docs/w57-2026-11-08.txt).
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
        BDR_RAISEDINNER, BDR_SUNKENOUTER, BF_RECT, BITMAPINFO, BITMAPINFOHEADER, BitBlt,
        CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, DIB_RGB_COLORS, DT_END_ELLIPSIS,
        DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawEdge,
        DrawFocusRect, DrawTextW, GRADIENT_FILL_RECT_H, GRADIENT_RECT, GdiFlush, GdiGradientFill,
        GetSysColor, GetWindowDC, HDC, HGDIOBJ, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
        RedrawWindow, ReleaseDC, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
        TRIVERTEX,
    },
    UI::WindowsAndMessaging::{
        DefWindowProcW, GWL_STYLE, GetPropW, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        IsZoomed, NONCLIENTMETRICSW, RemovePropW, SPI_GETNONCLIENTMETRICS, SendMessageW, SetPropW,
        SetWindowLongPtrW, SystemParametersInfoW, TITLEBARINFOEX, WM_GETTITLEBARINFOEX, WS_VISIBLE,
    },
};
use windows_sys::w;

/// Nonclient hit code of the ☰. `HTOBJECT` is otherwise unused, so the default
/// window procedure neither sizes, moves nor opens a menu for it.
pub const HIT: usize = 19;

/// Windows 7 with DWM composition (Aero). Its frame ignores nonclient GDI, so
/// the strip keeps the ☰ there instead.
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
/// Turn the caption ☰ on or off; called by the strip host when its visibility
/// changes. Aero composition is never passed `on`.
pub fn set(window: HWND, on: bool) {
    if active(window) == on {
        return;
    }
    // SAFETY: Scalar property on the live owner; documented uxtheme attribute.
    unsafe {
        if on {
            SetPropW(window, w!("V7TitleMenu"), 1_usize as _);
        } else {
            RemovePropW(window, w!("V7TitleMenu"));
            RemovePropW(window, w!("V7TitleHover"));
        }
    }
    refresh(window);
}
/// Repaint the frame so the overlay is redrawn over a fresh native caption.
pub fn refresh(window: HWND) {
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
    caption: RECT,
    button: RECT,
    text: RECT,
    /// The repainted span: from the ☰ to the caption buttons.
    area: RECT,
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
        for (state, rect) in info.rgstate.iter().zip(info.rgrect.iter()).skip(2) {
            if state & 0x8000 == 0 && rect.right > rect.left {
                right = right.min(rect.left - frame.left);
            }
        }
        // The client's left offset is the frame width in every chrome.
        let mut origin = POINT::default();
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &raw mut origin);
        let border = (origin.x - frame.left).max(0);
        let menu = v7_core::caption::title_menu(
            [bar.left, bar.top, bar.right, bar.bottom],
            right,
            crate::system_dpi(),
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
                bottom: bar.bottom,
            },
            button: rect(menu.button),
            text: rect(menu.text),
            area: rect(menu.area),
        })
    }
}
/// The ☰ in client coordinates, for the accessible button and menu anchor.
pub fn button_client(window: HWND) -> Option<RECT> {
    let g = geometry(window)?;
    let mut origin = POINT::default();
    let mut frame = RECT::default();
    // SAFETY: Read-only coordinate queries on our live HWND.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &raw mut origin);
        GetWindowRect(window, &raw mut frame);
    }
    let (dx, dy) = (frame.left - origin.x, frame.top - origin.y);
    Some(RECT {
        left: g.button.left + dx,
        top: g.button.top + dy,
        right: g.button.right + dx,
        bottom: g.button.bottom + dy,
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
    let Some(g) = geometry(window) else {
        return false;
    };
    let mut frame = RECT::default();
    // SAFETY: Read-only window rectangle of our live HWND.
    unsafe {
        GetWindowRect(window, &raw mut frame);
    }
    let x = i32::from(long as i16) - frame.left;
    let y = i32::from((long >> 16) as i16) - frame.top;
    x >= g.button.left && x < g.button.right && y >= g.area.top && y < g.area.bottom
}

/// Nonclient messages while the caption ☰ is shown; None keeps native handling.
pub fn message(window: HWND, message: u32, word: usize, long: isize) -> Option<isize> {
    if !active(window) {
        return None;
    }
    // SAFETY: Called from the window procedure with its live HWND and arguments.
    unsafe {
        match message {
            // WM_NCPAINT: the native frame outside our span, then the span from
            // memory. The native title never reaches the screen there, so no
            // frame shows it between the native paint and the overlay.
            0x0085 => Some(nonclient_paint(window, word, long)),
            // WM_NCACTIVATE, WM_SETTEXT, WM_SETICON: DefWindowProc repaints the
            // whole caption itself (a visual style ignores WM_NCACTIVATE's -1).
            // Let it update its state as if hidden, then repaint the frame
            // through WM_NCPAINT above.
            0x0086 | 0x000c | 0x0080 => Some(unpainted(window, message, word, long)),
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
fn nonclient_paint(window: HWND, word: usize, long: isize) -> isize {
    let outside = outside(window, word);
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
    paint(window, None);
    result
}
/// Default processing that would paint the caption, run as if the window were
/// hidden (its state still changes), followed by one frame repaint.
fn unpainted(window: HWND, message: u32, word: usize, long: isize) -> isize {
    // SAFETY: Our own style bits are restored before return; scalar property.
    unsafe {
        if message == 0x0086 {
            SetPropW(
                window,
                w!("V7TitleActive"),
                (usize::from(word != 0) + 1) as _,
            );
        }
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        let visible = style & WS_VISIBLE as isize != 0;
        if visible {
            SetWindowLongPtrW(window, GWL_STYLE, style & !(WS_VISIBLE as isize));
        }
        let result = DefWindowProcW(window, message, word, long);
        if visible {
            SetWindowLongPtrW(window, GWL_STYLE, style);
            refresh(window);
        }
        result
    }
}
/// The `WM_NCPAINT` update region without the span `paint` redraws, in screen
/// coordinates; null keeps the native region (no overlay will be drawn).
fn outside(window: HWND, word: usize) -> windows_sys::Win32::Graphics::Gdi::HRGN {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, RGN_DIFF, RGN_ERROR};
    if crate::glass::mode(window) == 0 {
        return ptr::null_mut();
    }
    let Some(g) = geometry(window) else {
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
            frame.left + g.area.left,
            frame.top + g.area.top,
            frame.left + g.area.right,
            frame.top + g.area.bottom,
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
    // Before the first glass refresh the chrome is unknown; the strip host
    // refreshes the frame once it is.
    if crate::glass::mode(window) == 0 {
        return;
    }
    let Some(g) = geometry(window) else {
        return;
    };
    // SAFETY: Window DC and an owned memory DIB, both released before return.
    unsafe {
        // The last WM_NCACTIVATE state, which the native frame also paints.
        let focused =
            activation.unwrap_or_else(|| match GetPropW(window, w!("V7TitleActive")) as usize {
                0 => windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == window,
                state => state == 2,
            });
        let dc = GetWindowDC(window);
        if dc.is_null() {
            return;
        }
        let area = g.area;
        // The whole caption row in memory, so both backgrounds are drawn over
        // the native caption rectangle; only `area` is copied back.
        let row = RECT {
            left: 0,
            top: area.top,
            right: g.caption.right + g.caption.left,
            bottom: area.bottom,
        };
        if let Some(memory) = Memory::new(dc, &row) {
            let local = |r: RECT| RECT {
                left: r.left,
                top: r.top - row.top,
                right: r.right,
                bottom: r.bottom - row.top,
            };
            let themed = crate::glass::chrome(window) == v7_tab_strip::Chrome::Basic;
            background(
                &memory,
                window,
                (local(g.caption), local(area), row.top),
                themed,
                focused,
            );
            button(&memory, local(g.button), (themed, focused), state(window));
            title(window, memory.dc, local(g.text), themed, focused);
            GdiFlush();
            BitBlt(
                dc,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                memory.dc,
                area.left,
                0,
                SRCCOPY,
            );
        }
        ReleaseDC(window, dc);
        publish(window, &g);
    }
}
/// Erase the native title under `area` with the native caption background.
/// `DrawCaption` is never used: on a themed window it drops the visual style.
fn background(
    memory: &Memory,
    window: HWND,
    (caption, area, top): (RECT, RECT, i32),
    themed: bool,
    focused: bool,
) {
    // SAFETY: Drawing into our memory DC; the theme handle is closed before return.
    unsafe {
        let api = theme();
        if themed
            && let (Some(open), Some(close), Some(fill)) = (api.open, api.close, api.background)
        {
            let handle = open(ptr::null_mut(), w!("WINDOW"));
            if !handle.is_null() {
                // WP_CAPTION spans the frame's top edge and the caption row.
                let zoomed = IsZoomed(window) != 0;
                let part = if zoomed {
                    caption
                } else {
                    // Measured against the native frame: the part ends one
                    // row below the title bar rectangle.
                    RECT {
                        left: 0,
                        top: -top,
                        right: caption.right + caption.left,
                        bottom: caption.bottom + 1,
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
        // Classic and High Contrast: the caption colours, as a horizontal
        // gradient when the system draws gradient captions.
        let mut gradient = 0_i32;
        SystemParametersInfoW(0x1008, 0, (&raw mut gradient).cast(), 0);
        let from = sys(if focused { 2 } else { 3 });
        let to = if gradient != 0 {
            sys(if focused { 27 } else { 28 })
        } else {
            from
        };
        let vertex = |x: i32, y: i32, c: u32| TRIVERTEX {
            x,
            y,
            Red: ((c & 0xff) << 8) as u16,
            Green: (c & 0xff00) as u16,
            Blue: ((c >> 8) & 0xff00) as u16,
            Alpha: 0,
        };
        let vertices = [
            vertex(caption.left, caption.top, from),
            vertex(caption.right, caption.bottom, to),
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
fn state(window: HWND) -> (bool, bool, bool) {
    // SAFETY: Read-only scalar properties on our live HWND.
    unsafe {
        (
            !GetPropW(window, w!("V7TitleHover")).is_null(),
            !GetPropW(window, w!("V7AppMenuPressed")).is_null(),
            !GetPropW(window, w!("V7AppFocus")).is_null(),
        )
    }
}
/// Screen rectangle of the ☰ for acceptance probes (offset by 32768).
fn publish(window: HWND, g: &Geometry) {
    let mut frame = RECT::default();
    // SAFETY: Scalar properties on our live HWND.
    unsafe {
        GetWindowRect(window, &raw mut frame);
        for (name, value) in [
            (w!("V7TitleMenuLeft"), g.button.left + frame.left),
            (w!("V7TitleMenuTop"), g.button.top + frame.top),
            (w!("V7TitleMenuRight"), g.button.right + frame.left),
            (w!("V7TitleMenuBottom"), g.button.bottom + frame.top),
            (w!("V7TitleTextLeft"), g.text.left + frame.left),
        ] {
            SetPropW(window, name, (value + 32768) as usize as _);
        }
    }
}

/// A top-down 32-bit DIB with the current screen pixels of `area`.
struct Memory {
    dc: HDC,
    bitmap: HGDIOBJ,
    previous: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}
impl Memory {
    unsafe fn new(source: HDC, area: &RECT) -> Option<Self> {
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
            // Basic: the native background, without text, just painted.
            BitBlt(
                dc, 0, 0, width, height, source, area.left, area.top, SRCCOPY,
            );
            GdiFlush();
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }
    /// Blend `color` (0x00RRGGBB) into one pixel with `coverage`.
    fn blend(&self, x: i32, y: i32, color: u32, coverage: f32) {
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
            *pixel = out;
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

/// The ☰ as a Quick Access Toolbar command beside the caption icon, as `WordPad`
/// draws its caption commands: the glyph alone at rest, and a plate only on
/// hover, while pressed (menu open) and with keyboard focus.
/// - Basic: the menu's own blue ☰ icon (`v7_core::menu_icon`, the same glyph as
///   the menu's Application Menu item) on a pale glass plate; deeper while
///   pressed. Inactive, the icon fades as the native caption glyphs do.
/// - Classic and High Contrast: the glyph in the caption text colour; a flat
///   toolbar button's raised edge on hover and sunken edge while pressed, in
///   system colours only.
fn button(
    memory: &Memory,
    r: RECT,
    (themed, active): (bool, bool),
    (hot, pressed, focused): (bool, bool, bool),
) {
    let dpi = crate::system_dpi();
    let size = (16 * i32::from(dpi) + 48) / 96;
    let lit = hot || pressed || focused;
    let mut shift = 0;
    let mono;
    if themed {
        if lit {
            plate(memory, r, pressed, f32::from(dpi) / 96.0);
        }
        mono = None;
    } else {
        if lit {
            let mut edge = r;
            // SAFETY: System-drawn flat-button edge into our memory DC.
            unsafe {
                DrawEdge(
                    memory.dc,
                    &raw mut edge,
                    if pressed {
                        BDR_SUNKENOUTER
                    } else {
                        BDR_RAISEDINNER
                    },
                    BF_RECT,
                );
            }
        }
        shift = i32::from(pressed);
        let text = sys(if active { 9 } else { 19 }); // COLOR_(INACTIVE)CAPTIONTEXT
        mono = Some([text as u8, (text >> 8) as u8, (text >> 16) as u8]);
    }
    let fade = if themed && !active && !lit { 0.6 } else { 1.0 };
    let left = r.left + (r.right - r.left - size) / 2 + shift;
    let top = r.top + (r.bottom - r.top - size) / 2 + shift;
    for y in 0..size {
        for x in 0..size {
            let (alpha, [red, green, blue]) =
                v7_core::menu_icon::sample(v7_core::menu_icon::Glyph::Menu, size, mono, x, y);
            let color = u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue);
            memory.blend(left + x, top + y, color, alpha * fade);
        }
    }
    if focused {
        let inset = (2 * i32::from(dpi) + 48) / 96;
        let ring = RECT {
            left: r.left + inset,
            top: r.top + inset,
            right: r.right - inset,
            bottom: r.bottom - inset,
        };
        // SAFETY: Native dotted focus rectangle in our memory DC.
        unsafe {
            DrawFocusRect(memory.dc, &raw const ring);
        }
    }
}
/// Basic's hover plate: pale glass with a soft blue-grey outline and a white
/// inner rim; pressed, a deeper blue and no rim. Corners are anti-aliased.
fn plate(memory: &Memory, rect: RECT, pressed: bool, dpi: f32) {
    // (colour, coverage) at the top and bottom of each ring.
    type Stop = ([u8; 3], f32, f32);
    let (outline, rim, body): (Stop, Stop, Stop) = if pressed {
        (
            ([62, 92, 136], 0.70, 0.62),
            ([70, 104, 150], 0.30, 0.10),
            ([104, 146, 198], 0.42, 0.24),
        )
    } else {
        (
            ([92, 124, 166], 0.55, 0.48),
            ([255, 255, 255], 0.85, 0.55),
            ([255, 255, 255], 0.62, 0.28),
        )
    };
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
            let (color, top, bottom) = if distance > -1.0 {
                outline
            } else if distance > -2.0 {
                rim
            } else {
                body
            };
            let [red, green, blue] = color;
            let color = u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue);
            memory.blend(
                rect.left + x,
                rect.top + y,
                color,
                coverage * (top + (bottom - top) * along),
            );
        }
    }
}
fn sys(index: i32) -> u32 {
    // SAFETY: Read-only system colour.
    unsafe { GetSysColor(index) }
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
        if themed && let (Some(open), Some(close), Some(draw)) = (api.open, api.close, api.draw) {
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
                draw(
                    handle,
                    dc,
                    part,
                    if focused { 1 } else { 2 },
                    text.as_ptr(),
                    length,
                    flags,
                    0,
                    &raw const r,
                );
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
fn caption_font() -> windows_sys::Win32::Graphics::Gdi::HFONT {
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
type Open = unsafe extern "system" fn(HWND, *const u16) -> *mut core::ffi::c_void;
type Close = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
type Draw = unsafe extern "system" fn(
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
type Font = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    i32,
    *mut windows_sys::Win32::Graphics::Gdi::LOGFONTW,
) -> i32;
type Background = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    HDC,
    i32,
    i32,
    *const RECT,
    *const RECT,
) -> i32;
/// uxtheme entry points, resolved once. uxtheme stays loaded by comctl32.
#[derive(Clone, Copy)]
struct Theme {
    open: Option<Open>,
    close: Option<Close>,
    draw: Option<Draw>,
    font: Option<Font>,
    background: Option<Background>,
}
fn theme() -> Theme {
    static ADDRESSES: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
    let [loaded, open, close, draw, font, attribute] = &ADDRESSES;
    if loaded.load(Ordering::Relaxed) == 0 {
        // SAFETY: Documented exports of the system uxtheme.dll (Vista and later).
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let module = LoadLibraryW(w!("uxtheme.dll"));
            for (slot, name) in [
                (open, c"OpenThemeData"),
                (close, c"CloseThemeData"),
                (draw, c"DrawThemeText"),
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
            font: get(font).map(|f| core::mem::transmute::<_, Font>(f)),
            background: get(attribute).map(|f| core::mem::transmute::<_, Background>(f)),
        }
    }
}
