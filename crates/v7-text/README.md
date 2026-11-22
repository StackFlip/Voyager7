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
input, and allocations. Owner-approved PNGs live in `tests/golden/`; pending
images live in `tests/golden-candidates/`. `cargo xtask vm-render` compares the
Windows renderer with the CPU reference on Windows 7 and Windows 10.

## Simple Latin shaping and raster policy

At font/size reconfiguration call `engine.configure_simple_text(&attrs, size_px)`.
The fixed 256-slot table confirms primary-face cmap IDs against singleton shaping,
then excludes glyphs covered by default GSUB/GPOS features (including kerning).
Legacy kern tables, unknown required features, missing glyphs,
custom feature requests and unsupported scalars retain full shaping. Variable
feature lookups resolve at the configured weight; context-free required variation
substitutions are cached at reconfiguration. Context rules whose mandatory
coverage cannot match any direct Latin glyph are safely excluded (for example
i/j followed by combining marks). No runtime
miss inserts into this table. Font/fallback reconfiguration invalidates it;
size/attribute mismatches fall back. Noto Sans retains its proportional advances;
Cascadia Mono emits its uniform monospace advances. Marks, RTL, tabs and shaping
scripts never qualify. `simple_text_eligible` exposes this decision, and
`disable_simple_text` permits an advanced-shaping reference comparison.

Eligible calls to `Engine::shape` and `RowLayout::resolve` plus `shape` allocate
zero times, including the first row after configuration. The Renderer builds the
table when configuring its physical font size. With the Latin Cascadia fixture,
1,000 unique synthetic directory rows cost 26,004 allocations through advanced
shaping and zero through the direct path. Of the corpus final-screen rows,
2,357/3,000 (78.57%) qualify, including 1,994/2,637 (75.62%) nonempty rows.
The allocation integration test decodes the harness records for this measurement;
it is a coverage sample, not a claim about every intermediate VT screen.

`RasterHinting::{Enabled, Disabled}` is independent of disabled layout hinting.
The default remains Enabled, matching all approved PNGs. `set_raster_hinting`
affects existing glyph handles, and every Engine raster lookup includes the mode
in its cosmic-text cache flags. The Renderer keys both atlas and row caches by
this setting. Raster changes need dirty-row invalidation when exposed as a live
configuration option. Approved PNGs remain byte-for-byte unchanged; records now
state the actual enabled raster mode. Pending hinted/unhinted Arabic and border
images are generated by the ignored `owner_line_candidates` test. Enlargements
are inspection artifacts under `build/w17/`; approval remains the owner's choice.

`nostalgia` backs `v7-nostalgia`. `BitmapFont` is one fixed-size strike in a
small packed format (`V7BF`: cell size, ascent, code point ranges, 1-bit rows);
`BitmapFont::from_file` reads the ANAKRON 8x12 sidecar (`ANAKRON_FILE`, the
zlib-compressed table in `data/`, which ships in `fonts\` and is not compiled
in), `from_masks` builds a strike from masks read at run time (the Windows
Terminal raster font), and `choose` picks the strike: the requested one, else
the other (a missing or corrupt ANAKRON file falls back to Terminal), else none. `scale(font_size, dpi)` is the whole-number enlargement.
`Engine::set_bitmap_font` selects the strike; `cell_source` decides per cell
whether the bitmap font, a sprite or shaping draws it; `rasterize_grid` draws a
shaped fallback glyph on the logical pixel grid (thresholded with
`alias::alias_mask` at the logical size, widened by the font's stem weight,
enlarged) or, for joining scripts at scale 2 and up, at device resolution.
Colour bitmaps are returned unchanged. `nostalgia::sprite` draws a sprite on
the base grid, aliased (shades as 2x2 ordered dither), then enlarges it. The
CPU compositor draws `Content::Bitmap` and nostalgia sprites the same way, and
`tests/nostalgia_goldens.rs` renders the mixed-script candidates at 1x, 2x and
3x. Plain `rasterize` is unaffected by the bitmap font, so approved PNGs are
unchanged.

## Paragraph bidi policy (ADR 0007)

`RowLayout::resolve(cells, Mode, Context)` resolves whole-cell maps. `Mode` is
`Explicit` or `Implicit(Base::Ltr | Base::Rtl)`. `classify` and `paragraph_base`
select RTL only for paragraphs containing strong RTL and no strong L; U+2500–259F
counts as L. Callers fold Ghostty soft-wrap chains, force alternate screens and
OSC 133 prompt rows LTR, and include erased cells for RTL right alignment. Levels
remain row-local. Empty `Context` preserves the plain-text fast path; soft-wrap
neighbours supply one edge grapheme each for shaping only. Context glyphs are
removed and lam/alef across a wrap cannot ligate. Maps include erased cells and
remain inverse permutations for cursor, backgrounds and eventual hit testing.

Voyager7 accepts `v7-bidi = implicit | off`, `v7-bidi-base = auto | ltr | rtl` through
`--config PATH`, with corresponding `--v7-bidi`/`--v7-bidi-base` overrides;
`--no-bidi` still disables reordering. Defaults are implicit and auto. Explicit
mode still shapes Arabic. Mixed Arabic/Latin prose stays LTR in auto mode; ASCII
borders are not detected, and paragraph heads above the viewport are unavailable.

Approved goldens remain byte-for-byte untouched; `bidi-arabic-rtl` is separately
proved to be the approved Arabic image shifted right 38 cells. UDHR, mixed-prompt
and wrap-joining images in `tests/golden-candidates/` await owner review; their
image tests stay ignored. `render_text` uses a page compositor with margin rows.

`RowLayout::new(columns, bytes, glyphs)` caps all reusable wrapper storage. The
byte cap includes the direction mark and up to two context graphemes (256 bytes
each), plus shaping-only join controls. Unicode-bidi and cosmic-text still
allocate internally on RTL/shaping paths; no strong RTL in an LTR paragraph keeps
the zero-allocation fast path. The grid remains logical; wide-cell continuations
are omitted from layout input and both columns remain adjacent in the maps.
