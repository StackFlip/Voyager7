//! Complete item images, owned for one popup (and therefore one DPI/theme).
use core::ptr;
use windows_sys::Win32::{
    Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, HBITMAP, HDC,
        HGDIOBJ, SRCCOPY, SelectObject,
    },
    UI::Controls::DRAWITEMSTRUCT,
};

pub(super) struct Image {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pub width: i32,
    pub height: i32,
    pub state: u32,
}
impl Image {
    pub fn new(draw: &DRAWITEMSTRUCT, state: u32) -> Option<Self> {
        let width = draw.rcItem.right - draw.rcItem.left;
        let height = draw.rcItem.bottom - draw.rcItem.top;
        if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
            return None;
        }
        // SAFETY: Compatible objects belong to this image until Drop. Restore
        // the original bitmap before deleting either owned GDI object.
        unsafe {
            let dc = CreateCompatibleDC(draw.hDC);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(draw.hDC, width, height);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            if old.is_null() || old == (-1_isize as HGDIOBJ) {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                old,
                width,
                height,
                state,
            })
        }
    }
    pub fn drawing(&self, source: &DRAWITEMSTRUCT) -> DRAWITEMSTRUCT {
        let mut draw = *source;
        draw.hDC = self.dc;
        draw.itemState = self.state;
        draw.rcItem = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        };
        draw
    }
    pub fn show(&self, draw: &DRAWITEMSTRUCT) {
        // SAFETY: Both DCs are live; the image covers the entire item.
        unsafe {
            BitBlt(
                draw.hDC,
                draw.rcItem.left,
                draw.rcItem.top,
                self.width,
                self.height,
                self.dc,
                0,
                0,
                SRCCOPY,
            );
        }
    }
}
impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: Restore the borrowed object before releasing our bitmap/DC.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
        self.dc = ptr::null_mut();
    }
}
