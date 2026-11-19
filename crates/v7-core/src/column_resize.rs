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
