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

## Row bidi layout (ADR 0006)

`bidi::RowLayout::new(columns, text_bytes, glyphs)` allocates caller-owned reusable
scratch and output. Feed `resolve(&[bidi::Cell { text, width }], implicit)` logical
extended graphemes, each width 1 or 2; omit wide continuation entries. Empty cells
act as spaces. `logical_to_visual()` and `visual_to_logical()` map **columns**, so
both columns of a wide cell stay adjacent and retain their internal order.
`directions()` is indexed by logical column. `used_bidi()` exposes the fast path.
Selection copies the original cells in logical order; hit-testing uses the inverse
map. The original row remains owned by the caller and unchanged.

Resolution uses unicode-bidi 0.3.18 at an explicit LTR base, applies line-end level
reset, then UAX #9 L2 to whole cells. The LTR path validates/copies capped input,
scans scalar bidi classes, and writes identity maps: O(bytes + columns), zero
allocations and no paragraph resolver. Explicit mode (`implicit = false`) also
returns identity. Directional controls without any strong RTL scalar intentionally
take this fast path, following ADR 0006's rule. Paragraph separators and tabs are
rejected; tabs must already have been expanded by the VT engine.

`shape(engine, attrs, size_px, cell_width_px)` shapes the logical row through
cosmic-text's directional/script runs, then returns `AnchoredGlyph`s in visual cell
order. Glyph x is relative to `visual_column * cell_width_px`; offsets within a
multi-glyph cluster survive. Consecutive overlapping shaped clusters form one ligature group. Internal shaped
offsets survive; spare RTL columns sit on the visual left, preserving the joining
right edge. Glyph anchors can differ from the per-cell cursor/selection maps. No proportional advance chooses a terminal column.
A synthetic LTR mark forces cosmic-text's otherwise auto-detected paragraph base;
glyph byte clusters refer to this internal UTF-8 string (three-byte prefix and
spaces for empty cells). Use `logical_column` for VT attributes. The byte cap must
include the prefix, and the Engine text cap must cover the same bytes. The glyph
cap also includes any synthetic control glyphs emitted by cosmic-text. Explicit
mode keeps columns logical but still shapes contextually; the strict-LTR before
candidate separately shapes isolated graphemes to show the old rendering.

All wrapper pushes are capped and reused. **The zero-allocation acceptance gate
is not met for RTL resolution or shaping:** unicode-bidi's public API allocates
owned scratch vectors and exposes no reuse interface. Measured warm calls on
Linux with the Cascadia fixture (`cargo test -p v7-text --test allocations --
--nocapture`), counting alloc and realloc calls, not frees:

| Owner line | Resolve | Shape after resolve |
|---|---:|---:|
| English | 0 | 30 |
| Arabic | 14 | 52 |
| Mixed filename | 10 | 41 |
| bat table | 14 | 51 |

The existing Engine probes currently measure 31 / 44 / 52 allocations for Hello /
lam-alef / mixed Noto text; the older counts above are historical. Cached raster
lookup remains zero and warm raster-cache miss one. Resolving this budget requires
an upstream reusable bidi scratch interface (or an approved dependency patch), plus
the already-needed cosmic-text shaping allocation work. Dirty-row caching avoids
repeating work for unchanged rows but does not satisfy zero allocations on changed
rows.

Unapproved Cascadia CPU images and provenance are in `tests/golden-candidates/`:
`bidi-english`, `bidi-arabic`, `bidi-mixed`, `bidi-bat`, and labeled `bidi-before`.
Generate with `cargo test -p v7-text --test arabic_cells -- --ignored`. No approved
PNG was replaced. The old unapproved repeated-beh candidate was superseded; the
joining test now exercises nonignored pixel coverage across both beh boundaries
and the shadda/base cell anchor. The subset includes every owner's requested line.

ADR qualifications: UAX #9 keeps the requested bat borders and filename suffix
aligned, but does not pin every neutral column: a neutral surrounded by RTL text
resolves RTL and can move. CJK is strong LTR; the wide-cell RTL-run test uses an
explicit RTL override. This is display-only per-row policy, not full terminal-wg
paragraph/escape-sequence support. Prior art read: local COSMIC Terminal and
cosmic-text shaping, [VTE's bidi cell maps](https://github.com/GNOME/vte/blob/master/src/bidi.cc),
and the [terminal-wg recommendation](https://terminal-wg.pages.freedesktop.org/bidi/).
No code was copied.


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
