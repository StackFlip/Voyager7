#![allow(clippy::float_cmp)]
use v7_core::{colors::Colors, tab_strip::Rect};
use v7_tab_strip::{App, Chrome, Hit, Theme, Widget};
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
    assert_eq!(widget.release(), Some((0, 2, false)));
    widget.press(0, 20.0, 16.0);
    widget.pointer(500.0, 80.0);
    assert_eq!(widget.release(), None);
    widget.press(0, 20.0, 16.0);
    widget.pointer(500.0, 16.0);
    widget.cancel();
    assert_eq!(widget.release(), None);
}
#[test]
fn a_tab_leaves_a_unit_past_the_row_or_outside_the_window() {
    let mut widget = widget(5);
    let left = widget.tab_bounds(1).map_or(0.0, |r| r.x);
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    widget.press(1, left + 30.0, 16.0);
    widget.pointer(left + 300.0, 16.0);
    assert_eq!(widget.leaving(800.0), None);
    // Within a unit (12) of the row's bottom (32): still reordering.
    widget.pointer(left + 30.0, 43.0);
    assert_eq!(widget.leaving(800.0), None);
    // The grab point maps the pointer onto the first slot of a new strip.
    widget.pointer(left + 30.0, 45.0);
    assert_eq!(widget.leaving(800.0), Some((1, (first + 30.0, 16.0))));
    widget.pointer(left + 30.0, -13.0);
    assert!(widget.leaving(800.0).is_some());
    widget.pointer(801.0, 16.0);
    assert!(widget.leaving(800.0).is_some());
    widget.pointer(-1.0, 16.0);
    assert!(widget.leaving(800.0).is_some());
    widget.cancel();
    assert_eq!(widget.leaving(800.0), None);
    // Below the drag threshold nothing leaves, even far below the row.
    widget.press(1, left + 30.0, 16.0);
    assert_eq!(widget.leaving(800.0), None);
}
#[test]
fn a_tab_from_another_window_opens_a_gap_at_its_slot_and_closes_it() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let mut widget = widget(3);
    let model = widget.model.clone();
    let row = Rect::new(0.0, 0.0, 800.0, 32.0);
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    let width = widget.tab_bounds(0).map_or(0.0, |r| r.width);
    widget.set_incoming(Some(first + width * 0.5 + 1.0));
    assert!(widget.dirty);
    widget.update(&model, row, 12.0, &mut engine);
    widget.frame(0.016, false);
    // Laid out for four: the incoming slot 1 opens, tab 1 and 2 move right.
    assert_eq!(widget.gap(), Some(1));
    let pitch = widget.layout.pitch();
    assert_eq!(widget.tab_bounds(0).map(|r| r.x), Some(first));
    assert_eq!(widget.tab_bounds(1).map(|r| r.x), Some(first + 2.0 * pitch));
    assert_eq!(widget.tab_bounds(2).map(|r| r.x), Some(first + 3.0 * pitch));
    // The drop slot reads the resting layout, not the opened gap.
    assert_eq!(widget.slot_at(first + width * 0.5 + 1.0), 1);
    // A slot opened past the last tab pushes the new-tab button after it.
    widget.set_incoming(Some(5000.0));
    widget.update(&model, row, 12.0, &mut engine);
    widget.frame(0.016, false);
    assert_eq!(widget.gap(), Some(3));
    assert_eq!(widget.new_tab_bounds().x, first + 4.0 * pitch);
    widget.set_incoming(None);
    widget.update(&model, row, 12.0, &mut engine);
    widget.frame(0.016, false);
    assert_eq!(widget.gap(), None);
    assert_eq!(
        widget.tab_bounds(1).map(|r| r.x),
        Some(first + widget.layout.pitch())
    );
}
#[test]
fn a_lone_tab_leaves_as_soon_as_it_is_dragged() {
    let mut widget = widget(1);
    widget.press(0, 20.0, 16.0);
    widget.pointer(25.0, 16.0);
    assert_eq!(widget.leaving(800.0), None);
    widget.pointer(40.0, 16.0);
    assert!(widget.leaving(800.0).is_some_and(|(index, _)| index == 0));
}
#[test]
fn a_dropped_tab_takes_the_slot_by_the_midpoint_rule() {
    let widget = widget(5);
    let pitch = widget.layout.pitch();
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    let width = widget.tab_bounds(0).map_or(0.0, |r| r.width);
    assert_eq!(widget.slot_at(-50.0), 0);
    assert_eq!(widget.slot_at(first + width * 0.5 - 1.0), 0);
    assert_eq!(widget.slot_at(first + width * 0.5 + 1.0), 1);
    assert_eq!(widget.slot_at(first + pitch * 2.0 + width * 0.5 + 1.0), 3);
    assert_eq!(widget.slot_at(5000.0), 5);
}
#[test]
fn the_new_tab_button_stays_after_the_resting_tabs_while_one_is_dragged() {
    let mut widget = widget(3);
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    let pitch = widget.layout.pitch();
    let rest = first + 3.0 * pitch;
    assert_eq!(widget.new_tab_bounds().x, rest);
    // The last tab dragged right, past the button: the button stays put.
    let last = widget.tab_bounds(2).map_or(0.0, |r| r.x);
    widget.press(2, last + 20.0, 16.0);
    widget.pointer(last + 300.0, 16.0);
    widget.frame(0.016, true);
    assert_eq!(widget.new_tab_bounds().x, rest);
    // Dragged left past the others: still put.
    widget.pointer(first + 5.0, 16.0);
    widget.frame(0.016, true);
    assert_eq!(widget.new_tab_bounds().x, rest);
}
#[test]
fn the_new_tab_button_slides_when_a_tab_leaves() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let mut widget = widget(3);
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    let pitch = widget.layout.pitch();
    let mut model = widget.model.clone();
    model.pop();
    widget.update(&model, Rect::new(0.0, 0.0, 800.0, 32.0), 12.0, &mut engine);
    widget.frame(0.016, true);
    let x = widget.new_tab_bounds().x;
    // Animated: on its way from three slots to two, not jumped.
    assert!(x < first + 3.0 * pitch && x > first + 2.0 * pitch, "{x}");
    for _ in 0..60 {
        widget.frame(0.016, true);
    }
    assert_eq!(widget.new_tab_bounds().x, first + 2.0 * pitch);
}
#[test]
fn a_copy_drag_keeps_the_original_and_opens_the_copys_slot_live() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let mut widget = widget(3);
    let model = widget.model.clone();
    let row = Rect::new(0.0, 0.0, 800.0, 32.0);
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    let pitch = widget.layout.pitch();
    let width = widget.layout.width;
    // Tab 0 dragged to the right half of tab 1: a move would take slot 1.
    widget.press(0, first + 20.0, 16.0);
    widget.pointer(first + pitch + width * 0.75, 16.0);
    assert_eq!(widget.gap(), Some(1));
    // Ctrl: a copy. The original stays at slot 0; the copy's slot is 2 of 4.
    widget.set_copy(true);
    assert!(widget.dirty);
    widget.update(&model, row, 12.0, &mut engine);
    widget.frame(0.016, false);
    let pitch = widget.layout.pitch();
    assert_eq!(widget.gap(), Some(2));
    assert_eq!(widget.tab_bounds(0).map(|r| r.x), Some(first));
    assert_eq!(widget.tab_bounds(1).map(|r| r.x), Some(first + pitch));
    assert_eq!(widget.tab_bounds(2).map(|r| r.x), Some(first + 3.0 * pitch));
    // Ctrl up again: back to a move, live.
    widget.set_copy(false);
    widget.update(&model, row, 12.0, &mut engine);
    widget.frame(0.016, false);
    assert_eq!(widget.gap(), Some(1));
    widget.set_copy(true);
    widget.update(&model, row, 12.0, &mut engine);
    widget.frame(0.016, false);
    assert_eq!(widget.release(), Some((0, 2, true)));
    // A copy outside the row opens nothing; the strip rests.
    widget.press(0, first + 20.0, 16.0);
    widget.set_copy(true);
    widget.pointer(first + 20.0, 200.0);
    assert_eq!(widget.gap(), None);
    assert_eq!(widget.release(), None);
}
#[test]
fn a_resumed_copy_drag_is_started_from_the_tab_middle() {
    let mut widget = widget(3);
    let mid = widget.tab_bounds(1).map_or(0.0, |r| r.x + r.width * 0.5);
    widget.resume(1, 400.0, 300.0);
    assert!(widget.pressed());
    // Outside the row the strip rests; the grab is the tab's middle.
    assert_eq!(widget.gap(), None);
    let first = widget.tab_bounds(0).map_or(0.0, |r| r.x);
    assert_eq!(
        widget.leaving(800.0),
        Some((
            1,
            (
                first + mid - widget.tab_bounds(1).map_or(0.0, |r| r.x),
                16.0
            )
        ))
    );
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

#[test]
fn flat_chrome_is_the_default_windows_10_path() {
    let widget = widget(2);
    assert_eq!(widget.chrome, Chrome::Flat);
    assert!(widget.app.is_none());
    // The Flat strip paints its opaque row first.
    let first = widget.instances.first().map(|q| q.rect);
    assert_eq!(first, Some([0.0, 0.0, 800.0, 32.0]));
}

fn aero(count: usize) -> Widget {
    let mut widget = widget(count);
    widget.chrome = Chrome::Aero;
    widget.app = Some(App {
        rect: Rect::new(2.0, 4.0, 47.0, 27.0),
        hot: false,
        pressed: false,
        focused: false,
    });
    widget.dirty = true;
    widget.frame(0.020, false);
    widget
}
fn covers(instance: &v7_gpu_d3d11::Instance, x: f32, y: f32) -> bool {
    let [left, top, right, bottom] = instance.rect;
    x >= left && x < right && y >= top && y < bottom
}
fn alpha_at(widget: &Widget, x: f32, y: f32) -> f32 {
    widget
        .instances
        .iter()
        .filter(|q| covers(q, x, y) && q.uv == [0.5 / 2048.0; 4])
        .fold(0.0, |a, q| q.color[3] + a * (1.0 - q.color[3]))
}

#[test]
fn aero_keeps_glass_clear_and_selected_tab_opaque_into_terminal() {
    let widget = aero(2);
    // Empty strip space stays glass; the selected tab is opaque down to the
    // terminal, with no edge line under it.
    assert_eq!(alpha_at(&widget, 700.0, 20.0), 0.0);
    assert_eq!(alpha_at(&widget, 60.0, 31.5), 1.0);
    assert_eq!(alpha_at(&widget, 60.0, 20.0), 1.0);
    // The light edge continues beside the tab.
    assert!(alpha_at(&widget, 700.0, 31.5) > 0.5);
    for instance in &widget.instances {
        let [red, green, blue, alpha] = instance.color;
        assert!(red <= alpha + 1e-6 && green <= alpha + 1e-6 && blue <= alpha + 1e-6);
    }
}

#[test]
fn aero_inactive_tabs_are_translucent_plates_that_brighten_on_hover() {
    let x = widget(2).layout.pitch() + 100.0;
    let mut widget = aero(2);
    let normal = alpha_at(&widget, x, 29.0);
    assert!(normal > 0.2 && normal < 1.0, "translucent plate {normal}");
    widget.pointer(x, 20.0);
    widget.frame(0.020, false);
    assert!(alpha_at(&widget, x, 12.0) > normal, "hover brightens");
}

#[test]
fn app_button_is_opaque_blue_and_reacts_to_hover_and_press() {
    let mut widget = aero(1);
    let sample = |w: &Widget| {
        w.instances
            .iter()
            .rev()
            .find(|q| covers(q, 8.0, 12.0) && q.color[3] == 1.0)
            .map(|q| q.color)
            .unwrap_or_default()
    };
    let normal = sample(&widget);
    assert!(normal[2] > normal[0] + 0.25, "saturated blue {normal:?}");
    for (hot, pressed, lighter) in [(true, false, true), (true, true, false)] {
        widget.app = widget.app.map(|a| App { hot, pressed, ..a });
        widget.dirty = true;
        widget.frame(0.020, false);
        let state = sample(&widget);
        assert_eq!(state[2] > normal[2], lighter, "{hot} {pressed} {state:?}");
    }
}

#[test]
fn app_button_keyboard_focus_adds_a_ring_without_changing_the_unfocused_look() {
    for chrome in [Chrome::Aero, Chrome::Basic, Chrome::Classic] {
        let mut widget = aero(1);
        widget.chrome = chrome;
        widget.dirty = true;
        widget.frame(0.020, false);
        let before = widget.instances.clone();
        widget.app = widget.app.map(|a| App { focused: true, ..a });
        widget.dirty = true;
        widget.frame(0.020, false);
        // The ring sits 3 px inside the 47 x 27 button at (2, 4).
        let ring = |w: &Widget| {
            w.instances
                .iter()
                .filter(|q| covers(q, 2.0 + 3.0 + 0.5, 4.0 + 13.0) && q.color[3] > 0.8)
                .count()
        };
        assert!(ring(&widget) > 0, "{chrome:?}");
        widget.app = widget.app.map(|a| App {
            focused: false,
            ..a
        });
        widget.dirty = true;
        widget.frame(0.020, false);
        assert_eq!(widget.instances.len(), before.len(), "{chrome:?}");
        for (a, b) in widget.instances.iter().zip(&before) {
            assert_eq!((a.rect, a.color), (b.rect, b.color));
        }
    }
}

#[test]
fn basic_and_classic_rows_are_opaque() {
    for chrome in [Chrome::Basic, Chrome::Classic] {
        let mut widget = aero(5);
        widget.chrome = chrome;
        widget.dirty = true;
        widget.frame(0.020, false);
        for x in [1.0, 300.0, 790.0] {
            assert_eq!(alpha_at(&widget, x, 2.0), 1.0, "{chrome:?} at {x}");
        }
        assert!(widget.instances.len() < v7_gpu_d3d11::INSTANCE_CAP);
    }
}

#[test]
fn glass_glow_with_overlapping_marks_stays_within_renderer_budget() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let title = format!("a{}", "\u{301}".repeat(250));
    let model: Vec<_> = (0..64).map(|i| (i, title.clone(), i == 0)).collect();
    let mut widget = Widget::new(Theme::terminal(&Colors::default()));
    widget.chrome = Chrome::Aero;
    widget.update(&model, Rect::new(0.0, 0.0, 8192.0, 32.0), 12.0, &mut engine);
    widget.frame(0.020, false);
    assert!(widget.instances.len() < v7_gpu_d3d11::INSTANCE_CAP);
}

#[test]
fn new_tab_button_is_a_plate_on_the_tab_baseline() {
    let mut widget = aero(2);
    let slot = widget.new_tab_bounds();
    let (x, y) = (slot.x + slot.width * 0.5, 16.0);
    assert_eq!(widget.hit(x, y), Hit::New);
    // Same plate top and baseline as an inactive tab plate.
    let tab = widget.tab_bounds(0).map_or(0.0, |r| r.x + 30.0);
    for row in [7.0, 29.5] {
        assert!(alpha_at(&widget, slot.x + 3.0, row) > 0.2, "plate at {row}");
        assert!(alpha_at(&widget, tab, row) > 0.2, "tab plate at {row}");
    }
    assert!(alpha_at(&widget, slot.x + 3.0, 4.5) < 0.05);
    let normal = alpha_at(&widget, slot.x + 3.0, 12.0);
    widget.pointer(x, y);
    widget.frame(0.020, false);
    assert!(
        alpha_at(&widget, slot.x + 3.0, 12.0) > normal,
        "hover brightens"
    );
}

#[test]
fn titles_a_face_cannot_draw_ask_for_symbols_once_added_they_do_not() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let tab = |title: &str| vec![(1_u64, title.to_owned(), true)];
    assert!(!v7_tab_strip::needs_symbols(&mut engine, &tab("Voyager7")));
    // Claude Code's title: the strip's only face has no U+2733.
    assert!(v7_tab_strip::needs_symbols(
        &mut engine,
        &tab("\u{2733} Claude Code")
    ));
    assert!(v7_tab_strip::needs_symbols(&mut engine, &tab("السلام")));
    engine
        .add_font(std::sync::Arc::new(
            include_bytes!("../../v7-text/tests/fonts/Arabic.ttf").to_vec(),
        ))
        .unwrap_or_else(|_| unreachable!());
    assert!(!v7_tab_strip::needs_symbols(&mut engine, &tab("السلام")));
}

fn has_color(widget: &Widget, color: [u8; 3]) -> bool {
    let wanted = color.map(|c| f32::from(c) / 255.0);
    widget.instances.iter().any(|i| {
        (i.color[0] - wanted[0]).abs() < 1e-4
            && (i.color[1] - wanted[1]).abs() < 1e-4
            && (i.color[2] - wanted[2]).abs() < 1e-4
            && i.color[3] > 0.99
    })
}

#[test]
fn progress_marks_show_on_background_tabs_only() {
    use v7_tab_strip::Mark;
    let color = [1, 2, 3];
    let mark = Some(Mark {
        color,
        value: Some(50),
    });
    for chrome in [Chrome::Flat, Chrome::Aero, Chrome::Basic, Chrome::Classic] {
        let mut widget = widget(3);
        widget.chrome = chrome;
        widget.dirty = false;
        // Tab 0 is active: the bar along the terminal shows its progress.
        assert!(widget.set_marks(&[mark, None, None]));
        assert!(widget.dirty);
        widget.frame(0.020, false);
        assert!(!has_color(&widget, color), "{chrome:?}");
        assert!(widget.set_marks(&[None, mark, None]));
        widget.frame(0.020, false);
        assert!(has_color(&widget, color), "{chrome:?}");
        let bounds = widget.tab_bounds(1).unwrap();
        let line = widget
            .instances
            .iter()
            .find(|i| (i.color[0] - 1.0 / 255.0).abs() < 1e-4)
            .unwrap();
        assert!(line.rect[0] >= bounds.x && line.rect[2] <= bounds.right());
        assert!(line.rect[3] <= bounds.y + bounds.height);
        assert!(line.rect[1] > bounds.y + bounds.height * 0.6);
        widget.dirty = false;
        assert!(!widget.set_marks(&[None, mark, None]));
        assert!(!widget.dirty);
    }
}

#[test]
fn mark_spans_fill_the_value_or_centre_a_busy_segment() {
    use v7_tab_strip::{Mark, mark_spans};
    let mark = |value| Mark {
        color: [0; 3],
        value,
    };
    let (track, fill) = mark_spans(10.0, 100.0, mark(Some(50)));
    assert_eq!(track, (10.0, 100.0));
    assert_eq!(fill, (10.0, 50.0));
    assert_eq!(mark_spans(10.0, 100.0, mark(Some(0))).1, (10.0, 0.0));
    assert_eq!(mark_spans(10.0, 100.0, mark(Some(100))).1, (10.0, 100.0));
    let (_, busy) = mark_spans(10.0, 90.0, mark(None));
    assert_eq!(busy, (40.0, 30.0));
}
