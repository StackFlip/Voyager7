//! Fit a terminal-requested width in the monitor's usable area.

/// A column-mode request can resize only the window owning the active tab.
#[must_use]
pub fn window_request(columns: u16, requesting_tab: usize, active_tab: usize) -> Option<u16> {
    (requesting_tab == active_tab).then_some(columns)
}

/// Return the widest whole-cell client width up to the requested column count.
#[must_use]
pub fn window_width(columns: u16, cell_width: u32, padding: u32, available: u32) -> Option<u32> {
    let fitting = available.checked_sub(padding)?.checked_div(cell_width)?;
    let columns = u32::from(columns).min(fitting);
    (columns != 0).then_some(columns * cell_width + padding)
}

/// Whether the host must resize the PTY after a column-mode request.
/// `OpenConsole` already processed DECCOLM at its new width, but its hard reset
/// keeps the buffer width. The Win7 agent (`in_band`) resizes its hidden console
/// itself at the byte boundary of the switch, so the host never follows.
#[must_use]
pub fn host_resizes_pty(reset: bool, in_band: bool) -> bool {
    reset && !in_band
}

/// The native console grid the Win7 agent applies after its terminal model
/// followed DECCOLM or RIS, if it differs from the current console grid.
#[must_use]
pub fn agent_console(requested: (u16, u16), current: (u16, u16)) -> Option<(u16, u16)> {
    (requested.0 != 0 && requested.1 != 0 && requested != current).then_some(requested)
}
