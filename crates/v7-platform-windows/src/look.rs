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
/// The Settings spacing scale, in pixels at 96 DPI (`space` scales them):
/// every margin, gutter and gap is one of these four.
/// Between a label and its control, and inside a list's frame.
pub(crate) const TIGHT: i32 = 4;
/// Between controls in a row and between rows of a form.
pub(crate) const GAP: i32 = 8;
/// The window's margin, the gutter between panes and the command bar's
/// padding.
pub(crate) const GUTTER: i32 = 12;
/// Between sections of a pane.
pub(crate) const SECTION: i32 = 16;
/// One step of the spacing scale at the window's DPI.
#[inline(never)]
pub(crate) fn space(pixels: i32) -> i32 {
    crate::app_ui::px(pixels)
}
/// The corner radius of Windows 7's buttons, drop-downs and text boxes
/// (the dark theme's Aero shapes), at 96 DPI.
pub(crate) const RADIUS: i32 = 3;
/// System icons by resource number (`OIC_*`), loaded at the requested size.
pub(crate) const ICON_ERROR: u16 = 32513;
pub(crate) const ICON_WARNING: u16 = 32515;
pub(crate) const ICON_INFORMATION: u16 = 32516;
/// Settings' and the Terminal Inspector's frame: resizable and maximizable,
/// but with no minimize box. They are owned by their terminal window, so
/// Windows gives them no taskbar button: minimized alone they would park as
/// a caption stub above the taskbar. Like other owned modeless windows
/// (Find, Properties), they minimize and come back with their owner.
pub(crate) const OWNED_WINDOW: u32 =
    windows_sys::Win32::UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW
        & !windows_sys::Win32::UI::WindowsAndMessaging::WS_MINIMIZEBOX;
/// Show a GDI window with its first paint done: cloaked (Windows 8+) across
/// `ShowWindow` and a synchronous paint of it and its children, so DWM never
/// composes its frame around a client that is not painted yet. Windows 7
/// shows it and paints at once.
pub(crate) fn show_painted(window: HWND, command: i32) {
    // SAFETY: Show and paint calls on a live window of this thread.
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_UPDATENOW, RedrawWindow};
        let cloaked = crate::caption::cloak(window, true);
        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(window, command);
        RedrawWindow(
            window,
            ptr::null(),
            ptr::null_mut(),
            RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
        if cloaked {
            // The paint reaches the window before DWM may compose it.
            windows_sys::Win32::Graphics::Gdi::GdiFlush();
            crate::caption::dwm_flush();
            crate::caption::cloak(window, false);
        }
    }
}
/// Posted by Settings and the Inspector to themselves after `WM_DPICHANGED`:
/// make their look (fonts, units) and controls again at the new DPI.
pub(crate) const RESCALE: u32 = 0x8061;
/// `WM_DPICHANGED` for an owned tool window: the DPI is recorded and the
/// window takes the rectangle Windows suggests; its look follows on
/// `RESCALE`, once the message that moved it has returned.
pub(crate) fn dpi_changed(window: HWND, word: usize, long: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SetWindowPos};
    crate::dpi::set(
        window,
        u16::try_from(word & 0xffff).unwrap_or(crate::dpi::BASE),
    );
    // SAFETY: WM_DPICHANGED carries the suggested RECT for this call; the
    // window is live on this thread.
    unsafe {
        if long != 0 {
            let r = *(long as *const RECT);
            SetWindowPos(
                window,
                ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                0x0014, // SWP_NOZORDER | SWP_NOACTIVATE
            );
        }
        PostMessageW(window, RESCALE, 0, 0);
    }
}
/// Destroy every child control of `window`, as a new look recreates them.
pub(crate) fn destroy_children(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, GW_CHILD, GetWindow};
    // SAFETY: Destroys this window's own children on its thread.
    unsafe {
        for _ in 0..1024 {
            let child = GetWindow(window, GW_CHILD);
            if child.is_null() {
                break;
            }
            DestroyWindow(child);
        }
    }
}
/// An owned window's `SC_MINIMIZE` (Win+Down, a tool) minimizes its owner,
/// which takes the window along to the taskbar, instead of parking the owned
/// window alone as a caption stub (`OWNED_WINDOW`).
pub(crate) fn minimize_owner(window: HWND, message: u32, word: usize) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_OWNER, GetWindow, SC_MINIMIZE, SW_MINIMIZE, ShowWindow, WM_SYSCOMMAND,
    };
    if message != WM_SYSCOMMAND || word & 0xfff0 != SC_MINIMIZE as usize {
        return None;
    }
    // SAFETY: Scalar window queries and a show command on live windows.
    unsafe {
        let owner = GetWindow(window, GW_OWNER);
        if owner.is_null() {
            return None;
        }
        ShowWindow(owner, SW_MINIMIZE);
    }
    Some(0)
}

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
        // Windows gives the font at the system DPI; the window may be at
        // another (ADR 0019).
        font.lfHeight = crate::dpi::from_system(font.lfHeight);
        metrics.lfMessageFont.lfHeight = font.lfHeight;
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
        Self::extent(font, text).0
    }
    /// Pixel width and height of one line of text in `font`.
    #[inline(never)]
    pub(crate) fn extent(font: HFONT, text: &str) -> (i32, i32) {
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
            (size.cx, size.cy)
        }
    }
    /// Main-instruction color (the theme's heading colour); plain window
    /// text under high contrast.
    pub(crate) fn instruction(&self) -> COLORREF {
        if self.contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            crate::theme::palette().heading
        }
    }
    pub(crate) fn error(&self) -> COLORREF {
        if self.contrast {
            sys(COLOR_WINDOWTEXT)
        } else {
            crate::theme::palette().error
        }
    }
    /// Background and text of a selected row: a soft tint of the highlight
    /// color (the theme's selection), or the system highlight itself under
    /// high contrast.
    pub(crate) fn selection(&self, focused: bool) -> (COLORREF, COLORREF) {
        if self.contrast {
            return (sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT));
        }
        let palette = crate::theme::palette();
        (
            if focused {
                palette.selection
            } else {
                palette.selection_idle
            },
            palette.text,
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
/// A system colour as the app UI theme shows it: Windows' own in light mode
/// and under High Contrast, the dark palette's counterpart in dark mode.
pub(crate) fn sys(index: windows_sys::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> COLORREF {
    if crate::theme::dark()
        && let Some(color) = crate::theme::dark_system(index)
    {
        return color;
    }
    system(index)
}
/// Windows' own system colour, whatever the theme.
pub(crate) fn system(index: windows_sys::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> COLORREF {
    // SAFETY: Reading a system color has no preconditions.
    unsafe { GetSysColor(index) }
}
/// A brush of the themed system colour `index` (`sys`), for `WM_CTLCOLOR*`.
pub(crate) fn brush(
    dc: HDC,
    index: windows_sys::Win32::Graphics::Gdi::SYS_COLOR_INDEX,
) -> windows_sys::Win32::Graphics::Gdi::HBRUSH {
    crate::theme::brush(dc, sys(index))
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
#[inline(never)]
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
#[inline(never)]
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
    // Themed fields sit inside their one-pixel frame (`theme::frames`); a
    // control with Voyager7's scroll bar gives it its right edge.
    let mut moves: Vec<(HWND, [i32; 4])> = Vec::with_capacity(rects.len() + 4);
    for (id, [x, y, width, height]) in rects {
        // SAFETY: Child lookup on the caller's live window.
        let child = unsafe { GetDlgItem(w, *id) };
        let mut rect = [*x, *y, *width, *height];
        if crate::theme::is_field(child) {
            crate::theme::set_frame(child, rect);
            rect = crate::theme::field_inner(child, rect);
        }
        let bar = crate::scroll::bar(child);
        if !bar.is_null() {
            let size = crate::scroll::width().min(rect[2] / 2);
            moves.push((bar, [rect[0] + rect[2] - size, rect[1], size, rect[3]]));
            rect[2] -= size;
        }
        moves.push((child, rect));
    }
    // SAFETY: Every child belongs to the caller's live window on this UI thread.
    unsafe {
        let mut batch = BeginDeferWindowPos(i32::try_from(moves.len()).unwrap_or(0));
        for (child, [x, y, width, height]) in &moves {
            if batch.is_null() {
                break;
            }
            batch = DeferWindowPos(
                batch,
                *child,
                core::ptr::null_mut(),
                *x,
                *y,
                (*width).max(1),
                (*height).max(1),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        if batch.is_null() || EndDeferWindowPos(batch) == 0 {
            for (child, [x, y, width, height]) in &moves {
                MoveWindow(*child, *x, *y, (*width).max(1), (*height).max(1), 1);
            }
        }
        // Expanded list boxes may preserve their old pixels after column widths
        // change. Repaint their full client areas and exposed parent surfaces.
        for (child, _) in &moves {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(*child, core::ptr::null(), 1);
        }
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(w, core::ptr::null(), 1);
    }
}

/// `COLORREF` from an RGB triple.
#[inline(never)]
pub(crate) fn rgb([red, green, blue]: [u8; 3]) -> COLORREF {
    u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16
}
/// Per-channel interpolation from `a` (t = 0) to `b` (t = 1).
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // Pixel channels and bounded geometry.
#[inline(never)]
pub(crate) fn lerp(a: COLORREF, b: COLORREF, t: f32) -> COLORREF {
    let t = t.clamp(0.0, 1.0);
    let mut result = 0;
    for shift in [0, 8, 16] {
        let from = ((a >> shift) & 0xff) as f32;
        let to = ((b >> shift) & 0xff) as f32;
        result |= ((from + (to - from) * t + 0.5) as u32 & 0xff) << shift;
    }
    result
}
/// Signed distance from a point to the rounded rectangle `[0, w] x [0, h]`.
#[inline(never)]
pub(crate) fn rounded_distance(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let qx = (x - w / 2.0).abs() - (w / 2.0 - radius);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - radius);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    libm::sqrtf(ox * ox + oy * oy) + qx.max(qy).min(0.0) - radius
}
/// Distance from a point to the segment `a`-`b`.
#[inline(never)]
pub(crate) fn segment_distance(x: f32, y: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
    let (px, py, sx, sy) = (x - from.0, y - from.1, to.0 - from.0, to.1 - from.1);
    let along = ((px * sx + py * sy) / (sx * sx + sy * sy).max(1e-6)).clamp(0.0, 1.0);
    let (dx, dy) = (px - sx * along, py - sy * along);
    libm::sqrtf(dx * dx + dy * dy)
}
/// Rasterize an anti-aliased shape over the opaque `under` color and blit it.
/// `paint` maps a pixel centre, relative to `rect`, to (coverage, color). GDI has
/// no anti-aliasing on Windows 7, and a known background avoids alpha blending.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // Pixel channels and bounded geometry.
#[inline(never)]
pub(crate) fn raster(
    dc: HDC,
    rect: &RECT,
    under: COLORREF,
    paint: &dyn Fn(f32, f32) -> (f32, COLORREF),
) {
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SetDIBitsToDevice,
    };
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return;
    }
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let (coverage, color) = paint(x as f32 + 0.5, y as f32 + 0.5);
            let c = lerp(under, color, coverage);
            // COLORREF is 0x00BBGGRR; a 32-bit DIB pixel is 0x00RRGGBB.
            pixels.push((c & 0xff) << 16 | (c & 0xff00) | (c >> 16) & 0xff);
        }
    }
    // SAFETY: The header describes exactly `pixels`; the DC is the caller's.
    unsafe {
        let mut info: BITMAPINFO = core::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..core::mem::zeroed()
        };
        SetDIBitsToDevice(
            dc,
            rect.left,
            rect.top,
            width as u32,
            height as u32,
            0,
            0,
            0,
            height as u32,
            pixels.as_ptr().cast(),
            &raw const info,
            DIB_RGB_COLORS,
        );
    }
}
/// Anti-aliased rounded rectangle: a vertical `fill` gradient inside a `stroke`
/// pixel border (no border when `stroke` is 0), over the opaque `under` color.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // Pixel channels and bounded geometry.
#[inline(never)]
pub(crate) fn rounded(
    dc: HDC,
    rect: &RECT,
    radius: f32,
    under: COLORREF,
    fill: [COLORREF; 2],
    border: COLORREF,
    stroke: f32,
) {
    rounded_part(dc, rect, rect, radius, under, fill, border, stroke);
}
/// The part `clip` of the rounded rectangle `shape` (see `rounded`), for a
/// child that paints the corners of the frame it sits in.
#[allow(
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    clippy::similar_names
)] // Pixel geometry; the shape, its paint and the clip.
#[inline(never)]
pub(crate) fn rounded_part(
    dc: HDC,
    shape: &RECT,
    clip: &RECT,
    radius: f32,
    under: COLORREF,
    fill: [COLORREF; 2],
    border: COLORREF,
    stroke: f32,
) {
    let (w, h) = (
        (shape.right - shape.left) as f32,
        (shape.bottom - shape.top) as f32,
    );
    let (dx, dy) = (
        (clip.left - shape.left) as f32,
        (clip.top - shape.top) as f32,
    );
    raster(dc, clip, under, &|x, y| {
        let (x, y) = (x + dx, y + dy);
        let distance = rounded_distance(x, y, w, h, radius);
        let outer = (0.5 - distance).clamp(0.0, 1.0);
        let inner = (0.5 - distance - stroke).clamp(0.0, 1.0);
        let body = lerp(fill[0], fill[1], y / h);
        let color = if outer > 0.0 {
            lerp(border, body, inner / outer)
        } else {
            body
        };
        (outer, color)
    });
}
/// The system message font at `percent` of its size; bold uses Segoe UI
/// Semibold where the message font is Segoe UI, as the headings do.
pub(crate) fn scaled_font(percent: i32, bold: bool) -> HFONT {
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
        font.lfHeight = crate::dpi::from_system(font.lfHeight) * percent / 100;
        if bold {
            let segoe = wide("Segoe UI");
            if font.lfFaceName.get(..segoe.len()) == Some(segoe.as_slice()) {
                copy_face(&mut font.lfFaceName, "Segoe UI Semibold");
            } else {
                font.lfWeight = i32::try_from(FW_BOLD).unwrap_or(700);
            }
        }
        CreateFontIndirectW(&raw const font)
    }
}
/// The executable's embedded application icon (icon group 1, generated by
/// `cargo xtask icon`) at `size` pixels. The caller owns the handle; it is null
/// when the module has no icon resource.
pub(crate) fn app_icon(size: i32) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    // SAFETY: Integer resource 1 in this process's own executable module.
    unsafe {
        LoadImageW(
            GetModuleHandleW(ptr::null()),
            core::ptr::without_provenance::<u16>(1),
            IMAGE_ICON,
            size,
            size,
            0,
        )
    }
}
/// Register a window class with the application icon at the system's large
/// (taskbar, Alt+Tab) and small (caption) sizes, each from its own .ico entry.
pub(crate) fn register(class: &windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSW) -> u16 {
    use core::sync::atomic::{AtomicPtr, Ordering};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, RegisterClassExW, SM_CXICON, SM_CXSMICON, WNDCLASSEXW,
    };
    // Loaded once and kept for the process lifetime, shared by every class.
    static ICONS: [AtomicPtr<core::ffi::c_void>; 2] = [
        AtomicPtr::new(ptr::null_mut()),
        AtomicPtr::new(ptr::null_mut()),
    ];
    let [large, small] = [SM_CXICON, SM_CXSMICON].map(|metric| {
        let slot = if metric == SM_CXICON {
            &ICONS[0]
        } else {
            &ICONS[1]
        };
        let mut icon = slot.load(Ordering::Relaxed);
        if icon.is_null() {
            // SAFETY: Reading a system metric has no preconditions.
            icon = app_icon(unsafe { GetSystemMetrics(metric) });
            slot.store(icon, Ordering::Relaxed);
        }
        icon
    });
    let extended = WNDCLASSEXW {
        cbSize: u32::try_from(core::mem::size_of::<WNDCLASSEXW>()).unwrap_or(0),
        style: class.style,
        lpfnWndProc: class.lpfnWndProc,
        cbClsExtra: class.cbClsExtra,
        cbWndExtra: class.cbWndExtra,
        hInstance: class.hInstance,
        hIcon: large,
        hCursor: class.hCursor,
        hbrBackground: class.hbrBackground,
        lpszMenuName: class.lpszMenuName,
        lpszClassName: class.lpszClassName,
        hIconSm: small,
    };
    // SAFETY: The class strings and procedure outlive registration (static data).
    unsafe { RegisterClassExW(&raw const extended) }
}

/// The child `id` of `w`.
pub(crate) fn child(w: HWND, id: i32) -> HWND {
    // SAFETY: Child lookup on a live parent has no preconditions.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(w, id) }
}
/// Set the text of the child `id` of `w`.
pub(crate) fn set_text(w: HWND, id: i32, text: &str) {
    // SAFETY: The live child copies this terminated string synchronously.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetDlgItemTextW(w, id, wide(text).as_ptr());
    }
}
/// The text of the child `id` of `w`, at most the configuration size limit.
pub(crate) fn text_of(w: HWND, id: i32) -> alloc::string::String {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW};
    let control = child(w, id);
    // SAFETY: Length query of a live child.
    let length = unsafe { GetWindowTextLengthW(control) };
    let capacity = usize::try_from(length)
        .unwrap_or(0)
        .min(v7_core::config::FILE_BYTES_MAX)
        + 1;
    let mut buffer = alloc::vec![0; capacity];
    // SAFETY: The live control writes at most this buffer's length.
    let count = unsafe {
        GetWindowTextW(
            control,
            buffer.as_mut_ptr(),
            i32::try_from(capacity).unwrap_or(0),
        )
    };
    alloc::string::String::from_utf16_lossy(
        buffer
            .get(..usize::try_from(count).unwrap_or(0))
            .unwrap_or_default(),
    )
}
