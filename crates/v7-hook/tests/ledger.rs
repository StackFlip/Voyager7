use v7_hook::legacy::WriteMode::Native;
use v7_hook::legacy::{Ledger, Prefix, WriteMode};
#[test]
fn credit_is_based_on_native_rows_and_wraps_instead_of_line_feeds() {
    let mut ledger = Ledger::new();
    assert_eq!(ledger.prefix(b"x"), Prefix::Untrusted);
    assert!(ledger.reset(4, 8, 3, 7, 3));
    assert_eq!(ledger.prefix(b"x"), Prefix::Write(1));
    assert!(ledger.accepted(b"x"));
    assert_eq!(ledger.layout().unwrap().scrolled(), 1);
    assert_eq!(ledger.layout().unwrap().advanced_rows(), 1);
    assert_eq!(ledger.prefix(b"\n\n\n\n\n\n\n"), Prefix::Write(6));
    assert!(ledger.accepted(b"\n\n\n\n\n\n"));
    assert_eq!(ledger.prefix(b"\n"), Prefix::Acquire);
    assert_eq!(ledger.layout().unwrap().scrolled(), 7);
    assert!(ledger.reset(4, 8, 0, 7, 3));
    assert_eq!(ledger.layout().unwrap().scrolled(), 0);
    assert_eq!(ledger.prefix(b"\rabc"), Prefix::Write(4));
}
#[test]
fn invalid_modes_and_widths_never_produce_trusted_scrolling() {
    let mut ledger = Ledger::new();
    assert!(!ledger.reset(0, 8, 0, 0, 3));
    assert!(!ledger.reset(80, 8, 0, 0, 1));
    assert!(ledger.reset(80, 8, 0, 0, 3));
    assert_eq!(ledger.prefix(&[0xff]), Prefix::Untrusted);
    assert!(!ledger.accepted(&[0xff]));
    assert!(ledger.layout().is_none());
    assert_eq!(ledger.prefix(b"ascii"), Prefix::Untrusted);
}
#[test]
fn credit_bounds_large_accepted_writes_before_any_native_mutation() {
    let mut ledger = Ledger::new();
    assert!(ledger.reset(80, 2048, 0, 2047, 3));
    let source = [b'\n'; 4096];
    assert_eq!(ledger.prefix(&source), Prefix::Write(2047));
    assert!(ledger.accepted(&source[..2047]));
    assert_eq!(ledger.prefix(&source), Prefix::Acquire);
    assert!(!ledger.accepted(b"\n"));
    assert!(ledger.layout().is_none());
}

#[test]
fn planned_commit_preserves_original_until_native_acceptance() {
    let mut ledger = Ledger::new();
    assert!(ledger.reset(4, 8, 3, 7, 3));
    let (prefix, predicted) = ledger.plan(b"x\r\nabc");
    assert_eq!(prefix, Prefix::Write(6));
    assert_eq!(ledger.layout().unwrap().cursor(), (3, 7));
    assert_eq!(ledger.layout().unwrap().scrolled(), 0);
    assert_eq!(predicted.layout().unwrap().cursor(), (3, 7));
    assert_eq!(predicted.layout().unwrap().scrolled(), 2);
    // A short native write must commit only that accepted prefix.
    assert!(ledger.accepted(b"x"));
    assert_eq!(ledger.layout().unwrap().cursor(), (0, 7));
    assert_eq!(ledger.layout().unwrap().scrolled(), 1);
    assert_eq!(ledger.plan(b"").0, Prefix::Write(0));
}
#[test]
fn replayable_text_streams_until_the_verified_row_and_never_mixes_with_credit() {
    use v7_hook::legacy::Plan;
    let mut ledger = Ledger::new();
    assert!(ledger.reset(4, 8, 0, 2, 3));
    // Without the listener's permission every trusted write spends credit.
    assert_eq!(ledger.route(b"ab", Native).0, Plan::Credit(2));
    ledger.allow_stream(4);
    let (plan, predicted) = ledger.route(b"ab\r\ncd\r\nef\r\ngh", Native);
    // Rows 3 and 4 are verified; the third line feed would enter row 5.
    assert_eq!(plan, Plan::Stream(11));
    assert!(!ledger.streamed());
    ledger = predicted;
    assert!(ledger.streamed() && ledger.pending());
    assert_eq!(ledger.layout().unwrap().cursor(), (0, 4));
    // The listener must take over before the cursor leaves the verified rows.
    assert_eq!(ledger.route(b"\ngh", Native).0, Plan::Acquire);
    // A unit that cannot be replayed ends the streamed epoch first...
    assert_eq!(ledger.route(b"\tx", Native).0, Plan::Acquire);
    assert_eq!(ledger.route(&[0xff], Native).0, Plan::Acquire);
    // ...and a fresh epoch then credits it, staying credited until the next acquisition.
    assert!(ledger.reset(4, 8, 0, 4, 3));
    ledger.allow_stream(4);
    let (plan, predicted) = ledger.route(b"\tx\r\n", Native);
    assert_eq!(plan, Plan::Credit(4));
    ledger = predicted;
    assert!(!ledger.streamed() && ledger.pending());
    assert_eq!(ledger.route(b"plain", Native).0, Plan::Credit(5));
    // Unpredictable text first hands over the rows already credited.
    assert_eq!(ledger.route(&[0xff], Native).0, Plan::Acquire);
    assert!(ledger.reset(4, 8, 0, 7, 3));
    assert_eq!(ledger.route(&[0xff], Native).0, Plan::Untrusted);
}
#[test]
fn the_last_buffer_row_lifts_the_stream_limit_and_other_modes_never_stream() {
    use v7_hook::legacy::Plan;
    let mut ledger = Ledger::new();
    assert!(ledger.reset(4, 8, 0, 7, 3));
    ledger.allow_stream(7);
    let source = [b'\n'; 4096];
    let (plan, predicted) = ledger.route(&source, Native);
    assert_eq!(plan, Plan::Stream(4096));
    assert_eq!(predicted.layout().unwrap().scrolled(), 4096);
    // No verified row below the cursor: a fresh epoch falls back to credit instead of stalling.
    assert!(ledger.reset(4, 8, 0, 3, 3));
    ledger.allow_stream(3);
    assert_eq!(ledger.route(b"x", Native).0, Plan::Stream(1));
    assert_eq!(ledger.route(b"\nx", Native).0, Plan::Credit(2));
    // Wrap without processed output prints control glyphs the listener cannot replay.
    assert!(ledger.reset(4, 8, 0, 7, 2));
    ledger.allow_stream(7);
    assert_eq!(ledger.route(b"x", Native).0, Plan::Credit(1));
    let mut partial = Ledger::new();
    assert!(partial.reset(4, 8, 0, 7, 3));
    partial.allow_stream(7);
    assert!(partial.streamed_units(b"ab\n".iter().map(|byte| u16::from(*byte))));
    assert!(partial.streamed());
    assert_eq!(partial.layout().unwrap().scrolled(), 1);
}

#[test]
fn default_vt_intercepts_escapes_without_changing_the_classic_route() {
    use v7_hook::legacy::Plan;
    let mut ledger = Ledger::new();
    assert!(ledger.reset(80, 2048, 0, 0, 3));
    ledger.allow_stream(2047);
    let plain = b"hello\r\n";
    let escape = b"\x1b[38;2;17;34;51m";
    assert_eq!(
        ledger
            .route(plain, WriteMode::bytes(plain, true, || false))
            .0,
        Plan::Stream(plain.len())
    );
    assert_eq!(
        ledger
            .route(escape, WriteMode::bytes(escape, true, || false))
            .0,
        Plan::Vt
    );
    assert_eq!(ledger.route(escape, Native).0, Plan::Credit(escape.len()));
    let split = [u16::from(b'\x1b')];
    assert_eq!(
        ledger.route_wide(&split, WriteMode::wide(&split, true)).0,
        Plan::Vt
    );
}

#[test]
fn mixed_unicode_write_enters_vt_before_writing_its_ascii_prefix() {
    use v7_hook::legacy::Plan;
    let mut ledger = Ledger::new();
    assert!(ledger.reset(80, 2048, 0, 0, 3));
    ledger.allow_stream(2047);
    let source: Vec<_> = "x: שלום\r\nend\r\n".encode_utf16().collect();
    assert_eq!(
        ledger.route_wide(&source, WriteMode::wide(&source, true)).0,
        Plan::Vt
    );
    assert_eq!(
        ledger
            .route_wide(&source, WriteMode::wide(&source, false))
            .0,
        Plan::Stream(3)
    );
}

#[test]
fn utf8_byte_write_acquires_earlier_ascii_before_entering_vt() {
    use v7_hook::legacy::Plan;
    let mut ledger = Ledger::new();
    assert!(ledger.reset(80, 2048, 0, 0, 3));
    ledger.allow_stream(2047);
    let ascii = b"previous\r\n";
    let (plan, pending) = ledger.route(ascii, WriteMode::bytes(ascii, true, || unreachable!()));
    assert_eq!(plan, Plan::Stream(ascii.len()));

    // First byte of a UTF-8 scalar at the end of this API call.
    let split = b"x: \xd7";
    let mode = WriteMode::bytes(split, true, || true);
    assert_eq!(pending.route(split, mode).0, Plan::Acquire);
    assert_eq!(ledger.route(split, mode).0, Plan::Vt);
    assert_eq!(
        ledger
            .route(split, WriteMode::bytes(split, true, || false))
            .0,
        Plan::Stream(3)
    );
}

#[test]
fn the_listener_releases_a_buffer_it_does_not_show_without_reading_it() {
    use v7_hook::legacy::{Answer, answer};
    // Far Manager x64 writes to its own CreateConsoleScreenBuffer before showing it.
    // The listener only reads the active buffer; waiting for a capture of the other
    // one would stall every producer until their console calls fail with a timeout.
    assert_eq!(answer(2, Some(1)), Answer::Release);
    assert_eq!(answer(1, Some(2)), Answer::Release);
    assert_eq!(answer(1, None), Answer::Release);
    assert_eq!(answer(2, Some(2)), Answer::Capture);
    // Vim activated buffer 2: the listener scrapes it without a ledger and shows
    // no ledger buffer, so Vim's writes and the hidden primary's are both released.
    assert_eq!(answer(2, None), Answer::Release);
    let mut ledger = Ledger::new();
    assert!(ledger.reset(80, 300, 0, 299, 3));
    assert!(ledger.accepted(b"x\n"));
    assert!(ledger.pending());
    ledger.release();
    // Released: no native control waits on it, and the next write goes out unpredicted
    // instead of asking for another acquisition of an uninitialized ledger.
    assert!(ledger.initialized() && !ledger.pending() && !ledger.streamed());
    assert!(ledger.layout().is_none());
    assert_eq!(ledger.prefix(b"x\n"), Prefix::Untrusted);
    let mut fresh = Ledger::new();
    fresh.release();
    assert!(fresh.initialized() && !fresh.pending());
}
