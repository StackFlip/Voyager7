//! A separate test process keeps allocator accounting independent of parallel tests.
use core::sync::atomic::{AtomicUsize, Ordering};
use std::alloc::{GlobalAlloc, Layout, System};
use v7_backend_scraper::{Diff, Hints, Snapshot};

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
fn no_allocations_per_frame() -> Result<(), v7_backend_scraper::Error> {
    let old = Snapshot::new(240, 80)?;
    let mut new = old.clone();
    let mut diff = Diff::new(4 * 1024 * 1024)?;
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    for frame in 0..1000_u16 {
        for cell in &mut new.cells {
            cell.character = 33 + frame % 90;
        }
        if let Some(cell) = new.cells.get_mut(1) {
            cell.character = 0x0301;
        }
        if let Some(cell) = new.cells.get_mut(3) {
            cell.character = 0x2192;
            cell.attributes |= v7_backend_scraper::LEADING;
        }
        if let Some(cell) = new.cells.get_mut(4) {
            cell.character = 0x2192;
            cell.attributes |= v7_backend_scraper::TRAILING;
        }
        diff.emit(
            Some(&old),
            &new,
            Hints {
                dy: if frame % 2 == 0 { Some(-1) } else { None },
                ..Hints::default()
            },
        )?;
    }
    assert_eq!(ALLOCATIONS.load(Ordering::Relaxed), before);
    Ok(())
}
