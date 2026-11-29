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

#[test]
fn a_lone_title_centres_on_the_window_then_shifts_clear_of_the_buttons() {
    use v7_core::tab_strip::centred_title;
    // An 800 px window; the ☰ leaves x >= 50, the "+" ▾ leave x < 700.
    // A short title is centred on the whole window, not on 50..700.
    assert_eq!(centred_title(800.0, 50.0, 700.0, 100.0), 350.0);
    // Odd leftovers round left, onto whole pixels.
    assert_eq!(centred_title(800.0, 50.0, 700.0, 101.0), 349.0);
    // Centred it would reach under the "+": it moves left until it clears.
    assert_eq!(centred_title(800.0, 50.0, 700.0, 640.0), 60.0);
    // The same on the left: a ☰ side wider than the button side.
    assert_eq!(centred_title(800.0, 360.0, 760.0, 100.0), 360.0);
    // Exactly as wide as the span: it fills it.
    assert_eq!(centred_title(800.0, 50.0, 700.0, 650.0), 50.0);
    // Wider (before truncation): pinned to the left of the span, never
    // under the ☰; the caller truncates it to `right - left`.
    assert_eq!(centred_title(800.0, 50.0, 700.0, 900.0), 50.0);
}
