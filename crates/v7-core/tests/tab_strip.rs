#![allow(clippy::float_cmp)] // Snap targets and integer pixel rules require exact equality.
use v7_core::tab_strip::{Host, Layout, Motion, Rect, drop_slot};

#[test]
fn equal_share_and_overflow() {
    let row = Rect::new(17.0, 20.0, 800.0, 32.0);
    let one = Layout::new(row, 12.0, 1);
    assert_eq!(one.width, 192.0);
    assert_eq!(one.maximum_scroll, 0.0);
    let five = Layout::new(row, 12.0, 5);
    assert!((120.0..=192.0).contains(&five.width));
    let many = Layout::new(row, 12.0, 20);
    assert_eq!(many.width, 120.0);
    assert!(many.maximum_scroll > 0.0);
    assert!(many.viewport.x > row.x);
    assert_eq!(many.scroll(1e6), many.maximum_scroll);
    assert_eq!(many.scroll(-1.0), 0.0);
}

#[test]
fn reveal_is_bounded_and_preserves_neighbor_edges_when_possible() {
    let layout = Layout::new(Rect::new(0.0, 0.0, 800.0, 32.0), 12.0, 20);
    let scroll = layout.reveal(12, 0.0);
    let tab = layout.tab(12, scroll);
    assert!(tab.x >= layout.viewport.x);
    assert!(tab.right() <= layout.viewport.right());
    assert_eq!(layout.reveal(12, scroll), scroll);
    assert_eq!(layout.reveal(0, scroll), 0.0);
    assert!(layout.reveal(19, scroll) <= layout.maximum_scroll);
}

#[test]
fn midpoint_rule_and_source_exclusion() {
    assert_eq!(drop_slot(&[(0.0, 120.0), (125.0, 120.0)], 59.0), 0);
    assert_eq!(drop_slot(&[(0.0, 120.0), (125.0, 120.0)], 60.0), 1);
    assert_eq!(drop_slot(&[(0.0, 120.0), (125.0, 120.0)], 185.0), 2);
    assert_eq!(drop_slot(&[], 90.0), 0);
}

#[test]
fn exponential_motion_converges_and_stops() {
    let mut motion = Motion::new(0.0);
    assert!(motion.step(192.0, 0.020, true));
    assert!((motion.value - 96.0).abs() < 0.001);
    for _ in 0..60 {
        motion.step(192.0, 1.0 / 60.0, true);
    }
    assert_eq!(motion.value, 192.0);
    assert!(!motion.step(192.0, 1.0 / 60.0, true));
    motion.step(0.0, 0.0, false);
    assert_eq!(motion.value, 0.0);
}

#[test]
fn host_owns_empty_space_policy() {
    assert!(Host::Client.new_tab_on_double_click());
    assert!(!Host::Caption.new_tab_on_double_click());
}
