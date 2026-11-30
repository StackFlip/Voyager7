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
fn warm_variation_raster_hit_allocates_nothing() {
    let mut engine = Engine::new(&[include_bytes!("fonts/Latin.ttf")], Limits::default()).unwrap();
    // Axes on the regular style send its rasters through the variation cache.
    engine.set_variations(0, &[(*b"wght", 400.0)]);
    let mut run = GlyphRun::new(16);
    let mut bitmap = Bitmap::new(4096);
    engine.shape("He", &Attrs::new(), 16.0, &mut run);
    engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    let first = bitmap.data().to_vec();
    assert!(!first.is_empty());
    for _ in 0..8 {
        engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap);
    }
    let hit = count(|| engine.rasterize(&run.glyphs()[0], 16.0, &mut bitmap));
    println!("warm variation raster hit H: {hit} allocations/call");
    assert_eq!(hit, 0);
    assert_eq!(bitmap.data(), first.as_slice());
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
            row.resolve(
                &cells,
                v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
                v7_text::bidi::Context::default(),
            );
            row.shape(&mut engine, &attrs, 20.48, 12);
        }
        let resolve = count(|| {
            row.resolve(
                &cells,
                v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
                v7_text::bidi::Context::default(),
            );
        });
        let shape = count(|| row.shape(&mut engine, &attrs, 20.48, 12));
        println!("row {text:?}: resolve={resolve}, shape={shape} allocations/call");
        if text.is_ascii() {
            assert_eq!(resolve, 0);
        }
    }
}

#[test]
fn configured_simple_rows_allocate_nothing() {
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono-Latin.ttf")],
        Limits::default(),
    )
    .unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let mut run = GlyphRun::new(256);
    let text = "11/06/2026  12:34 PM    <DIR>          Voyager7 files.txt";
    let before = count(|| engine.shape(text, &attrs, 20.48, &mut run));
    engine.configure_simple_text(&attrs, 20.48);
    assert!(engine.simple_text_eligible(text, &attrs, 20.48));
    let after = count(|| engine.shape(text, &attrs, 20.48, &mut run));
    println!("dir row allocations before={before}, after={after}");
    assert_eq!(after, 0);
    for text in ["لا", "AB بب C", "e\u{301}", "a\tbc"] {
        assert!(!engine.simple_text_eligible(text, &attrs, 20.48));
    }
}

#[test]
fn simple_stream_and_corpus_measurements() {
    use unicode_segmentation::UnicodeSegmentation;
    use v7_text::bidi::{Cell as RowCell, RowLayout};
    let mut engine = Engine::new(
        &[include_bytes!("fonts/CascadiaMono-Latin.ttf")],
        Limits::default(),
    )
    .unwrap();
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    let mut run = GlyphRun::new(256);
    let rows: Vec<_> = (0..1000)
        .map(|i| format!("11/06/2026  12:34 PM    {i:10} file-{i:04}.txt"))
        .collect();
    engine.shape(&rows[0], &attrs, 20.48, &mut run);
    let before = count(|| {
        for text in &rows {
            engine.shape(text, &attrs, 20.48, &mut run);
        }
    });
    engine.configure_simple_text(&attrs, 20.48);
    let after = count(|| {
        for text in &rows {
            engine.shape(text, &attrs, 20.48, &mut run);
        }
    });
    println!("1000 unique dir rows: before={before}, after={after}");
    assert_eq!(after, 0);
    let cells: Vec<_> = rows[0]
        .graphemes(true)
        .map(|text| RowCell { text, width: 1 })
        .collect();
    let mut row = RowLayout::new(256, 2048, 256);
    assert_eq!(
        count(|| {
            row.resolve(
                &cells,
                v7_text::bidi::Mode::Implicit(v7_text::bidi::Base::Ltr),
                v7_text::bidi::Context::default(),
            );
            row.shape(&mut engine, &attrs, 20.48, 12);
        }),
        0
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/expected");
    let (mut eligible, mut total, mut nonempty, mut eligible_nonempty) = (0, 0, 0, 0);
    for entry in std::fs::read_dir(root).unwrap() {
        let data = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for line in data.lines().filter(|s| s.starts_with("row ")) {
            let text = corpus_row(line).unwrap();
            let simple = engine.simple_text_eligible(&text, &attrs, 20.48);
            total += 1;
            eligible += u32::from(simple);
            if !text.trim().is_empty() {
                nonempty += 1;
                eligible_nonempty += u32::from(simple);
            }
        }
    }
    println!(
        "corpus final screen rows: {eligible}/{total} eligible; nonempty {eligible_nonempty}/{nonempty}"
    );
    assert!(eligible > 0);
}

fn corpus_row(line: &str) -> Option<String> {
    let mut text = String::new();
    for part in line.split(" [").skip(1) {
        let Some((encoded, width)) = part.rsplit_once("]:") else {
            continue;
        };
        if width.starts_with('2') || width.starts_with('3') {
            continue;
        }
        if encoded.is_empty() {
            text.push(' ');
            continue;
        }
        let mut rest = encoded;
        while !rest.is_empty() {
            if let Some(escape) = rest.strip_prefix("\\u{") {
                let end = escape.find('}')?;
                let scalar = u32::from_str_radix(&escape[..end], 16).ok()?;
                text.push(char::from_u32(scalar)?);
                rest = &escape[end + 1..];
            } else {
                let c = rest.chars().next()?;
                text.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    Some(text)
}
