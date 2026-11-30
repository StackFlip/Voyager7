# Terminal performance results

Voyager7 was built from `25df8c8` with cosmic-text 0.19.0 and the pinned patched libghostty-vt. The terminal process and console hosts ran in dedicated windows while Fable and Neon had marked both guests quiet. The baseline includes the Win7 hook when the matching DLL is loaded from the portable folder. In the initial scraper-only runs, the working copy's redirected profile prevented the bundled hook from finding its Windows cache folder. Voyager7's scraper-only burst was 14.1 s [14.0–15.4] and it used 100.1 MiB private commit after emitting 100k rows. The active-hook results below supersede that pilot for the main comparison.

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

## Windows method

- Win7 Ultimate SP1, 6.1.7601.24544, used D3D11 WARP at feature level 11_0. Win10 Pro 22H2, 10.0.19045.6456, used the D3D11 hardware API on the Microsoft Basic Render Driver software rasterizer at feature level 11_1. Win10 Voyager7 used bundled OpenConsole 1.25.2609.30003. WezTerm and Alacritty used the official WezTerm archive's software OpenGL library on Win10.
- Startup is from process launch to the controlled prompt. The renderer timer waits for the owned window's matching color marker in a capture. The console timer stops on the return from the fixture's marker write. Console acceptance can precede rendering. The posted-key timer includes harness polling and time until capture.
- The generated stream has 100,000 history rows followed by a 49,999,950-byte source fixture for the burst. Windows uses UTF-16 `WriteConsoleW`. Win7 uses the same row count with SGR removed, because its inbox console lacks VT mode. The colored cursor workload is Win10-only. `After emitting 100k` reports a process sample and provides no guarantee that the active viewport retained all 100k rows.
- Memory is Private Bytes and Working Set in MiB for the terminal family. The rollup includes only known terminal and console process images and excludes the controlled client. It filters unrelated process IDs from one earlier ConEmu sample that had a recycled ancestor PID. Summing working sets can count shared pages more than once. The test requested 100×30 where the terminal accepted it. Native/default geometries differed, and each emulator's accepted history settings determined the actual retained content. Tabs and two-pane trials used independent console clients. The after-close sample was at 1.6 s.
- An em dash indicates no verified sample. Values are median [min–max]. A suffix records the valid count wherever fewer than three samples completed. The full sequence can fail after earlier stages have collected valid samples. Fresh workload trials have separate rows. Host I/O pressure and guest timings varied widely, especially on Win10. Full-sequence deadlines were 42 s for history, 85 s for the burst and 15 s for the supplementary workloads. The fresh one-tab deadlines were 105 s for history, 128 s for the burst and 50 s for ASCII. The main matrix was serialized. Some later follow-ups ran while Sol tested the other VM. Throughput figures describe these guests and renderer paths. The Linux reference uses separate processes and a different platform.

## Win7

| Terminal | Full sequence completed | Startup rendered / console ms | Burst rendered / console s | Idle CPU ms/5s | Burst CPU ms | Idle private / WS MiB | 5 tabs | 10 tabs | Two panes | After tab closure | After emitting 100k | After burst |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Voyager7 25df8c8 | 3/3 | — / 394.4 [301.8–529.0] | 8.6 [8.5–8.9] / 8.6 [8.5–8.8] | 0.0 [0.0–0.0] | 8703.1 [8312.5–9421.9] | 98.9 [98.8–98.9] / 71.5 [71.5–71.8] | 216.5 [216.0–216.5] / 133.3 [133.0–134.7] | 364.8 [364.0–367.4] / 211.1 [211.0–215.3] | 142.5 [142.5–142.6] / 98.1 [98.0–98.1] | 97.8 [97.3–99.4] / 70.5 [70.3–70.7] | 183.9 [182.4–184.7] / 155.7 [155.7–156.5] | 183.9 [182.4–184.9] / 158.9 [158.9–160.0] |
| Inbox conhost | 1/3 | 100.0 [69.7–123.3] / 73.3 [47.6–108.2] | 54.8 [54.8–54.8] (n=1) / 54.8 [54.8–54.8] (n=1) | 0.0 [0.0–0.0] | 22546.9 [22546.9–22546.9] (n=1) | 1.7 [1.7–1.7] / 5.4 [5.4–5.5] | — | — | — | — | 2.0 [2.0–2.0] / 5.5 [5.5–5.6] | 2.2 [2.2–2.2] (n=1) / 5.7 [5.7–5.7] (n=1) |
| ConEmu 230724 | 0/3 | — / 449.7 [193.7–868.9] | — / — | 0.0 [0.0–0.0] | — | 17.0 [16.9–17.0] / 31.5 [31.4–31.5] | 70.3 [70.2–70.3] / 111.8 [111.7–111.8] | 137.0 [136.9–137.0] / 212.1 [211.7–212.3] | 23.9 [23.8–24.2] / 45.3 [45.3–46.3] | 17.8 [17.7–18.8] / 32.5 [32.4–32.6] | 18.0 [18.0–18.0] (n=1) / 32.8 [32.8–32.8] (n=1) | — |

| Terminal | 10 MB ASCII rendered / console s | 10 MB cursor rendered / console s | Posted key to frame ms | Scroll hid burst marker | Window width changed |
|---|---:|---:|---:|---:|---:|
| Voyager7 25df8c8 | 1.7 [1.7–1.8] / 1.7 [1.6–1.8] | — / — | 27.7 [27.7–28.7] | 3/3 | 3/3 |
| Inbox conhost | 4.9 [4.9–4.9] (n=1) / 4.9 [4.9–4.9] (n=1) | — / — | 30.7 [30.7–30.7] (n=1) | 1/1 | 0/1 |
| ConEmu 230724 | — / — | — / — | — | — | — |

### history-only trials from a fresh one-tab window

| Terminal | Completed / attempted | Rendered / console s | CPU ms | Private / WS after workload MiB |
|---|---:|---:|---:|---:|
| ConEmu 230724 | 3/3 | 75.7 [37.8–100.4] / 75.7 [37.8–100.3] | 52156.2 [20171.9–91328.1] | 17.5 [17.3–17.5] / 32.1 [32.0–32.2] |

## Win10

| Terminal | Full sequence completed | Startup rendered / console ms | Burst rendered / console s | Idle CPU ms/5s | Burst CPU ms | Idle private / WS MiB | 5 tabs | 10 tabs | Two panes | After tab closure | After emitting 100k | After burst |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Voyager7 25df8c8 | 1/3 | 549.7 [468.6–676.0] / 448.1 [379.4–648.5] | 12.9 [12.9–12.9] (n=1) / 12.8 [12.8–12.8] (n=1) | 0.0 [0.0–15.6] | 14453.1 [14453.1–14453.1] (n=1) | 76.6 [76.5–76.8] / 72.8 [72.8–73.2] | 113.2 [110.7–113.8] / 128.9 [125.8–128.9] | 136.2 [128.1–136.4] / 173.6 [167.5–173.9] | 111.9 [107.6–112.0] / 109.2 [105.1–109.2] | 104.3 [102.0–108.6] / 101.6 [100.4–104.9] | 163.9 [163.6–186.1] / 161.3 [161.2–182.5] | 160.5 [160.5–160.5] (n=1) / 160.0 [160.0–160.0] (n=1) |
| Inbox conhost | 3/3 | 260.9 [244.9–265.1] / 211.0 [187.2–220.3] | 27.8 [26.0–28.6] / 27.7 [25.9–28.6] | 0.0 [0.0–0.0] | 27078.1 [23687.5–27890.6] | 6.9 [6.9–6.9] / 16.7 [16.7–16.8] | — | — | — | — | 8.2 [8.2–8.2] / 17.9 [17.9–18.0] | 8.3 [8.3–8.3] / 17.9 [17.9–18.1] |
| ConEmu 230724 | — | — / 1636.1 [1498.1–2759.6] | — / — | 0.0 [0.0–0.0] | — | 23.6 [23.6–23.6] / 47.4 [47.4–47.4] | 103.5 [103.4–103.6] / 167.2 [165.7–167.3] | 203.2 [203.1–203.2] / 316.6 [315.5–316.9] | 36.0 [35.8–36.0] / 69.0 [68.9–69.0] | 24.4 [24.2–24.6] / 48.0 [46.5–48.0] | — | — |
| Windows Terminal 1.25.2733.0 portable | 3/3 | 1245.0 [1160.1–1359.1] / 1168.9 [968.8–1294.9] | 8.0 [2.5–23.9] / 7.9 [2.3–23.7] | 171.9 [156.2–203.1] | 7421.9 [4015.6–22375.0] | 18.7 [18.3–18.9] / 75.3 [72.8–77.0] | 46.1 [46.1–46.1] / 141.9 [141.9–142.0] | 80.1 [80.0–80.3] / 223.2 [221.0–224.6] | 24.7 [24.6–24.7] / 83.7 [81.9–83.7] | 30.1 [29.9–30.2] / 79.2 [79.0–79.5] | 37.5 [37.1–37.9] / 94.1 [91.7–96.4] | 37.3 [37.0–37.8] / 94.1 [91.7–96.3] |
| Alacritty 0.17.0 portable | 1/3 | 1026.0 [973.1–1087.6] / 983.2 [890.0–1012.6] | 43.4 [30.3–56.5] (n=2) / 43.3 [30.2–56.4] (n=2) | 0.0 [0.0–0.0] | 42906.2 [29796.9–56015.6] (n=2) | 39.0 [39.0–39.2] / 65.1 [65.0–66.0] | — | — | — | — | 287.5 [287.4–287.8] / 309.6 [309.3–310.2] | 287.6 [287.5–287.7] (n=2) / 309.9 [309.6–310.2] (n=2) |
| WezTerm 20240203-110809-5046fc22 | 0/1 | 1642.4 [1564.2–1702.6] / 884.9 [880.7–934.9] | — / — | 0.0 [0.0–0.0] | — | 53.5 [53.4–53.5] / 81.6 [81.4–81.7] | 121.8 [121.5–122.2] / 125.4 [125.3–125.5] | 204.1 [203.8–204.1] / 175.4 [175.1–175.4] | 73.2 [73.1–73.2] / 95.2 [95.1–95.6] | 58.0 [57.7–58.1] / 87.1 [87.1–87.2] | — | — |

| Terminal | 10 MB ASCII rendered / console s | 10 MB cursor rendered / console s | Posted key to frame ms | Scroll hid burst marker | Window width changed |
|---|---:|---:|---:|---:|---:|
| Voyager7 25df8c8 | 2.4 [2.4–2.4] (n=1) / 2.4 [2.4–2.4] (n=1) | 2.4 [2.4–2.4] (n=1) / 2.3 [2.3–2.3] (n=1) | 61.7 [61.7–61.7] (n=1) | 1/1 | 1/1 |
| Inbox conhost | 2.9 [2.9–3.5] / 2.8 [2.8–3.4] | 4.4 [3.8–5.9] / 4.4 [3.8–5.8] | 76.9 [59.5–91.4] | 3/3 | 3/3 |
| ConEmu 230724 | — / — | — / — | — | — | — |
| Windows Terminal 1.25.2733.0 portable | 1.3 [0.4–4.3] / 1.2 [0.3–4.1] | 1.4 [0.4–5.1] / 1.3 [0.3–5.0] | — | 3/3 | 3/3 |
| Alacritty 0.17.0 portable | 10.8 [8.5–13.1] (n=2) / 10.7 [8.4–13.0] (n=2) | 7.6 [7.6–7.6] (n=1) / 7.6 [7.6–7.6] (n=1) | 93.1 [93.1–93.1] (n=1) | 2/2 | 2/2 |
| WezTerm 20240203-110809-5046fc22 | — / — | — / — | — | — | — |

### history-only trials from a fresh one-tab window

| Terminal | Completed / attempted | Rendered / console s | CPU ms | Private / WS after workload MiB |
|---|---:|---:|---:|---:|
| ConEmu 230724 | 0/1 | — / — | — | — |
| WezTerm 20240203-110809-5046fc22 | 3/3 | 16.4 [16.1–21.1] / 16.0 [15.7–20.9] | 30796.9 [30062.5–40281.2] | 112.5 [112.1–112.5] / 154.6 [154.0–154.7] |

### burst-only trials from a fresh one-tab window

| Terminal | Completed / attempted | Rendered / console s | CPU ms | Private / WS after workload MiB |
|---|---:|---:|---:|---:|
| Voyager7 25df8c8 | 3/3 | — / 16.6 [16.5–19.6] | 20625.0 [19968.8–24328.1] | 159.5 [159.4–159.5] / 155.3 [155.3–155.4] |
| ConEmu 230724 | 0/1 | — / — | — | — |
| WezTerm 20240203-110809-5046fc22 | 0/1 | — / — | — | — |

### ascii-only trials from a fresh one-tab window

| Terminal | Completed / attempted | Rendered / console s | CPU ms | Private / WS after workload MiB |
|---|---:|---:|---:|---:|
| Voyager7 25df8c8 | 3/3 | — / 2.6 [2.3–2.8] | — | 162.9 [162.9–163.2] / 158.3 [158.2–158.3] |
| ConEmu 230724 | 0/3 | — / — | — | — |
| WezTerm 20240203-110809-5046fc22 | 1/3 | 45.7 [45.7–45.7] (n=1) / 45.6 [45.6–45.6] (n=1) | — | 83.3 [83.3–83.3] (n=1) / 124.8 [124.8–124.8] (n=1) |

## Prototype A/B

| Variant | Stage | Stock private / WS MiB | Candidate private / WS MiB | Paired private saving MiB |
|---|---|---:|---:|---:|
| Win10 lazy readback | idle | 76.7 [76.6–76.7] / 70.9 [70.9–70.9] | 74.7 [74.4–74.8] / 70.9 [70.9–71.0] | 2.07 [1.82–2.34] |
| Win10 lazy readback | split2 | 111.7 [111.7–111.8] / 107.4 [81.6–107.5] | 109.7 [109.7–109.7] / 107.3 [107.3–107.4] | 2.03 [2.00–2.11] |
| Win7 scraper buffers (hook active) | idle | 98.9 [98.9–98.9] / 71.7 [71.7–71.7] | 83.5 [83.4–83.5] / 71.7 [71.6–71.7] | 15.44 [15.43–15.52] |
| Win7 scraper buffers (hook active) | tabs5 | 220.0 [217.5–220.8] / 138.3 [134.3–138.4] | 139.0 [137.6–139.1] / 133.1 [131.6–134.0] | 81.05 [79.98–81.76] |
| Win7 scraper buffers (hook active) | tabs10 | 368.1 [364.2–368.6] / 215.5 [211.5–216.4] | 209.4 [209.4–213.8] / 211.5 [210.6–215.2] | 154.82 [154.34–159.20] |
| Win7 scraper buffers (hook active) | tabs_closed | 101.3 [98.9–103.1] / 71.6 [71.0–75.0] | 83.2 [83.2–84.6] / 70.6 [70.3–71.0] | 18.16 [15.70–18.54] |
| Win7 scraper buffers (scraper-only fallback) | idle | 98.5 [98.4–98.7] / 71.9 [71.7–72.1] | 82.9 [82.9–82.9] / 71.9 [71.8–71.9] | 15.56 [15.52–15.78] |
| Win7 scraper buffers (scraper-only fallback) | tabs5 | 213.9 [213.5–214.9] / 135.8 [135.0–136.8] | 137.2 [135.2–137.4] / 136.2 [135.7–136.3] | 77.49 [76.27–78.66] |
| Win7 scraper buffers (scraper-only fallback) | tabs10 | 359.4 [358.2–359.5] / 213.6 [212.7–213.9] | 203.2 [203.0–204.6] / 213.2 [213.2–215.8] | 155.05 [154.77–156.57] |
| Win7 scraper buffers (scraper-only fallback) | tabs_closed | 98.9 [98.5–99.6] / 71.1 [70.9–71.4] | 83.7 [82.9–84.3] / 70.8 [70.5–71.2] | 14.75 [14.64–16.73] |
## Modern VT programs on Windows 7: ConEmu vs Voyager7

Both terminals ran the installed Nushell 0.113.2 Windows 7 fork with `--no-config-file --no-history` in a private environment. At 920×644, Voyager7 displayed the last row of the 300-entry System32 listing and wheel-up exposed earlier rows. It completed `help commands` by the 21 s capture. Narrowing the window rewrapped the old table. A new command and clean prompt appeared at 760×470.

ConEmu 230724 started Nushell and rendered colored text. Its viewport jumped to a screen showing only the prompt after the listing. Wheel-up exposed a few rows near the start. The help table was still printing at the matching resize. Lines broke across columns and the next marker was absent at capture time. The pair verifies the scroll and prompt symptoms in these runs. The Voyager7 sidecar setup, the earlier scraper-only output and the paired screenshots are recorded in the campaign evidence.

## Voyager7 RAM attribution

The [RAM breakdown](RAM.md) includes paired Win7 scraper and Win10 readback trials, per-stage Windows process samples and the pinned libghostty page experiment. The standalone shell smoke case recorded 102.92 MiB of committed private ranges at 110×30.

For repetitive output at a 100 MB / 100,000-line limit, 99,971 retained rows compressed from 82.60 to 2.24 MiB. For a deterministic random Unicode and RGB fixture, the same number of retained rows compressed from 88.69 to 31.19 MiB. The random fixture's full-pass latency was 218.8–316.9 ms. The Windows port's `MEM_RESET` may lower working set while preserving the commit charge.

## Verification and cleanup

- `cargo xtask build-vt`, lint, workspace tests, package and size passed through `nix develop -c`.
- Workspace tests reported 1,180 passed, zero failed and 14 ignored.
- The size gate reported a 4,916,736-byte PE against the 5,000,000-byte budget. The packaged executable including the hook overlay was 4,981,503 bytes with SHA-256 `7561102365539703d2f329a6ff6f456132258e1cadf5844214902621c35be792`.
- Both Win7-targeted harness executables compiled with warnings treated as errors. All Python scripts passed syntax checks.
- All headless tests and Xvfb exited. The process audit found zero of 66 recorded Ghostty fixture PIDs and no live Linux probe script or Alacritty.
- Both VM audits passed and removed the benchmark folder and task. They verified 683 recorded identities on Win7 and 544 on Win10. One orphaned Win10 ConEmu helper from the earliest pilot was ended after its PID, full executable path, parent and benchmark command line matched on one CSV row. Fable's old Win7 dialogs were left alone. Targeted CSV queries found no matching remaining shell or crash reporter process to end.
- The [portable release manifest](README.md) records all four official download URLs and SHA-256 checksums.

The raw records were saved in `/home/sal/dev/Voyager7/build/fixes/sol-perf/`.
