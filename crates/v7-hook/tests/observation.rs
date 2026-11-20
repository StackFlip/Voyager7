//! What a hooked `GetConsoleScreenBufferInfo(Ex)` returns to the program.
use core::cell::Cell;
use v7_hook::observation::outcome;

const TIMEOUT: u32 = 1460;
const BROKEN_PIPE: u32 = 109;

/// Windows PowerShell 5.1's console host fails fast when its first console query
/// fails. When the hook cannot observe a call at all (its runtime lock refused it,
/// or recovery disabled observation), every hooked call of that process runs
/// natively, writes included: the native answer describes the screen its output
/// reaches. Fabricating `ERROR_BROKEN_PIPE` there killed PowerShell (win7-ps51 §4).
#[test]
fn an_unobserved_query_returns_the_native_answer() {
    assert_eq!(outcome(None, || (1, 0)), (1, 0));
    // A native failure stays the native failure (an invalid handle, say).
    assert_eq!(outcome(None, || (0, 6)), (0, 6));
}

/// While the hook observes the call, the buffer may be VT-owned: conhost's cursor
/// lags every VT write, so a native answer would be silently stale. A missing
/// cursor answer or a broken transport stays an explicit error, and the native
/// call is not consulted for it.
#[test]
fn an_observed_failure_stays_explicit_and_never_falls_back_to_native() {
    let asked = Cell::new(false);
    let native = || {
        asked.set(true);
        (1, 0)
    };
    assert_eq!(outcome(Some(Err(TIMEOUT)), native), (0, TIMEOUT));
    assert_eq!(outcome(Some(Err(BROKEN_PIPE)), native), (0, BROKEN_PIPE));
    assert!(!asked.get());
}

#[test]
fn an_observed_answer_passes_through() {
    assert_eq!(outcome(Some(Ok((1, 0))), || (0, 5)), (1, 0));
    assert_eq!(outcome(Some(Ok((0, 6))), || (1, 0)), (0, 6));
}
