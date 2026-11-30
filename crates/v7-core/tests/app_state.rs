use v7_core::app_state::{BYTES_MAX, GpuNotice, SOFTWARE_NOTICE, hide, shows};

#[test]
fn hiding_the_software_notice_round_trips() {
    assert!(shows(GpuNotice::NoHardware, None));
    let state = hide(SOFTWARE_NOTICE, None);
    assert!(!shows(GpuNotice::NoHardware, Some(&state)));
    // Hiding again keeps one line, not a growing file.
    let again = hide(SOFTWARE_NOTICE, Some(&state));
    assert_eq!(again, state);
    assert!(!shows(GpuNotice::NoHardware, Some(&again)));
}

#[test]
fn missing_or_unreadable_state_shows_the_notice() {
    // Missing file, or one the OS could not read.
    assert!(shows(GpuNotice::NoHardware, None));
    // Empty, not UTF-8, oversized, or not ours.
    assert!(shows(GpuNotice::NoHardware, Some(b"")));
    assert!(shows(
        GpuNotice::NoHardware,
        Some(b"software-rendering-notice = hidden\n\xff\xfe")
    ));
    let mut oversized = b"software-rendering-notice = hidden\n".to_vec();
    oversized.resize(BYTES_MAX + 1, b' ');
    assert!(shows(GpuNotice::NoHardware, Some(&oversized)));
    assert!(shows(GpuNotice::NoHardware, Some(b"garbage")));
    assert!(shows(
        GpuNotice::NoHardware,
        Some(b"software-rendering-notice = shown\n")
    ));
    assert!(shows(
        GpuNotice::NoHardware,
        Some(b"# software-rendering-notice = hidden\n")
    ));
}

#[test]
fn the_driver_reset_notice_is_never_hidden() {
    let state = hide(SOFTWARE_NOTICE, None);
    assert!(shows(GpuNotice::DriverReset, Some(&state)));
    assert!(shows(GpuNotice::DriverReset, None));
    assert!(GpuNotice::NoHardware.hideable());
    assert!(!GpuNotice::DriverReset.hideable());
}

#[test]
fn hiding_keeps_other_lines_and_the_last_value_wins() {
    let previous = b"# note\nfuture-key = 1\nsoftware-rendering-notice = shown\r\n";
    let state = hide(SOFTWARE_NOTICE, Some(previous));
    let text = core::str::from_utf8(&state).unwrap_or_default();
    assert_eq!(
        text,
        "# note\nfuture-key = 1\nsoftware-rendering-notice = hidden\n"
    );
    assert!(!shows(GpuNotice::NoHardware, Some(&state)));
    let shown_again = b"software-rendering-notice = hidden\nsoftware-rendering-notice = shown\n";
    assert!(shows(GpuNotice::NoHardware, Some(shown_again)));
    // An unreadable file is replaced by a fresh one.
    let fresh = hide(SOFTWARE_NOTICE, Some(b"\xff"));
    assert!(fresh.starts_with(b"# Voyager7 per-user state."));
}

#[test]
fn a_full_file_starts_fresh_so_the_choice_reads_back() {
    let mut previous = b"future-key = ".to_vec();
    previous.resize(BYTES_MAX - 1, b'x');
    previous.push(b'\n');
    let state = hide(SOFTWARE_NOTICE, Some(&previous));
    assert!(state.len() <= BYTES_MAX);
    assert!(!shows(GpuNotice::NoHardware, Some(&state)));
}

#[test]
fn the_console_host_notice_hides_on_its_own_line() {
    use v7_core::app_state::{CONSOLE_HOST_NOTICE, hidden, hide};
    assert!(!hidden(CONSOLE_HOST_NOTICE, None));
    let state = hide(CONSOLE_HOST_NOTICE, None);
    assert!(hidden(CONSOLE_HOST_NOTICE, Some(&state)));
    // Hiding one notice never hides the other.
    assert!(shows(GpuNotice::NoHardware, Some(&state)));
    let both = hide(SOFTWARE_NOTICE, Some(&state));
    assert!(hidden(CONSOLE_HOST_NOTICE, Some(&both)));
    assert!(!shows(GpuNotice::NoHardware, Some(&both)));
    // Hiding again keeps one line for it, and the other notice hidden.
    let again = hide(CONSOLE_HOST_NOTICE, Some(&both));
    let lines = core::str::from_utf8(&again).unwrap_or_default();
    assert_eq!(lines.matches(CONSOLE_HOST_NOTICE).count(), 1);
    assert!(hidden(CONSOLE_HOST_NOTICE, Some(&again)));
    assert!(!shows(GpuNotice::NoHardware, Some(&again)));
    let text = core::str::from_utf8(&both).unwrap_or_default();
    assert!(
        text.ends_with("console-host-crash-notice = hidden\nsoftware-rendering-notice = hidden\n")
    );
}
