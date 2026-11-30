# Voyager7 memory

## Pinned terminal core

The pinned patched libghostty-vt accepted the fixture at a 100×30 grid on Linux. These are libghostty's page-residency counters from the same library pin as Voyager7. Each result had identical bytes and row counts across three runs. It excludes Voyager7, all renderer and font allocations, and the host console.

| Configured limits | Idle | After emitting 100k lines | After compression | After the burst | After burst compression |
|---|---:|---:|---:|---:|---:|
| 50 MB, 100k lines | 0.38 MiB | 47.36 MiB, 57,284 rows | 1.44 MiB, 57,284 rows | 47.36 MiB, 57,331 rows | 1.44 MiB, 57,331 rows |
| 100 MB, 100k lines | 0.38 MiB | 82.60 MiB, 99,971 rows | 2.24 MiB, 99,971 rows | 82.22 MiB, 99,559 rows | 2.24 MiB, 99,559 rows |

For a second fixture with deterministic random Unicode text and RGB colors, 99,971 retained rows used 88.69 MiB before compression and 31.19 MiB after, saving 57.50 MiB. The full pass took 218.8–316.9 ms at this phase across three runs of the locally built library. This is a reason to schedule bounded steps during idle.

The synchronous full compression pass for the repetitive fixture took 14.1–15.2 ms at the 50 MB limit and 25.2–28.9 ms at 100 MB. The samples are highly compressible repetitive text. Libghostty frees history in whole pages, so the real retained row count can fall shy of the configured line limit. The default Voyager7 byte cap is 50,000,000 and the default line cap is unlimited. The 100,000-line limit in these probes makes the high-history tier comparable in intent across emulators with different underlying memory limits.

The build's Win7-compatible libghostty patch releases physical pages using `MEM_RESET` and keeps their commit charge. The Linux page-residency savings of 45.9–80.4 MiB are evidence for an idle working-set improvement, with Windows working-set timing subject to reclamation. They do not predict the same Windows Private Bytes reduction. Voyager7 never calls `ghostty_terminal_compress` in the baseline.

## Renderer and text allocation model

| Component | Source-derived payload |
|---|---|
| Visible terminal glyph atlas | 4 MiB for the 2048² R8 mask and 0.25 MiB for the 256² RGBA color atlas. The frame, the device-recovery copy and the D3D textures each hold these layouts. The three payloads total 12.75 MiB per visible renderer layer before alignment. |
| Visible frame and row caches | At 100×30 the per-row vectors reserve 4.39 MiB of quads and the assembled frame reserves about 4.42 MiB. The key and quad rings reserve another 1.28 MiB combined. These are vector capacities. Usage, commitment and RSS can be smaller. The device-recovery quad vector separately reserves about 3.19 MiB. |
| D3D draw and readback | One BGRA8 staging texture uses 2.40 MiB at 900×700 before row padding. Swap-chain target memory and driver pools are additional. Hardware uploads 48 bytes/quad. WARP keeps a 336 bytes/quad expanded upload and a D3D buffer in the same layout, both retaining their latest high-water allocation. |
| Fonts | The terminal reports mapped face bytes, retained text setup allocations and Swash bitmap payload separately. The terminal engine and the strip have separate caches, so the terminal's per-engine report omits strip usage. Mapped face bytes should not be added wholesale to Private Bytes. |
| Idle tabs | Each surface owns a libghostty terminal, console backend, input and state. The core's own idle primary pages measured 0.38 MiB per 100×30 surface on Linux. The renderer holds the active tab and visible splits; inactive tabs do not each hold a copy of the window's D3D device. Explicit close keeps a tab's backend and terminal alive during the 5 s default undo window. |

## Win10 smoke census

Fable's main-build shell smoke case supplies a separate one-window census at 110×30. It reported 102.92 MiB of committed private ranges, 55.55 MiB of busy process heap and 49.33 MiB of tracked Rust requests. These counters overlap. Internal counters showed 4.25 MiB of CPU atlas textures, 9.70 MiB of visible and assembled quad capacity, 1.43 MiB of row-cache storage, 0.96 MiB of captured screen cells, 0.68 MiB of mapped font source, 38.8 KiB of text configuration retained, 16.2 KiB of first text-build growth, 3.2 KiB of Swash bitmaps and 226.3 KiB of tracked VT requests. D3D and strip allocations are outside this granular terminal-frame accounting. The smoke run uses a real shell and campaign configuration. It is a separate observation from the controlled comparative workload.

## Changes to test first

1. **Allocate readback staging on first capture.** Keep it for windows doing repeated readback. At 900×700 that avoids about 2.4 MiB of texture payload for each ordinary render target that never reads back pixels. Verify screenshots, blur and tab thumbnails after resize and device loss. The amount charged to a process depends on the GPU path.
2. **Keep one recoverable CPU copy of each atlas.** Share ownership between the visible frame and device-loss recovery or give recovery a way to obtain the current frame's own pixels. That removes 4.25 MiB of duplicate CPU atlas storage for each affected visible layer. A size-adaptive R8 tab-strip atlas is another candidate. A 512² starting atlas saves 3.75 MiB in each 2048² copy if the title workload fits. Test the maximum tab count, non-Latin tab titles and high-DPI transitions.
3. **Grow quad storage on first need.** Capacity for the worst-case 100×30 grid is roughly 9 MiB across the per-row and assembled frame vectors. At idle, two quads per cell need about 0.27 MiB per copy. A measured gain depends on which reservation becomes committed and how much headroom is retained. Preserve the unchanged-frame no-allocation gate and compare normal output, resize and complex-script bursts.
4. **Schedule bounded idle compression and measure Win7/Win10 separately.** It is already available in the pinned core. To lower Windows Private Bytes for long histories immediately, an opt-in 16 MB cap saves roughly 32 MiB per saturated tab versus 50 MB and retains correspondingly fewer rows. Keep the Ghostty-compatible default. An eventual storage change that frees commit would need to keep compressed data intact across fallible recommit and reflow.
5. **Deduplicate retained font caches only after the per-engine census.** Count mapped face data and bitmaps separately. Shared mappings already avoid a full font-size copy. An evictable raster cache can save the sum of resident bitmap payloads that are no longer needed by either atlas. Its achievable saving needs representative CJK, emoji and font-switch workloads.

No production code was changed for these proposals. The pinned core experiment is the measured compression result.
