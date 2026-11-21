use v7_core::app_state::{BYTES_MAX, GpuNotice, hide_software_notice, shows};

#[test]
fn hiding_the_software_notice_round_trips() {
    assert!(shows(GpuNotice::NoHardware, None));
    let state = hide_software_notice(None);
    assert!(!shows(GpuNotice::NoHardware, Some(&state)));
    // Hiding again keeps one line, not a growing file.
    let again = hide_software_notice(Some(&state));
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
    let state = hide_software_notice(None);
    assert!(shows(GpuNotice::DriverReset, Some(&state)));
    assert!(shows(GpuNotice::DriverReset, None));
    assert!(GpuNotice::NoHardware.hideable());
    assert!(!GpuNotice::DriverReset.hideable());
}

#[test]
fn hiding_keeps_other_lines_and_the_last_value_wins() {
    let previous = b"# note\nfuture-key = 1\nsoftware-rendering-notice = shown\r\n";
    let state = hide_software_notice(Some(previous));
    let text = core::str::from_utf8(&state).unwrap_or_default();
    assert_eq!(
        text,
        "# note\nfuture-key = 1\nsoftware-rendering-notice = hidden\n"
    );
    assert!(!shows(GpuNotice::NoHardware, Some(&state)));
    let shown_again = b"software-rendering-notice = hidden\nsoftware-rendering-notice = shown\n";
    assert!(shows(GpuNotice::NoHardware, Some(shown_again)));
    // An unreadable file is replaced by a fresh one.
    let fresh = hide_software_notice(Some(b"\xff"));
    assert!(fresh.starts_with(b"# Voyager7 per-user state."));
}

#[test]
fn a_full_file_starts_fresh_so_the_choice_reads_back() {
    let mut previous = b"future-key = ".to_vec();
    previous.resize(BYTES_MAX - 1, b'x');
    previous.push(b'\n');
    let state = hide_software_notice(Some(&previous));
    assert!(state.len() <= BYTES_MAX);
    assert!(!shows(GpuNotice::NoHardware, Some(&state)));
}
