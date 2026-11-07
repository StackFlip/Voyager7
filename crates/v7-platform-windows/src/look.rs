//! Shared native look for Settings, the Terminal Inspector and the configuration
//! notice, matching the setup dialog: the system message font, dialog units
//! derived from it, a 12pt main instruction, semibold section headings with
//! hairline rules, and system colors throughout so high contrast stays legible.
use alloc::vec::Vec;
use core::ptr;
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, RECT, SIZE},
    Graphics::Gdi::{
        COLOR_3DLIGHT, COLOR_BTNSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
        COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontIndirectW, DC_BRUSH, DC_PEN, DRAW_TEXT_FORMAT,
        DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
        ETO_OPAQUE, Ellipse, ExtTextOutW, FW_BOLD, GetDC, GetStockObject, GetSysColor,
        GetTextExtentPoint32W, GetTextFaceW, GetTextMetricsW, HDC, HFONT, ReleaseDC, SelectObject,
        SetBkColor, SetBkMode, SetDCBrushColor, SetDCPenColor, SetTextColor, TEXTMETRICW,
        TRANSPARENT,
    },
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{
            CreateWindowExW, DI_NORMAL, DrawIconEx, IMAGE_ICON, LR_SHARED, LoadImageW,
            NONCLIENTMETRICSW, SPI_GETHIGHCONTRAST, SPI_GETNONCLIENTMETRICS, SendMessageW,
            SystemParametersInfoW, WM_SETFONT, WS_CHILD, WS_VISIBLE,
        },
    },
};
/// Windows' task-dialog main-instruction color, RGB(0, 51, 153).
pub(crate) const INSTRUCTION: COLORREF = 0x0099_3300;
/// Error text, RGB(196, 43, 28): the Windows validation red.
pub(crate) const ERROR_TEXT: COLORREF = 0x001C_2BC4;
/// Single-line, vertically centered text that ends in an ellipsis when cut.
pub(crate) const LINE: DRAW_TEXT_FORMAT =
    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
/// System icons by resource number (`OIC_*`), loaded at the requested size.
pub(crate) const ICON_ERROR: u16 = 32513;
pub(crate) const ICON_WARNING: u16 = 32515;
pub(crate) const ICON_INFORMATION: u16 = 32516;

#[derive(Debug)]
pub(crate) struct Look {
    pub body: HFONT,
    pub heading: HFONT,
    pub title: HFONT,
    pub mono: HFONT,
    /// Dialog base units in pixels: average character width and line height.
    pub unit: (i32, i32),
    pub title_height: i32,
    /// Hairline thickness: one pixel per 16 pixels of text height.
    pub line: i32,
    pub contrast: bool,
}
impl Look {
    pub(crate) fn new() -> Self {
        // SAFETY: NONCLIENTMETRICSW is plain data; zero is a valid initial value.
        let mut metrics: NONCLIENTMETRICSW = unsafe { core::mem::zeroed() };
        metrics.cbSize = u32::try_from(core::mem::size_of::<NONCLIENTMETRICSW>()).unwrap_or(0);
        // SAFETY: The structure size is set and the output is a live local.
        unsafe {
            SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                (&raw mut metrics).cast(),
                0,
            );
        }
        let mut font = metrics.lfMessageFont;
        let regular = font.lfHeight;
        // SAFETY: Font creation copies each LOGFONT.
        let (body, title) = unsafe {
            let body = CreateFontIndirectW(&raw const font);
            font.lfHeight = regular * 4 / 3;
            (body, CreateFontIndirectW(&raw const font))
        };
        font.lfHeight = regular;
        let segoe = wide("Segoe UI");
        if font.lfFaceName.get(..segoe.len()) == Some(segoe.as_slice()) {
            copy_face(&mut font.lfFaceName, "Segoe UI Semibold");
        } else {
            font.lfWeight = i32::try_from(FW_BOLD).unwrap_or(700);
        }
        // SAFETY: Font creation copies the LOGFONT.
        let heading = unsafe { CreateFontIndirectW(&raw const font) };
        font.lfWeight = metrics.lfMessageFont.lfWeight;
        let mono = monospace(&mut font);
        let (unit, title_height) = measure(body, title);
        Self {
            body,
            heading,
            title,
            mono,
            unit,
            title_height,
            line: (unit.1 / 16).max(1),
            contrast: high_contrast(),
        }
    }
    pub(crate) fn x(&self, units: i32) -> i32 {
        (units * self.unit.0 + 2) / 4
    }
    pub(crate) fn y(&self, units: i32) -> i32 {
        (units * self.unit.1 + 4) / 8
    }
    /// Pixel width of one line of text in `font`.
    pub(crate) fn width(font: HFONT, text: &str) -> i32 {
        let text = wide(text);
        // SAFETY: The screen DC is borrowed, restored and released on this thread.
        unsafe {
            let dc = GetDC(ptr::null_mut());
            let previous = SelectObject(dc, font);
            let mut size = SIZE::default();
            GetTextExtentPoint32W(
                dc,
                text.as_ptr(),
                i32::try_from(text.len() - 1).unwrap_or(0),
                &raw mut size,
            );
            SelectObject(dc, previous);
            ReleaseDC(ptr::null_mut(), dc);
            size.cx
        }
    }
    /// Main-instruction color; plain window text under high contrast.
    pub(crate) fn instruction(&self) -> COLORREF {
        if self.contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            INSTRUCTION
        }
    }
    pub(crate) fn error(&self) -> COLORREF {
        if self.contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            ERROR_TEXT
        }
    }
    /// Background and text of a selected row: a soft tint of the highlight
    /// color, or the system highlight itself under high contrast.
    pub(crate) fn selection(&self, focused: bool) -> (COLORREF, COLORREF) {
        if self.contrast {
            return (sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT));
        }
        let tint = if focused { 22 } else { 10 };
        (
            blend(sys(COLOR_HIGHLIGHT), sys(COLOR_WINDOW), tint),
            sys(COLOR_WINDOWTEXT),
        )
    }
}
impl Drop for Look {
    fn drop(&mut self) {
        // SAFETY: Windows using these fonts are destroyed before their Look drops.
        unsafe {
            DeleteObject(self.body);
            DeleteObject(self.heading);
            DeleteObject(self.title);
            DeleteObject(self.mono);
        }
    }
}
fn copy_face(target: &mut [u16; 32], face: &str) {
    target.fill(0);
    for (slot, unit) in target.iter_mut().zip(face.encode_utf16().take(31)) {
        *slot = unit;
    }
}
/// Consolas (Windows Vista and later), else Cascadia Mono, else Courier New.
fn monospace(font: &mut windows_sys::Win32::Graphics::Gdi::LOGFONTW) -> HFONT {
    for face in ["Consolas", "Cascadia Mono", "Courier New"] {
        copy_face(&mut font.lfFaceName, face);
        // SAFETY: Font creation copies the LOGFONT; the probe DC is released.
        unsafe {
            let candidate = CreateFontIndirectW(&raw const *font);
            let dc = GetDC(ptr::null_mut());
            let previous = SelectObject(dc, candidate);
            let mut name = [0_u16; 32];
            let length = GetTextFaceW(dc, 32, name.as_mut_ptr());
            SelectObject(dc, previous);
            ReleaseDC(ptr::null_mut(), dc);
            let actual = name.get(..usize::try_from(length).unwrap_or(0).saturating_sub(1));
            if actual == wide(face).get(..face.len()) || face == "Courier New" {
                return candidate;
            }
            DeleteObject(candidate);
        }
    }
    ptr::null_mut()
}
fn measure(body: HFONT, title: HFONT) -> ((i32, i32), i32) {
    let alphabet = wide("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz");
    // SAFETY: The screen DC is borrowed, restored and released on this thread.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, body);
        let mut size = SIZE::default();
        GetTextExtentPoint32W(dc, alphabet.as_ptr(), 52, &raw mut size);
        let mut metrics: TEXTMETRICW = core::mem::zeroed();
        GetTextMetricsW(dc, &raw mut metrics);
        let height = metrics.tmHeight.max(8);
        SelectObject(dc, title);
        GetTextMetricsW(dc, &raw mut metrics);
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
        (
            (((size.cx / 26 + 1) / 2).max(4), height),
            metrics.tmHeight.max(height),
        )
    }
}
fn high_contrast() -> bool {
    // SAFETY: The structure size is set and the output is a live local.
    unsafe {
        let mut info: HIGHCONTRASTW = core::mem::zeroed();
        info.cbSize = u32::try_from(core::mem::size_of::<HIGHCONTRASTW>()).unwrap_or(0);
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, (&raw mut info).cast(), 0) != 0
            && info.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
pub(crate) fn sys(index: windows_sys::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> COLORREF {
    // SAFETY: Reading a system color has no preconditions.
    unsafe { GetSysColor(index) }
}
/// Mix `percent` of `color` into `base`, per channel.
pub(crate) fn blend(color: COLORREF, base: COLORREF, percent: u32) -> COLORREF {
    let mut result = 0;
    for shift in [0, 8, 16] {
        let top = (color >> shift) & 0xff;
        let bottom = (base >> shift) & 0xff;
        result |= ((top * percent + bottom * (100 - percent) + 50) / 100) << shift;
    }
    result
}
/// Create one visible child with the given font.
pub(crate) fn control(
    parent: HWND,
    font: HFONT,
    class: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    id: i32,
) -> HWND {
    // SAFETY: Parent is live; strings remain alive through the synchronous call.
    unsafe {
        let handle = CreateWindowExW(
            ex_style,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            1,
            1,
            parent,
            id as _,
            ptr::null_mut(),
            ptr::null(),
        );
        SendMessageW(handle, WM_SETFONT, font as usize, 0);
        handle
    }
}
pub(crate) fn fill(dc: HDC, rect: &RECT, color: COLORREF) {
    // SAFETY: The DC belongs to the caller's paint request.
    unsafe {
        SetBkColor(dc, color);
        ExtTextOutW(dc, 0, 0, ETO_OPAQUE, rect, ptr::null(), 0, ptr::null());
    }
}
/// Horizontal hairline in the light separator color.
pub(crate) fn rule(dc: HDC, look: &Look, left: i32, right: i32, top: i32) {
    if right > left {
        let rect = RECT {
            left,
            top,
            right,
            bottom: top + look.line,
        };
        fill(dc, &rect, sys(COLOR_3DLIGHT));
    }
}
pub(crate) fn text(
    dc: HDC,
    font: HFONT,
    color: COLORREF,
    rect: &RECT,
    text: &str,
    format: DRAW_TEXT_FORMAT,
) {
    if text.is_empty() || rect.right <= rect.left {
        return;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut target = *rect;
    // SAFETY: The DC belongs to the caller's paint request; the font is restored.
    unsafe {
        let previous = SelectObject(dc, font);
        SetBkMode(dc, i32::try_from(TRANSPARENT).unwrap_or(1));
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            units.as_ptr(),
            i32::try_from(units.len()).unwrap_or(0),
            &raw mut target,
            format,
        );
        SelectObject(dc, previous);
    }
}
/// Color sample with a one-pixel neutral frame, so white and black both show.
pub(crate) fn swatch(dc: HDC, rect: &RECT, [red, green, blue]: [u8; 3]) {
    fill(dc, rect, sys(COLOR_BTNSHADOW));
    let inner = RECT {
        left: rect.left + 1,
        top: rect.top + 1,
        right: rect.right - 1,
        bottom: rect.bottom - 1,
    };
    let color = u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16;
    fill(dc, &inner, color);
}
/// Empty sample frame for a value that is not a color.
pub(crate) fn frame(dc: HDC, rect: &RECT) {
    fill(dc, rect, sys(COLOR_BTNSHADOW));
    let inner = RECT {
        left: rect.left + 1,
        top: rect.top + 1,
        right: rect.right - 1,
        bottom: rect.bottom - 1,
    };
    fill(dc, &inner, sys(COLOR_WINDOW));
}
/// On/off state dot: filled with the highlight color when on, a gray ring when off.
pub(crate) fn indicator(dc: HDC, rect: &RECT, on: bool) {
    let (pen, brush) = if on {
        (sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHT))
    } else {
        (sys(COLOR_GRAYTEXT), sys(COLOR_WINDOW))
    };
    // SAFETY: Stock DC objects are selected, used and restored in this paint.
    unsafe {
        let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
        let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        SetDCPenColor(dc, pen);
        SetDCBrushColor(dc, brush);
        Ellipse(dc, rect.left, rect.top, rect.right, rect.bottom);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}
/// Draw a shared system icon (`ICON_*`) at `size` pixels.
pub(crate) fn icon(dc: HDC, x: i32, y: i32, size: i32, id: u16) {
    // SAFETY: Shared system icons are owned by the system; the DC is the caller's.
    unsafe {
        let handle = LoadImageW(
            ptr::null_mut(),
            usize::from(id) as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        );
        if !handle.is_null() {
            DrawIconEx(dc, x, y, handle, size, size, 0, ptr::null_mut(), DI_NORMAL);
        }
    }
}
/// Window text color, or gray for secondary text.
pub(crate) fn ink(secondary: bool) -> COLORREF {
    sys(if secondary {
        COLOR_GRAYTEXT
    } else {
        COLOR_WINDOWTEXT
    })
}

/// Move a set of child windows atomically, avoiding intermediate layouts.
pub(crate) fn positions(w: HWND, rects: &[(i32, [i32; 4])]) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetDlgItem, MoveWindow,
        SWP_NOACTIVATE, SWP_NOZORDER,
    };
    // SAFETY: Every child belongs to the caller's live window on this UI thread.
    unsafe {
        let mut batch = BeginDeferWindowPos(i32::try_from(rects.len()).unwrap_or(0));
        for (id, [x, y, width, height]) in rects {
            if batch.is_null() {
                break;
            }
            batch = DeferWindowPos(
                batch,
                GetDlgItem(w, *id),
                core::ptr::null_mut(),
                *x,
                *y,
                (*width).max(1),
                (*height).max(1),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        if batch.is_null() || EndDeferWindowPos(batch) == 0 {
            for (id, [x, y, width, height]) in rects {
                MoveWindow(
                    GetDlgItem(w, *id),
                    *x,
                    *y,
                    (*width).max(1),
                    (*height).max(1),
                    1,
                );
            }
        }
        // Expanded list boxes may preserve their old pixels after column widths
        // change. Repaint their full client areas and exposed parent surfaces.
        for (id, _) in rects {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                GetDlgItem(w, *id),
                core::ptr::null(),
                1,
            );
        }
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(w, core::ptr::null(), 1);
    }
}
