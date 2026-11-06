# v7-text

A Rust-native Text Engine, `no_std` + `alloc` and `forbid(unsafe_code)`, over
unpatched crates.io cosmic-text **=0.19.0**, with only `no_std` and `swash` features.
The caller supplies fonts; this crate does no discovery or filesystem access.

```rust
use v7_text::{Attrs, Bitmap, Engine, Family, GlyphRun, Limits};
# fn example(font: &[u8]) -> Result<(), v7_text::FontError> {
let mut engine = Engine::new(&[font], Limits::default())?;
let mut run = GlyphRun::new(256);
let mut bitmap = Bitmap::new(256 * 256 * 4);
engine.shape("Hello", &Attrs::new().family(Family::SansSerif), 16.0, &mut run);
for glyph in run.glyphs() {
    engine.rasterize(glyph, 16.0, &mut bitmap);
    // Upload bitmap.data() to an atlas, using bitmap.format() and placement.
}
# Ok(())
# }
```

Construct the engine and output buffers at initialization/reconfiguration and reuse
them. `Limits` caps font blobs AND collection faces, total source font bytes, line
UTF-8 bytes, pixel size, and raster cache entries. `GlyphRun` and `Bitmap` have
separate fixed output caps. Invalid fonts return `FontError`; programmer errors
(input/output cap violations, unsupported attribute size/spacing overrides,
multiple paragraphs, invalid size) assert in release too. Missing characters use
cosmic-text fallback; no matching font yields its missing-glyph behavior.

Glyphs refer to the engine that shaped them; do not pass them to another engine.
Clusters are UTF-8 byte ranges. Output is in visual left-to-right order, with
per-glyph direction preserved. Advances, x positions, and offsets are pixels;
positive shaping y offset is upward. The Renderer owns grid placement. Rasterize
at the desired size, then apply the shaped offset and bitmap placement when
composing. Rasterization is at an integer origin; subpixel positioning is outside
this initial API. Empty/space glyphs have empty bitmaps. Alpha masks use one byte
per pixel; color glyphs retain swash RGBA data. No font changes are supported on
an existing Engine: construct its replacement during reconfiguration.

The wrapper reuses its output capacities. cosmic-text still allocates internally:
measured warm shape calls allocate 27 times for `Hello`, 33 for `لا`, and 37 for
`AB بب C`. A cached H raster costs zero allocations; a warmed scaler with a raster
cache miss costs one. Counts include allocation/reallocation calls and are measured
on the calling thread; deallocations are not counted. `tests/allocations.rs` is a
separate host test executable with the unsafe System allocator forwarding necessary
for instrumentation; the library remains unconditionally unsafe-forbidden.
The bounded raster cache clears on a miss at capacity; cache eviction may allocate
again inside swash. Upstream shaping caches/scratch are opaque and their total
retained memory is not claimed to satisfy the final steady-state allocation budget.

Font fixtures, hashes, license, reproduction commands, hmtx expectations, and the
HarfBuzz cross-check are recorded in [tests/fonts/README.md](tests/fonts/README.md).
Tests cover shaping, bidi, raster determinism and coverage, caps, invalid font
input, and allocations. Color output is supported but has no color font fixture
in this task. No PNG goldens, Windows executable, or VM test is included here.
