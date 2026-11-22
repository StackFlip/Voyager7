//! The system "Terminal" raster font, read through GDI for `v7-nostalgia-font =
//! terminal`: the 8x12 OEM strike conhost draws with (vgaoem.fon on en-US).
//!
//! Each byte of the OEM code page is drawn once into a small DIB section and
//! read back as a cell-sized mask; `MultiByteToWideChar(MB_USEGLYPHCHARS)` gives
//! its character, including the CP437 pictographs in 0x01..0x1F. The realised
//! font is checked before anything is drawn: face "Terminal", raster (not
//! TrueType, vector or device), OEM charset, fixed pitch, exactly 8x12. GDI
//! silently substitutes a different face or size when the requested one is
//! missing; any of those is reported as an error instead.
use alloc::{format, string::String, vec, vec::Vec};
use core::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::RECT,
    Globalization::{GetOEMCP, IsDBCSLeadByteEx, MB_USEGLYPHCHARS, MultiByteToWideChar},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
        CreateFontIndirectW, DIB_RGB_COLORS, DeleteDC, DeleteObject, ETO_OPAQUE, ExtTextOutA,
        FF_MODERN, FIXED_PITCH, GdiFlush, GetTextFaceW, GetTextMetricsW, HDC, HGDIOBJ, LOGFONTW,
        NONANTIALIASED_QUALITY, OEM_CHARSET, OPAQUE, OUT_RASTER_PRECIS, SelectObject, SetBkColor,
        SetBkMode, SetTextColor, TEXTMETRICW, TMPF_DEVICE, TMPF_FIXED_PITCH, TMPF_TRUETYPE,
        TMPF_VECTOR,
    },
};

const WIDTH: u16 = 8;
const HEIGHT: u16 = 12;

/// Cell-sized masks (0 or 255, `width * height` bytes each) per character.
#[derive(Debug)]
pub struct RasterFont {
    pub width: u16,
    pub height: u16,
    pub ascent: u16,
    pub code_page: u32,
    pub glyphs: Vec<(char, Vec<u8>)>,
}

/// GDI objects released in reverse order on every path.
struct Gdi {
    dc: HDC,
    font: HGDIOBJ,
    bitmap: HGDIOBJ,
    previous: [HGDIOBJ; 2],
}

impl Drop for Gdi {
    fn drop(&mut self) {
        // SAFETY: Handles were created by this struct's owner on this thread;
        // the original objects are selected back before deletion.
        unsafe {
            for previous in self.previous {
                if !previous.is_null() {
                    SelectObject(self.dc, previous);
                }
            }
            for object in [self.bitmap, self.font] {
                if !object.is_null() {
                    DeleteObject(object);
                }
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

/// Read the system Terminal raster font's 8x12 strike.
/// # Errors
/// Describes why the exact strike could not be realised (substituted face,
/// wrong size, not a raster font, GDI failure).
pub fn terminal_raster() -> Result<RasterFont, String> {
    let mut gdi = Gdi {
        // SAFETY: A memory DC compatible with the screen; released by Drop.
        dc: unsafe { CreateCompatibleDC(null_mut()) },
        font: null_mut(),
        bitmap: null_mut(),
        previous: [null_mut(); 2],
    };
    if gdi.dc.is_null() {
        return Err("no memory DC".into());
    }
    let mut face = [0_u16; 32];
    for (target, unit) in face.iter_mut().zip("Terminal".encode_utf16()) {
        *target = unit;
    }
    let request = LOGFONTW {
        lfHeight: i32::from(HEIGHT),
        lfWidth: i32::from(WIDTH),
        lfCharSet: OEM_CHARSET,
        lfOutPrecision: OUT_RASTER_PRECIS,
        lfQuality: NONANTIALIASED_QUALITY,
        lfPitchAndFamily: FIXED_PITCH | FF_MODERN,
        lfFaceName: face,
        ..LOGFONTW::default()
    };
    // SAFETY: The LOGFONTW is fully initialised; the font is owned by `gdi`.
    gdi.font = unsafe { CreateFontIndirectW(&raw const request) };
    if gdi.font.is_null() {
        return Err("CreateFontIndirect failed".into());
    }
    // SAFETY: Both handles are live; the previous font is restored by Drop.
    gdi.previous[0] = unsafe { SelectObject(gdi.dc, gdi.font) };
    let ascent = verify(gdi.dc)?;
    let bits = surface(&mut gdi)?;
    // SAFETY: Reads the OEM code page; no arguments.
    let code_page = unsafe { GetOEMCP() };
    Ok(RasterFont {
        width: WIDTH,
        height: HEIGHT,
        ascent,
        code_page,
        glyphs: draw(&gdi, bits, code_page)?,
    })
}

/// Select a WIDTH x HEIGHT top-down 32 bpp DIB for white-on-black text and
/// return its pixels.
fn surface(gdi: &mut Gdi) -> Result<*const u32, String> {
    let mut bits = null_mut();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(core::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
            biWidth: i32::from(WIDTH),
            biHeight: -i32::from(HEIGHT),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    // SAFETY: A top-down 32 bpp DIB of WIDTH x HEIGHT; `bits` receives its
    // pixels, valid while the bitmap lives (owned by `gdi`).
    unsafe {
        gdi.bitmap = CreateDIBSection(
            gdi.dc,
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            null_mut(),
            0,
        );
        if gdi.bitmap.is_null() || bits.is_null() {
            return Err("CreateDIBSection failed".into());
        }
        gdi.previous[1] = SelectObject(gdi.dc, gdi.bitmap);
        SetTextColor(gdi.dc, 0x00ff_ffff);
        SetBkColor(gdi.dc, 0);
        SetBkMode(gdi.dc, i32::try_from(OPAQUE).unwrap_or(2));
    }
    Ok(bits.cast::<u32>().cast_const())
}

/// Draw every single-byte character of `code_page` and read back its mask.
fn draw(gdi: &Gdi, bits: *const u32, code_page: u32) -> Result<Vec<(char, Vec<u8>)>, String> {
    let pixels = usize::from(WIDTH) * usize::from(HEIGHT);
    let mut glyphs = Vec::with_capacity(255);
    for byte in 1..=u8::MAX {
        let Some(character) = oem_character(code_page, byte) else {
            continue;
        };
        let cell = RECT {
            left: 0,
            top: 0,
            right: i32::from(WIDTH),
            bottom: i32::from(HEIGHT),
        };
        let mut mask = vec![0_u8; pixels];
        // SAFETY: One byte drawn opaquely into the selected DIB; GdiFlush
        // completes it before the CPU reads `pixels` 32-bit values from `bits`.
        unsafe {
            if ExtTextOutA(
                gdi.dc,
                0,
                0,
                ETO_OPAQUE,
                &raw const cell,
                &raw const byte,
                1,
                null_mut(),
            ) == 0
            {
                return Err(format!("ExtTextOut failed for byte {byte:#04x}"));
            }
            GdiFlush();
            let source = core::slice::from_raw_parts(bits, pixels);
            for (target, pixel) in mask.iter_mut().zip(source) {
                if pixel & 0x00ff_ffff != 0 {
                    *target = 255;
                }
            }
        }
        glyphs.push((character, mask));
    }
    Ok(glyphs)
}

/// Check the realised font and return its ascent.
fn verify(dc: HDC) -> Result<u16, String> {
    let mut face = [0_u16; 32];
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: Buffers are live and sized as passed.
    let (length, measured) = unsafe {
        (
            GetTextFaceW(dc, 32, face.as_mut_ptr()),
            GetTextMetricsW(dc, &raw mut metrics),
        )
    };
    let name = String::from_utf16_lossy(
        face.get(..usize::try_from(length).unwrap_or(0).saturating_sub(1))
            .unwrap_or_default(),
    );
    if measured == 0 {
        return Err("GetTextMetrics failed".into());
    }
    if !name.eq_ignore_ascii_case("Terminal") {
        return Err(format!("GDI substituted face {name:?}"));
    }
    let kind = metrics.tmPitchAndFamily;
    if kind & (TMPF_TRUETYPE | TMPF_VECTOR | TMPF_DEVICE) != 0 {
        return Err(format!(
            "Terminal is not a raster font here (flags {kind:#x})"
        ));
    }
    if kind & TMPF_FIXED_PITCH != 0 {
        // The bit is set for variable-pitch fonts (a historical inversion).
        return Err("Terminal is not fixed pitch".into());
    }
    if metrics.tmCharSet != OEM_CHARSET {
        return Err(format!("charset {} instead of OEM", metrics.tmCharSet));
    }
    let size = (
        metrics.tmAveCharWidth,
        metrics.tmMaxCharWidth,
        metrics.tmHeight,
    );
    if size != (i32::from(WIDTH), i32::from(WIDTH), i32::from(HEIGHT)) {
        return Err(format!(
            "realised {}x{} (max width {}) instead of 8x12",
            size.0, size.2, size.1
        ));
    }
    u16::try_from(metrics.tmAscent)
        .ok()
        .filter(|a| (1..=HEIGHT).contains(a))
        .ok_or_else(|| format!("ascent {}", metrics.tmAscent))
}

/// The Unicode character the OEM byte shows, or `None` for DBCS lead bytes.
fn oem_character(code_page: u32, byte: u8) -> Option<char> {
    let mut unit = 0_u16;
    // SAFETY: One input byte, one output unit, both live.
    let count = unsafe {
        if IsDBCSLeadByteEx(code_page, byte) != 0 {
            return None;
        }
        MultiByteToWideChar(
            code_page,
            MB_USEGLYPHCHARS,
            &raw const byte,
            1,
            &raw mut unit,
            1,
        )
    };
    (count == 1)
        .then(|| char::from_u32(u32::from(unit)))
        .flatten()
}
