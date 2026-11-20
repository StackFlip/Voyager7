//! What a hooked console metadata query (`GetConsoleScreenBufferInfo(Ex)`) returns.

/// Combine the hook's observation of a query with the native answer, each a
/// `(result, last error)` pair.
///
/// `observed` is `None` when the hook could not observe this call at all: its
/// runtime lock refused the call, or recovery disabled observation. Every hooked
/// call of the process runs natively then, writes included, so the native answer
/// describes the screen its output reaches. Failing such a query instead killed
/// Windows PowerShell 5.1, whose console host fails fast on it.
///
/// An observed failure (no cursor answer in time, a broken transport) stays
/// explicit and `native` is not called: the buffer may be VT-owned, and conhost's
/// cursor lags every VT write, so a native answer would be silently stale.
#[must_use]
pub fn outcome(
    observed: Option<Result<(i32, u32), u32>>,
    native: impl FnOnce() -> (i32, u32),
) -> (i32, u32) {
    match observed {
        Some(Ok(answer)) => answer,
        Some(Err(error)) => (0, error),
        None => native(),
    }
}
