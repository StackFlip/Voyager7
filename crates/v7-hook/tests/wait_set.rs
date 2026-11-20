//! A shared lock waits on its listener, its wake event and the owner's lifetime mutex at once.
use v7_hook::wait_set::joins_wait_set;

#[test]
fn pseudo_handles_never_join_a_multiple_object_wait() {
    // GetCurrentProcess(), GetCurrentThread(), and the token pseudo handles of later
    // Windows versions are not in the handle table. WaitForMultipleObjects looks every
    // handle up there and fails the whole wait with ERROR_INVALID_HANDLE, so the hook's
    // runtime lock refused every contended call when its listener was GetCurrentProcess().
    for pseudo in [-1_isize, -2, -3, -4, -5, -6] {
        assert!(!joins_wait_set(pseudo), "{pseudo}");
    }
    assert!(!joins_wait_set(0), "null");
}

#[test]
fn handle_table_entries_join_a_wait_set() {
    for handle in [4_isize, 0x2c8, 0x7ffc, 0x10_0000] {
        assert!(joins_wait_set(handle), "{handle:#x}");
    }
}
