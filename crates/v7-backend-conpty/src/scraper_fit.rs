//! Lets the hidden console take any window size the terminal asks for.
//!
//! A console window can never be larger than the desktop measured in cells of the
//! console's own font (`GetLargestConsoleWindowSize`), and `SetConsoleWindowInfo`
//! fails with `ERROR_INVALID_PARAMETER` beyond that. The hidden console draws
//! nothing, so when a requested size does not fit its font is made smaller, the
//! same face first, until it does. A console that already fits is left untouched.
use core::mem::{size_of, zeroed};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE},
    System::Console::{
        CONSOLE_FONT_INFOEX, GetCurrentConsoleFontEx, GetLargestConsoleWindowSize,
        SetCurrentConsoleFontEx,
    },
};

/// `TMPF_TRUETYPE` in a font's pitch-and-family byte: the face scales to any height.
const TRUETYPE: u32 = 4;
/// Heights tried for a scalable face, tallest first, so the least change that fits wins.
const HEIGHTS: [i16; 9] = [12, 10, 8, 6, 5, 4, 3, 2, 1];
/// Cell sizes of the raster console font below its common 8x12.
const RASTER: [(i16, i16); 2] = [(6, 8), (4, 6)];
/// Present on every supported Windows; used when the current face cannot shrink enough.
const FALLBACK: &[u16] = &[
    76, 117, 99, 105, 100, 97, 32, 67, 111, 110, 115, 111, 108, 101, 0,
];

fn fits(console: HANDLE, cols: i16, rows: i16) -> bool {
    // SAFETY: Live console output handle; the call returns a zero size on failure.
    let largest = unsafe { GetLargestConsoleWindowSize(console) };
    largest.X >= cols && largest.Y >= rows
}
fn set(console: HANDLE, font: &CONSOLE_FONT_INFOEX, cols: i16, rows: i16) -> bool {
    // SAFETY: Initialized size-tagged structure; the console copies it during the call.
    unsafe { SetCurrentConsoleFontEx(console, 0, font) != 0 && fits(console, cols, rows) }
}
/// Make a `cols` by `rows` window possible on `console`.
pub(super) fn window(console: HANDLE, cols: i16, rows: i16) -> Result<(), u32> {
    if fits(console, cols, rows) {
        return Ok(());
    }
    // SAFETY: Initialized size-tagged output structure for a live console.
    let mut font: CONSOLE_FONT_INFOEX = unsafe { zeroed() };
    font.cbSize = u32::try_from(size_of::<CONSOLE_FONT_INFOEX>()).map_err(|_| 87_u32)?;
    // SAFETY: As above.
    if unsafe { GetCurrentConsoleFontEx(console, 0, &raw mut font) } == 0 {
        return Err(unsafe { GetLastError() });
    }
    font.nFont = 0;
    if font.FontFamily & TRUETYPE == 0 {
        for (width, height) in RASTER {
            if height < font.dwFontSize.Y {
                font.dwFontSize.X = width;
                font.dwFontSize.Y = height;
                if set(console, &font, cols, rows) {
                    return Ok(());
                }
            }
        }
        font.FontFamily = 0x36;
        font.FontWeight = 400;
        font.FaceName = [0; 32];
        for (target, unit) in font.FaceName.iter_mut().zip(FALLBACK) {
            *target = *unit;
        }
        font.dwFontSize.Y = i16::MAX;
    }
    for height in HEIGHTS {
        if height < font.dwFontSize.Y {
            font.dwFontSize.X = 0;
            font.dwFontSize.Y = height;
            if set(console, &font, cols, rows) {
                return Ok(());
            }
        }
    }
    Err(87)
}
