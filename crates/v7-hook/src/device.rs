//! Console device names that `CreateFile` resolves to the active screen buffer.

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

/// Whether `CreateFile(name, access)` opens the active console screen buffer.
/// `name` excludes the terminating NUL.
///
/// `CONOUT$` names the active screen buffer. `CON` names it when opened for
/// writing only; with read access it opens the input buffer, and with both the
/// native call fails. Win7 ulib (mode.com and other system utilities) writes
/// through a `CON` handle.
#[must_use]
pub fn opens_output(name: &[u16], access: u32) -> bool {
    matches_ascii(name, b"CONOUT$")
        || (matches_ascii(name, b"CON")
            && access & GENERIC_WRITE != 0
            && access & GENERIC_READ == 0)
}

fn matches_ascii(name: &[u16], expected: &[u8]) -> bool {
    name.len() == expected.len()
        && name.iter().zip(expected).all(|(&unit, &byte)| {
            u8::try_from(unit).is_ok_and(|unit| unit.to_ascii_uppercase() == byte)
        })
}
