//! Kitty graphics (ADR 0016): the storage budget and media, the cell size
//! images are measured in, image pixels, and the PNG and zlib decoders that
//! libghostty-vt calls back into.
use crate::{Error, Terminal, check, ffi};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

/// Ghostty's `image-storage-limit` default, in bytes per screen.
pub const STORAGE_LIMIT: u64 = 320_000_000;
/// Largest inflated `o=z` payload or decoded PNG (Kitty's and libghostty's
/// 400 MB `max_size`; libghostty passes its own limit too).
const DECODED_MAX: usize = 400 * 1024 * 1024;

#[repr(C)]
struct SysImage {
    width: u32,
    height: u32,
    data: *mut u8,
    data_len: usize,
}
#[repr(C)]
struct SysBuffer {
    data: *mut u8,
    data_len: usize,
}
unsafe extern "C" {
    fn ghostty_sys_set(option: u32, value: *const c_void) -> i32;
    fn ghostty_alloc(allocator: *const ffi::Allocator, len: usize) -> *mut u8;
    fn ghostty_kitty_graphics_image(graphics: *mut c_void, id: u32) -> *mut c_void;
    fn ghostty_kitty_graphics_image_get(image: *mut c_void, key: u32, out: *mut c_void) -> i32;
    fn ghostty_kitty_graphics_animation_tick(
        graphics: *mut c_void,
        now_ms: u64,
        next_ms: *mut u64,
    ) -> i32;
}

/// Install the PNG and zlib decoders once per process.
pub(crate) fn install_decoders() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    // SAFETY: Options 1 (GHOSTTY_SYS_OPT_DECODE_PNG) and 64 (patch 0010's
    // GHOSTTY_SYS_OPT_DECODE_ZLIB) take these callbacks' signatures.
    unsafe {
        ghostty_sys_set(1, decode_png as *const c_void);
        ghostty_sys_set(64, decode_zlib as *const c_void);
    }
}

/// Allocate `len` bytes with libghostty's allocator, which then owns them.
fn allocate<'a>(allocator: *const ffi::Allocator, len: usize) -> Option<&'a mut [u8]> {
    // SAFETY: The allocator is live for this callback; a non-null result has
    // `len` writable bytes until libghostty frees it.
    unsafe {
        let pointer = ghostty_alloc(allocator, len);
        (!pointer.is_null()).then(|| core::slice::from_raw_parts_mut(pointer, len))
    }
}

unsafe extern "C" fn decode_png(
    _userdata: *mut c_void,
    allocator: *const ffi::Allocator,
    data: *const u8,
    len: usize,
    out: *mut SysImage,
) -> bool {
    // SAFETY: libghostty passes `len` readable bytes and a zeroed `out` for
    // this synchronous call.
    let (bytes, out) = unsafe { (core::slice::from_raw_parts(data, len), &mut *out) };
    let Ok(image) = crate::png::decode(bytes, DECODED_MAX) else {
        return false;
    };
    let Some(target) = allocate(allocator, image.rgba.len()) else {
        return false;
    };
    target.copy_from_slice(&image.rgba);
    *out = SysImage {
        width: image.width,
        height: image.height,
        data: target.as_mut_ptr(),
        data_len: target.len(),
    };
    true
}

unsafe extern "C" fn decode_zlib(
    _userdata: *mut c_void,
    allocator: *const ffi::Allocator,
    data: *const u8,
    len: usize,
    limit: usize,
    _size_hint: usize,
    out: *mut SysBuffer,
) -> bool {
    // SAFETY: As for decode_png.
    let (bytes, out) = unsafe { (core::slice::from_raw_parts(data, len), &mut *out) };
    let Ok(inflated) =
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, limit.min(DECODED_MAX))
    else {
        return false;
    };
    // No image is empty, and libghostty must own a non-empty buffer.
    if inflated.is_empty() {
        return false;
    }
    let Some(target) = allocate(allocator, inflated.len()) else {
        return false;
    };
    target.copy_from_slice(&inflated);
    *out = SysBuffer {
        data: target.as_mut_ptr(),
        data_len: target.len(),
    };
    true
}

/// Stored pixel layouts (`GhosttyKittyImageFormat`); PNG is stored as RGBA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Rgb,
    Rgba,
    GrayAlpha,
    Gray,
}
impl Format {
    #[must_use]
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgb => 3,
            Self::Rgba => 4,
            Self::GrayAlpha => 2,
            Self::Gray => 1,
        }
    }
}

/// An image's pixels, borrowed from the terminal until it next changes.
#[derive(Debug)]
pub struct Image<'a> {
    pub width: u32,
    pub height: u32,
    pub format: Format,
    pub pixels: &'a [u8],
    /// Changes whenever the pixels may have; libghostty never reuses one.
    pub generation: u64,
}

/// Which kitty transmission media a terminal reads besides direct data.
#[derive(Debug, Clone, Copy, Default)]
pub struct Media<'a> {
    pub file: bool,
    /// The directory temporary files (`t=t`) must be in.
    pub temporary_directory: Option<&'a str>,
    /// Named file mappings on Windows, POSIX shared memory elsewhere.
    pub shared_memory: bool,
}

impl Terminal {
    /// Bytes of images each screen keeps (`image-storage-limit`); 0 turns
    /// the protocol off, so a query gets no reply.
    /// # Errors
    /// Returns a VT option error.
    pub fn set_image_storage_limit(&mut self, bytes: u64) -> Result<(), Error> {
        // SAFETY: Option 15 takes a uint64_t pointer, read synchronously.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                15,
                ptr::from_ref(&bytes).cast(),
            ))
        }
    }
    /// # Errors
    /// Returns a VT option error.
    pub fn set_image_media(&mut self, media: Media<'_>) -> Result<(), Error> {
        let directory = media.temporary_directory.map(|d| ffi::StringView {
            pointer: d.as_ptr(),
            len: d.len(),
        });
        // SAFETY: Options 16 and 18 take bool pointers and option 17 a
        // GhosttyString or null; libghostty copies the string.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                16,
                ptr::from_ref(&media.file).cast(),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                17,
                directory
                    .as_ref()
                    .map_or(ptr::null(), |d| ptr::from_ref(d).cast()),
            ))?;
            check(ffi::ghostty_terminal_set(
                self.raw,
                18,
                ptr::from_ref(&media.shared_memory).cast(),
            ))
        }
    }
    /// The size of a cell in pixels, which kitty images are measured in and
    /// `CSI 14 t` / `CSI 16 t` report. Returns whether it changed.
    /// # Errors
    /// Returns a resize error.
    pub fn set_cell_pixels(&mut self, width: u32, height: u32) -> Result<bool, Error> {
        if width == 0 || height == 0 {
            return Err(Error(-1));
        }
        if self.cell_pixels == (width, height) {
            return Ok(false);
        }
        self.cell_pixels = (width, height);
        self.replies.cell_pixels = (width, height);
        let (cols, rows) = self.size()?;
        // SAFETY: The handle is live and uniquely borrowed.
        unsafe {
            check(ffi::ghostty_terminal_resize(
                self.raw, cols, rows, width, height,
            ))?;
        }
        Ok(true)
    }
    fn graphics(&self) -> Option<*mut c_void> {
        let mut graphics: *mut c_void = ptr::null_mut();
        // SAFETY: Data key 30 writes a GhosttyKittyGraphics handle borrowed
        // until the terminal next changes.
        unsafe { self.get(30, &mut graphics).ok()? };
        (!graphics.is_null()).then_some(graphics)
    }
    /// The pixels of image `id`, or None while it is missing or incomplete.
    #[must_use]
    pub fn image(&self, id: u32) -> Option<Image<'_>> {
        let graphics = self.graphics()?;
        // SAFETY: The storage handle is live while `self` is borrowed.
        let image = unsafe { ghostty_kitty_graphics_image(graphics, id) };
        if image.is_null() {
            return None;
        }
        let (mut width, mut height, mut format) = (0_u32, 0_u32, 0_u32);
        let (mut data, mut len, mut generation) = (ptr::null::<u8>(), 0_usize, 0_u64);
        // SAFETY: Keys 3, 4 (u32), 5 (format enum), 7 (const uint8_t*),
        // 8 (size_t) and 9 (u64) per kitty_graphics.h.
        unsafe {
            for (key, out) in [
                (3, ptr::from_mut(&mut width).cast::<c_void>()),
                (4, ptr::from_mut(&mut height).cast()),
                (5, ptr::from_mut(&mut format).cast()),
                (7, ptr::from_mut(&mut data).cast()),
                (8, ptr::from_mut(&mut len).cast()),
                (9, ptr::from_mut(&mut generation).cast()),
            ] {
                if ghostty_kitty_graphics_image_get(image, key, out) != 0 {
                    return None;
                }
            }
        }
        let format = match format {
            0 => Format::Rgb,
            1 => Format::Rgba,
            3 => Format::GrayAlpha,
            4 => Format::Gray,
            _ => return None,
        };
        let expected = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(format.bytes_per_pixel())?;
        if data.is_null() || len != expected {
            return None;
        }
        // SAFETY: libghostty reports `len` readable bytes, valid until the
        // terminal changes, which needs `&mut self`.
        let pixels = unsafe { core::slice::from_raw_parts(data, len) };
        Some(Image {
            width,
            height,
            format,
            pixels,
            generation,
        })
    }
    /// Move playing animations to the frame due at `now_ms` (any clock that
    /// only moves forward); returns when the next frame is due.
    pub fn animate(&mut self, now_ms: u64) -> Option<u64> {
        let graphics = self.graphics()?;
        let mut next = 0;
        // SAFETY: The storage handle is live; `next` is writable.
        let result =
            unsafe { ghostty_kitty_graphics_animation_tick(graphics, now_ms, &raw mut next) };
        (result == 0).then_some(next)
    }
}
