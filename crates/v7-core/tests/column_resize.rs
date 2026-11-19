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
