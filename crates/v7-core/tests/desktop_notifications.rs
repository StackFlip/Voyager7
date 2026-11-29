//! Ghostty's GTK `desktop_notifications.zig` tests, ported, and the window
//! level Voyager7 adds (newest, deadlines, text counts).
use v7_core::desktop_notifications::{FOCUSED_TIMEOUT_MS, LIMIT, Notifications};

fn ids(n: &Notifications, surface: u64) -> Vec<String> {
    n.surface(surface).iter().map(|e| e.body.clone()).collect()
}

fn send(n: &mut Notifications, surface: u64, body: &str) -> (Option<String>, Option<String>) {
    let sent = n.send(surface, "T", body, false, 0);
    (sent.replaced.map(|e| e.body), sent.evicted.map(|e| e.body))
}

#[test]
fn ghosttys_limit_is_64_per_surface() {
    assert_eq!(LIMIT, 64);
    assert_eq!(FOCUSED_TIMEOUT_MS, 3_000);
    let mut n = Notifications::default();
    for i in 0..64 {
        assert_eq!(send(&mut n, 1, &i.to_string()), (None, None));
    }
    // Another surface has its own 64.
    assert_eq!(send(&mut n, 2, "0"), (None, None));
    assert_eq!(send(&mut n, 1, "64"), (None, Some("0".into())));
    assert_eq!(n.surface(1).len(), 64);
    assert_eq!(n.surface(2).len(), 1);
}

#[test]
fn replace_and_evict_first_entry() {
    let mut n = Notifications::with_limit(3);
    for b in ["1", "2", "3"] {
        send(&mut n, 1, b);
    }
    // The same text replaces its entry and moves it to the newest place.
    assert_eq!(send(&mut n, 1, "1"), (Some("1".into()), None));
    assert_eq!(send(&mut n, 1, "4"), (None, Some("3".into())));
    assert_eq!(n.surface(1).len(), 3);
}

#[test]
fn removal_swaps_in_the_last_entry() {
    let mut n = Notifications::with_limit(3);
    for b in ["1", "2", "3", "4"] {
        send(&mut n, 1, b);
    }
    assert_eq!(send(&mut n, 1, "3"), (Some("3".into()), None));
    assert_eq!(ids(&n, 1), ["2", "4", "3"]);
}

#[test]
fn title_and_body_compare_as_concatenated_text() {
    let mut n = Notifications::default();
    n.send(1, "ab", "c", false, 0);
    let sent = n.send(1, "a", "bc", false, 0);
    assert!(sent.replaced.is_some());
    assert_eq!(n.surface(1).len(), 1);
}

#[test]
fn surfaces_remove_and_drain_independently() {
    let mut n = Notifications::default();
    send(&mut n, 1, "1");
    send(&mut n, 1, "2");
    send(&mut n, 2, "1");
    let gone: Vec<_> = n
        .clear(1)
        .into_iter()
        .map(|e| (e.surface, e.body))
        .collect();
    assert_eq!(gone, [(1, "1".into()), (1, "2".into())]);
    assert!(n.surface(1).is_empty());
    assert_eq!(ids(&n, 2), ["1"]);
    assert!(n.clear(1).is_empty());
    let gone = n.retain(|s| s != 2);
    assert_eq!(gone.len(), 1);
    assert!(n.is_empty());
}

#[test]
fn focused_notifications_expire_after_three_seconds_each() {
    let mut n = Notifications::default();
    n.send(1, "T", "a", true, 1_000);
    n.send(1, "T", "b", false, 1_500);
    n.send(2, "T", "c", true, 2_000);
    assert_eq!(n.deadline(), Some(4_000));
    assert!(n.expire(3_999).is_empty());
    let gone: Vec<_> = n.expire(4_000).into_iter().map(|e| e.body).collect();
    assert_eq!(gone, ["a"]);
    assert_eq!(n.deadline(), Some(5_000));
    // Sent again unfocused: the timer goes with the old entry.
    n.send(2, "T", "c", false, 4_500);
    assert_eq!(n.deadline(), None);
    assert!(n.expire(10_000).is_empty());
    assert_eq!(ids(&n, 1), ["b"]);
    assert_eq!(ids(&n, 2), ["c"]);
}

#[test]
fn replacing_resets_the_timer() {
    let mut n = Notifications::default();
    n.send(1, "T", "a", true, 0);
    n.send(1, "T", "a", true, 2_000);
    assert_eq!(n.deadline(), Some(5_000));
    assert!(n.expire(3_000).is_empty());
    assert_eq!(n.expire(5_000).len(), 1);
}

#[test]
fn newest_and_same_text_span_the_window() {
    let mut n = Notifications::default();
    assert!(n.newest().is_none());
    let first = n.send(1, "T", "x", false, 0).sequence;
    n.send(2, "T", "y", false, 0);
    n.send(3, "T", "x", false, 0);
    assert_eq!(n.newest().map(|e| e.surface), Some(3));
    assert_eq!(n.same_text("T", "x"), 2);
    assert_eq!(n.same_text("T", "z"), 0);
    assert_eq!(n.get(first).map(|e| e.surface), Some(1));
    n.clear(3);
    assert_eq!(n.newest().map(|e| e.surface), Some(2));
    assert_eq!(n.same_text("T", "x"), 1);
    assert!(n.get(first).is_some());
    n.clear(1);
    assert!(n.get(first).is_none());
}
