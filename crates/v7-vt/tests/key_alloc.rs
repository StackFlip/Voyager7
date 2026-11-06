//! A separate test process keeps allocator accounting independent of parallel tests.
use core::sync::atomic::{AtomicUsize, Ordering};
use std::alloc::{GlobalAlloc, Layout, System};
use v7_vt::key::{Action, Encoder, Event, Key, Options};

struct CountingAllocator;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
// SAFETY: All allocations and frees retain System's pointer/layout contracts.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Forward the caller's valid layout unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: Forward the live System allocation and its original layout.
        unsafe {
            System.dealloc(pointer, layout);
        }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Forward the caller's live allocation and valid replacement size.
        unsafe { System.realloc(pointer, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn no_allocations_per_key_batch() -> Result<(), v7_vt::Error> {
    let mut encoder = Encoder::new()?;
    let mut output = [0; 128];
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    for kitty_flags in [0, 1, 3, 13, 31] {
        encoder.configure(Options {
            kitty_flags,
            ..Options::default()
        });
        for _ in 0..1024 {
            for action in [Action::Press, Action::Repeat, Action::Release] {
                encoder.encode(
                    Event {
                        key: Key::A,
                        action,
                        mods: 1,
                        consumed_mods: 0,
                        text: "A",
                        composing: false,
                        unshifted: Some('a'),
                    },
                    &mut output,
                )?;
            }
        }
    }
    let after = ALLOCATIONS.load(Ordering::Relaxed);
    assert_eq!(after, before, "steady-state key encoding allocated");
    Ok(())
}
