use v7_hook::device::opens_output;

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
