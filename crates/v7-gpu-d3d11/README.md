# First-frame Renderer

`nix develop -c cargo xtask shaders` reproduces the checked-in SM4 DXBC using
vkd3d-compiler 2.1 from the workspace's pinned nixpkgs. Neither voyager7 nor this
crate compiles shaders at runtime. The initial Windows D3DCompile experiment was
replaced after both HLSL entry points compiled with vkd3d.

Hardware is tried separately at 11_1, 11_0, 10_1 and 10_0, then WARP at the same
levels. Separate attempts handle unpatched Windows 7 rejecting the 11_1 enum.
Only the base D3D11/DXGI 1.0 interfaces are used. The only imported GPU function is
D3D11CreateDeviceAndSwapChain; COM calls reach DXGI through that function. No
Platform Update, D3D11.1 interface, flip model or d3dcompiler DLL is required.
windows-sys 0.61 omits these COM interfaces; abi.rs defines the minimal C layouts
and COM slots, using windows-sys's HWND and GUID types.

The window uses DXGI_SWAP_EFFECT_DISCARD (blt), one BGRA8 buffer, and Present(1,0).
This intentionally uses the same Windows 7 path on Windows 10. Offscreen mode uses
a BGRA8 target and a CPU-readable staging texture with pitch-aware readback.
BMP output is top down, 32-bit BGRA, uncompressed.

Masks use an R8_UNORM atlas, point sampling, a one-texel empty gutter, and a reserved
white texel for backgrounds. Color glyphs are rejected explicitly in this skeleton;
the future color path will use a separate RGBA8 atlas containing premultiplied
pixels and no foreground tint. Coverage multiplies premultiplied instance color.
Blending is in encoded RGB (no sRGB resource conversion), source ONE and destination
INV_SRC_ALPHA. This is a deliberate first-frame policy, not linear-light blending.

One combined instance buffer contains backgrounds first, then glyph quads. A single
DrawInstanced triangle strip draws the frame, preserving the layer order. Caps are
2048 squared atlas pixels, 32768 instances, 4096 cached glyphs, 256 columns and 64
rows. The immutable Frame fixes face variations (default), normal style/weight,
physical raster size, disabled hinting, alpha mode and integer raster origin.
Within that Frame the cache distinguishes font face and glyph ID. Reconfiguration
creates a new Frame, invalidating the entire cache. Colors are applied at drawing
time, not included in monochrome raster keys.

The replay adapter decodes Terminal::dump during initialization because v7-vt has
no public typed snapshot accessor. Shaping, atlas packing, upload, readback and BMP
encoding allocate only during initialization/export. Painting does not shape or
rasterize. An allocator counter asserts zero Rust allocations over eight repeated
paints on every replay render. Driver-internal allocations are outside this counter.
Window resize currently uses DXGI blt scaling of the immutable grid; DPI is read
once through GetDeviceCaps, and per-monitor DPI/reflow is outside this skeleton.

`nix develop -c cargo xtask vm-render` renders four corpus fixtures on WARP on both
VMs into C:\v7\w8, pulls BMPs and the installed font into build/vm-render/<vm>, and
checks dimensions against host v7-core Geometry, styled space backgrounds,
foreground coverage and blank cells. Fixtures cover ANSI/indexed/RGB colors and
wide Unicode; the corpus contains no Arabic fixture. These are property checks,
not approved image goldens.

The QEMU guest agent runs in session 0. Window replay creation there returns
0x887a0022 (DXGI_ERROR_NOT_CURRENTLY_AVAILABLE), as documented by Microsoft:
https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-d3d11createdeviceandswapchain
The offscreen renderer works in session 0. Interactive presentation still needs
verification from a logged-in desktop; `--replay F.vt --smoke --warp` exits the
window automatically for that check.
