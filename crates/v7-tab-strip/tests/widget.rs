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

fn emoji_engine() -> Engine {
    let mut engine = Engine::new(
        &[
            include_bytes!("../../v7-text/tests/fonts/Latin.ttf"),
            include_bytes!("../../v7-text/tests/golden-fixtures/CosmicTestEmoji.ttf"),
        ],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    // As the Windows host binds emoji clusters to the colour face.
    engine
        .set_cluster_family("\u{26a1}", "CosmicTestEmoji")
        .unwrap_or_else(|_| unreachable!());
    engine
}
fn emoji_widget(chrome: Chrome) -> Widget {
    let mut engine = emoji_engine();
    let mut widget = Widget::new(Theme::terminal(&Colors::default()));
    widget.chrome = chrome;
    let tabs = vec![
        (1, "title".to_owned(), true),
        (2, "\u{26a1} build".to_owned(), false),
    ];
    assert!(widget.update(&tabs, Rect::new(0.0, 0.0, 800.0, 32.0), 12.0, &mut engine));
    widget.frame(0.020, false);
    widget
}
fn artwork(widget: &Widget) -> Vec<v7_gpu_d3d11::Instance> {
    widget
        .instances
        .iter()
        .filter(|i| i.color[3] < 0.0)
        .copied()
        .collect()
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Atlas texel indices from normalized edges.
fn color_emoji_keep_their_artwork_premultiplied_in_the_color_atlas() {
    let widget = emoji_widget(Chrome::Flat);
    let side = v7_tab_strip::COLOR_ATLAS_SIZE as usize;
    assert_eq!(widget.colors.len(), side * side * 4);
    assert_eq!(&widget.colors[..4], &[0; 4], "texel (0,0) stays clear");
    let pixels: Vec<_> = widget.colors.chunks_exact(4).filter(|p| p[3] > 0).collect();
    assert!(!pixels.is_empty(), "the ⚡ artwork is in the colour atlas");
    assert!(
        pixels
            .iter()
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]),
        "premultiplied alpha"
    );
    // Not a grey mask: the test face's lightning has distinct channels.
    assert!(pixels.iter().any(|p| p[0] != p[2]));
    let drawn = artwork(&widget);
    assert_eq!(drawn.len(), 1, "one untinted colour quad for ⚡");
    let uv = drawn[0].uv;
    assert!(uv.iter().all(|v| (0.0..=1.0).contains(v)) && uv[2] > uv[0] && uv[3] > uv[1]);
    // The texels under that quad are the colour artwork.
    let [x0, y0, x1, y1] = uv.map(|v| (v * side as f32) as usize);
    assert!(
        (y0..y1).any(|y| (x0..x1).any(|x| widget.colors[(y * side + x) * 4 + 3] > 0)),
        "{uv:?}"
    );
}

#[test]
fn mask_glyphs_beside_an_emoji_keep_the_text_tint() {
    let widget = emoji_widget(Chrome::Flat);
    let foreground = Theme::terminal(&Colors::default()).foreground;
    let tint = foreground.map(|c| f32::from(c) / 255.0);
    // Every other textured quad is a coverage mask in the text colour.
    let masks: Vec<_> = widget
        .instances
        .iter()
        .filter(|i| i.uv != [0.5 / 2048.0; 4] && i.color[3] >= 0.0)
        .collect();
    assert!(masks.len() >= 3, "{}", masks.len());
    assert!(
        masks
            .iter()
            .all(|i| (0..3).all(|c| (i.color[c] - tint[c]).abs() < 1e-4) && i.color[3] == 1.0)
    );
    // Without a colour face the same title stays monochrome.
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let mut plain = Widget::new(Theme::terminal(&Colors::default()));
    plain.update(
        &[(2, "\u{26a1} build".to_owned(), true)],
        Rect::new(0.0, 0.0, 800.0, 32.0),
        12.0,
        &mut engine,
    );
    plain.frame(0.020, false);
    assert!(artwork(&plain).is_empty());
    assert!(plain.colors.iter().all(|&b| b == 0));
}

#[test]
fn windows_7_chromes_draw_emoji_artwork_without_the_glass_halo() {
    for chrome in [Chrome::Aero, Chrome::Basic, Chrome::Classic] {
        let widget = emoji_widget(chrome);
        // The ⚡ tab is inactive: on Aero its mask glyphs get eight halo
        // copies each, the colour glyph none.
        assert_eq!(artwork(&widget).len(), 1, "{chrome:?}");
        let uv = artwork(&widget)[0].uv;
        assert!(
            widget
                .instances
                .iter()
                .all(|i| i.color[3] < 0.0 || i.uv != uv),
            "{chrome:?}: no tinted quad samples the colour glyph's texels"
        );
    }
}

#[test]
fn a_full_color_atlas_falls_back_to_tinted_coverage() {
    let mut engine = emoji_engine();
    let mut widget = Widget::new(Theme::terminal(&Colors::default()));
    // Large glyphs: a few dozen fill the 256-texel colour atlas.
    let tabs: Vec<_> = (0..12).map(|i| (i, "\u{26a1}".repeat(8), i == 0)).collect();
    widget.update(&tabs, Rect::new(0.0, 0.0, 8000.0, 160.0), 64.0, &mut engine);
    widget.frame(0.020, false);
    let colour = artwork(&widget).len();
    let tinted = widget
        .instances
        .iter()
        .filter(|i| i.uv != [0.5 / 2048.0; 4] && i.color[3] > 0.0)
        .count();
    assert!(colour > 0, "some emoji fit");
    assert!(tinted > 0, "the rest still show, as coverage");
}

#[test]
fn emoji_clusters_split_emoji_from_text_presentation() {
    let tabs = vec![
        (1, "\u{1f680} build \u{2705} 日本".to_owned(), true),
        (2, "\u{1f514} \u{2733} Claude Code".to_owned(), false),
        (
            3,
            "\u{2733}\u{fe0f} \u{1f680} plain ascii".to_owned(),
            false,
        ),
        (4, "ascii only".to_owned(), false),
    ];
    let mut seen = Vec::new();
    v7_tab_strip::emoji_clusters(&tabs, |cluster, emoji| {
        seen.push((cluster.to_owned(), emoji));
    });
    assert_eq!(
        seen,
        [
            ("\u{1f680}".to_owned(), true),
            ("\u{2705}".to_owned(), true),
            ("\u{1f514}".to_owned(), true),
            ("\u{2733}".to_owned(), false),
            ("\u{2733}\u{fe0f}".to_owned(), true),
        ]
    );
}

#[test]
fn missing_clusters_name_what_no_loaded_face_draws() {
    let mut engine = Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!());
    let tabs = vec![
        (1, "日本".to_owned(), true),
        (2, "Tab title".to_owned(), false),
    ];
    let mut missing = Vec::new();
    v7_tab_strip::missing_clusters(&mut engine, &tabs, |c| missing.push(c.to_owned()));
    assert_eq!(missing, ["日", "本"]);
    engine
        .add_font(std::sync::Arc::new(
            include_bytes!("../../v7-text/tests/fonts/CJK.otf").to_vec(),
        ))
        .unwrap_or_else(|_| unreachable!());
    missing.clear();
    v7_tab_strip::missing_clusters(&mut engine, &tabs, |c| missing.push(c.to_owned()));
    assert!(missing.is_empty(), "{missing:?}");
    assert!(!v7_tab_strip::needs_symbols(&mut engine, &tabs));
}

// ---- The title bar (Windows 10+, one tab, window-show-tab-bar = auto) ----

/// The Windows 10 caption's row at 96 DPI in an 800 px window: after the ☰
/// cell (41 px), before three units and the three caption buttons.
fn caption_row() -> Rect {
    Rect::new(41.0, 0.0, 800.0 - 4.0 * 41.0 - 36.0, 32.0)
}
fn titled(engine: &mut Engine, tabs: &[(u64, String, bool)]) -> Widget {
    let mut widget = Widget::new(Theme::terminal(&Colors::default()));
    widget.set_profiles(true, &[]);
    widget.set_title_bar(Some(800.0));
    widget.update(tabs, caption_row(), 12.0, engine);
    widget.frame(0.020, true);
    widget
}
fn latin() -> Engine {
    Engine::new(
        &[include_bytes!("../../v7-text/tests/fonts/Latin.ttf")],
        Limits::default(),
    )
    .unwrap_or_else(|_| unreachable!())
}
/// The horizontal extent of the tinted (mask) glyph quads.
fn text_span(widget: &Widget) -> Option<(f32, f32)> {
    widget
        .instances
        .iter()
        .filter(|q| q.uv != [0.5 / 2048.0; 4] && q.color[3] > 0.0)
        .map(|q| (q.rect[0], q.rect[2]))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

#[test]
fn the_title_bar_shows_no_tab_and_centres_the_title_on_the_window() {
    let mut engine = latin();
    let widget = titled(&mut engine, &[(7, "title".to_owned(), true)]);
    assert!(widget.titled());
    // No tab: nothing to hit, close or drag where it was.
    assert_eq!(widget.tab_bounds(0), None);
    assert_eq!(widget.hit(80.0, 16.0), Hit::Empty);
    assert_eq!(widget.hit(400.0, 16.0), Hit::Empty);
    // "+" ▾ at the row's right end, before the drag margin and the buttons.
    let row = caption_row();
    let plus = widget.new_tab_bounds();
    let drop = widget.dropdown_bounds();
    assert_eq!(drop.right(), row.right());
    assert_eq!(plus.right(), drop.x);
    assert_eq!(widget.hit(plus.x + 5.0, 16.0), Hit::New);
    assert_eq!(widget.hit(drop.x + 5.0, 16.0), Hit::Profiles);
    // The title is centred on the whole 800 px window, not on the row.
    let (i, x) = widget.title_at().unwrap_or_default();
    assert_eq!(i, 0);
    // Its advance box, [x, 800 - x], is centred on the window and holds
    // every glyph (the test face lacks some letters, so the ink alone is not
    // centred).
    let (left, right) = text_span(&widget).unwrap_or_default();
    assert!(x > 360.0 && x < 400.0, "{x}");
    assert!(
        left >= x - 1.0 && right <= 800.0 - x + 1.0,
        "{left}..{right} in {x}"
    );
    // On the caption buttons' centre line: the row's middle, 16.
    assert!(widget.instances.iter().all(|q| q.rect[3] <= 32.0));
}

#[test]
fn a_long_title_shifts_clear_of_the_buttons_then_ends_in_an_ellipsis() {
    let mut engine = latin();
    let long = "title ".repeat(40);
    let widget = titled(&mut engine, &[(7, long, true)]);
    let (span_left, span_right) = widget.title_span();
    let (_, x) = widget.title_at().unwrap_or_default();
    assert_eq!(x, libm::ceilf(span_left));
    let (left, right) = text_span(&widget).unwrap_or_default();
    assert!(left >= span_left - 1.0, "{left} under the ☰");
    assert!(right <= span_right, "{right} under the +");
    // Truncated, so most of the span is used and nothing is clipped mid-glyph.
    assert!(right - left > (span_right - span_left) * 0.8);
    // A title a little too long for the middle moves left, whole.
    let mid = "title ".repeat(16);
    let widget = titled(&mut engine, &[(7, mid, true)]);
    let (left, right) = text_span(&widget).unwrap_or_default();
    assert!(right <= span_right && left >= span_left - 1.0);
    assert!(
        (left + right) * 0.5 < 399.0,
        "shifted left of the window centre"
    );
}

#[test]
fn the_title_bar_draws_emoji_artwork_and_a_coloured_tabs_accent() {
    let mut engine = emoji_engine();
    let mut widget = Widget::new(Theme::terminal(&Colors::default()));
    widget.set_profiles(
        true,
        &[v7_tab_strip::TabProfile {
            icon: None,
            color: Some([200, 40, 40]),
        }],
    );
    widget.set_title_bar(Some(800.0));
    widget.update(
        &[(1, "\u{26a1} build".to_owned(), true)],
        caption_row(),
        12.0,
        &mut engine,
    );
    widget.frame(0.020, false);
    let art = artwork(&widget);
    assert!(!art.is_empty(), "the emoji keeps its colour artwork");
    assert!(art.iter().all(|q| q.rect[0] > 300.0 && q.rect[2] < 500.0));
    // The accent line: the tab's colour under the title, the bar stays neutral.
    let accent: Vec<_> = widget
        .instances
        .iter()
        .filter(|q| q.color == [200.0 / 255.0, 40.0 / 255.0, 40.0 / 255.0, 1.0])
        .collect();
    let [accent] = accent.as_slice() else {
        unreachable!("one accent line, not {}", accent.len());
    };
    assert!(accent.rect[1] >= 26.0 && accent.rect[3] <= 32.0);
    let background = widget.instances.first().map(|q| q.color);
    assert_ne!(background, Some(accent.color));
}

#[test]
fn leaving_the_title_bar_shows_the_tabs_without_sliding_the_plus_across() {
    let mut engine = latin();
    let one = [(7, "title".to_owned(), true)];
    let mut widget = titled(&mut engine, &one);
    let titled_plus = widget.new_tab_bounds().x;
    // A second tab: the tabs come back; the old tab is in place at once and
    // the "+" starts after it, then follows the new tab as it grows.
    let two = [(7, "title".to_owned(), false), (8, "Two".to_owned(), true)];
    widget.set_title_bar(None);
    widget.update(&two, caption_row(), 12.0, &mut engine);
    assert!(!widget.titled());
    let pitch = widget.layout.pitch();
    let first = widget.new_tab_bounds().x;
    assert_eq!(first, widget.layout.viewport.x + pitch);
    assert!(first < titled_plus);
    while widget.frame(0.016, true) {}
    assert_eq!(
        widget.new_tab_bounds().x,
        widget.layout.viewport.x + 2.0 * pitch
    );
    assert!(widget.tab_bounds(0).is_some());
    let tab = widget.tab_bounds(0).unwrap_or_default();
    assert_eq!(tab.x, widget.layout.viewport.x);
    // Back to one tab: the "+" is at the row's end on the first frame.
    widget.set_title_bar(Some(800.0));
    widget.update(&one, caption_row(), 12.0, &mut engine);
    widget.frame(0.016, true);
    assert_eq!(widget.new_tab_bounds().x, titled_plus);
    // A window resize moves it with the row's end, never lagging behind.
    let wide = Rect::new(41.0, 0.0, 1000.0 - 4.0 * 41.0 - 36.0, 32.0);
    widget.set_title_bar(Some(1000.0));
    widget.update(&one, wide, 12.0, &mut engine);
    widget.frame(0.016, true);
    assert_eq!(
        widget.new_tab_bounds().right() + widget.dropdown_width(),
        wide.right()
    );
}

// ---- Glyphs centred on their plates, measured on rendered pixels ----

/// The widget's solid quads composed over white, as the quad shader does
/// (premultiplied colour, coverage by pixel centre).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn raster(widget: &Widget, width: usize, height: usize) -> Vec<[f32; 3]> {
    let mut image = vec![[1.0_f32; 3]; width * height];
    for q in widget
        .instances
        .iter()
        .filter(|q| q.uv == [0.5 / 2048.0; 4])
    {
        let [x0, y0, x1, y1] = q.rect;
        let (cx0, cy0) = ((x0 - 0.5).ceil().max(0.0), (y0 - 0.5).ceil().max(0.0));
        let mut y = cy0;
        while y + 0.5 < y1 && (y as usize) < height {
            let mut x = cx0;
            while x + 0.5 < x1 && (x as usize) < width {
                if let Some(p) = image.get_mut(y as usize * width + x as usize) {
                    for (c, source) in p.iter_mut().zip(q.color) {
                        *c = source + *c * (1.0 - q.color[3]);
                    }
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }
    image
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum()
}
/// In `slot` of the rendered row: the plate's inside (left, top, right,
/// bottom, exclusive) and the centre of the glyph's ink core, both measured
/// on pixels. The plate is what differs from the row's own colour (at x =
/// 795, past every control); the ink is what differs from the plate's fill
/// at its left edge, on the same row, by more than half the most any pixel does.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn measure(
    widget: &Widget,
    slot: Rect,
    height: usize,
    border: f32,
    corner: usize,
) -> ([f32; 4], (f32, f32)) {
    let width = 800;
    let image = raster(widget, width, height);
    let at = |x: usize, y: usize| image.get(y * width + x).copied().unwrap_or_default();
    let (sx0, sx1) = (slot.x as usize, slot.right() as usize);
    let mut plate = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for y in 0..height {
        for x in sx0..sx1 {
            if distance(at(x, y), at(795, y)) > 0.02 {
                plate[0] = plate[0].min(x as f32);
                plate[1] = plate[1].min(y as f32);
                plate[2] = plate[2].max(x as f32 + 1.0);
                plate[3] = plate[3].max(y as f32 + 1.0);
            }
        }
    }
    let inside = [
        plate[0] + border,
        plate[1] + border,
        plate[2] - border,
        plate[3],
    ];
    let reference = (inside[0] + border + 1.0) as usize;
    // Clear of the plate's rounded corners, which the glyphs never reach.
    let (x0, x1) = (inside[0] as usize + corner, inside[2] as usize - corner);
    let (y0, y1) = (inside[1] as usize + corner, inside[3] as usize);
    let strength = |x: usize, y: usize| distance(at(x, y), at(reference, y));
    let most = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| strength(x, y))
        .fold(0.0, f32::max);
    let mut ink = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for y in y0..y1 {
        for x in x0..x1 {
            if strength(x, y) > most * 0.5 {
                ink[0] = ink[0].min(x as f32);
                ink[1] = ink[1].min(y as f32);
                ink[2] = ink[2].max(x as f32 + 1.0);
                ink[3] = ink[3].max(y as f32 + 1.0);
            }
        }
    }
    (inside, ((ink[0] + ink[2]) * 0.5, (ink[1] + ink[3]) * 0.5))
}

#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn plus_and_chevron_sit_on_their_plates_centre_at_96_120_and_144_dpi() {
    let mut engine = latin();
    for chrome in [Chrome::Flat, Chrome::Basic, Chrome::Aero, Chrome::Classic] {
        for dpi in [96_u32, 120, 144] {
            let unit = dpi as f32 / 8.0;
            let height = (dpi * 27 + 40) / 80;
            let mut centres = Vec::new();
            for control in [Hit::New, Hit::Profiles] {
                let mut widget = Widget::new(Theme::terminal(&Colors::default()));
                widget.chrome = chrome;
                widget.set_profiles(true, &[]);
                let tabs = [(1, "One".to_owned(), true), (2, "Two".to_owned(), false)];
                let row = Rect::new(0.0, 0.0, 800.0, height as f32);
                widget.update(&tabs, row, unit, &mut engine);
                widget.frame(0.020, false);
                let slot = if control == Hit::New {
                    widget.new_tab_bounds()
                } else {
                    widget.dropdown_bounds()
                };
                // Hovered, so the Windows 10 plate shows.
                widget.pointer(slot.x + slot.width * 0.5, height as f32 * 0.6);
                assert_eq!(widget.hover, control);
                widget.frame(0.020, false);
                // A Windows 7 plate's border and inner highlight, Classic's
                // two-pixel bevel; Windows 10's plate is a flat fill.
                let one = (unit / 12.0).round().max(1.0);
                let border = match chrome {
                    Chrome::Flat => 0.0,
                    Chrome::Classic => 2.0 * one,
                    _ => one,
                };
                let corner = (unit / 3.0).round() as usize;
                let (inside, ink) = measure(&widget, slot, height as usize, border, corner);
                let bottom = if chrome == Chrome::Classic {
                    inside[3] - border
                } else {
                    // The row's bottom line closes the plate: the inside
                    // runs down to it.
                    inside[3]
                };
                let centre = ((inside[0] + inside[2]) * 0.5, (inside[1] + bottom) * 0.5);
                let what = format!("{chrome:?} {dpi} {control:?}: ink {ink:?} plate {centre:?}");
                // Centred to the pixel; a half pixel the grid can't avoid
                // goes right and down, never left or up.
                for (ink, centre) in [(ink.0, centre.0), (ink.1, centre.1)] {
                    assert!(ink - centre >= 0.0 && ink - centre <= 0.5, "{what}");
                }
                centres.push(ink.1);
            }
            // The "+" and the ▾ share one centre line.
            let [plus, chevron] = centres.as_slice() else {
                unreachable!();
            };
            assert!(
                (plus - chevron).abs() <= 0.5,
                "{chrome:?} {dpi} {centres:?}"
            );
        }
    }
}
