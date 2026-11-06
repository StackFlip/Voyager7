# Pending CPU reference images

On 2026-11-06 the owner approved the three sprite sheets, `box-table` and
`latin-arabic` (as a shaped-run reference); they moved to `tests/golden/` and their
tests run. `powerline-prompt` is still pending and `color-lightning` is not approved:
its FE0E case draws in color because only the color font is loaded.

These PNGs are candidates, not approved goldens. Each adjacent `.txt`
contains its input, fonts and SHA256 hashes, pixel size, scale, backend, OS and
color/alpha policy. Pending candidates keep their tests ignored until a person reviews the images
and records approval in the adding commit. Approved images continue to run.

- `sprites-6x12.png`, `sprites-9x17.png`, `sprites-24x48.png`: all 164 sprites.
- `powerline-prompt.png`: opposing arrows between contrasting prompt segments.
- `box-table.png`: a connected 11-column table.
- `latin-arabic.png`: Latin and Arabic, with contextual shaping and bidi.
- `color-lightning.png`: bare lightning and FE0E/FE0F requests in a pinned color
  font. This proves artwork preservation, not text-versus-emoji fallback choice.

Regenerate with `cargo test -p v7-text --test compose_goldens -- --ignored`.
Until approval this intentionally fails, writing candidates and records under
`target/golden-candidates/`. Copy updated candidates here for review; never
blindly promote them to `tests/golden/`. The comparison decodes PNG pixels, so
encoder metadata/compression changes do not cause false differences.

The CPU compositor uses straight RGBA8, source-over in encoded sRGB, and applies
coverage once to source alpha. It clips glyphs to the image, preserving cell
overhangs. Images and scratch allocate only at construction; Engine raster-cache
misses can allocate as documented in the existing Engine API. Integer origins
are already physical pixels; logical-to-physical snapping belongs to seam 5.

The task explicitly requests sprites. This overrides terminal-rendering.md's
font-shape-preservation guidance for these selected code points; that document
needs owner reconciliation. No Engine API was changed.

`arabic-terminal-cells.png` is a separate pending Cascadia Mono candidate with
its complete record in `arabic-terminal-cells.txt`. Its ignored test reads actual
libghostty-vt cells and verifies both joining boundaries before writing the PNG.
Run `cargo test -p v7-text --test arabic_cells -- --ignored` to regenerate. Arabic
runs are assembled by reading physical cells right-to-left; cluster anchors map
back to those cells. This three-beh fixture isolates joining; arbitrary mixed bidi
text and multi-cell ligatures remain outside this candidate's coverage.

## Bidi candidates (2026-11-06)

The owner viewed the bidi candidates natively at 100%: `bidi-english`, `bidi-mixed`
and `bidi-bat` are approved and live in `tests/golden/`. `bidi-arabic` is not:
the owner found the joins unsatisfactory. The R1 research traced the reported
mid-cell coverage dips to curves within single glyph masks, rather than shared
antialiased edges. Separately, independent cluster anchoring split the two
lam–alef glyphs, which share a shaped origin.
`bidi-before` is a comparison image only and is never a golden.


W17 candidates (ignored until owner approval): `bidi-arabic-hinted.png`,
`bidi-arabic-unhinted.png`, and `bidi-ligature-border.png` (`│ علا مرحبا │`, hinted).
Each has a provenance record. The new placement preserves lam–alef artwork as a
unit, reserving its spare column on visual left and retaining all cell maps and
border columns. Existing approved images were not regenerated. All older records
now distinguish disabled layout hinting from enabled raster hinting.

Generate: `cargo test -p v7-text --test arabic_cells -- --ignored`.
Four-times nearest-neighbour inspection images are under `build/w17/`.
