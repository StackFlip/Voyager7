use v7_core::taskbar_tabs::{
    HOLLOW_CURSOR, KEY, MIN_TABS, Op, REFRESH_MS, Registry, Tab, cursor, enabled, fit, grouped,
    letterbox, parse, placement, preview_origin, scale,
};

fn tab(id: u64, title: &str) -> Tab<'_> {
    Tab {
        id,
        title,
        progress: (0, 0),
    }
}

/// Apply the taskbar-order ops the way `ITaskbarList3` does and return the
/// resulting thumbnail order.
fn replay(order: &mut Vec<u64>, ops: &[Op]) {
    for op in ops {
        match op {
            Op::Create(id) => order.push(*id),
            Op::Destroy(id) => order.retain(|i| i != id),
            Op::Order(id, before) => {
                order.retain(|i| i != id);
                let at = before
                    .and_then(|b| order.iter().position(|i| *i == b))
                    .unwrap_or(order.len());
                order.insert(at, *id);
            }
            _ => {}
        }
    }
}

#[test]
fn config_key_is_ghostty_style_and_defaults_to_true() {
    assert_eq!(KEY, "v7-taskbar-tabs");
    assert_eq!(parse(""), Some(true));
    assert_eq!(parse("true"), Some(true));
    assert_eq!(parse("false"), Some(false));
    assert_eq!(parse("yes"), None);
    assert_eq!(parse("True"), None);
    // A Voyager7 extension key: accepted, never "not supported yet".
    assert!(v7_core::config::EXTENSION_KEYS.contains(&KEY));
    assert_eq!(v7_core::settings_editor::choices(KEY), ["true", "false"]);
    assert!(
        v7_core::settings_editor::defaults_entries()
            .iter()
            .any(|(k, v)| k == KEY && v == "true")
    );
}

#[test]
fn enabled_needs_the_option_and_desktop_composition() {
    assert!(enabled(true, true));
    assert!(!enabled(false, true));
    // Windows 7 Basic and Classic: today's single button.
    assert!(!enabled(true, false));
}

#[test]
fn new_tabs_register_in_order_with_title_and_active_tab() {
    let mut registry = Registry::default();
    let ops = registry.sync(true, &[tab(1, "cmd"), tab(2, "nu")], Some(2));
    assert_eq!(
        ops,
        [
            Op::Create(1),
            Op::Title(1, "cmd".into()),
            Op::Create(2),
            Op::Title(2, "nu".into()),
            Op::Activate(2),
        ]
    );
    assert_eq!(registry.ids().collect::<Vec<_>>(), [1, 2]);
    // Nothing changed: no work.
    assert!(
        registry
            .sync(true, &[tab(1, "cmd"), tab(2, "nu")], Some(2))
            .is_empty()
    );
}

#[test]
fn titles_and_progress_follow_each_tab() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, "a"), tab(2, "b")], Some(1));
    let mut busy = tab(2, "b");
    busy.progress = (2, 40);
    let ops = registry.sync(true, &[tab(1, "a2"), busy], Some(1));
    assert_eq!(ops, [Op::Title(1, "a2".into()), Op::Progress(2, 2, 40)]);
    // A new tab that already reports progress says so once.
    let mut fresh = tab(3, "c");
    fresh.progress = (1, 0);
    let ops = registry.sync(true, &[tab(1, "a2"), busy, fresh], Some(1));
    assert_eq!(
        ops,
        [
            Op::Create(3),
            Op::Title(3, "c".into()),
            Op::Progress(3, 1, 0)
        ]
    );
}

#[test]
fn reordering_matches_the_tab_order_with_few_calls() {
    let mut registry = Registry::default();
    let mut taskbar = Vec::new();
    let tabs = [tab(1, "a"), tab(2, "b"), tab(3, "c"), tab(4, "d")];
    replay(&mut taskbar, &registry.sync(true, &tabs, Some(1)));
    assert_eq!(taskbar, [1, 2, 3, 4]);
    // Drag the first tab to the end: one move.
    let moved = [tab(2, "b"), tab(3, "c"), tab(4, "d"), tab(1, "a")];
    let ops = registry.sync(true, &moved, Some(1));
    assert_eq!(ops, [Op::Order(1, None)]);
    replay(&mut taskbar, &ops);
    assert_eq!(taskbar, [2, 3, 4, 1]);
    // Every permutation of four tabs converges.
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let pick = [a, b, c, d];
                    if (0..4).any(|i| pick.iter().filter(|p| **p == i).count() != 1) {
                        continue;
                    }
                    let order: Vec<_> = pick.iter().map(|i| tabs[*i]).collect();
                    let ops = registry.sync(true, &order, Some(1));
                    assert!(ops.iter().all(|op| matches!(op, Op::Order(..))));
                    assert!(ops.len() < 4, "{ops:?}");
                    replay(&mut taskbar, &ops);
                    let want: Vec<_> = order.iter().map(|t| t.id).collect();
                    assert_eq!(taskbar, want);
                    assert_eq!(registry.ids().collect::<Vec<_>>(), want);
                }
            }
        }
    }
}

#[test]
fn new_tab_in_the_middle_and_closed_tabs() {
    let mut registry = Registry::default();
    let mut taskbar = Vec::new();
    replay(
        &mut taskbar,
        &registry.sync(true, &[tab(1, ""), tab(2, "")], Some(1)),
    );
    // A new tab opens after the active one, as Voyager7 inserts it.
    let ops = registry.sync(true, &[tab(1, ""), tab(3, ""), tab(2, "")], Some(3));
    replay(&mut taskbar, &ops);
    assert_eq!(taskbar, [1, 3, 2]);
    assert!(ops.contains(&Op::Activate(3)));
    // Closing the active tab activates its neighbour.
    let ops = registry.sync(true, &[tab(1, ""), tab(2, "")], Some(2));
    assert_eq!(ops, [Op::Destroy(3), Op::Activate(2)]);
    replay(&mut taskbar, &ops);
    assert_eq!(taskbar, [1, 2]);
    // Back to one tab, the window closing or the option turning off removes
    // every proxy, so the window's own button returns.
    let ops = registry.sync(true, &[], None);
    assert_eq!(ops, [Op::Destroy(1), Op::Destroy(2), Op::Restore]);
    assert!(registry.is_empty());
}

#[test]
fn turning_off_unregisters_and_turning_on_registers_again() {
    let mut registry = Registry::default();
    let tabs = [tab(1, "a"), tab(2, "b")];
    registry.sync(true, &tabs, Some(2));
    // Composition off (WM_DWMCOMPOSITIONCHANGED) or v7-taskbar-tabs = false.
    assert_eq!(
        registry.sync(false, &tabs, Some(2)),
        [Op::Destroy(1), Op::Destroy(2), Op::Restore]
    );
    assert!(registry.sync(false, &tabs, Some(2)).is_empty());
    let ops = registry.sync(true, &tabs, Some(2));
    assert_eq!(ops.first(), Some(&Op::Create(1)));
    assert_eq!(ops.last(), Some(&Op::Activate(2)));
}

#[test]
fn index_maps_a_proxy_back_to_its_tab() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(7, ""), tab(9, ""), tab(8, "")], Some(7));
    assert_eq!(registry.index(9), Some(1));
    assert_eq!(registry.index(8), Some(2));
    assert_eq!(registry.index(5), None);
}

#[test]
fn no_invalidation_until_windows_holds_a_bitmap() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, ""), tab(2, "")], Some(1));
    // Output while nobody looks: nothing to tell Windows, no timer.
    registry.dirty(1);
    registry.dirty(2);
    assert_eq!(registry.invalidations(1_000), (vec![], None));
}

#[test]
fn a_changed_tab_invalidates_once_then_waits_for_the_next_request() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, ""), tab(2, "")], Some(1));
    registry.provided(2, 1_000);
    // Unchanged: Windows keeps its bitmap.
    assert_eq!(registry.invalidations(5_000), (vec![], None));
    registry.dirty(2);
    assert_eq!(registry.invalidations(5_000), (vec![2], None));
    // Windows asks again only while the thumbnail shows; until then more
    // output costs nothing.
    registry.dirty(2);
    assert_eq!(registry.invalidations(6_000), (vec![], None));
}

#[test]
fn live_thumbnails_refresh_at_most_every_refresh_interval() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, ""), tab(2, "")], Some(1));
    registry.provided(1, 10_000);
    registry.dirty(1);
    // Too soon after the last bitmap: wake up when the interval ends.
    assert_eq!(
        registry.invalidations(10_050),
        (vec![], Some(10_000 + REFRESH_MS))
    );
    assert_eq!(registry.invalidations(10_000 + REFRESH_MS), (vec![1], None));
    const { assert!(REFRESH_MS >= 100 && REFRESH_MS <= 1_000) };
}

#[test]
fn switching_tabs_or_resizing_marks_bitmaps_stale() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, ""), tab(2, ""), tab(3, "")], Some(1));
    for id in 1..=3 {
        registry.provided(id, 0);
    }
    // The old and new active tabs change (cursor focus, live preview).
    registry.sync(true, &[tab(1, ""), tab(2, ""), tab(3, "")], Some(2));
    assert_eq!(registry.invalidations(1_000), (vec![1, 2], None));
    for id in 1..=3 {
        registry.provided(id, 1_000);
    }
    registry.all_dirty();
    assert_eq!(registry.invalidations(2_000), (vec![1, 2, 3], None));
}

#[test]
fn closed_tabs_forget_their_bitmaps() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, ""), tab(2, ""), tab(3, "")], Some(1));
    registry.provided(2, 0);
    registry.dirty(2);
    registry.sync(true, &[tab(1, ""), tab(3, "")], Some(1));
    assert_eq!(registry.invalidations(1_000), (vec![], None));
    // Marking or providing unknown tabs is harmless.
    registry.dirty(9);
    registry.provided(9, 0);
}

#[test]
fn thumbnails_fit_inside_the_requested_box_keeping_the_aspect() {
    assert_eq!(fit((800, 600), (200, 120)), (160, 120));
    assert_eq!(fit((800, 600), (300, 600)), (300, 225));
    // Never larger than the window.
    assert_eq!(fit((100, 50), (200, 120)), (100, 50));
    // Never empty.
    assert_eq!(fit((4000, 10), (200, 120)), (200, 1));
    assert_eq!(fit((0, 0), (200, 120)), (0, 0));
    assert_eq!(fit((800, 600), (0, 0)), (0, 0));
}

#[test]
fn scaling_averages_pixels_and_makes_them_opaque() {
    // 4x2 BGRA source: left half white, right half black, alpha 0.
    let mut source = Vec::new();
    for _ in 0..2 {
        for x in 0..4 {
            let v = if x < 2 { 255 } else { 0 };
            source.extend_from_slice(&[v, v, v, 0]);
        }
    }
    let mut out = vec![0; 2 * 4];
    scale(&source, (4, 2), 16, &mut out, (2, 1));
    assert_eq!(out, [255, 255, 255, 255, 0, 0, 0, 255]);
    // One output pixel averages everything.
    let mut one = vec![0; 4];
    scale(&source, (4, 2), 16, &mut one, (1, 1));
    assert_eq!(one, [128, 128, 128, 255]);
    // A row stride wider than the pixels (BMP padding) is honoured.
    let mut padded = Vec::new();
    for _ in 0..2 {
        padded.extend_from_slice(&[10, 20, 30, 40, 9, 9, 9, 9]);
    }
    let mut same = vec![0; 4];
    scale(&padded, (1, 2), 8, &mut same, (1, 1));
    assert_eq!(same, [10, 20, 30, 255]);
}

/// Windows 10 sizes a thumbnail's slot to the whole requested box when it
/// holds no bitmap yet, and stretches what it gets into it. So the answer is
/// always exactly the box: the terminal fitted and centred, bars around it.
#[test]
fn thumbnails_fill_the_box_with_the_terminal_centred() {
    // A 1600x1024 terminal in Windows 10's 200x108 box: 15 px bars.
    assert_eq!(placement((1600, 1024), (200, 108)), (15, 0, 169, 108));
    // Wider than the box: bars above and below, the odd pixel at the bottom.
    assert_eq!(placement((800, 300), (200, 120)), (0, 22, 200, 75));
    // Smaller than the box: not enlarged, centred both ways.
    assert_eq!(placement((100, 50), (200, 120)), (50, 35, 100, 50));
    // The same aspect: no bars.
    assert_eq!(placement((400, 216), (200, 108)), (0, 0, 200, 108));
    // Nothing to show: all bars.
    assert_eq!(placement((0, 0), (200, 108)), (0, 0, 0, 0));
    assert_eq!(placement((800, 600), (0, 0)), (0, 0, 0, 0));
}

#[test]
fn the_bars_are_the_terminal_background_and_everything_is_opaque() {
    const BAR: [u8; 4] = [3, 2, 1, 255]; // BGRA of the RGB background [1, 2, 3].
    const WHITE: [u8; 4] = [255; 4];
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    // 2x2 white, alpha 0, in a 4x2 box: one bar column each side.
    let source = [255, 255, 255, 0].repeat(4);
    let mut out = vec![9; 4 * 2 * 4];
    letterbox(&source, (2, 2), 8, &mut out, (4, 2), [1, 2, 3]);
    let row = [BAR, WHITE, WHITE, BAR].concat();
    assert_eq!(out, [row.clone(), row].concat());
    // 4x2, left white and right black, in a 2x2 box: scaled to 2x1 at the
    // top, a bar row below.
    let mut halves = Vec::new();
    for _ in 0..2 {
        halves.extend_from_slice(&[[255; 4], [255; 4], [0; 4], [0; 4]].concat());
    }
    let mut out = vec![9; 2 * 2 * 4];
    letterbox(&halves, (4, 2), 16, &mut out, (2, 2), [1, 2, 3]);
    assert_eq!(out, [WHITE, BLACK, BAR, BAR].concat());
    // Nothing to draw: the whole box is background.
    let mut out = vec![9; 2 * 4];
    letterbox(&[], (0, 0), 0, &mut out, (2, 1), [1, 2, 3]);
    assert_eq!(out, [BAR, BAR].concat());
    // A short buffer is left alone past its end, never overrun.
    let mut short = vec![9; 4];
    letterbox(&source, (2, 2), 8, &mut short, (4, 2), [1, 2, 3]);
    assert_eq!(short, BAR);
}

#[test]
fn a_new_taskbar_hears_every_tab_again_without_new_proxies() {
    let mut registry = Registry::default();
    let mut busy = tab(2, "b");
    busy.progress = (8, 30);
    registry.sync(true, &[tab(1, "a"), busy, tab(3, "c")], Some(3));
    registry.sync(true, &[tab(3, "c"), tab(1, "a"), busy], Some(3));
    // TaskbarButtonCreated (Explorer restarted, or the window's button
    // appeared after the first registration): register the same proxies in
    // tab order, then their progress and the active tab. Nothing is
    // unregistered, so the window's own button never comes back and asks
    // again.
    assert_eq!(
        registry.replay(),
        [
            Op::Register(3),
            Op::Register(1),
            Op::Register(2),
            Op::Progress(2, 8, 30),
            Op::Activate(3),
        ]
    );
    let mut taskbar = Vec::new();
    for op in registry.replay() {
        if let Op::Register(id) = op {
            taskbar.push(id);
        }
    }
    assert_eq!(taskbar, registry.ids().collect::<Vec<_>>());
    assert!(Registry::default().replay().is_empty());
}

#[test]
fn only_two_or_more_tabs_get_their_own_thumbnails() {
    assert_eq!(MIN_TABS, 2);
    assert!(!grouped(true, 0));
    // One tab: Windows' own whole-window thumbnail and peek, as before.
    assert!(!grouped(true, 1));
    assert!(grouped(true, 2));
    assert!(grouped(true, 9));
    assert!(!grouped(false, 2));
}

#[test]
fn a_single_tab_registers_nothing() {
    let mut registry = Registry::default();
    let mut busy = tab(1, "cmd");
    busy.progress = (2, 50);
    // A new window, its title and progress changing: no proxy, no call.
    assert!(registry.sync(true, &[tab(1, "cmd")], Some(1)).is_empty());
    assert!(registry.sync(true, &[busy], Some(1)).is_empty());
    assert!(registry.is_empty());
    assert!(registry.replay().is_empty());
    assert_eq!(registry.index(1), None);
    // Nothing held, nothing to refresh.
    registry.dirty(1);
    registry.all_dirty();
    assert_eq!(registry.invalidations(10_000), (vec![], None));
}

#[test]
fn the_second_tab_registers_both_and_back_to_one_restores_the_button() {
    let mut registry = Registry::default();
    let mut first = tab(1, "cmd");
    first.progress = (2, 40);
    registry.sync(true, &[first], Some(1));
    // A new tab: both proxies, in order, with the first tab's title and
    // progress and the new active tab.
    let ops = registry.sync(true, &[first, tab(2, "nu")], Some(2));
    assert_eq!(
        ops,
        [
            Op::Create(1),
            Op::Title(1, "cmd".into()),
            Op::Progress(1, 2, 40),
            Op::Create(2),
            Op::Title(2, "nu".into()),
            Op::Activate(2),
        ]
    );
    // Closing either tab removes both; the window's button comes back with
    // its own progress (Restore), exactly once.
    let ops = registry.sync(true, &[tab(2, "nu")], Some(2));
    assert_eq!(ops, [Op::Destroy(1), Op::Destroy(2), Op::Restore]);
    assert!(registry.is_empty());
    assert!(registry.sync(true, &[tab(2, "nu")], Some(2)).is_empty());
    assert!(registry.replay().is_empty());
    // And again: a fresh pair, nothing left over from before.
    let ops = registry.sync(true, &[tab(2, "nu"), tab(3, "pwsh")], Some(3));
    assert_eq!(ops.first(), Some(&Op::Create(2)));
    assert!(ops.contains(&Op::Create(3)));
    assert_eq!(ops.last(), Some(&Op::Activate(3)));
    assert_eq!(registry.ids().collect::<Vec<_>>(), [2, 3]);
}

#[test]
fn closing_from_a_thumbnail_down_to_one_tab_ungroups() {
    let mut registry = Registry::default();
    registry.sync(true, &[tab(1, ""), tab(2, ""), tab(3, "")], Some(3));
    registry.provided(1, 0);
    // Three to two: still grouped, no restore.
    let ops = registry.sync(true, &[tab(1, ""), tab(2, "")], Some(2));
    assert_eq!(ops, [Op::Destroy(3), Op::Activate(2)]);
    // Two to one: everything goes, the held bitmap with it.
    let ops = registry.sync(true, &[tab(1, "")], Some(1));
    assert_eq!(ops, [Op::Destroy(1), Op::Destroy(2), Op::Restore]);
    registry.dirty(1);
    assert_eq!(registry.invalidations(1_000), (vec![], None));
}

#[test]
fn reload_and_composition_with_one_or_more_tabs() {
    let mut registry = Registry::default();
    let one = [tab(1, "a")];
    let two = [tab(1, "a"), tab(2, "b")];
    // Option or compositor off with one tab: nothing was registered, so
    // nothing to undo and no restore.
    assert!(registry.sync(false, &one, Some(1)).is_empty());
    assert!(registry.sync(true, &one, Some(1)).is_empty());
    // Two tabs, then the option off: restore once; on again: registered.
    registry.sync(true, &two, Some(1));
    assert_eq!(
        registry.sync(false, &two, Some(1)),
        [Op::Destroy(1), Op::Destroy(2), Op::Restore]
    );
    assert!(registry.sync(false, &two, Some(1)).is_empty());
    assert_eq!(registry.sync(true, &two, Some(1)).len(), 5);
}

#[test]
fn each_window_keeps_its_own_set() {
    let (mut left, mut right) = (Registry::default(), Registry::default());
    left.sync(true, &[tab(1, ""), tab(2, "")], Some(1));
    assert!(right.sync(true, &[tab(3, "")], Some(3)).is_empty());
    // One window back to one tab leaves the other's thumbnails alone.
    assert_eq!(
        right.sync(true, &[tab(3, ""), tab(4, "")], Some(4)),
        [Op::Create(3), Op::Create(4), Op::Activate(4)]
    );
    assert_eq!(
        left.sync(true, &[tab(2, "")], Some(2)),
        [Op::Destroy(1), Op::Destroy(2), Op::Restore]
    );
    assert_eq!(right.ids().collect::<Vec<_>>(), [3, 4]);
    assert_eq!(right.replay().len(), 3);
}

#[test]
fn background_thumbnails_draw_a_hollow_cursor() {
    assert_eq!(HOLLOW_CURSOR, 3);
    for shape in 0..4 {
        // A background tab: hollow, like an unfocused window.
        assert_eq!(cursor(false, shape), HOLLOW_CURSOR);
        // The active tab: whatever the live window shows.
        assert_eq!(cursor(true, shape), shape);
    }
}

/// Windows 10 places a live preview bitmap from the window's visible frame
/// (DWM's extended frame bounds), not from `GetWindowRect`, which also counts
/// the invisible resize borders left, right and below. Measured from the
/// window rect, a background tab's peek sat 8 px to the right.
#[test]
fn live_preview_offset_is_measured_from_the_visible_frame() {
    // Win10, 100 % DPI: window rect from x 20, visible frame from x 27, the
    // client (custom caption, so no title bar) at (28, 20).
    let window = (20, 20);
    assert_eq!(preview_origin((28, 20), window, Some((27, 20))), (1, 0));
    // Without DWM's bounds (Windows 7 Basic/Classic), the window rect.
    assert_eq!(preview_origin((28, 20), window, None), (8, 0));
    // Windows 7 Aero: no invisible borders, both agree.
    assert_eq!(preview_origin((28, 50), window, Some((20, 20))), (8, 30));
}
