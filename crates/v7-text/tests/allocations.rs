//! The allocator instrumentation is isolated from the unsafe-forbidden library.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use v7_text::{Attrs, Bitmap, Engine, Family, GlyphRun, Limits};

struct CountingAllocator;
thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
}

fn record() {
    if ENABLED.try_with(Cell::get).unwrap_or(false) {
        let _ = COUNT.try_with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: Every operation forwards its unchanged pointer/layout contract to System.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record();
        // SAFETY: The caller supplies GlobalAlloc's valid layout.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record();
        // SAFETY: The caller supplies GlobalAlloc's valid layout.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: This allocation came from System with the same layout.
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record();
        // SAFETY: The caller supplies a live allocation and valid new size.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn count(operation: impl FnOnce()) -> u32 {
    COUNT.set(0);
    ENABLED.set(true);
    operation();
    ENABLED.set(false);
    COUNT.get()
}

#[test]
fn warm_call_allocation_counts() {
    let mut engine = Engine::new(
        &[
            include_bytes!("fonts/Latin.ttf"),
            include_bytes!("fonts/Arabic.ttf"),
        ],
        Limits::default(),
    )
    .unwrap();
    let mut run = GlyphRun::new(128);
    let mut bitmap = Bitmap::new(4096);
    let attrs = Attrs::new().family(Family::Name("Noto Sans"));
    let mut shape_counts = Vec::new();
    for text in ["Hello", "لا", "AB بب C"] {
        for _ in 0..8 {
            engine.shape(text, &attrs, 16.0, &mut run);
        }
        let counts: Vec<_> = (0..4)
            .map(|_| count(|| engine.shape(text, &attrs, 16.0, &mut run)))
            .collect();
        println!("warm shape {text:?}: {counts:?} allocations/call (including realloc)");
        assert!(counts.windows(2).all(|pair| pair[0] == pair[1]));
        shape_counts.push(counts);
    }
    engine.shape("Hello", &attrs, 16.0, &mut run);
    for _ in 0..8 {
        engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    }
    let raster_count = count(|| engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap));
    println!("warm cached rasterize H: {raster_count} allocations/call");
    assert_eq!(raster_count, 0);
    assert_eq!(shape_counts.len(), 3);
}

#[test]
fn warm_scaler_cache_miss_allocation_counts() {
    let limits = Limits {
        raster_entries: 1,
        ..Limits::default()
    };
    let mut engine = Engine::new(&[include_bytes!("fonts/Latin.ttf")], limits).unwrap();
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(4096);
    engine.shape("He", &Attrs::new(), 16.0, &mut run);
    for _ in 0..8 {
        engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
        engine.rasterize(&run.glyphs()[1], 16.0, &mut bitmap);
    }
    let misses: Vec<_> = (0..4)
        .map(|_| {
            engine.rasterize(&run.glyphs()[1], 16.0, &mut bitmap);
            count(|| engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap))
        })
        .collect();
    println!("warm scaler, raster cache miss H (cap=1): {misses:?} allocations/call");
    assert!(misses.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn row_layout_allocation_counts() {
    use unicode_segmentation::UnicodeSegmentation;
    use v7_text::bidi::{Cell as RowCell, RowLayout};
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono.ttf")],
        Limits::default(),
    )
    .unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let mut row = RowLayout::new(128, 2048, 256);
    for text in [
        "Whereas disregard and contempt for human rights have resulted",
        "لمّا كان الاعتراف بالكرامة المتأصلة في جميع",
        "File: مرحبا.txt",
        "│ 1 │ هذا ملف تجريبي │",
    ] {
        let cells: Vec<_> = text
            .graphemes(true)
            .map(|text| RowCell { text, width: 1 })
            .collect();
        for _ in 0..8 {
            row.resolve(&cells, true);
            row.shape(&mut engine, &attrs, 20.48, 12);
        }
        let resolve = count(|| row.resolve(&cells, true));
        let shape = count(|| row.shape(&mut engine, &attrs, 20.48, 12));
        println!("row {text:?}: resolve={resolve}, shape={shape} allocations/call");
        if text.is_ascii() {
            assert_eq!(resolve, 0);
        }
    }
}
