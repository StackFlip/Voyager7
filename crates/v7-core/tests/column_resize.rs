use v7_core::column_resize::{window_request, window_width};

#[test]
fn column_resize_fits_whole_cells_in_the_monitor_work_area() {
    assert_eq!(window_width(132, 8, 8, 1040), Some(1040));
    assert_eq!(window_width(132, 9, 8, 1010), Some(1007));
    assert_eq!(window_width(80, 9, 8, 1010), Some(728));
}

#[test]
fn only_the_active_tab_resizes_the_window() {
    assert_eq!(window_request(132, 1, 0), None);
    assert_eq!(window_request(132, 1, 1), Some(132));
}

#[test]
fn only_conpty_reset_needs_a_host_pty_resize() {
    use v7_core::column_resize::host_resizes_pty;
    // OpenConsole processed the mode switch at its new width already.
    assert!(!host_resizes_pty(false, false));
    // OpenConsole's hard reset keeps its buffer width.
    assert!(host_resizes_pty(true, false));
    // The Win7 agent resizes its console in band for both, at the byte boundary.
    assert!(!host_resizes_pty(false, true));
    assert!(!host_resizes_pty(true, true));
}

#[test]
fn agent_console_follows_only_a_changed_grid() {
    use v7_core::column_resize::agent_console;
    assert_eq!(agent_console((132, 25), (80, 25)), Some((132, 25)));
    assert_eq!(agent_console((80, 25), (132, 25)), Some((80, 25)));
    assert_eq!(agent_console((80, 25), (80, 25)), None);
    assert_eq!(agent_console((0, 25), (80, 25)), None);
    assert_eq!(agent_console((132, 0), (80, 25)), None);
}
