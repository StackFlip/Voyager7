use v7_core::taskbar_tabs::{KEY, Op, REFRESH_MS, Registry, Tab, enabled, fit, parse, scale};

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
    // The last tab closing (the window closes) or the option turning off
    // removes every proxy, so the window's own button returns.
    let ops = registry.sync(true, &[], None);
    assert_eq!(ops, [Op::Destroy(1), Op::Destroy(2)]);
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
        [Op::Destroy(1), Op::Destroy(2)]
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
    registry.sync(true, &[tab(1, "")], Some(1));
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
    registry.sync(true, &[tab(1, ""), tab(2, "")], Some(1));
    registry.provided(2, 0);
    registry.dirty(2);
    registry.sync(true, &[tab(1, "")], Some(1));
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
