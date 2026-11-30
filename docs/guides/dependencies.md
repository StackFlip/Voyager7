# Dependency allowlist

Every crate Voyager7 depends on, with the reason it earned its place. Adding a crate
means adding a row. "Windows" says whether the crate may be used in crates that ship
on Windows, which must be `no_std` ([ADR 0004](../adr/0004-no-std-on-windows.md)).

## Runtime

| Crate | Pulled in by | Why | Windows |
|---|---|---|---|
| cosmic-text `=0.19.0`, crates.io, unpatched (`no_std`, `swash` features) | `v7-text` | Text Engine: shaping (harfrust), rasterization (swash), font database (fontdb). [ADR 0001](../adr/0001-cosmic-text-as-text-engine.md). If a fix is needed later it is carried as a local patch, like Ghostty. | Yes |
| windows-sys | `v7-platform-windows`, `v7-gpu-d3d11`, `v7-backend-*`, `v7-hook` | Raw Win32 and D3D11 bindings with no runtime of its own. | Yes |
| hashbrown | `v7-core`, `v7-text` | Hash maps without the standard library. | Yes |
| ttf-parser `=0.25.1` (already a cosmic-text dependency) | `v7-text` | Reads name, OS/2 and style tables for the font discovery index without a full cmap scan. | Yes |
| unicode-bidi `=0.3.18` (already a cosmic-text dependency) | `v7-text` | UAX #9 row levels at a fixed LTR base, with whole-cell reordering. `no_std`, hardcoded Unicode data. | Yes |
| unicode-segmentation (already a cosmic-text dependency) | `v7-text` | Splits text into extended grapheme clusters for per-cluster fallback. | Yes |
| libm `0.2` (already a text-stack dependency) | `v7-core`, `v7-tab-strip` | `no_std` exponential animation, pixel rounding and rounded-corner geometry. | Yes |
| wgpu | `v7-gpu-wgpu` (Linux and macOS only) | GPU backend selecting Vulkan, Metal or OpenGL. [ADR 0003](../adr/0003-gpu-backends.md). | No |

Transitive crates of cosmic-text (harfrust, swash, skrifa, fontdb, ttf-parser,
unicode-* tables) are accepted with it and reviewed on each cosmic-text bump.

## Build and test only

| Crate | Pulled in by | Why |
|---|---|---|
| png | golden tests | Decode and encode golden images; reference decoder for `v7-vt`'s own PNG decoder (ADR 0017). |
| A snapshot helper (to be chosen when seam 5 lands) | golden tests | Diff and review golden text output. |

## Not Rust

| Component | Why |
|---|---|
| libghostty-vt (Zig, `vendor/ghostty`, patched in `patches/`) | VT engine, linked as a static library through its C API. |
| Zig 0.17 | Builds libghostty-vt and links the Windows executables. |

`miniz_oxide =0.8.9` (`no_std`, `with-alloc`) is used by CLI actions to
inflate the bounded MIT documentation and temporary animation data, and by
`v7-backend-conpty` to inflate the packaged exe's own copy of the hook DLL
(`hook_overlay.rs`), and by `v7-vt` to inflate kitty graphics images (`o=z`)
and PNG data for its own PNG decoder (ADR 0017). No runtime compression or extra system DLL is involved.
The CLI also uses the already-allowlisted `ttf-parser =0.25.1` to distinguish
color-capable font containers for `show-face --presentation`.
