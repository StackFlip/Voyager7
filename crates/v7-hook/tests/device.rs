use v7_hook::device::{opens_output, terminal_buffer, terminal_window};

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

fn name(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn conout_opens_the_active_buffer_for_any_access() {
    for access in [GENERIC_READ | GENERIC_WRITE, GENERIC_WRITE, GENERIC_READ] {
        assert!(opens_output(&name("CONOUT$"), access));
        assert!(opens_output(&name("conout$"), access));
    }
}

/// Win7 mode.com writes through ulib, which opens "CON" for writing.
#[test]
fn con_opened_for_writing_is_the_active_output_buffer() {
    assert!(opens_output(&name("CON"), GENERIC_WRITE));
    assert!(opens_output(&name("con"), GENERIC_WRITE));
    // CON opened for reading is the input buffer, and both fail natively.
    assert!(!opens_output(&name("CON"), GENERIC_READ));
    assert!(!opens_output(&name("CON"), GENERIC_READ | GENERIC_WRITE));
}

#[test]
fn other_names_are_not_console_output() {
    for other in [
        "CONIN$",
        "CONOUT",
        "CONOUT$$",
        "CON.txt",
        "C",
        "",
        "COM1",
        "C\u{d6}NOUT$",
    ] {
        assert!(!opens_output(&name(other), GENERIC_WRITE), "{other}");
    }
}

/// Native cell writes (Far Manager draws its panels with `WriteConsoleOutputW`) land
/// in the handle's own buffer, or in the active one through a handle the hook never
/// saw open. That buffer is handed back from an implicit VT stream first.
#[test]
fn native_cell_writes_hand_back_the_buffer_they_land_in() {
    use v7_hook::device::{native_target, writes_native_cells};
    assert_eq!(native_target(1, Some(1)), Some(1));
    assert_eq!(native_target(2, Some(1)), Some(2));
    assert_eq!(native_target(0, Some(3)), Some(3));
    assert_eq!(native_target(0, None), None);
    for api in [
        "WriteConsoleOutputW",
        "WriteConsoleOutputA",
        "WriteConsoleOutputCharacterW",
        "WriteConsoleOutputCharacterA",
        "WriteConsoleOutputAttribute",
    ] {
        assert!(writes_native_cells(api.as_bytes()), "{api}");
    }
    // Fills and scrolls are mirrored into the VT stream as records instead.
    for api in [
        "FillConsoleOutputCharacterW",
        "ScrollConsoleScreenBufferW",
        "WriteConsoleW",
        "WriteConsoleOutput",
    ] {
        assert!(!writes_native_cells(api.as_bytes()), "{api}");
    }
}

/// Native cell reads see conhost, which lacks every cell written as VT while a VT
/// stream owns the buffer. Windows PowerShell 5.1's progress pane saves the cells
/// under it with `ReadConsoleOutputW` and restores them when it hides: on Win7 the
/// line printed after a progress loop came back blank. A read hands the buffer to
/// native output first, as a cell write does, so conhost holds the terminal's cells.
#[test]
fn native_cell_reads_hand_the_buffer_to_native_output_first() {
    use v7_hook::device::{reads_native_cells, writes_native_cells};
    for api in [
        "ReadConsoleOutputW",
        "ReadConsoleOutputA",
        "ReadConsoleOutputCharacterW",
        "ReadConsoleOutputCharacterA",
        "ReadConsoleOutputAttribute",
    ] {
        assert!(reads_native_cells(api.as_bytes()), "{api}");
        assert!(!writes_native_cells(api.as_bytes()), "{api}");
    }
    // Input reads and the cursor query have their own replacements.
    for api in [
        "ReadConsoleW",
        "ReadConsoleInputW",
        "PeekConsoleInputW",
        "GetConsoleScreenBufferInfo",
        "WriteConsoleOutputW",
        "ReadConsoleOutput",
    ] {
        assert!(!reads_native_cells(api.as_bytes()), "{api}");
    }
}

/// Win32-OpenSSH writes every byte of remote output with
/// `WriteFile(handle, buf, len, NULL, NULL)` (`processBuffer` in tnnet.c). Win7
/// accepts a console write without a written-count pointer, so the hook must
/// take that write over like any other synchronous one; left native, it lands in
/// a hidden VT-owned buffer and ssh.exe shows nothing. Only an OVERLAPPED write
/// stays native.
#[test]
fn a_console_write_without_a_count_is_still_taken_over() {
    use v7_hook::device::takes_over_byte_write;
    // WriteFile(h, buf, len, NULL, NULL) and WriteFile(h, buf, len, &count, NULL).
    assert!(takes_over_byte_write(false));
    assert!(!takes_over_byte_write(true));
}

/// Win32-OpenSSH without `ConPTY` (`ConRestoreViewRect_NoPtyHack`) sets the window back to
/// the rectangle it saved after its previous write. After a terminal resize that is the
/// old size: the console would keep the old rows and report them to the remote.
#[test]
fn restoring_an_older_view_keeps_the_terminal_size() {
    // Widened 80x24 -> 108x31.
    assert_eq!(
        terminal_window((0, 0, 107, 30), (108, 2048), (0, 0, 79, 23), true),
        (0, 0, 107, 30)
    );
    // Narrowed to 64x16.
    assert_eq!(
        terminal_window((0, 0, 63, 15), (64, 2048), (0, 0, 79, 23), true),
        (0, 0, 63, 15)
    );
    // ...after it widened the buffer back to its old width: the width stays the terminal's.
    assert_eq!(terminal_buffer((64, 2048), (79, 2048)), (64, 2048));
    assert_eq!(terminal_buffer((108, 2048), (79, 2048)), (108, 2048));
}

/// Scrolling the view (what that restore is for) still works.
#[test]
fn the_view_still_moves() {
    assert_eq!(
        terminal_window((0, 100, 107, 130), (108, 2048), (0, 40, 107, 70), true),
        (0, 40, 107, 70)
    );
    // An origin past the end of the buffer stops at its last full window.
    assert_eq!(
        terminal_window((0, 100, 107, 130), (108, 2048), (0, 2040, 107, 2070), true),
        (0, 2017, 107, 2047)
    );
    // Relative: five rows up; a relative size change keeps the size.
    assert_eq!(
        terminal_window((0, 100, 107, 130), (108, 2048), (0, -5, 0, -5), false),
        (0, 95, 107, 125)
    );
    assert_eq!(
        terminal_window((0, 100, 107, 130), (108, 2048), (0, 0, 10, 10), false),
        (0, 100, 107, 130)
    );
    // A buffer height change is kept.
    assert_eq!(terminal_buffer((108, 2048), (108, 300)), (108, 300));
}
