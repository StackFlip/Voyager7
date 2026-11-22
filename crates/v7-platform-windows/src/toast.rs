//! Ghostty's in-app toast: "Copied to clipboard" or "Reloaded the
//! configuration", centred near the bottom of the terminal for three seconds,
//! with a close button. One toast per window; a new one replaces the text and
//! restarts the timer, and hovering pauses it.
//!
//! The toast is a layered popup owned by the terminal window, so it stays
//! just above it and never above other applications. It never takes
//! activation or keyboard focus: `WS_EX_NOACTIVATE`, `SW_SHOWNOACTIVATE` and
//! `MA_NOACTIVATE`, and its close button is painted and hit-tested rather
//! than a focusable child. Outside the pill it is transparent to the mouse.
//!
//! Windows 7 Aero and Basic and Windows 8 and later draw Ghostty's translucent
//! black pill (`v7_core::toast`) with per-pixel alpha, which works with and
//! without desktop composition. Classic and High Contrast draw an opaque
//! rectangle in the system tooltip colours. Screen readers hear the text as
//! a system alert.
// Bounded physical pixel geometry.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
use crate::look::{self, Look, wide};
use alloc::{boxed::Box, vec::Vec};
use core::ptr;
use v7_core::toast::{FADE_MS, Hit, Layout, TIMEOUT_MS};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
            COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_INFOBK, COLOR_INFOTEXT, COLOR_WINDOWFRAME,
            ClientToScreen, CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW,
            DIB_RGB_COLORS, DT_CENTER, DeleteDC, DeleteObject, GdiFlush, GetDC, HDC, HFONT,
            LOGFONTW, ReleaseDC, SelectObject,
        },
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
                GetClientRect, GetPropW, GetWindow, GetWindowLongPtrW, GetWindowRect, IDC_ARROW,
                IsIconic, IsWindow, IsWindowVisible, KillTimer, LoadCursorW, MA_NOACTIVATE,
                NONCLIENTMETRICSW, RegisterClassW, RemovePropW, SPI_GETNONCLIENTMETRICS,
                SW_SHOWNOACTIVATE, SetPropW, SetTimer, SetWindowLongPtrW, SetWindowTextW,
                ShowWindow, SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow, WM_LBUTTONUP,
                WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_TIMER,
                WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    w,
};

/// Dismiss timer and fade frame timer on the toast window.
const DISMISS: usize = 1;
const FADE: usize = 2;
const FRAME_MS: u32 = 15;
/// Toasts are short phrases; longer text is cut.
const TEXT_MAX: usize = 120;
/// Sent when the pointer leaves a window tracked with `TrackMouseEvent`.
const WM_MOUSELEAVE: u32 = 0x02a3;
/// `HTTRANSPARENT`: clicks beside the pill reach the terminal below.
const TRANSPARENT: LRESULT = -1;
/// `EVENT_SYSTEM_ALERT` and `EVENT_OBJECT_NAMECHANGE` for screen readers.
const EVENT_SYSTEM_ALERT: u32 = 0x0002;
const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;
/// The owner's property holding its toast.
const PROPERTY: *const u16 = w!("V7Toast");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    /// Ghostty's translucent black pill.
    Pill,
    /// Classic and High Contrast: opaque system tooltip colours.
    System,
}

#[derive(Clone, Copy, Debug)]
struct Fade {
    start: i64,
    showing: bool,
}

#[derive(Debug)]
struct State {
    look: Look,
    /// Pill text: the semibold message font with grayscale anti-aliasing,
    /// whose coverage composes over the translucent background.
    font: HFONT,
    /// Marlett, for the System style's close glyph.
    glyphs: HFONT,
    style: Style,
    text: Vec<u16>,
    layout: Layout,
    hover: Hit,
    fade: Option<Fade>,
    alpha: u8,
    animate: bool,
}
impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: The toast that drew with these fonts has been destroyed.
        unsafe {
            DeleteObject(self.font);
            DeleteObject(self.glyphs);
        }
    }
}

/// Show `text` in `owner`'s toast, replacing any text it shows. Nothing is
/// shown while the owner is minimized or hidden.
pub fn show(owner: HWND, text: &str) {
    // SAFETY: Window queries and creation on the owner's UI thread.
    unsafe {
        if owner.is_null() || IsWindow(owner) == 0 || IsIconic(owner) != 0 {
            return;
        }
        if IsWindowVisible(owner) == 0 {
            return;
        }
    }
    let text: Vec<u16> = text
        .chars()
        .take(TEXT_MAX)
        .collect::<alloc::string::String>()
        .encode_utf16()
        .collect();
    let existing = current(owner);
    if !existing.is_null()
        && let Some(state) = state(existing)
    {
        state.text = text;
        state.hover = Hit::Outside;
        if state.fade.is_some_and(|f| !f.showing) {
            state.fade = None;
            state.alpha = u8::MAX;
            // SAFETY: The fade timer belongs to this live toast.
            unsafe {
                KillTimer(existing, FADE);
            }
        }
        announce(existing, state, EVENT_OBJECT_NAMECHANGE);
        place(owner, existing, state);
        restart(existing);
        return;
    }
    create(owner, text);
}

/// Keep the toast centred at the bottom of its owner (`WM_MOVE`, `WM_SIZE`);
/// a minimized owner drops it.
pub fn follow(owner: HWND) {
    let toast = current(owner);
    if toast.is_null() {
        return;
    }
    // SAFETY: Both windows belong to this UI thread.
    unsafe {
        if IsIconic(owner) != 0 {
            DestroyWindow(toast);
            return;
        }
    }
    if let Some(state) = state(toast) {
        place(owner, toast, state);
    }
}

fn current(owner: HWND) -> HWND {
    // SAFETY: Scalar property on the live owner; validated before use.
    unsafe {
        let toast = GetPropW(owner, PROPERTY);
        if toast.is_null() || IsWindow(toast) == 0 {
            return ptr::null_mut();
        }
        toast
    }
}

fn state<'a>(toast: HWND) -> Option<&'a mut State> {
    // SAFETY: The pointer is installed at WM_NCCREATE and cleared at
    // WM_NCDESTROY; the toast is used only on this thread.
    unsafe { (GetWindowLongPtrW(toast, GWLP_USERDATA) as *mut State).as_mut() }
}

fn create(owner: HWND, text: Vec<u16>) {
    let look = Look::new();
    let style = if look.contrast
        || (crate::caption::legacy()
            && crate::glass::chrome(owner) == v7_tab_strip::Chrome::Classic)
    {
        Style::System
    } else {
        Style::Pill
    };
    let mut animate = 1_i32;
    // SAFETY: SPI writes a BOOL on this thread; failure conservatively disables motion.
    unsafe {
        if SystemParametersInfoW(0x1042, 0, (&raw mut animate).cast(), 0) == 0 {
            animate = 0;
        }
    }
    let animate = animate != 0;
    let state = Box::new(State {
        font: pill_font(),
        glyphs: marlett(&look),
        look,
        style,
        text,
        layout: v7_core::toast::layout(16, 0, 0, true),
        hover: Hit::Outside,
        fade: animate.then(|| Fade {
            start: crate::fonts::ticks(),
            showing: true,
        }),
        alpha: if animate { 0 } else { u8::MAX },
        animate,
    });
    let class = w!("Voyager7Toast");
    // SAFETY: The class and state outlive creation; the window takes ownership
    // of the state pointer and frees it at WM_NCDESTROY.
    unsafe {
        let definition = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: class,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        // A second registration fails harmlessly with the class already present.
        RegisterClassW(&raw const definition);
        let toast = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            ptr::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            Box::into_raw(state).cast(),
        );
        if toast.is_null() {
            return;
        }
        SetPropW(owner, PROPERTY, toast);
        let Some(state) = self::state(toast) else {
            DestroyWindow(toast);
            return;
        };
        place(owner, toast, state);
        ShowWindow(toast, SW_SHOWNOACTIVATE);
        announce(toast, state, EVENT_SYSTEM_ALERT);
        if state.animate {
            SetTimer(toast, FADE, FRAME_MS, None);
        }
        restart(toast);
    }
}

/// Name the toast after its text and tell assistive technology.
fn announce(toast: HWND, state: &State, event: u32) {
    let name: Vec<u16> = state.text.iter().copied().chain(Some(0)).collect();
    // SAFETY: The terminated text outlives the synchronous calls.
    unsafe {
        SetWindowTextW(toast, name.as_ptr());
        windows_sys::Win32::UI::Accessibility::NotifyWinEvent(event, toast, -4, 0);
    }
}

fn restart(toast: HWND) {
    // SAFETY: The timer belongs to this live toast; destruction cancels it.
    unsafe {
        SetTimer(toast, DISMISS, TIMEOUT_MS, None);
    }
}

/// The semibold message font with grayscale anti-aliasing.
fn pill_font() -> HFONT {
    // SAFETY: NONCLIENTMETRICSW is plain data; the size is set before the query.
    unsafe {
        let mut metrics: NONCLIENTMETRICSW = core::mem::zeroed();
        metrics.cbSize = u32::try_from(core::mem::size_of::<NONCLIENTMETRICSW>()).unwrap_or(0);
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&raw mut metrics).cast(),
            0,
        );
        let mut font = metrics.lfMessageFont;
        let segoe = wide("Segoe UI");
        if font.lfFaceName.get(..segoe.len()) == Some(segoe.as_slice()) {
            font.lfFaceName.fill(0);
            for (slot, unit) in font
                .lfFaceName
                .iter_mut()
                .zip("Segoe UI Semibold".encode_utf16())
            {
                *slot = unit;
            }
        } else {
            font.lfWeight = 700;
        }
        // ANTIALIASED_QUALITY: coverage without ClearType colour fringes.
        font.lfQuality = 4;
        CreateFontIndirectW(&raw const font)
    }
}

fn marlett(look: &Look) -> HFONT {
    // SAFETY: Marlett ships with every Windows version; the LOGFONT is copied.
    unsafe {
        let mut font: LOGFONTW = core::mem::zeroed();
        font.lfHeight = -look.unit.1 * 3 / 4;
        font.lfCharSet = 2;
        for (slot, unit) in font.lfFaceName.iter_mut().zip("Marlett".encode_utf16()) {
            *slot = unit;
        }
        CreateFontIndirectW(&raw const font)
    }
}

/// Lay out for the owner's client width, centre at its bottom, and redraw.
fn place(owner: HWND, toast: HWND, state: &mut State) {
    let mut client = RECT::default();
    // SAFETY: Query of the live owner into a writable local.
    unsafe {
        GetClientRect(owner, &raw mut client);
    }
    let look = &state.look;
    let (height, font) = match state.style {
        Style::Pill => (look.y(20), state.font),
        Style::System => (look.y(16), look.body),
    };
    let text = text_width(font, &state.text);
    state.layout = v7_core::toast::layout(
        height,
        text,
        client.right - 2 * look.x(8),
        state.style == Style::Pill,
    );
    let layout = state.layout;
    let mut origin = POINT {
        x: (client.right - layout.size.0) / 2,
        y: client.bottom - look.y(12) - layout.pill.1 - layout.margin,
    };
    // SAFETY: Conversion for the live owner.
    unsafe {
        ClientToScreen(owner, &raw mut origin);
    }
    render(toast, state, Some(origin));
}

fn text_width(font: HFONT, text: &[u16]) -> i32 {
    let mut size = SIZE::default();
    // SAFETY: The screen DC is borrowed, restored and released on this thread.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, font);
        windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
            dc,
            text.as_ptr(),
            i32::try_from(text.len()).unwrap_or(0),
            &raw mut size,
        );
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
    }
    size.cx
}

/// Draw the toast into a premultiplied 32-bit DIB and hand it to the layered
/// window, at `origin` when it moves.
fn render(toast: HWND, state: &State, origin: Option<POINT>) {
    let (width, height) = state.layout.size;
    if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return;
    }
    // SAFETY: The DIB section, memory DC and fonts are created, selected,
    // restored and deleted within this call on the UI thread; the header
    // describes the pixel buffer exactly.
    unsafe {
        let screen = GetDC(ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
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
            ReleaseDC(ptr::null_mut(), screen);
            return;
        }
        let previous = SelectObject(dc, bitmap);
        let pixels = core::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        match state.style {
            Style::Pill => pill(dc, state, pixels),
            Style::System => system(dc, state, pixels),
        }
        let source = POINT::default();
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: state.alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            toast,
            screen,
            origin.as_ref().map_or(ptr::null(), core::ptr::from_ref),
            &raw const size,
            dc,
            &raw const source,
            0,
            &raw const blend,
            ULW_ALPHA,
        );
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(ptr::null_mut(), screen);
    }
}

fn text_rect(layout: &Layout) -> RECT {
    RECT {
        left: layout.text[0],
        top: layout.text[1],
        right: layout.text[2],
        bottom: layout.text[3],
    }
}

/// White text coverage on black, then each pixel composed by `v7_core::toast`.
fn pill(dc: HDC, state: &State, pixels: &mut [u32]) {
    pixels.fill(0);
    let text = alloc::string::String::from_utf16_lossy(&state.text);
    look::text(
        dc,
        state.font,
        0x00ff_ffff,
        &text_rect(&state.layout),
        &text,
        look::LINE,
    );
    // SAFETY: GDI finishes drawing into the DIB before the CPU reads it.
    unsafe {
        GdiFlush();
    }
    let layout = &state.layout;
    let width = layout.size.0;
    let hover = state.hover == Hit::Close;
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = (index as i32 % width, index as i32 / width);
        // Grayscale text: every channel holds the coverage.
        let coverage = ((*pixel >> 8) & 0xff) as u8;
        *pixel = u32::from_le_bytes(v7_core::toast::shade(layout, x, y, coverage, hover));
    }
}

/// Opaque rectangle in tooltip colours with a one-pixel frame.
fn system(dc: HDC, state: &State, pixels: &mut [u32]) {
    let look = &state.look;
    let layout = &state.layout;
    let outer = RECT {
        left: 0,
        top: 0,
        right: layout.size.0,
        bottom: layout.size.1,
    };
    look::fill(dc, &outer, look::sys(COLOR_WINDOWFRAME));
    let inner = RECT {
        left: 1,
        top: 1,
        right: outer.right - 1,
        bottom: outer.bottom - 1,
    };
    look::fill(dc, &inner, look::sys(COLOR_INFOBK));
    let text = alloc::string::String::from_utf16_lossy(&state.text);
    look::text(
        dc,
        look.body,
        look::sys(COLOR_INFOTEXT),
        &text_rect(layout),
        &text,
        look::LINE,
    );
    let r = layout.close_radius as i32;
    let close = RECT {
        left: layout.close.0 as i32 - r,
        top: layout.close.1 as i32 - r,
        right: layout.close.0 as i32 + r,
        bottom: layout.close.1 as i32 + r,
    };
    let ink = if state.hover == Hit::Close {
        look::fill(dc, &close, look::sys(COLOR_HIGHLIGHT));
        look::sys(COLOR_HIGHLIGHTTEXT)
    } else {
        look::sys(COLOR_INFOTEXT)
    };
    // Marlett "r" is the system close glyph.
    look::text(dc, state.glyphs, ink, &close, "r", DT_CENTER | look::LINE);
    // SAFETY: GDI finishes drawing into the DIB before the CPU reads it.
    unsafe {
        GdiFlush();
    }
    // GDI leaves alpha zero; the rectangle is opaque.
    for pixel in pixels.iter_mut() {
        *pixel |= 0xff00_0000;
    }
}

fn point(l: LPARAM) -> (i32, i32) {
    (
        i32::from((l & 0xffff) as u16 as i16),
        i32::from(((l >> 16) & 0xffff) as u16 as i16),
    )
}

fn dismiss(toast: HWND, state: &mut State) {
    // SAFETY: Timers and destruction of this live toast on its own thread.
    unsafe {
        KillTimer(toast, DISMISS);
        if !state.animate {
            DestroyWindow(toast);
            return;
        }
        if state.fade.is_some_and(|f| !f.showing) {
            return;
        }
        // Fade out from the current opacity.
        let done = u32::from(u8::MAX - state.alpha) * FADE_MS / 255;
        let mut start = crate::fonts::ticks();
        let mut frequency = 0_i64;
        windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&raw mut frequency);
        start -= i64::from(done) * frequency / 1000;
        state.fade = Some(Fade {
            start,
            showing: false,
        });
        SetTimer(toast, FADE, FRAME_MS, None);
    }
}

fn step(toast: HWND, state: &mut State) {
    let Some(fade) = state.fade else {
        // SAFETY: The timer belongs to this live toast.
        unsafe {
            KillTimer(toast, FADE);
        }
        return;
    };
    let elapsed = u32::try_from(crate::fonts::elapsed_us(fade.start) / 1000).unwrap_or(u32::MAX);
    state.alpha = v7_core::toast::fade(elapsed, fade.showing);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: state.alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: Opacity-only update of the live layered toast; contents are retained.
    unsafe {
        UpdateLayeredWindow(
            toast,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            0,
            &raw const blend,
            ULW_ALPHA,
        );
        if elapsed >= FADE_MS {
            KillTimer(toast, FADE);
            state.fade = None;
            if !fade.showing {
                DestroyWindow(toast);
            }
        }
    }
}

fn hover(toast: HWND, state: &mut State, message: u32, l: LPARAM) {
    let hit = if message == WM_MOUSELEAVE {
        Hit::Outside
    } else {
        let (x, y) = point(l);
        state.layout.hit(x, y)
    };
    let close = |h: Hit| h == Hit::Close;
    let changed = close(hit) != close(state.hover);
    let entered = state.hover == Hit::Outside && hit != Hit::Outside;
    let left = state.hover != Hit::Outside && hit == Hit::Outside;
    state.hover = hit;
    // SAFETY: Timers and pointer tracking of this live toast.
    unsafe {
        if entered {
            // Hovering keeps the toast up, as Adwaita's toasts do.
            KillTimer(toast, DISMISS);
            let mut track = TRACKMOUSEEVENT {
                cbSize: u32::try_from(core::mem::size_of::<TRACKMOUSEEVENT>()).unwrap_or(0),
                dwFlags: TME_LEAVE,
                hwndTrack: toast,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&raw mut track);
        }
        if left && state.fade.is_none_or(|f| f.showing) {
            restart(toast);
        }
    }
    if changed {
        render(toast, state, None);
    }
}

unsafe extern "system" fn procedure(toast: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: State is installed at WM_NCCREATE, used only on this thread and
    // reclaimed at WM_NCDESTROY.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(toast, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        if message == WM_NCDESTROY {
            let data = GetWindowLongPtrW(toast, GWLP_USERDATA) as *mut State;
            SetWindowLongPtrW(toast, GWLP_USERDATA, 0);
            let owner = GetWindow(toast, 4);
            if !owner.is_null() && GetPropW(owner, PROPERTY) == toast {
                RemovePropW(owner, PROPERTY);
            }
            if !data.is_null() {
                drop(Box::from_raw(data));
            }
            return DefWindowProcW(toast, message, w, l);
        }
        let Some(state) = state(toast) else {
            return DefWindowProcW(toast, message, w, l);
        };
        match message {
            WM_MOUSEACTIVATE => LRESULT::try_from(MA_NOACTIVATE).unwrap_or(3),
            WM_NCHITTEST => {
                let (x, y) = point(l);
                let mut rect = RECT::default();
                GetWindowRect(toast, &raw mut rect);
                if state.layout.hit(x - rect.left, y - rect.top) == Hit::Outside {
                    TRANSPARENT
                } else {
                    1
                }
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                hover(toast, state, message, l);
                0
            }
            WM_LBUTTONUP => {
                let (x, y) = point(l);
                if state.layout.hit(x, y) == Hit::Close {
                    dismiss(toast, state);
                }
                0
            }
            WM_TIMER if w == DISMISS => {
                if state.hover == Hit::Outside {
                    dismiss(toast, state);
                }
                0
            }
            WM_TIMER if w == FADE => {
                step(toast, state);
                0
            }
            _ => DefWindowProcW(toast, message, w, l),
        }
    }
}
