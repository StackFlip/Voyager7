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

/// Console APIs that write cells straight into a screen buffer. Unlike fills and
/// scrolls, the hook does not mirror them into a VT stream (Far Manager draws its
/// panels with `WriteConsoleOutputW`).
#[must_use]
pub fn writes_native_cells(api: &[u8]) -> bool {
    matches!(
        api,
        b"WriteConsoleOutputW"
            | b"WriteConsoleOutputA"
            | b"WriteConsoleOutputCharacterW"
            | b"WriteConsoleOutputCharacterA"
            | b"WriteConsoleOutputAttribute"
    )
}

/// The buffer a native write through a console output handle lands in: the
/// handle's own identity, or the active buffer for a handle the hook never saw
/// open (identity 0).
#[must_use]
pub fn native_target(identity: u64, active: Option<u64>) -> Option<u64> {
    if identity == 0 {
        active
    } else {
        Some(identity)
    }
}

/// Whether the hook takes over a byte write (`WriteFile` or `WriteConsoleA`) to a
/// console output handle: streams it as VT or accounts for it, instead of leaving
/// it to conhost unseen.
///
/// Only an OVERLAPPED write stays native. A missing written-count pointer does
/// not: Win7 accepts `WriteFile` on a console handle without one, and
/// Win32-OpenSSH writes all remote output that way.
#[must_use]
pub fn takes_over_byte_write(overlapped: bool) -> bool {
    !overlapped
}

/// Console APIs that read cells straight from a screen buffer. Conhost lacks every
/// cell written as VT while a VT stream owns the buffer, so the hook hands the
/// buffer to native output first, as for a cell write: the agent copies the
/// terminal's cells into conhost before the read (Windows PowerShell 5.1's
/// progress pane saves and later restores the cells under it this way).
#[must_use]
pub fn reads_native_cells(api: &[u8]) -> bool {
    matches!(
        api,
        b"ReadConsoleOutputW"
            | b"ReadConsoleOutputA"
            | b"ReadConsoleOutputCharacterW"
            | b"ReadConsoleOutputCharacterA"
            | b"ReadConsoleOutputAttribute"
    )
}

fn matches_ascii(name: &[u16], expected: &[u8]) -> bool {
    name.len() == expected.len()
        && name.iter().zip(expected).all(|(&unit, &byte)| {
            u8::try_from(unit).is_ok_and(|unit| unit.to_ascii_uppercase() == byte)
        })
}

/// A console rectangle as `SMALL_RECT` holds it: left, top, right, bottom, inclusive.
pub type Rect = (i16, i16, i16, i16);

/// The window `SetConsoleWindowInfo` gets on a buffer VT owns. While VT owns a buffer
/// the terminal shows the VT model, which is always the terminal's size, and the
/// console's window only reports that size back to programs: as a terminal owns its
/// tty's size, a program may move the window but not resize it. Win32-OpenSSH without
/// `ConPTY` puts back the rectangle it saved after its previous write before every
/// write, which after a terminal resize is the old size.
#[must_use]
pub fn terminal_window(window: Rect, buffer: (i16, i16), requested: Rect, absolute: bool) -> Rect {
    let (left, top) = if absolute {
        (requested.0, requested.1)
    } else {
        (
            window.0.saturating_add(requested.0),
            window.1.saturating_add(requested.1),
        )
    };
    let width = window.2.saturating_sub(window.0);
    let height = window.3.saturating_sub(window.1);
    let left = left
        .min(buffer.0.saturating_sub(width).saturating_sub(1))
        .max(0);
    let top = top
        .min(buffer.1.saturating_sub(height).saturating_sub(1))
        .max(0);
    (
        left,
        top,
        left.saturating_add(width),
        top.saturating_add(height),
    )
}

/// The size `SetConsoleScreenBufferSize` gets on a buffer VT owns: its rows change,
/// its width stays the terminal's (see `terminal_window`).
#[must_use]
pub fn terminal_buffer(buffer: (i16, i16), requested: (i16, i16)) -> (i16, i16) {
    (buffer.0, requested.1)
}
