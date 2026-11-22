//! Owner-drawn list box rows with an optional column header. A standard list
//! box keeps keyboard navigation, accessible row text and the `LB_*` messages
//! acceptance probes use; drawing adds the hierarchy a plain list box lacks.
use crate::look::{self, Look, wide};
use alloc::{string::String, vec, vec::Vec};
use core::ptr;
use v7_core::inspector_view as sheet;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{
        DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_WORDBREAK, DrawTextW, GetDC, InvalidateRect,
        ReleaseDC, SelectObject,
    },
    System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    UI::{
        Controls::{
            DRAWITEMSTRUCT, HDF_LEFT, HDF_STRING, HDI_FORMAT, HDI_TEXT, HDI_WIDTH, HDITEMW,
            HDM_DELETEITEM, HDM_GETITEMCOUNT, HDM_GETITEMRECT, HDM_INSERTITEMW, HDM_SETITEMW,
            HDN_ITEMCHANGEDW, HDS_FULLDRAG, HDS_HORZ, ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX,
            NMHDR,
        },
        WindowsAndMessaging::{
            GetClientRect, GetDlgItem, GetParent, LB_GETTEXT, LB_GETTEXTLEN, SendMessageW,
        },
    },
};
/// Register the common-controls v6 header class selected by the manifest,
/// without a static comctl32 import.
pub(crate) fn load_common_controls() {
    // SAFETY: The library stays loaded for the process; the export has the
    // documented InitCommonControlsEx signature and receives a live structure.
    unsafe {
        let library = LoadLibraryW(windows_sys::core::w!("comctl32.dll"));
        if library.is_null() {
            return;
        }
        let Some(init) = GetProcAddress(library, c"InitCommonControlsEx".as_ptr().cast()) else {
            return;
        };
        let init: unsafe extern "system" fn(*const INITCOMMONCONTROLSEX) -> i32 =
            core::mem::transmute(init);
        let controls = INITCOMMONCONTROLSEX {
            dwSize: u32::try_from(core::mem::size_of::<INITCOMMONCONTROLSEX>()).unwrap_or(0),
            dwICC: windows_sys::Win32::UI::Controls::ICC_LINK_CLASS
                | ICC_LISTVIEW_CLASSES
                | windows_sys::Win32::UI::Controls::ICC_BAR_CLASSES,
        };
        init(&raw const controls);
    }
}
pub(crate) fn header(parent: HWND, look: &Look, id: i32) -> HWND {
    look::control(
        parent,
        look.body,
        "SysHeader32",
        "",
        HDS_HORZ | HDS_FULLDRAG,
        0,
        id,
    )
}
/// Replace the header columns from `title:width[m]` fields (width in average
/// characters, `m` for monospace). Returns the monospace flag of each column.
pub(crate) fn columns(parent: HWND, id: i32, look: &Look, spec: &str) -> Vec<bool> {
    // SAFETY: The header is a live child; item text is copied synchronously.
    let header = unsafe { GetDlgItem(parent, id) };
    unsafe {
        while SendMessageW(header, HDM_GETITEMCOUNT, 0, 0) > 0 {
            SendMessageW(header, HDM_DELETEITEM, 0, 0);
        }
    }
    let mut mono = Vec::new();
    for (index, column) in spec.split('\t').filter(|c| !c.is_empty()).enumerate() {
        let (title, width) = column.rsplit_once(':').unwrap_or((column, "10"));
        mono.push(width.ends_with('m'));
        let characters: i32 = width.trim_end_matches('m').parse().unwrap_or(10);
        let mut text = wide(title);
        let item = HDITEMW {
            mask: HDI_TEXT | HDI_WIDTH | HDI_FORMAT,
            cxy: characters * look.unit.0 + look.x(6),
            pszText: text.as_mut_ptr(),
            fmt: HDF_LEFT | HDF_STRING,
            // SAFETY: The remaining HDITEMW fields are plain data or null pointers.
            ..unsafe { core::mem::zeroed() }
        };
        // SAFETY: The header copies the item and its text during the call.
        unsafe {
            SendMessageW(header, HDM_INSERTITEMW, index, (&raw const item) as isize);
        }
    }
    mono
}
/// Stretch the last column to the header width.
pub(crate) fn fit(parent: HWND, id: i32, width: i32) {
    let edges = edges(parent, id);
    let Some(&(left, _)) = edges.last() else {
        return;
    };
    let item = HDITEMW {
        mask: HDI_WIDTH,
        cxy: (width - left).max(40),
        // SAFETY: The remaining HDITEMW fields are plain data or null pointers.
        ..unsafe { core::mem::zeroed() }
    };
    // SAFETY: The header copies the item during the call.
    unsafe {
        SendMessageW(
            GetDlgItem(parent, id),
            HDM_SETITEMW,
            edges.len() - 1,
            (&raw const item) as isize,
        );
    }
}
/// Set every column width, in pixels.
pub(crate) fn widths(parent: HWND, id: i32, widths: &[i32]) {
    for (index, width) in widths.iter().enumerate() {
        let item = HDITEMW {
            mask: HDI_WIDTH,
            cxy: *width,
            // SAFETY: The remaining HDITEMW fields are plain data or null pointers.
            ..unsafe { core::mem::zeroed() }
        };
        // SAFETY: The header copies the item during the call.
        unsafe {
            SendMessageW(
                GetDlgItem(parent, id),
                HDM_SETITEMW,
                index,
                (&raw const item) as isize,
            );
        }
    }
}
/// Column edges of the sibling header `id` of `list`.
pub(crate) fn edges_of(list: HWND, id: i32) -> Vec<(i32, i32)> {
    // SAFETY: The list's parent is live on this thread.
    edges(unsafe { GetParent(list) }, id)
}
/// Left and right pixel edge of each header column.
fn edges(parent: HWND, id: i32) -> Vec<(i32, i32)> {
    // SAFETY: Queries of the live header into writable locals.
    unsafe {
        let header = GetDlgItem(parent, id);
        let count = usize::try_from(SendMessageW(header, HDM_GETITEMCOUNT, 0, 0)).unwrap_or(0);
        let mut result = Vec::new();
        for index in 0..count.min(32) {
            let mut rect = RECT::default();
            SendMessageW(header, HDM_GETITEMRECT, index, (&raw mut rect) as isize);
            result.push((rect.left, rect.right));
        }
        result
    }
}
/// Repaint the rows when a column is resized.
pub(crate) fn notify(parent: HWND, lp: LPARAM, list: i32) {
    // SAFETY: WM_NOTIFY supplies a live NMHDR for this call.
    let code = unsafe { (*(lp as *const NMHDR)).code };
    if code == HDN_ITEMCHANGEDW {
        // SAFETY: Repaint request for a live child.
        unsafe {
            InvalidateRect(GetDlgItem(parent, list), ptr::null(), 1);
        }
    }
}
/// An owner-drawn item asked to paint while its window's state was borrowed:
/// repaint it once the current callback has finished.
pub(crate) fn redraw_later(lp: LPARAM) {
    // SAFETY: WM_DRAWITEM supplies a live DRAWITEMSTRUCT for this call.
    unsafe {
        let item = &*(lp as *const DRAWITEMSTRUCT);
        InvalidateRect(item.hwndItem, &raw const item.rcItem, 0);
    }
}
pub(crate) fn item_text(list: HWND, index: u32) -> String {
    let index = index as usize;
    // SAFETY: The buffer holds the reported length plus a terminator.
    unsafe {
        let length = usize::try_from(SendMessageW(list, LB_GETTEXTLEN, index, 0)).unwrap_or(0);
        let mut buffer = vec![0_u16; length.min(65536) + 1];
        if length > 65536 {
            return String::new();
        }
        let count = SendMessageW(list, LB_GETTEXT, index, buffer.as_mut_ptr() as isize);
        String::from_utf16_lossy(
            buffer
                .get(..usize::try_from(count).unwrap_or(0))
                .unwrap_or_default(),
        )
    }
}
/// `DT_CALCRECT` word-wrapped measure of `units` in the DC's font.
///
/// An empty `Vec`'s pointer is dangling (0x2), and Windows 7's `DrawTextW`
/// reads the first character even for a zero length: an empty Settings
/// description crashed the app in user32 (WER offset 0x230f0). An empty text
/// passes a real empty string instead.
///
/// # Safety
/// `dc` must be a live device context on this thread.
unsafe fn measure(dc: windows_sys::Win32::Graphics::Gdi::HDC, units: &[u16], rect: &mut RECT) {
    const EMPTY: [u16; 1] = [0];
    let text = if units.is_empty() { &EMPTY[..] } else { units };
    // SAFETY: `text` points at readable UTF-16 (or a NUL) for the given length.
    unsafe {
        DrawTextW(
            dc,
            text.as_ptr(),
            i32::try_from(units.len()).unwrap_or(0),
            rect,
            DT_CALCRECT | DT_WORDBREAK | DT_LEFT | DT_NOPREFIX,
        );
    }
}
/// Height of `text` wrapped in the body font at `width` pixels.
pub(crate) fn wrapped_height(look: &Look, text: &str, width: i32) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        right: width.max(1),
        ..RECT::default()
    };
    // SAFETY: The screen DC is borrowed, restored and released on this thread.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, look.body);
        measure(dc, &units, &mut rect);
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
    }
    rect.bottom
}
/// Height of a wrapped note at the list's current width.
pub(crate) fn note_height(list: HWND, look: &Look, text: &str) -> i32 {
    let mut client = RECT::default();
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: The list DC is borrowed, restored and released on this thread.
    unsafe {
        GetClientRect(list, &raw mut client);
        let mut rect = RECT {
            right: (client.right - look.x(4)).max(look.x(40)),
            ..RECT::default()
        };
        let dc = GetDC(list);
        let previous = SelectObject(dc, look.body);
        measure(dc, &units, &mut rect);
        SelectObject(dc, previous);
        ReleaseDC(list, dc);
        rect.bottom.max(look.unit.1) + look.y(6)
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style<'a> {
    pub look: &'a Look,
    pub name_width: i32,
    pub mono: &'a [bool],
    pub header: i32,
}
/// Draw one sheet row over its already-filled background.
pub(crate) fn draw_row(style: Style<'_>, item: &DRAWITEMSTRUCT, kind: char, text: &str) {
    let look = style.look;
    let rect = item.rcItem;
    let mut fields = text.split('\t');
    let first = fields.next().unwrap_or("");
    match kind {
        sheet::HEADING => heading(item, look, first),
        sheet::NOTE => {
            let area = RECT {
                top: rect.top + look.y(2),
                ..rect
            };
            let wrap = DT_WORDBREAK | DT_LEFT | DT_NOPREFIX;
            look::text(item.hDC, look.body, look::ink(true), &area, first, wrap);
        }
        sheet::ROW => table(&style, item, text),
        _ => {
            let name = RECT {
                right: rect.left + style.name_width - look.x(4),
                ..rect
            };
            look::text(
                item.hDC,
                look.body,
                look::ink(false),
                &name,
                first,
                look::LINE,
            );
            let value = RECT {
                left: rect.left + style.name_width,
                ..rect
            };
            let others: Vec<&str> = fields.collect();
            match kind {
                sheet::COLOR => color(item, look, value, &others),
                sheet::FLAG => flag(item, look, value, &others),
                _ => {
                    let shown = others.first().copied().unwrap_or("");
                    let font = if kind == sheet::CODE {
                        look.mono
                    } else {
                        look.body
                    };
                    let ink = look::ink(shown == "None");
                    look::text(item.hDC, font, ink, &value, shown, look::LINE);
                }
            }
        }
    }
}
fn heading(item: &DRAWITEMSTRUCT, look: &Look, title: &str) {
    let rect = RECT {
        top: item.rcItem.bottom - look.unit.1 - look.y(4),
        bottom: item.rcItem.bottom - look.y(4),
        ..item.rcItem
    };
    look::text(
        item.hDC,
        look.heading,
        look::ink(false),
        &rect,
        title,
        look::LINE,
    );
    let start = rect.left + Look::width(look.heading, title) + look.x(4);
    let middle = i32::midpoint(rect.top, rect.bottom);
    look::rule(item.hDC, look, start, rect.right - look.x(2), middle);
}
fn color(item: &DRAWITEMSTRUCT, look: &Look, value: RECT, fields: &[&str]) {
    let hex = fields.first().copied().unwrap_or("");
    let size = look.unit.1 - 2;
    let top = i32::midpoint(value.top, value.bottom) - size / 2;
    if let Some(rgb) = parse_hex(hex) {
        let sample = RECT {
            left: value.left,
            top,
            right: value.left + size * 3 / 2,
            bottom: top + size,
        };
        look::swatch(item.hDC, &sample, rgb);
    }
    let hex_left = value.left + size * 3 / 2 + look.x(4);
    let code = RECT {
        left: hex_left,
        ..value
    };
    look::text(
        item.hDC,
        look.mono,
        look::ink(false),
        &code,
        hex,
        look::LINE,
    );
    let source = RECT {
        left: hex_left + Look::width(look.mono, "#000000") + look.x(8),
        ..value
    };
    let from = fields.get(1).copied().unwrap_or("");
    look::text(
        item.hDC,
        look.body,
        look::ink(true),
        &source,
        from,
        look::LINE,
    );
}
fn flag(item: &DRAWITEMSTRUCT, look: &Look, value: RECT, fields: &[&str]) {
    let code = fields.first().copied().unwrap_or("");
    let state = fields.get(1).copied().unwrap_or("");
    let mut left = value.left;
    if !code.is_empty() {
        let area = RECT { left, ..value };
        look::text(
            item.hDC,
            look.mono,
            look::ink(true),
            &area,
            code,
            look::LINE,
        );
        left += look.x(30);
    }
    let size = (look.unit.1 * 3 / 5).max(6);
    let top = i32::midpoint(value.top, value.bottom) - size / 2;
    let dot = RECT {
        left,
        top,
        right: left + size,
        bottom: top + size,
    };
    let on = state == "On";
    look::indicator(item.hDC, &dot, on);
    let label = RECT {
        left: left + size + look.x(4),
        ..value
    };
    look::text(
        item.hDC,
        look.body,
        look::ink(!on),
        &label,
        state,
        look::LINE,
    );
}
fn table(style: &Style<'_>, item: &DRAWITEMSTRUCT, text: &str) {
    let look = style.look;
    // SAFETY: The list's parent owns the header child; both are live.
    let parent = unsafe { GetParent(item.hwndItem) };
    let edges = edges(parent, style.header);
    let pad = look.x(3);
    for (index, cell) in text.split('\t').enumerate() {
        let Some(&(left, right)) = edges.get(index) else {
            break;
        };
        let area = RECT {
            left: item.rcItem.left + left + pad,
            right: item.rcItem.left + right - pad,
            ..item.rcItem
        };
        let mono = style.mono.get(index).copied().unwrap_or(false);
        let font = if mono { look.mono } else { look.body };
        let ink = look::ink(cell == "—");
        look::text(item.hDC, font, ink, &area, cell, look::LINE);
    }
    let bottom = item.rcItem.bottom - look.line;
    look::rule(item.hDC, look, item.rcItem.left, item.rcItem.right, bottom);
}
fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [_, red, green, blue] = value.to_be_bytes();
    Some([red, green, blue])
}
