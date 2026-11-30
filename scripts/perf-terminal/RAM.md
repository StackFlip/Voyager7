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

## Live Windows process attribution

| Baseline | One tab private / WS MiB | Five tabs | Ten tabs | 1.6 s after nine close |
|---|---:|---:|---:|---:|
| Win7 WARP, active hook, whole terminal family | 98.9 / 71.5 | 216.5 / 133.3 | 364.8 / 211.1 | 97.8 / 70.5 |
| Win10 Basic Render Driver, whole terminal family | 76.6 / 72.8 | 113.2 / 128.9 | 136.2 / 173.6 | 104.3 / 101.6 |

The Win7 host UI process, scraper helper and native conhost account for roughly 71, 25.5 and 2.2 MiB of private commit at one tab. Each additional tab starts another helper and console. Two eager 8 MiB output buffers explain most of the helper's commit. The app UI retains the visible renderer and has its own per-tab allocations. The Win10 backend uses bundled OpenConsole, about 1.9 MiB of private commit per idle host. At 1.6 s after tabs close, the Win10 group still held 27.7 MiB above one-tab baseline. In a diagnostic run the UI heap reported more free space inside retained heap blocks after closure, rising from 0.78 MiB to 11.07 MiB. That observation accounts for part of the retained commit. The other allocations and their retention time are unresolved.

The diagnostic single-window runs observed about 4.25 MiB of CPU mask and color bitmaps, 8.83 MiB of visible and assembled quad capacity, 1.30 MiB of row-cache storage and 0.87 MiB of captured screen cells on each VM at the requested 100×30. The terminal engine's source-font mapping grew from 0.68 MiB at idle to 19.47 MiB on Win10 and 21.44 MiB in the Win7 scraper-only diagnostic after emitting 100k lines. Its Swash bitmap payload at that point was about 5 KiB, with up to 1.6 MiB of incremental text allocations in later burst samples. Mapped font payload, Rust allocations, heap counters and D3D driver memory have different accounting scopes. Adding them would double-count some allocations. The terminal's tracked VT allocator reported 0.21 MiB idle and 0.32 MiB after history on Win10. The separate libghostty page experiment above measures pages outside that counter.

## Measured prototypes

- **Win7 scraper buffers.** Start each diff buffer at 256 KiB and retain the 8 MiB output cap. With the sidecar hook active, three alternating stock/candidate pairs cut private commit by **15.44 MiB [15.43–15.52]** at one tab, **81.05 MiB [79.98–81.76]** at five and **154.82 MiB [154.34–159.20]** at ten. Ten-tab working-set medians were 215.5 MiB stock and 211.5 MiB with the candidate. The independently measured scraper-only fallback also saved 155.05 MiB [154.77–156.57] at ten. The prototype is a moderate-risk startup allocation change. Large diffs can now allocate during a tick. The scraper crate passed 52 tests, including its steady-state allocation checks, and the Win7 package passed the import audit. Exercise an actual large pending diff, resize storm, complex output and VT/native ownership transitions before shipping.
- **Win10 lazy readback.** Create CPU-readable D3D11 staging on first readback and clear it when the target is resized. Three pairs saved **2.07 MiB [1.82–2.34]** private at one pane and **2.03 MiB [2.00–2.11]** in a two-pane window. Ordinary windows share one staging target across panes. Idle working set had little change. This is a lower-risk candidate with a smaller saving. Verify screenshot and thumbnail capture after resize and on device loss before shipping.

Both prototypes are available as patches in the campaign evidence. Main was the baseline and neither prototype was merged.

## Other candidates

| Candidate | Potential saving | Risk |
|---|---|---|
| Bounded idle libghostty compression | 57.5–80.4 MiB of core page residency at 100k retained rows for the two host fixtures. The Windows memory reset keeps commit and residency reclamation timing varies. An opt-in 16 MB cap would save roughly 32 MiB per saturated tab versus the current 50 MB byte cap and retain fewer rows. | Moderate for bounded idle scheduling. High for changing Windows page storage to release commit and recover lazily. Preserve reflow and compressed-data integrity. |
| Share one CPU atlas with device-loss recovery | Estimated 4.25 MiB of duplicate CPU payload per affected visible terminal layer. Shrinking a 2048² mask to an initial 512² would also save 3.75 MiB per copy for workloads which fit it. | Moderate. Exercise upload snapshots, device removal, split transitions and high-DPI glyph overflow. |
| Grow quad scratch on demand | Up to roughly 9 MiB of source capacity across per-row and assembled quads at 100×30. Actual private savings depend on commitment and high-water retention. | Moderate. Preserve allocation-free unchanged frames and test complex-script bursts and resize. |
| Share or evict font-engine cache entries | Unquantified. Idle Swash bitmap payload in this fixture was small and mapped fonts already use shared backing. | Moderate. Collect a separate tab-strip and multilingual census before changing cache ownership. |
