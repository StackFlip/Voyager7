//! A Diff that starts with a small output buffer (the Win7 Scraper's 256 KiB)
//! keeps the full output cap, emits the same bytes as a fully reserved one,
//! grows once for a large frame and then stops allocating. A separate test
//! process keeps allocator accounting independent of other tests.
#![allow(clippy::cast_possible_truncation)]
use core::sync::atomic::{AtomicUsize, Ordering};
use std::alloc::{GlobalAlloc, Layout, System};
use v7_backend_scraper::{Diff, Error, Hints, Snapshot};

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

/// Every cell a different character and colour pair: a full redraw needs an
/// SGR per cell, far more than the small initial buffer.
fn busy(snapshot: &mut Snapshot, frame: u16) {
    for (index, cell) in snapshot.cells.iter_mut().enumerate() {
        let index = index as u16;
        cell.character = 33 + (index + frame) % 90;
        cell.attributes = index.wrapping_mul(7).wrapping_add(frame) & 0xff;
    }
}

// One test: a parallel test would disturb the allocation count.
#[test]
fn small_initial_buffer_keeps_cap_bytes_and_steady_state() -> Result<(), Error> {
    const LIMIT: usize = 8 * 1024 * 1024;
    const INITIAL: usize = 4 * 1024;
    let blank = Snapshot::new(240, 80)?;
    let mut frame = blank.clone();
    busy(&mut frame, 0);
    let mut small = Diff::with_initial_capacity(LIMIT, INITIAL)?;
    let mut full = Diff::new(LIMIT)?;
    let mut small_fork = small.fork()?;
    let mut full_fork = full.fork()?;
    let first = small.emit(None, &frame, Hints::default())?.to_vec();
    assert!(first.len() > INITIAL, "the frame must outgrow {INITIAL}");
    assert_eq!(first, full.emit(None, &frame, Hints::default())?);
    // The fork starts as small and emits the same bytes.
    assert_eq!(
        small_fork.emit(None, &frame, Hints::default())?,
        full_fork.emit(None, &frame, Hints::default())?
    );
    // The cap is the limit, not the initial capacity.
    let mut capped = Diff::with_initial_capacity(first.len() - 1, INITIAL)?;
    assert_eq!(
        capped.emit(None, &frame, Hints::default()).map(<[u8]>::len),
        Err(Error::OutputLimit)
    );
    let mut exact = Diff::with_initial_capacity(first.len(), INITIAL)?;
    assert_eq!(exact.emit(None, &frame, Hints::default())?, first);
    // Once grown, full redraws of the same size allocate nothing.
    let mut old = frame.clone();
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    for step in 1..200_u16 {
        busy(&mut frame, step);
        let hints = Hints {
            dy: Some(0),
            ..Hints::default()
        };
        small.emit(Some(&old), &frame, hints)?;
        core::mem::swap(&mut old, &mut frame);
    }
    assert_eq!(ALLOCATIONS.load(Ordering::Relaxed), before);
    Ok(())
}
