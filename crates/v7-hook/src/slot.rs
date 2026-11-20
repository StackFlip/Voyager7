//! Import-address-table slot access that stays atomic at any 4-byte alignment.
//!
//! GNU ld lays out PE32+ thunk tables on 4-byte boundaries (msys-2.0.dll,
//! cygwin1.dll), so an 8-byte slot need not be naturally aligned and can even
//! cross a cache line. Rust atomics require natural alignment, so slots are read
//! and replaced with x86-64 instructions instead: a `LOCK`ed `CMPXCHG` is atomic
//! for any alignment (Intel SDM vol. 3A, 9.1.2.2), and other threads may be
//! calling through the slot while it is replaced.

/// Read the slot.
/// # Safety
/// `slot` points to 8 readable bytes.
#[must_use]
pub unsafe fn load(slot: *const u8) -> usize {
    let value: usize;
    // SAFETY: Caller guarantees 8 readable bytes. Within a cache line one MOV is not
    // torn. Across lines it can be, if a writer races it; the hook's writer is
    // serialized, and a torn value only fails the caller's comparison.
    unsafe {
        core::arch::asm!(
            "mov {value}, qword ptr [{slot}]",
            slot = in(reg) slot,
            value = out(reg) value,
            options(nostack, readonly, preserves_flags),
        );
    }
    value
}

/// Replace `current` with `new`; on a mismatch return the value found instead.
/// # Safety
/// `slot` points to 8 writable bytes.
/// # Errors
/// Returns the slot's actual value when it is not `current`.
pub unsafe fn exchange(slot: *mut u8, current: usize, new: usize) -> Result<(), usize> {
    let found: usize;
    // SAFETY: Caller guarantees 8 writable bytes; LOCK CMPXCHG accepts any alignment
    // and leaves RAX holding the value it found.
    unsafe {
        core::arch::asm!(
            "lock cmpxchg qword ptr [{slot}], {new}",
            slot = in(reg) slot,
            new = in(reg) new,
            inout("rax") current => found,
            options(nostack),
        );
    }
    if found == current { Ok(()) } else { Err(found) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[repr(align(64))]
    struct Line([u8; 192]);
    #[test]
    fn unaligned_slots_and_cache_line_splits_are_replaced() {
        let mut memory = Line([0; 192]);
        for offset in [8_usize, 12, 60, 124] {
            let slot = memory.0.as_mut_ptr().wrapping_add(offset);
            // SAFETY: Each slot lies inside the 192-byte buffer.
            unsafe {
                slot.cast::<usize>().write_unaligned(0x1111_2222_3333_4444);
                assert_eq!(load(slot), 0x1111_2222_3333_4444);
                assert_eq!(
                    exchange(slot, 0x1111_2222_3333_4444, 0x5555_6666_7777_8888),
                    Ok(())
                );
                assert_eq!(load(slot), 0x5555_6666_7777_8888);
                assert_eq!(exchange(slot, 1, 2), Err(0x5555_6666_7777_8888));
                assert_eq!(load(slot), 0x5555_6666_7777_8888);
            }
        }
    }
}
