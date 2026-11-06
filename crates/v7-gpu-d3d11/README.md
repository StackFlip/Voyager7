# D3D11 Renderer

`nix develop -c cargo xtask shaders` reproduces the checked-in SM4 DXBC using
vkd3d-compiler. Runtime shader compilation is unnecessary.

Hardware is tried at 11_1, 11_0, 10_1 and 10_0, then WARP at the same levels.
Only base D3D11 and DXGI 1.0 interfaces are used, with a Windows 7 blt/discard
swap chain and Present(1,0). Offscreen output is pitch-aware, top-down BGRA BMP.

The Renderer binds a 2048-square R8 coverage atlas and a 256-square premultiplied
RGBA8 color atlas together. Instances select color artwork with negative color
alpha; the pixel shader returns that artwork without foreground tint. Masks
multiply instance color. Both use point sampling and empty one-texel gutters.
Blending is in encoded RGB, source ONE and destination INV_SRC_ALPHA.
One DrawInstanced submits backgrounds, glyphs, decorations and cursor overlays.
The instance cap is 69632, cached font glyphs 4096, columns 256 and rows 64.
Color atlas exhaustion is a configuration error, not a silent monochrome fallback.

`v7-vt::render::RenderState` owns a typed Ghostty render snapshot and reusable row
and cell iterators. Its reads use caller buffers and do not allocate. Update can
grow upstream snapshot storage for resized grids or new graphemes. Voyager7 caches
instances per row, rebuilds dirty rows only, and cleans both dirty layers after
upload. Glyph keys distinguish face, glyph, weight and italic style within the
Frame's fixed physical size/hinting/origin configuration. Sprites cover U+2500–259F
and U+E0B0–E0B3 by default; `--no-sprites` selects font artwork.

The geometry origin includes four physical pixels of padding. Client-size changes
resize the terminal grid, release old target references, call ResizeBuffers and
rebuild geometry/caches. Focus changes draw a hollow cursor. Block, bar and underline
cursors, five underline styles, strikethrough, inverse and invisible are supported.
The application owns the blocking event loop. Eight repeated paints assert zero
Rust allocator calls; driver allocations are outside this measurement. Shaping
cache misses inside the Text Engine are outside the paint-only measurement.

`flock build/vm.lock nix develop -c cargo xtask vm-render` renders the four corpus
checks plus `tests/fixtures/alpha.vt` on both VMs in C:\v7\w11. The alpha fixture
checks uninterrupted coverage across twelve sprite cells, a cursor cell, a full
underline row and actual color glyph output on Windows 10. These are property
checks, not human-approved goldens. Artifacts are in build/vm-render/<vm>.

The guest agent runs in session 0, where swap chains fail with 0x887a0022.
Offscreen rendering works there; interactive resize/focus requires desktop
verification. System DPI is sampled through GetDeviceCaps; per-monitor DPI
transitions remain outside this Renderer.
