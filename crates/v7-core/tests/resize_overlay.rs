use v7_core::resize_overlay::{Position, ResizeOverlay, Show, duration_ms, label};
use v7_core::splits::Splits;

#[test]
fn ghostty_defaults_through_the_split_settings() {
    let s = Splits::default();
    assert_eq!(s.overlay, ResizeOverlay::default());
    assert_eq!(s.overlay.show, Show::AfterFirst);
    assert_eq!(s.overlay.position, Position::Center);
    assert_eq!(s.overlay.duration_ms, 750);
    let entries = s.entries();
    let tail: Vec<_> = entries.iter().skip(6).cloned().collect();
    assert_eq!(
        tail,
        [
            ("resize-overlay".into(), "after-first".into()),
            ("resize-overlay-position".into(), "center".into()),
            ("resize-overlay-duration".into(), "750ms".into()),
        ]
    );
}

#[test]
fn values_parse_and_empty_resets() {
    let mut s = Splits::default();
    assert!(s.set("resize-overlay", "always"));
    assert_eq!(s.overlay.show, Show::Always);
    assert!(s.set("resize-overlay", "never"));
    assert_eq!(s.overlay.show, Show::Never);
    assert!(!s.set("resize-overlay", "sometimes"));
    assert!(s.set("resize-overlay", ""));
    assert_eq!(s.overlay.show, Show::AfterFirst);
    assert!(s.set("resize-overlay-position", "bottom-right"));
    assert_eq!(s.overlay.position, Position::BottomRight);
    assert_eq!(s.overlay.position.align(), (2, 2));
    assert_eq!(Position::TopCenter.align(), (1, 0));
    assert!(!s.set("resize-overlay-position", "middle"));
    assert!(s.set("resize-overlay-duration", "1s 500ms"));
    assert_eq!(s.overlay.duration_ms, 1500);
    assert!(!s.set("resize-overlay-duration", "5"));
    assert_eq!(s.overlay.duration_ms, 1500);
    assert!(s.set("resize-overlay-duration", ""));
    assert_eq!(s.overlay.duration_ms, 750);
}

#[test]
fn ghostty_duration_syntax() {
    assert_eq!(duration_ms("750ms"), Some(750));
    assert_eq!(duration_ms("1m30s"), Some(90_000));
    assert_eq!(duration_ms(" 2s  250ms "), Some(2250));
    // Ghostty reads no space between a number and its unit.
    assert_eq!(duration_ms("250 ms"), None);
    assert_eq!(duration_ms("1h"), Some(3_600_000));
    assert_eq!(duration_ms("1500us"), Some(1));
    assert_eq!(duration_ms("2000µs"), Some(2));
    assert_eq!(duration_ms("0"), Some(0));
    assert_eq!(duration_ms("1y"), Some(31_536_000_000));
    assert_eq!(duration_ms("5"), None);
    assert_eq!(duration_ms("ms"), None);
    assert_eq!(duration_ms("5parsecs"), None);
    assert_eq!(duration_ms(""), None);
    // Saturates rather than overflows.
    assert_eq!(duration_ms("999999999999y"), Some(u64::MAX / 1_000_000));
}

#[test]
fn label_and_placement() {
    assert_eq!(label((80, 24)), "80 x 24");
    // Start, centre and end of a 100 px pane at 10 for a 20 px label.
    assert_eq!(Position::place(10, 100, 20, 0), 10);
    assert_eq!(Position::place(10, 100, 20, 1), 50);
    assert_eq!(Position::place(10, 100, 20, 2), 90);
    // A label wider than its pane starts at the pane.
    assert_eq!(Position::place(10, 10, 20, 1), 10);
}

#[test]
fn shown_when_the_size_changes_and_first_only_with_always() {
    let mut o = ResizeOverlay::default();
    assert!(!o.shows(None, (800, 600)));
    assert!(o.shows(Some((800, 600)), (400, 600)));
    assert!(!o.shows(Some((400, 600)), (400, 600)));
    o.show = Show::Always;
    assert!(o.shows(None, (800, 600)));
    assert!(!o.shows(Some((800, 600)), (800, 600)));
    o.show = Show::Never;
    assert!(!o.shows(Some((800, 600)), (400, 600)));
    assert_eq!(o.timer_ms(), 750);
    o.duration_ms = u64::MAX;
    assert_eq!(o.timer_ms(), 0x7fff_ffff);
}
