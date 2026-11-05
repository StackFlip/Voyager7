# Dependency allowlist

Every crate Voyager7 depends on, with the reason it earned its place. Adding a crate
means adding a row. "Windows" says whether the crate may be used in crates that ship
on Windows, which must be `no_std` ([ADR 0004](adr/0004-no-std-on-windows.md)).

## Runtime

| Crate | Pulled in by | Why | Windows |
|---|---|---|---|
| cosmic-text (`no_std`, `swash` features) | `v7-text` | Text Engine: shaping (rustybuzz via harfrust), rasterization (swash), font database (fontdb). [ADR 0001](adr/0001-cosmic-text-as-text-engine.md). | Yes |
| windows-sys | `v7-platform-windows`, `v7-gpu-d3d11`, `v7-backend-*`, `v7-hook` | Raw Win32 and D3D11 bindings with no runtime of its own. | Yes |
| hashbrown | `v7-core`, `v7-text` | Hash maps without the standard library. | Yes |
| wgpu | `v7-gpu-wgpu` (Linux and macOS only) | GPU backend selecting Vulkan, Metal or OpenGL. [ADR 0003](adr/0003-gpu-backends.md). | No |

Transitive crates of cosmic-text (harfrust, swash, skrifa, fontdb, ttf-parser,
unicode-* tables) are accepted with it and reviewed on each cosmic-text bump.

## Build and test only

| Crate | Pulled in by | Why |
|---|---|---|
| png | golden tests | Decode and encode golden images. |
| A snapshot helper (to be chosen when seam 5 lands) | golden tests | Diff and review golden text output. |

## Not Rust

| Component | Why |
|---|---|
| libghostty-vt (Zig, `vendor/ghostty`, patched in `patches/`) | VT engine, linked as a static library through its C API. |
| Zig 0.17 | Builds libghostty-vt and links the Windows executables. |
