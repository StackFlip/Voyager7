use v7_hook::legacy::{Ledger, Prefix};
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
