# Terminal performance results

Voyager7 was packaged from `25df8c8` with cosmic-text 0.19.0 and the pinned patched libghostty-vt. The Windows benchmark was prepared and cross-compiled. Neither VM had a quiet post from both test agents. Fable's run stopped at its usage limit with Win10 still marked busy, and Neon was still testing Win7. No benchmark files were copied to either VM and no Sol windows or processes were started on either VM. The Windows benchmark's rendered startup, throughput, CPU, RAM, input, scrolling, resize and D3D11-path checks are pending.

## Linux reference

The applications ran in private Xvfb on the Intel Core i7-9750H Linux host with llvmpipe and no hardware OpenGL acceleration. All reported values use three runs, median [min–max]. Private resident and RSS are from Linux `smaps_rollup`; these measure resident pages. Their values cannot be treated as Windows Private Bytes. The timer stops on a visible post-output marker. The first frame shows a controlled prompt marker. Input latency runs from the synthetic key to a visible response.

Ghostty's history was capped at 64 MiB. Alacritty's history had a 100,000-line limit. Both receive the same bytes. Their retained row counts differ. Timing spread includes contention from other host tasks.

| Linux reference | Startup ms | 50 MB s | Idle CPU ms/5s | Burst CPU ms | Input marker ms | Idle priv/RSS MiB | 100k emitted priv/RSS MiB | Burst priv/RSS MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Ghostty 1.2.3 | 1940.7 [594.2–3382.9] | 10.2 [7.4–16.0] | 640.0 [600.0–660.0] | 34410.0 [13740.0–38770.0] | 36.0 [18.3–162.4] | 212.9 [212.8–291.8]/273.0 [273.0–351.9] | 277.4 [277.1–355.6]/337.5 [337.3–415.6] | 279.7 [279.4–357.9]/339.8 [339.5–418.0] |
| Alacritty 0.13.2 | 226.6 [222.9–822.2] | 1.8 [1.7–7.0] | 0.0 [0.0–0.0] | 3070.0 [3050.0–7620.0] | 16.2 [15.7–30.2] | 88.6 [88.6–94.8]/132.7 [132.6–138.9] | 323.3 [323.2–329.4]/367.3 [367.3–373.5] | 323.3 [323.2–329.3]/367.3 [367.3–373.4] |

| Ghostty 1.2.3, 3 private Xvfb runs | Private resident, MiB | RSS, MiB |
|---|---:|---:|
| 1 tab | 211.31 [209.97–290.96] | 274.98 [272.92–353.96] |
| 10 tabs | 423.68 [419.61–496.68] | 486.78 [482.58–559.70] |
| 1 tab, 1.5 s after closing 9 | 420.38 [412.50–503.31] | 483.37 [475.60–566.32] |
| 1 tab, 10 s after closing 9 | 420.36 [412.45–503.15] | 483.37 [475.60–566.22] |

| Headless app | 10 MB ASCII scrolling s | 10 MB colored cursor updates s |
|---|---:|---:|
| Ghostty 1.2.3 | 0.81 [0.77–0.85] | 0.52 [0.50–0.93] |
| Alacritty 0.13.2 | 0.49 [0.46–0.49] | 0.21 [0.20–0.26] |

The two 10 MB passes are a small vtebench-style matrix. The colored cursor workload updates fixed screen coordinates without scrolling.

## win7

| Terminal | Complete trials | Startup rendered / console ms | Burst rendered / console s | Idle CPU ms/5s | Burst CPU ms | Idle private / WS MiB | 10 tabs | After tab closure | After emitting 100k | After burst |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Voyager7 25df8c8 | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| Inbox conhost | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| ConEmu 230724 | 0/0 | — / — | — / — | — | — | — | — | — | — | — |

## win10

| Terminal | Complete trials | Startup rendered / console ms | Burst rendered / console s | Idle CPU ms/5s | Burst CPU ms | Idle private / WS MiB | 10 tabs | After tab closure | After emitting 100k | After burst |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Voyager7 25df8c8 | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| Inbox conhost | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| ConEmu 230724 | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| Windows Terminal 1.25.2733.0 portable | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| Alacritty 0.17.0 portable | 0/0 | — / — | — / — | — | — | — | — | — | — | — |
| WezTerm 20240203-110809-5046fc22 | 0/0 | — / — | — / — | — | — | — | — | — | — | — |

## Voyager7 RAM attribution

The [RAM breakdown](RAM.md) separates measured libghostty page residency, Fable's Win10 shell smoke census and source-derived renderer and font capacities. The smoke test recorded 102.92 MiB of committed private ranges at 110×30. It did not collect a matched working-set sample or competitor run.

For repetitive output at a 100 MB / 100,000-line limit, 99,971 retained rows compressed from 82.60 to 2.24 MiB. For a deterministic random Unicode and RGB fixture, the same number of retained rows compressed from 88.69 to 31.19 MiB. The random fixture's full-pass latency was 218.8–316.9 ms. The Windows port's `MEM_RESET` may lower working set but preserves the commit charge. No production memory changes were made.

## Verification and cleanup

- `cargo xtask build-vt`, lint, workspace tests, package and size passed through `nix develop -c`.
- Workspace tests reported 1,180 passed, zero failed and 14 ignored.
- The Voyager7 executable was 4,916,736 bytes against the 5,000,000-byte size budget. Its SHA-256 was `7561102365539703d2f329a6ff6f456132258e1cadf5844214902621c35be792`.
- Both Win7-targeted harness executables compiled with warnings treated as errors. All Python scripts passed syntax checks.
- All headless tests and Xvfb exited. The process audit found zero of 66 recorded Ghostty fixture PIDs and no live Linux probe script or Alacritty. No VM processes were started by Sol.
- See the [portable release manifest](README.md) for all four official download URLs and SHA-256 checksums.

The raw records were saved in `/home/sal/dev/Voyager7/build/fixes/sol-perf/`.
