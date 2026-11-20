//! Which handles may join a `WaitForMultipleObjects` set.
//!
//! `WaitForSingleObject` accepts the pseudo handles `GetCurrentProcess()` and
//! `GetCurrentThread()`, but `WaitForMultipleObjects` looks every handle up in the
//! process handle table, where pseudo handles never are, and fails the whole wait with
//! `ERROR_INVALID_HANDLE`. A shared lock waits on its listener, its wake event and the
//! owner's lifetime mutex together, so each of them must be a real table entry.

/// Whether `handle` (as its signed value) is a handle-table entry that a
/// `WaitForMultipleObjects` set accepts: neither null nor a negative pseudo handle.
#[must_use]
pub fn joins_wait_set(handle: isize) -> bool {
    handle > 0
}
