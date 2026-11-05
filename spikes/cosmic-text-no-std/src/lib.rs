#![no_std]
extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::slice;

use cosmic_text::{
    fontdb, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent,
};

// ---- allocator: C side supplies these -------------------------------------
extern "C" {
    fn ct_malloc(size: usize) -> *mut u8;
    fn ct_free(ptr: *mut u8);
    fn ct_abort() -> !;
}

struct CAlloc;
unsafe impl GlobalAlloc for CAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // Assume caller's malloc is 16-byte aligned (true for MSVCRT/glibc on x86_64).
        if l.align() > 16 {
            return core::ptr::null_mut();
        }
        ct_malloc(l.size().max(1))
    }
    unsafe fn dealloc(&self, p: *mut u8, _l: Layout) {
        ct_free(p)
    }
}
#[global_allocator]
static A: CAlloc = CAlloc;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ct_abort() }
}

// ---- API -----------------------------------------------------------------
pub struct Ctx {
    fs: FontSystem,
    cache: SwashCache,
}

#[repr(C)]
pub struct CtGlyph {
    pub glyph_id: u16,
    pub x_advance: f32,
    pub x: f32,
    pub font_size: f32,
    pub cluster_start: u32,
}

#[repr(C)]
pub struct CtBitmap {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub is_color: u8, // 0 = mask (1 byte/px), 1 = RGBA
    pub data: *mut u8,
    pub len: usize,
}

/// Create a context from one or more font files. Returns NULL on failure.
#[no_mangle]
pub unsafe extern "C" fn ct_create(
    font_ptrs: *const *const u8,
    font_lens: *const usize,
    count: usize,
) -> *mut Ctx {
    let mut db = fontdb::Database::new();
    for i in 0..count {
        let p = *font_ptrs.add(i);
        let n = *font_lens.add(i);
        let bytes = slice::from_raw_parts(p, n).to_vec();
        db.load_font_data(bytes);
    }
    if db.is_empty() {
        return core::ptr::null_mut();
    }
    let fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
    Box::into_raw(Box::new(Ctx { fs, cache: SwashCache::new() }))
}

#[no_mangle]
pub unsafe extern "C" fn ct_destroy(ctx: *mut Ctx) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

/// Shape a single line of UTF-8 text. Writes up to `cap` glyphs into `out`,
/// returns the total number of glyphs produced (may exceed cap).
#[no_mangle]
pub unsafe extern "C" fn ct_shape_line(
    ctx: *mut Ctx,
    utf8: *const u8,
    len: usize,
    font_size: f32,
    out: *mut CtGlyph,
    cap: usize,
) -> usize {
    let ctx = &mut *ctx;
    let text = match core::str::from_utf8(slice::from_raw_parts(utf8, len)) {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let metrics = Metrics::new(font_size, font_size * 1.2);
    let mut buffer = Buffer::new(&mut ctx.fs, metrics);
    let mut b = buffer.borrow_with(&mut ctx.fs);
    b.set_size(None, None);
    b.set_text(text, &Attrs::new().family(Family::Monospace), Shaping::Advanced, None);
    b.shape_until_scroll(false);
    let mut n = 0usize;
    for run in b.layout_runs() {
        for g in run.glyphs.iter() {
            if n < cap {
                *out.add(n) = CtGlyph {
                    glyph_id: g.glyph_id,
                    x_advance: g.w,
                    x: g.x,
                    font_size: g.font_size,
                    cluster_start: g.start as u32,
                };
            }
            n += 1;
        }
    }
    n
}

/// Rasterize the glyph at index `idx` of the shaped line (re-shapes the text).
/// The returned bitmap data must be released with ct_free_bitmap.
#[no_mangle]
pub unsafe extern "C" fn ct_raster_glyph(
    ctx: *mut Ctx,
    utf8: *const u8,
    len: usize,
    font_size: f32,
    idx: usize,
    out: *mut CtBitmap,
) -> i32 {
    let ctx = &mut *ctx;
    let text = match core::str::from_utf8(slice::from_raw_parts(utf8, len)) {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let metrics = Metrics::new(font_size, font_size * 1.2);
    let mut buffer = Buffer::new(&mut ctx.fs, metrics);
    buffer.set_size(None, None);
    buffer.set_text(text, &Attrs::new().family(Family::Monospace), Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut ctx.fs, false);
    let mut i = 0usize;
    for run in buffer.layout_runs() {
        for g in run.glyphs.iter() {
            if i == idx {
                let pg = g.physical((0.0, 0.0), 1.0);
                let img = match ctx.cache.get_image(&mut ctx.fs, pg.cache_key) {
                    Some(img) => img,
                    None => return -2,
                };
                let img = img.clone();
                let mut data: Vec<u8> = img.data.clone();
                let o = &mut *out;
                o.left = img.placement.left;
                o.top = img.placement.top;
                o.width = img.placement.width;
                o.height = img.placement.height;
                o.is_color = match img.content {
                    SwashContent::Mask => 0,
                    _ => 1,
                };
                o.len = data.len();
                data.shrink_to_fit();
                o.data = Box::into_raw(data.into_boxed_slice()) as *mut u8;
                return 0;
            }
            i += 1;
        }
    }
    -3
}

#[no_mangle]
pub unsafe extern "C" fn ct_free_bitmap(bm: *mut CtBitmap) {
    let o = &mut *bm;
    if !o.data.is_null() && o.len > 0 {
        drop(Box::from_raw(slice::from_raw_parts_mut(o.data, o.len)));
    }
    o.data = core::ptr::null_mut();
    o.len = 0;
}
