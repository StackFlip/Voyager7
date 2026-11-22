use v7_core::progress::{
    Progress, Report, Shown, State, TIMEOUT_MS, Tone, bar, bounce, effective, taskbar, title,
    window,
};

fn report(state: State, value: Option<u8>) -> Report {
    Report { state, value }
}
const fn shown(tone: Tone, value: Option<u8>) -> Shown {
    Shown { tone, value }
}

#[test]
fn c_reports_map_every_conemu_state_and_reject_unknown_ones() {
    assert_eq!(Report::from_c(0, -1), Some(report(State::Remove, None)));
    assert_eq!(Report::from_c(1, 42), Some(report(State::Set, Some(42))));
    assert_eq!(Report::from_c(2, -1), Some(report(State::Error, None)));
    assert_eq!(
        Report::from_c(3, -1),
        Some(report(State::Indeterminate, None))
    );
    assert_eq!(Report::from_c(4, 7), Some(report(State::Pause, Some(7))));
    assert_eq!(Report::from_c(5, 0), None);
    // The parser clamps to 0..=100; anything else is treated as absent.
    assert_eq!(Report::from_c(1, 101), Some(report(State::Set, None)));
    assert_eq!(Report::from_c(1, -2), Some(report(State::Set, None)));
}

#[test]
fn each_state_shows_like_ghostty() {
    let mut p = Progress::default();
    assert_eq!(p.shown(), None);
    p.report(report(State::Set, Some(30)), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Normal, Some(30))));
    // A set without a parsable value bounces, as Ghostty pulses.
    p.report(report(State::Set, None), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Normal, None)));
    p.report(report(State::Error, Some(60)), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Error, Some(60))));
    p.report(report(State::Error, None), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Error, None)));
    p.report(report(State::Indeterminate, Some(5)), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Normal, None)));
    p.report(report(State::Remove, None), 0);
    assert_eq!(p.shown(), None);
}

#[test]
fn pause_keeps_the_last_value_or_shows_full() {
    let mut p = Progress::default();
    p.report(report(State::Pause, None), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Paused, Some(100))));
    p.report(report(State::Set, Some(40)), 0);
    p.report(report(State::Pause, None), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Paused, Some(40))));
    p.report(report(State::Pause, Some(55)), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Paused, Some(55))));
    // A bouncing bar has no value to keep.
    p.report(report(State::Indeterminate, None), 0);
    p.report(report(State::Pause, None), 0);
    assert_eq!(p.shown(), Some(shown(Tone::Paused, Some(100))));
}

#[test]
fn a_report_expires_fifteen_seconds_after_the_last_update() {
    let mut p = Progress::default();
    assert_eq!(p.deadline(), None);
    assert!(!p.expire(u64::MAX));
    p.report(report(State::Set, Some(10)), 1_000);
    assert_eq!(p.deadline(), Some(1_000 + TIMEOUT_MS));
    assert!(!p.expire(1_000 + TIMEOUT_MS - 1));
    p.report(report(State::Set, Some(20)), 5_000);
    assert!(!p.expire(1_000 + TIMEOUT_MS));
    assert_eq!(p.shown(), Some(shown(Tone::Normal, Some(20))));
    assert!(p.expire(5_000 + TIMEOUT_MS));
    assert_eq!(p.shown(), None);
    assert_eq!(p.deadline(), None);
    assert!(!p.expire(u64::MAX));
    // Removing cancels the deadline.
    p.report(report(State::Indeterminate, None), 0);
    p.report(report(State::Remove, None), 1);
    assert_eq!(p.deadline(), None);
}

#[test]
fn a_clock_that_goes_backwards_never_expires_early() {
    let mut p = Progress::default();
    p.report(report(State::Set, Some(1)), 10_000);
    assert!(!p.expire(0));
    assert!(p.shown().is_some());
}

#[test]
fn report_says_whether_anything_visible_changed() {
    let mut p = Progress::default();
    assert!(!p.report(report(State::Remove, None), 0));
    assert!(p.report(report(State::Set, Some(1)), 0));
    assert!(!p.report(report(State::Set, Some(1)), 9));
    assert!(p.report(report(State::Set, Some(2)), 9));
    assert!(p.clear());
    assert!(!p.clear());
}

#[test]
fn the_bounce_starts_when_the_bar_starts_bouncing() {
    let mut p = Progress::default();
    p.report(report(State::Indeterminate, None), 400);
    assert_eq!(p.since(), 400);
    // Repeats keep the animation phase, as Claude Code resends state 3.
    p.report(report(State::Indeterminate, None), 900);
    assert_eq!(p.since(), 400);
    p.report(report(State::Error, None), 1_000);
    assert_eq!(p.since(), 400);
    p.report(report(State::Set, Some(5)), 1_100);
    p.report(report(State::Indeterminate, None), 1_200);
    assert_eq!(p.since(), 1_200);
}

#[test]
fn bounce_eases_from_left_to_right_and_back() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(near(bounce(0), 0.0));
    assert!(near(bounce(600), 0.5));
    assert!(near(bounce(1_200), 1.0));
    assert!(near(bounce(1_800), 0.5));
    assert!(near(bounce(2_400), 0.0));
    assert!(near(bounce(2_400 * 1000 + 1_200), 1.0));
    // Ease in and out: slower near the ends than in the middle.
    assert!(bounce(100) < 100.0 / 1_200.0);
    assert!(bounce(650) - bounce(550) > 100.0 / 1_200.0);
    for t in (0..5_000).step_by(37) {
        assert!((0.0..=1.0).contains(&bounce(t)));
    }
}

#[test]
fn bar_geometry_fills_the_value_or_bounces_a_quarter() {
    assert_eq!(bar(shown(Tone::Normal, Some(0)), 800, 0), (0, 0));
    assert_eq!(bar(shown(Tone::Normal, Some(50)), 800, 0), (0, 400));
    assert_eq!(bar(shown(Tone::Error, Some(100)), 801, 0), (0, 801));
    assert_eq!(bar(shown(Tone::Normal, None), 800, 0), (0, 200));
    assert_eq!(bar(shown(Tone::Normal, None), 800, 1_200), (600, 200));
    assert_eq!(bar(shown(Tone::Normal, None), 0, 1_200), (0, 0));
    let (x, w) = bar(shown(Tone::Normal, None), 800, 600);
    assert_eq!((x, w), (300, 200));
}

#[test]
fn taskbar_mirrors_each_state() {
    // ITaskbarList3 flags: none 0, indeterminate 1, normal 2, error 4, paused 8.
    assert_eq!(taskbar(None), (0, 0));
    assert_eq!(taskbar(Some(shown(Tone::Normal, Some(40)))), (2, 40));
    assert_eq!(taskbar(Some(shown(Tone::Normal, None))), (1, 0));
    assert_eq!(taskbar(Some(shown(Tone::Error, Some(70)))), (4, 70));
    assert_eq!(taskbar(Some(shown(Tone::Error, None))), (4, 100));
    assert_eq!(taskbar(Some(shown(Tone::Paused, Some(30)))), (8, 30));
}

#[test]
fn the_window_shows_the_active_tab_or_the_most_urgent_background_tab() {
    let normal = shown(Tone::Normal, Some(10));
    let error = shown(Tone::Error, Some(20));
    let paused = shown(Tone::Paused, Some(30));
    assert_eq!(window(Some(normal), &[Some(error)]), Some(normal));
    assert_eq!(window(None, &[]), None);
    assert_eq!(
        window(None, &[None, Some(paused), Some(error)]),
        Some(error)
    );
    assert_eq!(window(None, &[Some(paused), Some(normal)]), Some(normal));
    assert_eq!(window(None, &[None, Some(paused)]), Some(paused));
}

#[test]
fn title_progress_accepts_a_bracketed_percentage_at_either_end() {
    for (text, value) in [
        ("[35%] your title", 35),
        ("{35%} C:\\Arch\\7z.exe a", 35),
        ("[0%]", 0),
        ("[100%] done", 100),
        ("{7%}\tcopying", 7),
        ("[005%] padded", 5),
        ("build [35%]", 35),
        ("copying files {80%}", 80),
        ("[10%] both ends [90%]", 10),
    ] {
        assert_eq!(title(text), Some(value), "{text}");
    }
    for text in [
        "",
        "35% done",
        " [35%] leading space",
        "build[35%] glued",
        "build[35%]",
        "a [35%] b middle",
        "build [35%] ",
        "[35 %] spaced",
        "[ 35%] spaced",
        "[35%]x glued",
        "[35%} mismatched",
        "{35%] mismatched",
        "(35%) parentheses",
        "[101%] too large",
        "[1000%] too long",
        "[-5%] negative",
        "[3.5%] decimal",
        "[%] empty",
        "[35] no percent",
        "[35%",
        "{*35%} ConEmu background marker",
        "[٣٥%] non-ASCII digits",
    ] {
        assert_eq!(title(text), None, "{text}");
    }
}

#[test]
fn osc_progress_wins_over_the_title() {
    let osc = shown(Tone::Error, None);
    assert_eq!(effective(Some(osc), Some(50), true), Some(osc));
    assert_eq!(
        effective(None, Some(50), true),
        Some(shown(Tone::Normal, Some(50)))
    );
    assert_eq!(effective(None, Some(50), false), None);
    assert_eq!(effective(None, None, true), None);
}
