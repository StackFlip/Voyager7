//! A producer that sends a round trip (cursor query, echo, mode or implicit-VT
//! barrier) holds the session call lock until the listener answers it. The
//! listener must be able to see that from the queue, or a step it gates on the
//! call lock waits for a lock whose owner waits for the listener.
use v7_hook::protocol::{Kind, Queue, Record};

fn record(kind: Kind) -> Record {
    let mut record = Record::empty(kind);
    record.buffer = 1;
    record.process = 320;
    record
}

#[test]
fn a_queued_cursor_query_behind_deferred_text_means_its_sender_waits_on_the_listener() {
    // Win7 PowerShell 5.1: the progress pane lends buffer 1 to native cells, then
    // `'progress-done'` arrives as VT text and Out-LineOutput asks for the cursor.
    let mut queue = Queue::<8>::new();
    assert_eq!(queue.awaiting_reply(), Ok(false));
    let mut text = record(Kind::Vt);
    text.length = 13;
    assert_eq!(queue.push(text), Ok(1));
    assert_eq!(queue.awaiting_reply(), Ok(false));
    assert_eq!(queue.push(record(Kind::CursorQuery)), Ok(2));
    // The agent took the text and deferred it until it has read the lent cells.
    assert_eq!(queue.pop().unwrap().unwrap().kind, Kind::Vt as u32);
    assert_eq!(queue.awaiting_reply(), Ok(true));
    // Once the query is consumed (and answered), nobody waits any more.
    assert_eq!(queue.pop().unwrap().unwrap().kind, Kind::CursorQuery as u32);
    assert_eq!(queue.awaiting_reply(), Ok(false));
}

#[test]
fn every_barrier_sent_under_the_call_lock_counts_and_nothing_else() {
    for kind in [
        Kind::CursorQuery,
        Kind::EchoBegin,
        Kind::EchoEnd,
        Kind::OutputMode,
        Kind::ImplicitVt,
    ] {
        let mut queue = Queue::<4>::new();
        assert_eq!(queue.push(record(Kind::Dirty)), Ok(1));
        assert_eq!(queue.push(record(kind)), Ok(2));
        assert_eq!(queue.awaiting_reply(), Ok(true), "{kind:?}");
    }
    // A credit request is answered by an acquisition, and its sender released the
    // call lock before asking; ordinary records have nobody waiting at all.
    for kind in [
        Kind::Vt,
        Kind::LineFeeds,
        Kind::Dirty,
        Kind::NativeGrid,
        Kind::NativeCursor,
        Kind::NativeCells,
        Kind::LegacyAcquire,
    ] {
        let mut queue = Queue::<4>::new();
        assert_eq!(queue.push(record(kind)), Ok(1));
        assert_eq!(queue.awaiting_reply(), Ok(false), "{kind:?}");
    }
}

#[test]
fn a_round_trip_anywhere_in_a_wrapped_queue_is_seen() {
    let mut queue = Queue::<3>::new();
    for _ in 0..2 {
        assert!(queue.push(record(Kind::Dirty)).is_ok());
        assert!(queue.pop().unwrap().is_some());
    }
    // Slots wrap: the query sits in the middle, a later notice behind it.
    assert_eq!(queue.push(record(Kind::Vt)), Ok(3));
    assert_eq!(queue.push(record(Kind::OutputMode)), Ok(4));
    assert_eq!(queue.push(record(Kind::LegacyAcquire)), Ok(5));
    assert_eq!(queue.awaiting_reply(), Ok(true));
    assert!(queue.pop().unwrap().is_some());
    assert!(queue.pop().unwrap().is_some());
    assert_eq!(queue.awaiting_reply(), Ok(false));
}
