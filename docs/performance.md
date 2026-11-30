# Performance

Measured on the Windows 7 and Windows 10 test VMs, which have no GPU (Direct3D 11 runs on WARP
and on the Microsoft Basic Render Driver). Up to three runs each, medians. Times are for printing
50 MB of text; memory is working set.

| | Voyager7 | conhost | Windows Terminal | ConEmu | Alacritty | WezTerm |
|---|---:|---:|---:|---:|---:|---:|
| Windows 7, 50 MB | **8.6 s** | 54.8 s | (no Win7) | did not finish | (no Win7) | (no Win7) |
| Windows 10, 50 MB | 12.9 to 16.6 s | 27.8 s | **8.0 s** | did not finish | 43.4 s | did not finish |
| Windows 10, 1 tab | 73 MiB | 17 MiB | 75 MiB | 47 MiB | 65 MiB | 82 MiB |
| Windows 10, 10 tabs | **174 MiB** | n/a | 223 MiB | 317 MiB | n/a | 175 MiB |

In these runs Voyager7 printed 50 MB in about 13 to 17 s on Windows 10, where Alacritty took
43 s and WezTerm did not finish, at similar or lower memory than WezTerm (73 vs 82 MiB for one
tab, 174 vs 175 MiB for ten). Unlike both, it also runs on Windows 7.

Versions: ConEmu 230724, Windows Terminal 1.25.2733.0, Alacritty 0.17.0, WezTerm 20240203.
Results on real GPUs will differ. Method, raw numbers and the Nushell comparison:
[build notes](https://github.com/StackFlip/Voyager7/blob/main/scripts/perf-terminal/RESULTS.md).

Executable size and VT throughput budgets are in [Executable size](guides/size.md), and idle
memory in [Memory](guides/memory.md).
