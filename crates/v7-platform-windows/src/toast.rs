//! Ghostty's in-app toast: "Copied to clipboard" or "Reloaded the
//! configuration", centred near the bottom of the terminal for three seconds,
//! with a close button. One toast per window and never a queue
//! (`v7_core::toast::arrive`): a different message replaces the text at
//! once, the same message only restarts the timer, and either restarts the
//! full three seconds. Hovering pauses the timer, also for a message that
//! arrives under the pointer; leaving starts the full time again. The close
//! button dismisses it. Deactivating the window or switching tabs leaves it
//! alone; minimizing the window drops it.
//!
//! It looks like the system's own tooltip, so it follows every Windows
//! version and theme the way tooltips and balloon tips do: the visual
//! style's `TOOLTIP` part (`TTP_STANDARD`) for the box and its `TTP_CLOSE`
//! part for the close button, in the tooltip font (`lfStatusFont`) and the
//! theme's tooltip text colour, with the system drop shadow
//! (`CS_DROPSHADOW`). Without visual styles (Classic) and under High
//! Contrast it is the classic tooltip: `COLOR_INFOBK`, `COLOR_INFOTEXT` and a
//! `COLOR_WINDOWFRAME` border, with a Marlett close glyph. Windows 11 rounds
//! tooltips (`DWMWCP_ROUNDSMALL`); the toast rounds its corners to match.
//!
//! The toast is a layered popup owned by the terminal window, so it stays
//! just above it and never above other applications. It never takes
//! activation or keyboard focus: `WS_EX_NOACTIVATE`, `SW_SHOWNOACTIVATE` and
//! `MA_NOACTIVATE`, and its close button is painted and hit-tested rather
//! than a focusable child. Screen readers hear the text as a system alert.
// Bounded physical pixel geometry.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
use crate::look;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};
use v7_core::toast::{FADE_MS, Hit, Layout, Metrics, TIMEOUT_MS};
use windows_sys::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BDR_RAISEDINNER, BDR_SUNKENOUTER, BF_RECT, BITMAPINFO,
            BITMAPINFOHEADER, BLENDFUNCTION, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_INFOBK,
            COLOR_INFOTEXT, COLOR_WINDOWFRAME, ClientToScreen, CreateCompatibleDC,
            CreateDIBSection, CreateFontIndirectW, DIB_RGB_COLORS, DT_CENTER, DeleteDC,
            DeleteObject, DrawEdge, GdiFlush, GetDC, GetTextExtentPoint32W, GetTextMetricsW,
            HBITMAP, HDC, HFONT, LOGFONTW, ReleaseDC, SelectObject, TEXTMETRICW,
        },
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CREATESTRUCTW, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow,
                GWLP_USERDATA, GetClientRect, GetCursorPos, GetPropW, GetWindow, GetWindowLongPtrW,
                GetWindowRect, IDC_ARROW, IsIconic, IsWindow, IsWindowVisible, KillTimer,
                LoadCursorW, MA_NOACTIVATE, NONCLIENTMETRICSW, RegisterClassW, RemovePropW,
                SPI_GETNONCLIENTMETRICS, SW_SHOWNOACTIVATE, SetPropW, SetTimer, SetWindowLongPtrW,
                SetWindowTextW, ShowWindow, SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE,
                WM_NCDESTROY, WM_NCHITTEST, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_POPUP,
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
/// `HTTRANSPARENT`: clicks beside a rounded corner reach the terminal below.
const TRANSPARENT: LRESULT = -1;
/// `EVENT_SYSTEM_ALERT` and `EVENT_OBJECT_NAMECHANGE` for screen readers.
const EVENT_SYSTEM_ALERT: u32 = 0x0002;
const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;
/// The owner's property holding its toast.
const PROPERTY: *const u16 = w!("V7Toast");
/// `vssym32.h`: the tooltip class's parts, states and properties.
const TTP_STANDARD: i32 = 1;
const TTP_CLOSE: i32 = 5;
const TTSS_NORMAL: i32 = 1;
const TTCS_NORMAL: i32 = 1;
const TTCS_HOT: i32 = 2;
const TTCS_PRESSED: i32 = 3;
const TMT_TEXTCOLOR: i32 = 3803;
/// `THEMESIZE::TS_TRUE`.
const TS_TRUE: i32 = 1;
/// `SPI_GETCLIENTAREAANIMATION`, `SPI_GETTOOLTIPANIMATION`, `SPI_GETTOOLTIPFADE`.
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
const SPI_GETTOOLTIPANIMATION: u32 = 0x1016;
const SPI_GETTOOLTIPFADE: u32 = 0x1018;
/// Windows 11 rounds tooltips with `DWMWCP_ROUNDSMALL`: 4 pixels at 96 DPI.
const WINDOWS_11: u32 = 22_000;
const ROUND_SMALL: i32 = 4;

/// System tooltip colours, for Classic and High Contrast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    pub background: COLORREF,
    pub text: COLORREF,
    pub frame: COLORREF,
    pub hot: COLORREF,
    pub hot_text: COLORREF,
    /// High Contrast lights the close button with the highlight colour;
    /// Classic raises it like a flat toolbar button.
    pub contrast: bool,
}
impl Palette {
    fn system(contrast: bool) -> Self {
        Self {
            background: look::sys(COLOR_INFOBK),
            text: look::sys(COLOR_INFOTEXT),
            frame: look::sys(COLOR_WINDOWFRAME),
            hot: look::sys(COLOR_HIGHLIGHT),
            hot_text: look::sys(COLOR_HIGHLIGHTTEXT),
            contrast,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    /// The visual style's tooltip.
    Themed,
    /// The classic tooltip in system colours.
    System(Palette),
}

/// The pointer's state over the close button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Normal,
    Hot,
    Pressed,
}

/// Everything the toast draws with, chosen once per toast.
#[derive(Debug)]
pub(crate) struct Skin {
    style: Style,
    /// `TOOLTIP` theme data, null for the System style.
    theme: *mut c_void,
    /// Whether the theme draws `TTP_CLOSE`; else the Marlett glyph.
    close_part: bool,
    /// Tooltip text colour.
    ink: COLORREF,
    /// The tooltip font, `lfStatusFont`.
    font: HFONT,
    /// Marlett, for the close glyph without a theme part.
    glyphs: HFONT,
    metrics: Metrics,
}
impl Drop for Skin {
    fn drop(&mut self) {
        // SAFETY: Nothing draws with these after the toast is destroyed.
        unsafe {
            DeleteObject(self.font);
            DeleteObject(self.glyphs);
            if !self.theme.is_null()
                && let Some(close) = crate::title7::theme().close
            {
                close(self.theme);
            }
        }
    }
}

/// A style the diagnostic sheet forces instead of the system's.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Force {
    Theme { round: bool },
    System(Palette),
}

/// A layout rectangle (left, top, right, bottom) as a `RECT`.
fn rect([left, top, right, bottom]: [i32; 4]) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

/// The visual style's tooltip, or null without one.
fn open_tooltip(owner: HWND) -> *mut c_void {
    let uxtheme = crate::title7::theme();
    let Some(open) = uxtheme.open else {
        return ptr::null_mut();
    };
    // SAFETY: A documented uxtheme call; null means no visual style.
    let theme = unsafe { open(owner, w!("TOOLTIP")) };
    if !theme.is_null() && !defined(theme, TTP_STANDARD) {
        if let Some(close) = uxtheme.close {
            // SAFETY: Closing the handle opened above.
            unsafe { close(theme) };
        }
        return ptr::null_mut();
    }
    theme
}

fn defined(theme: *mut c_void, part: i32) -> bool {
    // SAFETY: The theme handle is live.
    !theme.is_null()
        && calls()
            .defined
            .is_some_and(|f| unsafe { f(theme, part, 0) } != 0)
}

/// The theme's close glyph size, if it draws one, and its tooltip text colour.
fn theme_details(theme: *mut c_void) -> (Option<(i32, i32)>, Option<COLORREF>) {
    let calls = calls();
    let mut glyph = None;
    let mut ink = None;
    // SAFETY: Size and colour queries of the live theme into locals.
    unsafe {
        if defined(theme, TTP_CLOSE)
            && let Some(size) = calls.part_size
        {
            let mut part = SIZE::default();
            let status = size(
                theme,
                ptr::null_mut(),
                TTP_CLOSE,
                TTCS_NORMAL,
                ptr::null(),
                TS_TRUE,
                &raw mut part,
            );
            if status >= 0 && part.cx > 0 && part.cy > 0 {
                glyph = Some((part.cx, part.cy));
            }
        }
        let mut colour = 0;
        if let Some(color) = calls.color
            && color(
                theme,
                TTP_STANDARD,
                TTSS_NORMAL,
                TMT_TEXTCOLOR,
                &raw mut colour,
            ) >= 0
        {
            ink = Some(colour);
        }
    }
    (glyph, ink)
}

impl Skin {
    /// The system's tooltip look for `owner`, or a forced one.
    pub(crate) fn new(owner: HWND, force: Option<Force>) -> Self {
        let font = status_font();
        let (line, char_width) = font_metrics(font);
        let contrast = crate::caption::high_contrast();
        // High Contrast draws in system colours, as Windows' own tooltips do;
        // a dark app theme (`window-theme`) draws the tooltip in its dark
        // colours (`look::sys`), since the light visual style would not.
        let wants_theme = match force {
            Some(Force::Theme { .. }) => true,
            Some(Force::System(_)) => false,
            None => !contrast && !crate::theme::dark(),
        };
        let theme = if wants_theme {
            open_tooltip(owner)
        } else {
            ptr::null_mut()
        };
        let style = match (force, theme.is_null()) {
            (Some(Force::System(palette)), _) => Style::System(palette),
            (_, false) => Style::Themed,
            (_, true) => Style::System(Palette::system(contrast)),
        };
        let (close_part, ink) = theme_details(theme);
        let rounded = match force {
            Some(Force::Theme { round }) => round,
            _ => crate::caption::build() >= WINDOWS_11,
        };
        Self {
            style,
            theme,
            close_part: close_part.is_some(),
            ink: ink.unwrap_or_else(|| look::sys(COLOR_INFOTEXT)),
            font,
            glyphs: marlett(line),
            metrics: Metrics {
                line,
                char_width,
                glyph: close_part.unwrap_or((line * 2 / 3, line * 2 / 3)),
                radius: if rounded {
                    (ROUND_SMALL * i32::from(crate::dpi::current()) + 48) / 96
                } else {
                    0
                },
            },
        }
    }

    /// Lay out `text` for a window `max_width` pixels wide.
    pub(crate) fn layout(&self, text: &[u16], max_width: i32) -> Layout {
        v7_core::toast::layout(&self.metrics, text_width(self.font, text), max_width)
    }

    /// Paint once over whatever the DC holds.
    fn paint(&self, dc: HDC, layout: &Layout, text: &[u16], button: Button) {
        let label = String::from_utf16_lossy(text);
        match self.style {
            Style::Themed => self.paint_themed(dc, layout, &label, button),
            Style::System(palette) => self.paint_system(dc, layout, &label, button, &palette),
        }
    }

    fn paint_themed(&self, dc: HDC, layout: &Layout, label: &str, button: Button) {
        let whole = rect([0, 0, layout.size.0, layout.size.1]);
        let close = rect(layout.close);
        let draw = crate::title7::theme().background;
        if let Some(draw) = draw {
            // SAFETY: The theme handle is live; rectangles are locals.
            unsafe {
                draw(
                    self.theme,
                    dc,
                    TTP_STANDARD,
                    TTSS_NORMAL,
                    &raw const whole,
                    ptr::null(),
                );
            }
        }
        look::text(
            dc,
            self.font,
            self.ink,
            &rect(layout.text),
            label,
            look::LINE,
        );
        if self.close_part
            && let Some(draw) = draw
        {
            let w = self.metrics.glyph.0.min(close.right - close.left);
            let h = self.metrics.glyph.1.min(close.bottom - close.top);
            let left = close.left + (close.right - close.left - w) / 2;
            let top = close.top + (close.bottom - close.top - h) / 2;
            let glyph = rect([left, top, left + w, top + h]);
            let state = match button {
                Button::Normal => TTCS_NORMAL,
                Button::Hot => TTCS_HOT,
                Button::Pressed => TTCS_PRESSED,
            };
            // SAFETY: As above.
            unsafe {
                draw(
                    self.theme,
                    dc,
                    TTP_CLOSE,
                    state,
                    &raw const glyph,
                    ptr::null(),
                );
            }
            return;
        }
        if button != Button::Normal {
            // A faint wash of the text colour over the box's own colour.
            // SAFETY: Reading a pixel this call painted.
            let under = unsafe {
                windows_sys::Win32::Graphics::Gdi::GetPixel(
                    dc,
                    close.left.midpoint(close.right),
                    close.top.midpoint(close.bottom),
                )
            };
            let percent = if button == Button::Hot { 12 } else { 24 };
            look::fill(dc, &close, look::blend(self.ink, under, percent));
        }
        self.glyph(dc, &close, self.ink);
    }

    fn paint_system(
        &self,
        dc: HDC,
        layout: &Layout,
        label: &str,
        button: Button,
        palette: &Palette,
    ) {
        look::fill(
            dc,
            &rect([0, 0, layout.size.0, layout.size.1]),
            palette.frame,
        );
        let inner = rect([1, 1, layout.size.0 - 1, layout.size.1 - 1]);
        look::fill(dc, &inner, palette.background);
        look::text(
            dc,
            self.font,
            palette.text,
            &rect(layout.text),
            label,
            look::LINE,
        );
        let close = rect(layout.close);
        let mut ink = palette.text;
        let mut glyph = close;
        let mut edge = close;
        match (button, palette.contrast) {
            (Button::Normal, _) => {}
            (_, true) => {
                look::fill(dc, &close, palette.hot);
                ink = palette.hot_text;
            }
            (Button::Hot, false) => {
                // SAFETY: Drawing into the caller's DC.
                unsafe { DrawEdge(dc, &raw mut edge, BDR_RAISEDINNER, BF_RECT) };
            }
            (Button::Pressed, false) => {
                // SAFETY: Drawing into the caller's DC.
                unsafe { DrawEdge(dc, &raw mut edge, BDR_SUNKENOUTER, BF_RECT) };
                glyph = rect([
                    close.left + 1,
                    close.top + 1,
                    close.right + 1,
                    close.bottom + 1,
                ]);
            }
        }
        self.glyph(dc, &glyph, ink);
    }

    /// Marlett "r", the system close glyph.
    fn glyph(&self, dc: HDC, rect: &RECT, ink: COLORREF) {
        look::text(dc, self.glyphs, ink, rect, "r", DT_CENTER | look::LINE);
    }

    /// Premultiplied BGRA pixels of the toast, from paints over black and
    /// over white: theme parts carry their own transparency (Windows 7's
    /// tooltip has soft corners), which the two passes recover.
    pub(crate) fn pixels(&self, layout: &Layout, text: &[u16], button: Button) -> Vec<u32> {
        let (width, height) = layout.size;
        if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
            return Vec::new();
        }
        let count = (width * height) as usize;
        let Some(mut dib) = Dib::new(width, height) else {
            return Vec::new();
        };
        let mut passes = [Vec::new(), Vec::new()];
        for (pass, background) in passes.iter_mut().zip([0, 0x00ff_ffff]) {
            look::fill(
                dib.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                background,
            );
            self.paint(dib.dc, layout, text, button);
            // SAFETY: GDI finishes drawing into the DIB before the CPU reads it.
            unsafe { GdiFlush() };
            pass.extend_from_slice(dib.pixels(count));
        }
        let [black, white] = passes;
        let mut pixels: Vec<u32> = black
            .iter()
            .zip(&white)
            .map(|(&b, &w)| v7_core::toast::matte(b, w))
            .collect();
        if layout.radius > 0 {
            // The border colour where the top edge is straight.
            let border = pixels
                .get((width / 2) as usize)
                .copied()
                .unwrap_or(0xff00_0000);
            for (index, pixel) in pixels.iter_mut().enumerate() {
                let (x, y) = (index as i32 % width, index as i32 / width);
                let ring = u32::from(v7_core::toast::ring(layout, x, y));
                let cover = u32::from(v7_core::toast::corner(layout, x, y));
                if cover == 255 && ring == 0 {
                    continue;
                }
                let mut word = 0;
                for shift in [0, 8, 16, 24] {
                    let top = (border >> shift) & 0xff;
                    let under = (*pixel >> shift) & 0xff;
                    let mixed = (top * ring + under * (255 - ring) + 127) / 255;
                    word |= ((mixed * cover + 127) / 255) << shift;
                }
                *pixel = word;
            }
        }
        pixels
    }
}

/// A top-down 32-bit DIB selected into a memory DC.
struct Dib {
    screen: HDC,
    dc: HDC,
    bitmap: HBITMAP,
    previous: *mut c_void,
    bits: *mut c_void,
}
impl Dib {
    fn new(width: i32, height: i32) -> Option<Self> {
        // SAFETY: The DIB and DCs are released in Drop; the header describes
        // the buffer exactly.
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
            let bitmap = if dc.is_null() {
                ptr::null_mut()
            } else {
                CreateDIBSection(
                    dc,
                    &raw const info,
                    DIB_RGB_COLORS,
                    &raw mut bits,
                    ptr::null_mut(),
                    0,
                )
            };
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                ReleaseDC(ptr::null_mut(), screen);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            Some(Self {
                screen,
                dc,
                bitmap,
                previous,
                bits,
            })
        }
    }
    fn pixels(&mut self, count: usize) -> &mut [u32] {
        // SAFETY: The DIB holds exactly `count` 32-bit pixels while self lives.
        unsafe { core::slice::from_raw_parts_mut(self.bits.cast::<u32>(), count) }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: Restores and releases what `new` created.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
            ReleaseDC(ptr::null_mut(), self.screen);
        }
    }
}

/// uxtheme calls this module needs beyond `title7::theme`, resolved once.
#[derive(Clone, Copy)]
struct Calls {
    defined: Option<unsafe extern "system" fn(*mut c_void, i32, i32) -> i32>,
    color: Option<unsafe extern "system" fn(*mut c_void, i32, i32, i32, *mut COLORREF) -> i32>,
    part_size: Option<
        unsafe extern "system" fn(*mut c_void, HDC, i32, i32, *const RECT, i32, *mut SIZE) -> i32,
    >,
}
fn calls() -> Calls {
    static ADDRESSES: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
    let [loaded, defined, color, part_size] = &ADDRESSES;
    if loaded.load(Ordering::Relaxed) == 0 {
        // SAFETY: Documented exports of the system uxtheme.dll (XP and later).
        unsafe {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let module = LoadLibraryW(w!("uxtheme.dll"));
            for (slot, name) in [
                (defined, c"IsThemePartDefined"),
                (color, c"GetThemeColor"),
                (part_size, c"GetThemePartSize"),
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
    let get = |slot: &AtomicUsize| slot.load(Ordering::Relaxed);
    // SAFETY: Each slot holds zero or the export with the matching signature.
    unsafe {
        Calls {
            defined: (get(defined) != 0).then(|| core::mem::transmute(get(defined))),
            color: (get(color) != 0).then(|| core::mem::transmute(get(color))),
            part_size: (get(part_size) != 0).then(|| core::mem::transmute(get(part_size))),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Fade {
    start: i64,
    showing: bool,
}

#[derive(Debug)]
struct State {
    skin: Skin,
    text: Vec<u16>,
    layout: Layout,
    hover: Hit,
    pressed: bool,
    fade: Option<Fade>,
    alpha: u8,
    animate: bool,
}
impl State {
    fn button(&self) -> Button {
        match (self.hover, self.pressed) {
            (Hit::Close, true) => Button::Pressed,
            (Hit::Close, false) => Button::Hot,
            _ => Button::Normal,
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
        .collect::<String>()
        .encode_utf16()
        .collect();
    let existing = current(owner);
    if !existing.is_null()
        && let Some(state) = state(existing)
    {
        let shown = String::from_utf16_lossy(&state.text);
        let incoming = String::from_utf16_lossy(&text);
        let arrival = v7_core::toast::arrive(Some(&shown), &incoming);
        // A toast fading out is still the visible one: it snaps back to
        // opaque rather than replaying its fade in.
        if state.fade.is_some_and(|f| !f.showing) {
            state.fade = None;
            state.alpha = u8::MAX;
            // SAFETY: The fade timer belongs to this live toast.
            unsafe {
                KillTimer(existing, FADE);
            }
            render(existing, state, None);
        }
        if arrival.relayout() {
            state.text = text;
            state.pressed = false;
            state.hover = Hit::Outside;
            place(owner, existing, state);
        }
        if arrival.announce() {
            announce(existing, state, EVENT_OBJECT_NAMECHANGE);
        }
        let before = state.button();
        state.hover = pointer(existing, state);
        match v7_core::toast::timer(state.hover != Hit::Outside) {
            v7_core::toast::Timer::Start => restart(existing),
            v7_core::toast::Timer::Pause => pause(existing),
        }
        if state.button() != before {
            render(existing, state, None);
        }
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

/// Windows' switches for tooltip motion, "Animate controls and elements
/// inside windows" and "Fade or slide `ToolTips` into view"; a slide counts
/// as off, since a toast only fades.
fn animate() -> bool {
    [
        SPI_GETCLIENTAREAANIMATION,
        SPI_GETTOOLTIPANIMATION,
        SPI_GETTOOLTIPFADE,
    ]
    .into_iter()
    .all(|query| {
        let mut on = 0_i32;
        // SAFETY: SPI writes a BOOL on this thread; failure conservatively disables motion.
        unsafe { SystemParametersInfoW(query, 0, (&raw mut on).cast(), 0) != 0 && on != 0 }
    })
}

fn create(owner: HWND, text: Vec<u16>) {
    let animate = animate();
    let skin = Skin::new(owner, None);
    let layout = skin.layout(&text, 1);
    let state = Box::new(State {
        skin,
        text,
        layout,
        hover: Hit::Outside,
        pressed: false,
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
            // The tooltip's own shadow, when the system shows shadows.
            style: CS_DROPSHADOW,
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

/// The tooltip font: Windows draws tooltips in the status bar font.
fn status_font() -> HFONT {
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
        let mut font = metrics.lfStatusFont;
        // At the owner window's DPI, not the system's (ADR 0020).
        font.lfHeight = crate::dpi::from_system(font.lfHeight);
        CreateFontIndirectW(&raw const font)
    }
}

/// Line height and average character width of `font`.
fn font_metrics(font: HFONT) -> (i32, i32) {
    // SAFETY: The screen DC is borrowed, restored and released on this thread.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, font);
        let mut metrics: TEXTMETRICW = core::mem::zeroed();
        GetTextMetricsW(dc, &raw mut metrics);
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
        (metrics.tmHeight.max(8), metrics.tmAveCharWidth.max(4))
    }
}

fn marlett(line: i32) -> HFONT {
    // SAFETY: Marlett ships with every Windows version; the LOGFONT is copied.
    unsafe {
        let mut font: LOGFONTW = core::mem::zeroed();
        font.lfHeight = -(line * 2 / 3).max(6);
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
    let line = state.skin.metrics.line;
    state.layout = state.skin.layout(&state.text, client.right - 2 * line);
    let layout = state.layout;
    // About a line above the bottom edge, clear of the terminal's padding.
    let mut origin = POINT {
        x: (client.right - layout.size.0) / 2,
        y: client.bottom - line - layout.size.1,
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
        GetTextExtentPoint32W(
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

/// Hand the toast's pixels to the layered window, at `origin` when it moves.
fn render(toast: HWND, state: &State, origin: Option<POINT>) {
    let (width, height) = state.layout.size;
    let pixels = state
        .skin
        .pixels(&state.layout, &state.text, state.button());
    let Some(mut dib) = Dib::new(width, height) else {
        return;
    };
    if pixels.len() != (width * height) as usize {
        return;
    }
    dib.pixels(pixels.len()).copy_from_slice(&pixels);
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
    // SAFETY: The DIB stays selected in its DC for the synchronous call.
    unsafe {
        UpdateLayeredWindow(
            toast,
            dib.screen,
            origin.as_ref().map_or(ptr::null(), core::ptr::from_ref),
            &raw const size,
            dib.dc,
            &raw const source,
            0,
            &raw const blend,
            ULW_ALPHA,
        );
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

/// Hovering keeps the toast up, as Adwaita's toasts do, until the pointer
/// leaves.
fn pause(toast: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: u32::try_from(core::mem::size_of::<TRACKMOUSEEVENT>()).unwrap_or(0),
        dwFlags: TME_LEAVE,
        hwndTrack: toast,
        dwHoverTime: 0,
    };
    // SAFETY: Timer and pointer tracking of this live toast.
    unsafe {
        KillTimer(toast, DISMISS);
        TrackMouseEvent(&raw mut track);
    }
}

/// What the pointer is over now, without waiting for it to move.
fn pointer(toast: HWND, state: &State) -> Hit {
    let mut at = POINT::default();
    let mut rect = RECT::default();
    // SAFETY: Queries into locals for this live toast.
    unsafe {
        if GetCursorPos(&raw mut at) == 0 || GetWindowRect(toast, &raw mut rect) == 0 {
            return Hit::Outside;
        }
    }
    state.layout.hit(at.x - rect.left, at.y - rect.top)
}

fn hover(toast: HWND, state: &mut State, message: u32, l: LPARAM) {
    let hit = if message == WM_MOUSELEAVE {
        Hit::Outside
    } else {
        let (x, y) = point(l);
        state.layout.hit(x, y)
    };
    let before = state.button();
    let entered = state.hover == Hit::Outside && hit != Hit::Outside;
    let left = state.hover != Hit::Outside && hit == Hit::Outside;
    state.hover = hit;
    if left {
        state.pressed = false;
    }
    if entered {
        pause(toast);
    }
    if left && state.fade.is_none_or(|f| f.showing) {
        restart(toast);
    }
    if state.button() != before {
        render(toast, state, None);
    }
}

unsafe extern "system" fn procedure(toast: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(toast);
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
            WM_LBUTTONDOWN => {
                let (x, y) = point(l);
                if state.layout.hit(x, y) == Hit::Close {
                    state.pressed = true;
                    render(toast, state, None);
                }
                0
            }
            WM_LBUTTONUP => {
                let (x, y) = point(l);
                let pressed = core::mem::take(&mut state.pressed);
                if pressed && state.layout.hit(x, y) == Hit::Close {
                    dismiss(toast, state);
                } else if pressed {
                    render(toast, state, None);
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

/// The sheet's rows: the live choice, the visual style square and rounded,
/// and the System style in the Windows Classic scheme and Windows 10's
/// High Contrast Black and White colours (simulated, as switching the theme
/// would change the whole desktop).
fn sheet_rows() -> [(&'static str, Option<Force>); 6] {
    let palette = |background, text, hot, hot_text, contrast| Palette {
        background,
        text,
        frame: text,
        hot,
        hot_text,
        contrast,
    };
    [
        ("This system (as shown live)", None),
        ("Visual style", Some(Force::Theme { round: false })),
        (
            "Visual style, Windows 11 corners",
            Some(Force::Theme { round: true }),
        ),
        (
            "Classic (Windows Classic colours)",
            Some(Force::System(palette(
                0x00e1_ffff,
                0,
                0x006a_240a,
                0x00ff_ffff,
                false,
            ))),
        ),
        (
            "High Contrast Black (Win10 colours)",
            Some(Force::System(palette(0, 0x00ff_ffff, 0x00ff_eb1a, 0, true))),
        ),
        (
            "High Contrast White (Win10 colours)",
            Some(Force::System(palette(
                0x00ff_ffff,
                0,
                0x006e_0037,
                0x00ff_ffff,
                true,
            ))),
        ),
    ]
}

/// Compose premultiplied `pixels` of `size` over `canvas` at `origin`.
fn compose(canvas: &mut [u32], width: i32, origin: (i32, i32), size: (i32, i32), pixels: &[u32]) {
    for (index, &pixel) in pixels.iter().enumerate() {
        let x = origin.0 + index as i32 % size.0;
        let y = origin.1 + index as i32 / size.0;
        if let Some(target) = canvas.get_mut((y * width + x) as usize) {
            let alpha = pixel >> 24;
            let mut word = 0;
            for shift in [0, 8, 16] {
                let under = (*target >> shift) & 0xff;
                let over = (pixel >> shift) & 0xff;
                word |= (over + under * (255 - alpha) / 255).min(255) << shift;
            }
            *target = word;
        }
    }
}

/// A top-down 32-bit BMP file.
fn bmp(width: i32, height: i32, pixels: &[u32]) -> Vec<u8> {
    let image = pixels.len() * 4;
    let mut file = Vec::with_capacity(54 + image);
    file.extend_from_slice(b"BM");
    for word in [54 + image as u32, 0, 54, 40, width as u32, (-height) as u32] {
        file.extend_from_slice(&word.to_le_bytes());
    }
    // One plane of 32 bits, uncompressed.
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&32_u16.to_le_bytes());
    file.resize(54, 0);
    for pixel in pixels {
        file.extend_from_slice(&pixel.to_le_bytes());
    }
    file
}

/// `--diag-toast-sheet`: draw the toast offscreen in every style, as the
/// visual style and as Classic and High Contrast would show it, without
/// changing the system theme, over the terminal's default background.
/// Writes a BMP to `path`.
/// # Errors
/// Fails when drawing or writing the file fails.
pub fn sheet(path: &str) -> Result<(), u32> {
    let rows = sheet_rows();
    let text: Vec<u16> = "Copied to clipboard".encode_utf16().collect();
    let skins: Vec<Skin> = rows
        .iter()
        .map(|(_, force)| Skin::new(ptr::null_mut(), *force))
        .collect();
    let layouts: Vec<Layout> = skins.iter().map(|s| s.layout(&text, 4000)).collect();
    let font = status_font();
    let (line, _) = font_metrics(font);
    let cell = layouts.iter().map(|l| l.size.0).max().unwrap_or(0) + 2 * line;
    let row = layouts.iter().map(|l| l.size.1).max().unwrap_or(0) + 2 * line;
    let label = 16 * line;
    let (width, height) = (label + 3 * cell, row * rows.len() as i32 + line * 2);
    let mut dib = Dib::new(width, height).ok_or(1_u32)?;
    look::fill(dib.dc, &rect([0, 0, width, height]), 0x0034_2c28);
    let headings = ["Normal", "Close hot", "Close pressed"];
    for (column, name) in headings.iter().enumerate() {
        let left = label + column as i32 * cell + line;
        let place = rect([left, 0, left + cell, line * 2]);
        look::text(dib.dc, font, 0x00ff_ffff, &place, name, look::LINE);
    }
    for (index, (name, _)) in rows.iter().enumerate() {
        let top = line * 2 + index as i32 * row;
        let place = rect([line, top, label, top + row]);
        look::text(dib.dc, font, 0x00ff_ffff, &place, name, look::LINE);
    }
    // SAFETY: GDI finishes drawing before the CPU composes into the DIB; the
    // label font is no longer selected.
    unsafe {
        GdiFlush();
        DeleteObject(font);
    }
    let canvas = dib.pixels((width * height) as usize);
    for (index, (skin, layout)) in skins.iter().zip(&layouts).enumerate() {
        let top = line * 2 + index as i32 * row + line;
        for (column, button) in [Button::Normal, Button::Hot, Button::Pressed]
            .into_iter()
            .enumerate()
        {
            let left = label + column as i32 * cell + line;
            let pixels = skin.pixels(layout, &text, button);
            compose(canvas, width, (left, top), layout.size, &pixels);
        }
    }
    crate::write_file(path, &bmp(width, height, canvas))
}
