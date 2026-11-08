#![allow(clippy::float_cmp)]
use v7_core::{colors::Colors, tab_strip::Rect};
use v7_tab_strip::{Hit, Theme, Widget};
use v7_text::{Engine, Limits};
fn widget(count: usize) -> Widget {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let mut widget = Widget::new(Theme::terminal(&Colors::default()));
    let tabs: Vec<_> = (0..count)
        .map(|i| {
            (
                i as u64,
                format!("Tab {i} long title with Arabic العربية"),
                i == 0,
            )
        })
        .collect();
    widget.update(&tabs, Rect::new(0.0, 0.0, 800.0, 32.0), 12.0, &mut engine);
    widget.frame(0.020, false);
    widget
}
#[test]
fn hover_close_hit_target_and_middle_close_identity() {
    let mut widget = widget(5);
    assert_eq!(widget.hit(140.0, 16.0), Hit::Close(0));
    let second = widget.layout.pitch() + 140.0;
    assert_eq!(widget.hit(second, 16.0), Hit::Tab(1));
    widget.pointer(second, 16.0);
    assert_eq!(widget.hit(second, 16.0), Hit::Close(1));
}
#[test]
fn dragging_reorders_only_after_threshold_and_inside_strip() {
    let mut widget = widget(5);
    widget.press(0, 20.0, 16.0);
    widget.pointer(31.0, 16.0);
    assert_eq!(widget.release(), None);
    widget.press(0, 20.0, 16.0);
    widget.pointer(500.0, 16.0);
    assert!(widget.frame(0.016, true));
    assert_eq!(widget.tab_bounds(0).map(|r| r.x), Some(480.0));
    assert_eq!(widget.release(), Some(2));
    widget.press(0, 20.0, 16.0);
    widget.pointer(500.0, 80.0);
    assert_eq!(widget.release(), None);
    widget.press(0, 20.0, 16.0);
    widget.pointer(500.0, 16.0);
    widget.cancel();
    assert_eq!(widget.release(), None);
}
#[test]
fn scrolling_and_reorder_eventually_stop_requesting_frames() {
    let mut widget = widget(20);
    widget.pointer(100.0, 16.0);
    widget.wheel(-5.0);
    assert!(widget.frame(0.016, true));
    for _ in 0..120 {
        widget.frame(0.016, true);
    }
    assert_eq!(widget.hover, Hit::Tab(5));
    assert!(!widget.dirty);
    assert!(!widget.frame(0.016, true));
    assert!(matches!(widget.hit(100.0, 16.0), Hit::Tab(5)));
    assert!(widget.instances.len() < v7_gpu_d3d11::INSTANCE_CAP);
}

#[test]
fn external_tab_order_or_selection_changes_cancel_drag() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    for reorder in [false, true] {
        let mut widget = widget(5);
        widget.press(0, 20.0, 16.0);
        widget.pointer(500.0, 16.0);
        let mut model = widget.model.clone();
        if reorder {
            model.swap(0, 1);
        } else {
            for tab in &mut model {
                tab.2 = tab.0 == 1;
            }
        }
        widget.update(&model, Rect::new(0.0, 0.0, 800.0, 32.0), 12.0, &mut engine);
        assert!(!widget.pressed());
        assert_eq!(widget.release(), None);
    }
}
