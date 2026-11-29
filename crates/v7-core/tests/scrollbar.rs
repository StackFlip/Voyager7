use v7_core::scrollbar::{
    Hit, Kind, Lane, Metrics, Mode, State, alpha, drag_row, hit, in_zone, jump_row, layout, mark_y,
    page_rows,
};

fn state(total: u64, offset: u64, len: u64) -> State {
    State { total, offset, len }
}

#[test]
fn ghostty_values_and_default() {
    // Config.zig: `scrollbar: Scrollbar = .system`, values system and never.
    assert_eq!(Mode::default(), Mode::System);
    assert_eq!(Mode::parse("system"), Some(Mode::System));
    assert_eq!(Mode::parse("never"), Some(Mode::Never));
    assert_eq!(Mode::parse(""), Some(Mode::System));
    assert_eq!(Mode::parse("always"), None);
    assert_eq!(Mode::System.name(), "system");
    assert_eq!(Mode::Never.name(), "never");
}

#[test]
fn nothing_to_scroll_draws_nothing() {
    let m = Metrics::at_dpi(96);
    // A fresh terminal or the alternate screen: the viewport is everything.
    assert!(layout(state(24, 0, 24), (800, 480), m, false).is_none());
    assert!(layout(state(0, 0, 0), (800, 480), m, false).is_none());
    // A pane too small for a track.
    assert!(layout(state(100, 0, 24), (800, 4), m, false).is_none());
}

#[test]
fn thumb_follows_the_viewport() {
    let m = Metrics::at_dpi(96);
    let pane = (800, 504);
    let top = layout(state(100, 0, 25), pane, m, false).unwrap();
    let bottom = layout(state(100, 75, 25), pane, m, false).unwrap();
    // The track keeps its margins and sits on the right edge.
    assert_eq!(top.track[1], m.margin);
    assert_eq!(top.track[3], 504 - m.margin);
    assert_eq!(top.track[2], 800 - m.margin);
    assert_eq!(top.track[2] - top.track[0], m.thin);
    // A quarter of the content is visible: a quarter of the track.
    let height = top.track[3] - top.track[1];
    assert_eq!(top.thumb[1], top.track[1]);
    assert_eq!(top.thumb[3] - top.thumb[1], height / 4);
    assert_eq!(bottom.thumb[3], bottom.track[3]);
    // Hovered, the bar is wider and still on the right edge.
    let wide = layout(state(100, 0, 25), pane, m, true).unwrap();
    assert_eq!(wide.track[2] - wide.track[0], m.wide);
    assert_eq!(wide.track[2], 800 - m.margin);
}

#[test]
fn a_long_scrollback_keeps_a_grabbable_thumb() {
    let m = Metrics::at_dpi(96);
    let l = layout(state(1_000_000, 500_000, 24), (800, 600), m, true).unwrap();
    assert_eq!(l.thumb[3] - l.thumb[1], m.min_thumb);
    assert!(l.thumb[1] > l.track[1]);
    assert!(l.thumb[3] < l.track[3]);
}

#[test]
fn dpi_scales_every_size() {
    let small = Metrics::at_dpi(96);
    let big = Metrics::at_dpi(192);
    assert_eq!(big.thin, small.thin * 2);
    assert_eq!(big.wide, small.wide * 2);
    assert_eq!(big.zone, small.zone * 2);
    assert_eq!(big.min_thumb, small.min_thumb * 2);
    assert!(Metrics::at_dpi(0).thin >= 1);
}

#[test]
fn hit_testing_the_zone_thumb_and_track() {
    let m = Metrics::at_dpi(96);
    let pane = (800, 504);
    let s = state(100, 50, 25);
    let l = layout(s, pane, m, true).unwrap();
    let x = l.track[0] + 1;
    assert!(in_zone(m, pane, 800 - 1, 10));
    assert!(!in_zone(m, pane, 800 - m.zone - 1, 10));
    assert!(!in_zone(m, pane, 790, 600));
    assert_eq!(hit(l, x, l.thumb[1] + 1), Some(Hit::Thumb));
    assert_eq!(hit(l, x, l.track[1]), Some(Hit::Above));
    assert_eq!(hit(l, x, l.track[3] - 1), Some(Hit::Below));
    // The zone left of the bar still belongs to it: it is easier to hit.
    assert_eq!(hit(l, 800 - m.zone, l.thumb[1] + 1), Some(Hit::Thumb));
    assert_eq!(hit(l, 400, l.thumb[1] + 1), None);
    assert_eq!(hit(l, x, l.track[3] + 1), None);
}

#[test]
fn dragging_and_jumping_map_pixels_to_rows() {
    let m = Metrics::at_dpi(96);
    let s = state(100, 0, 25);
    let l = layout(s, (800, 504), m, true).unwrap();
    let range = l.track[3] - l.track[1] - (l.thumb[3] - l.thumb[1]);
    // Grabbed at its top, moved by the whole free range: the bottom.
    assert_eq!(drag_row(s, l, 0, l.track[1] + range), 75);
    assert_eq!(drag_row(s, l, 0, l.track[1]), 0);
    assert_eq!(drag_row(s, l, 0, l.track[1] + range / 2), 37);
    // Out of the track clamps.
    assert_eq!(drag_row(s, l, 0, -500), 0);
    assert_eq!(drag_row(s, l, 0, 5000), 75);
    // A jump centres the thumb on the pointer.
    assert_eq!(jump_row(s, l, l.track[3]), 75);
    assert_eq!(jump_row(s, l, l.track[1]), 0);
    // A page is the viewport less one row, as a classic scrollbar pages.
    assert_eq!(page_rows(s), 24);
    assert_eq!(page_rows(state(10, 0, 1)), 1);
}

#[test]
fn marks_land_where_their_rows_are() {
    let track = [790, 2, 798, 102];
    let s = state(1000, 0, 25);
    assert_eq!(mark_y(s, track, 0), 2);
    assert_eq!(mark_y(s, track, 500), 52);
    assert_eq!(mark_y(s, track, 999), 101);
    // Rows past the end (a stale mark) clamp inside the track.
    assert_eq!(mark_y(s, track, 5000), 101);
}

#[test]
fn the_bar_fades_after_activity() {
    // Shown at once, held for SHOW_MS, then fading to nothing.
    let (a, wake) = alpha(1000, 1000, false);
    assert_eq!(a, 255);
    assert!(wake.is_some());
    let (a, _) = alpha(1000 + v7_core::scrollbar::SHOW_MS, 1000, false);
    assert_eq!(a, 255);
    let (a, wake) = alpha(
        1000 + v7_core::scrollbar::SHOW_MS + v7_core::scrollbar::FADE_MS / 2,
        1000,
        false,
    );
    assert!(a > 100 && a < 155, "{a}");
    assert_eq!(wake, Some(v7_core::scrollbar::FADE_FRAME_MS));
    let (a, wake) = alpha(
        1000 + v7_core::scrollbar::SHOW_MS + v7_core::scrollbar::FADE_MS,
        1000,
        false,
    );
    assert_eq!(a, 0);
    assert_eq!(wake, None);
    // Hovered or dragged: held without a timer.
    assert_eq!(alpha(99_999, 0, true), (255, None));
    // Never shown yet.
    assert_eq!(alpha(5, u64::MAX, false), (0, None));
}

#[test]
fn lanes_merge_runs_by_priority() {
    let mut lane = Lane::default();
    lane.reset(10, 100);
    lane.paint(12, 14, Kind::Selection);
    lane.paint(13, 14, Kind::Search);
    lane.paint(20, 22, Kind::PromptFailed);
    lane.paint(21, 23, Kind::Prompt);
    // Out of range paints are clipped, not wrapped.
    lane.paint(5, 11, Kind::Search);
    lane.paint(150, 160, Kind::Search);
    let runs: Vec<_> = lane.runs().collect();
    assert_eq!(
        runs,
        [
            (10, 11, Kind::Search),
            (12, 13, Kind::Selection),
            (13, 14, Kind::Search),
            (20, 22, Kind::PromptFailed),
            (22, 23, Kind::Prompt),
        ]
    );
    // A reset to the same size keeps the allocation and clears it.
    lane.reset(10, 100);
    assert_eq!(lane.runs().count(), 0);
}
