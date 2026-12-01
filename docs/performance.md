# Performance

Measured on pre-release build `25df8c8` in the GPU-less Windows 7 and Windows 10 test VMs
(Direct3D 11 on WARP on Windows 7 and on Microsoft Basic Render Driver on Windows 10; Alacritty
and WezTerm used software OpenGL from WezTerm's official archive). Burst times use the 50 MB
source fixture (49,999,950 UTF-8 bytes, 673,400 rows; SGR stripped to 43,265,950 bytes on
Windows 7 before UTF-16 `WriteConsoleW`). Values are medians across valid runs (`n` shown when
fewer than 3). Memory is summed working set across the terminal and its console host processes,
which can double-count shared pages (idle private bytes for Voyager7 on Windows 10: 76.6 MiB for
1 tab, 136.2 MiB for 10 tabs).

| | Voyager7 | conhost | Windows Terminal | ConEmu | Alacritty | WezTerm |
|---|---:|---:|---:|---:|---:|---:|
| Win7, 50 MB source (rendered) | **8.6 s** (n=3) | 54.8 s (n=1) | (no Win7) | no verified result | (no Win7) | (no Win7) |
| Win10, 50 MB source (rendered) | 12.9 s (n=1) | 27.8 s (n=3) | **8.0 s** (n=3, 2.5 to 23.9 s) | no verified result | 43.4 s (n=2, 30.3 to 56.5 s) | no verified result |
| Win10, 50 MB source (fresh burst-only, console acceptance) | 16.6 s (n=3, 16.5 to 19.6 s) | not run | not run | no verified result (0/1) | not run | no verified result (0/1) |
| Win10, 1 tab (summed WS) | 73 MiB | 17 MiB | 75 MiB | 47 MiB | 65 MiB | 82 MiB |
| Win10, 10 tabs (summed WS) | **174 MiB** | n/a | 223 MiB | 317 MiB | n/a | 175 MiB |

On Windows 7 (active-hook baseline), Voyager7 rendered the 50 MB source fixture in 8.6 s across
three runs, while inbox conhost took 54.8 s in its one verified run and ConEmu had no verified
burst result within the test deadlines. On Windows 10, Voyager7 rendered the burst in 12.9 s in
its one completed full-sequence run (console acceptance 12.8 s), and in three separate fresh
burst-only trials accepted the fixture in a median 16.6 s (16.5 to 19.6 s, no verified rendered
frame). In the same Windows 10 VM, Alacritty (on software OpenGL) rendered the burst in 43.4 s
across two runs, while ConEmu and WezTerm (also on software OpenGL) had no verified burst result
within the test deadlines (ConEmu had no eligible full-sequence sample, WezTerm failed earlier in
its sole full-sequence attempt, and neither finished a fresh burst-only trial). For idle memory on
Windows 10, Voyager7 had lower summed working set than WezTerm at 1 tab (73 vs 82 MiB, though
higher private bytes at 76.6 vs 53.5 MiB) and similar summed working set at 10 tabs (174 vs 175
MiB, with lower private bytes at 136.2 vs 204.1 MiB). Unlike Alacritty and WezTerm, Voyager7 also
runs on Windows 7.

Versions: Voyager7 `25df8c8` (bundled OpenConsole 1.25.2609.30003 on Windows 10), ConEmu 230724,
Windows Terminal 1.25.2733.0, Alacritty 0.17.0, WezTerm 20240203. Results on real GPUs will
differ. Method, raw numbers and the Nushell comparison:
[build notes](https://github.com/StackFlip/Voyager7/blob/main/scripts/perf-terminal/RESULTS.md).

## Memory changes since these measurements

The tables above were measured on pre-release build `25df8c8`. Two memory reductions shipped in
1.0.0 after that and were measured on the same VMs:

- Windows 7: each tab's console agent starts with small output buffers (they still grow to
  8 MiB when needed). Private bytes per tab agent fell from 25.5 to 10.0 MiB, and the whole
  process family with 10 tabs fell from 369 to 207 MiB.
- Windows 10: the GPU readback copy is created only when something reads the screen back. Private
  bytes for one 920x614 window fell from 75.0 to 72.6 MiB (108.7 to 105.9 MiB with a split).
  Working set did not change.

Executable size and VT throughput budgets are in [Executable size](guides/size.md), and idle
memory in [Memory](guides/memory.md).
