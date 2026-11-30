# Terminal performance campaign

The Windows controller runs in the unlocked interactive session. It uses a controlled console client so the shell and workload stay the same across terminals. The client writes mixed UTF-8 source text converted to UTF-16 for `WriteConsoleW`. The Win7 pass removes SGR from the shared workload because the native host has no VT output mode. This pass emits 100,000 and 673,400 rows. The latter is 49,999,950 bytes in the original UTF-8 and SGR fixture.

The suite also emits the same 10 MB ASCII stream and 9,998,997-byte colored cursor-update sequence as the Linux reference. Win7 omits the cursor-update case, which needs VT. The Win7 mixed-output pass uses the original row count with SGR removed.

The controller reports the interval from launch to the console accepting a startup marker and the interval from beginning each write to the console accepting its final marker. When `PrintWindow` captures the terminal's surface, the controller also reports when a unique color block becomes visible. The two measurements have separate columns. A console can return from a write while there is still pending terminal work. Confirmed rendering is necessary for a direct throughput comparison. Input uses messages posted to the benchmark terminal's own PID-checked window. It measures synthetic input to the terminal client and to the visible response when supported. The controller does not use global synthetic input.

RAM samples report process private bytes and working set. The CSV includes process rows so the terminal and related hosts can be compared individually or as a group. The benchmark client is excluded. Summing working sets can double-count shared pages. One terminal app may allocate GPU resources in Windows or a driver outside its own process. The benchmark uses the observed app and console processes, not system-wide private bytes.

In the tab test nine independent copies of the fixture are opened, with samples at five and ten tabs. The nine additional clients then exit. Fresh-window split trials avoid mixing retained tab allocations into the split sample. Windows Terminal uses its portable executable's command list to assemble tabs and panes in a fresh window. The one-tab streaming case remains separate. Conhost and Alacritty have no native tabs. Voyager7's separate optional `--profile` pass uses its existing diagnostics to measure font and render allocations. The console workload after this pass is unchanged, but snapshot overhead can affect later timing samples.

## Run

Generate the host samples on a private Xvfb display. The harness starts and stops the display and both test applications.

```sh
python3 scripts/perf-terminal/host.py build/perf-host --repeats 3
python3 scripts/perf-terminal/host.py build/perf-host --repeats 3 --tabs-only
python3 scripts/perf-terminal/host.py build/perf-host-suite --repeats 3 --suite
```

Build a candidate from 25df8c8 before placing campaign commits on the worktree. The four portable release assets must be in the download directory with their original names. The preparation step checks all four SHA-256 digests against `windows.py`.

```sh
nix develop -c python3 scripts/perf-terminal/windows.py prepare \
  build/perf-stage build/perf-downloads dist/voyager7-0.0.0-win64.zip \
  --7z /absolute/path/to/7z
python3 scripts/perf-terminal/windows.py stage win7 build/perf-stage
python3 scripts/perf-terminal/windows.py measure win7
python3 scripts/perf-terminal/windows.py stage win10 build/perf-stage
python3 scripts/perf-terminal/windows.py measure win10
python3 scripts/perf-terminal/windows.py measure win10 --terminals voyager7 --first 4 --repeats 1 --profile
python3 scripts/perf-terminal/windows.py measure win10 --terminals wt --group 5
python3 scripts/perf-terminal/windows.py measure win10 --terminals wt --group 10
python3 scripts/perf-terminal/windows.py measure win10 --terminals voyager7 --layout
python3 scripts/perf-terminal/windows.py measure win10 --terminals conemu wezterm --ascii-only
python3 scripts/perf-terminal/windows.py measure win7 --terminals voyager7 conemu --nushell --repeats 1
python3 scripts/perf-terminal/summarize.py /home/sal/dev/Voyager7/build/fixes/sol-perf
python3 scripts/perf-terminal/windows.py clean win7
python3 scripts/perf-terminal/windows.py clean win10
```

The Windows 10 QXL guest exposed OpenGL too old for the default Alacritty and WezTerm startups. The campaign used the portable WezTerm release's Mesa OpenGL DLL beside both executables, with WezTerm's Software front end. It created a hardlink inside the staging folder to avoid storing another DLL copy.

The Win7 staged Voyager7 executable uses the release ZIP's sidecar hook. The driver verifies that the embedded compressed hook matches the sidecar byte-for-byte, then strips only the overlay from the staged executable. This keeps DLL loading inside the benchmark folder. In the initial redirected-profile pilot, the embedded hook could not find the Windows cache folder and Voyager7 fell back to scraping console cells.

The Windows driver expects the campaign's shared board, guest agent, VM locks and interactive account. It checks for both agents to mark the selected VM quiet, rejects a locked or logged-out desktop, locks the desktop during each trial and posts its own schedule entries. It uses an interactive scheduled task and closes it between trials. Staged files live under `C:\v7\sol-perf\`. The driver only launches the ZIP distribution of Windows Terminal with `.portable` present and the settings file beside that portable copy.

Fresh single-workload trials help isolate startup and history effects when the full sequence times out. Use `--history-only`, `--ascii-only` or `--burst-only`. The tables keep these trials separate. The Win7 Nushell demonstration uses the pre-existing fork at `C:\v7\nushell-fork\nu.exe` with `--no-config-file --no-history` and a private XDG config directory. Input goes into the verified descendant shell's console. Scroll posts and screenshots target only the benchmark window.

For the libghostty-vt probe, build the pinned terminal library with `cargo xtask build-vt`, then run the following on the host.

```sh
python3 scripts/perf-terminal/workload.py build/core-workload
base=build/out/x86_64-linux-gnu
cc -O2 -Wall -Wextra -Werror -I"$base/include" scripts/perf-terminal/core.c \
  -L"$base/lib" -Wl,-rpath,"$PWD/$base/lib" -lghostty-vt -o build/perf-core
build/perf-core 50000000 build/core-workload/history.bin build/core-workload/burst.bin
```

## Release sources

| Terminal | Release | Original SHA-256 |
|---|---|---|
| Windows Terminal | [1.25.2733.0 x64 unpackaged ZIP](https://github.com/microsoft/terminal/releases/tag/v1.25.2733.0) | `bf3ef2012f6c44d8340a4c58125acc9498d19b580f9890dc043cdf831852e796` |
| ConEmu | [230724 7-Zip portable pack](https://github.com/ConEmu/ConEmu/releases/tag/v23.07.24) | `2a9b98ebecaede62665ef427b05b3a5ccdac7bd3202414fc0f4c10825b4f4ea2` |
| Alacritty | [0.17.0 portable executable](https://github.com/alacritty/alacritty/releases/tag/v0.17.0) | `5ad70ddc5c2a2bfe84084a2c4c73558e9360914f035a902d7a69277be7249f1f` |
| WezTerm | [20240203-110809-5046fc22 portable ZIP](https://github.com/wezterm/wezterm/releases/tag/20240203-110809-5046fc22) | `57e5d03b585303d81e8b8e96d1230362852eb39aca92b3b29c7a42cfb82f9ac4` |

The Windows Terminal and Alacritty digests match the GitHub release API. WezTerm matches the project's published SHA-256 sidecar. ConEmu matches the official MD5 `04bdf9da25bc5712bc35787e01f90298` and the SHA-256 above records the downloaded bytes.
