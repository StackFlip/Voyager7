//! The hidden console's face decides what conhost keeps of a written character.
//!
//! With a raster face, Win7 conhost converts every unit written to the buffer
//! through the OEM code page, whichever API wrote it (`WriteConsoleW`,
//! `WriteConsoleOutputW`, `WriteConsoleOutputCharacterW`), and converts the cells
//! already there when a raster face is selected: U+4E2D reads back as `?` under
//! code page 437. With a TrueType face the buffer keeps the UTF-16 unit and the
//! LEADING/TRAILING flags as written. The hidden console draws nothing, so its
//! face only decides what the scraper reads back, including the VT cells the
//! handoff mirror writes before a native program takes over.
use windows_sys::Win32::System::Console::CONSOLE_FONT_INFOEX;

/// `TMPF_TRUETYPE` in a font's pitch-and-family byte.
pub(super) const TRUETYPE: u32 = 4;
/// Present on every supported Windows.
pub(super) const LUCIDA_CONSOLE: &[u16] = &[
    76, 117, 99, 105, 100, 97, 32, 67, 111, 110, 115, 111, 108, 101, 0,
];

/// The TrueType face to give a console whose current face is `font`, or None
/// when it already keeps Unicode. The cell height is kept.
#[must_use]
pub(super) fn unicode_face(font: &CONSOLE_FONT_INFOEX) -> Option<CONSOLE_FONT_INFOEX> {
    if font.FontFamily & TRUETYPE != 0 {
        return None;
    }
    let mut face = *font;
    face.nFont = 0;
    face.FontFamily = 0x36;
    face.FontWeight = 400;
    face.FaceName = [0; 32];
    for (target, unit) in face.FaceName.iter_mut().zip(LUCIDA_CONSOLE) {
        *target = *unit;
    }
    face.dwFontSize.X = 0;
    if face.dwFontSize.Y <= 0 {
        face.dwFontSize.Y = 12;
    }
    Some(face)
}

/// Select `unicode_face` on the agent's console. Best effort: a console that
/// keeps its raster face still works and reads `?` for characters outside the
/// OEM code page, as before.
#[cfg(windows)]
pub(super) fn keep_unicode(console: windows_sys::Win32::Foundation::HANDLE) -> Result<(), u32> {
    use core::mem::{size_of, zeroed};
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Console::{GetCurrentConsoleFontEx, SetCurrentConsoleFontEx},
    };
    // SAFETY: Initialized size-tagged output structure for a live console.
    let mut font: CONSOLE_FONT_INFOEX = unsafe { zeroed() };
    font.cbSize = u32::try_from(size_of::<CONSOLE_FONT_INFOEX>()).map_err(|_| 87_u32)?;
    // SAFETY: As above.
    if unsafe { GetCurrentConsoleFontEx(console, 0, &raw mut font) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    let Some(face) = unicode_face(&font) else {
        return Ok(());
    };
    // SAFETY: Initialized size-tagged structure; the console copies it during the call.
    if unsafe { SetCurrentConsoleFontEx(console, 0, &raw const face) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Console::COORD;

    fn font(family: u32, face: &str, width: i16, height: i16) -> CONSOLE_FONT_INFOEX {
        // SAFETY: Plain C structure; all-zero is valid.
        let mut font: CONSOLE_FONT_INFOEX = unsafe { core::mem::zeroed() };
        font.cbSize = u32::try_from(core::mem::size_of::<CONSOLE_FONT_INFOEX>()).unwrap();
        font.nFont = 7;
        font.FontFamily = family;
        font.FontWeight = 700;
        font.dwFontSize = COORD {
            X: width,
            Y: height,
        };
        for (target, unit) in font.FaceName.iter_mut().zip(face.encode_utf16()) {
            *target = unit;
        }
        font
    }

    #[test]
    fn raster_console_gets_a_truetype_face_of_the_same_height() {
        // Win7's AllocConsole default in the probe: "Terminal", 8x12, family 0x30.
        let face = unicode_face(&font(0x30, "Terminal", 8, 12)).expect("raster face replaced");
        assert_eq!(face.FontFamily & TRUETYPE, TRUETYPE);
        assert_eq!(&face.FaceName[..LUCIDA_CONSOLE.len()], LUCIDA_CONSOLE);
        assert!(
            face.FaceName[LUCIDA_CONSOLE.len()..]
                .iter()
                .all(|&u| u == 0)
        );
        assert_eq!((face.dwFontSize.X, face.dwFontSize.Y), (0, 12));
        assert_eq!((face.nFont, face.FontWeight), (0, 400));
        assert_eq!(face.cbSize, font(0, "", 0, 0).cbSize);
        assert_eq!(
            unicode_face(&font(0x30, "Terminal", 0, 0))
                .unwrap()
                .dwFontSize
                .Y,
            12
        );
    }

    #[test]
    fn truetype_console_keeps_its_face() {
        assert!(unicode_face(&font(0x36, "Consolas", 8, 16)).is_none());
        assert!(unicode_face(&font(0x36, "Lucida Console", 7, 12)).is_none());
    }
}
