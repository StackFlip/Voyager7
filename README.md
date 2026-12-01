# Voyager7

A terminal emulator for 64-bit Windows 7 and later, built in Rust on
[libghostty-vt](https://github.com/ghostty-org/ghostty) and Direct3D 11.

**Download:** [**Voyager7-Setup.exe**](https://github.com/StackFlip/Voyager7/releases/latest/download/Voyager7-Setup.exe)
(64-bit Windows 7 SP1 and later, about 16 MB) ·
[All releases](https://github.com/StackFlip/Voyager7/releases) ·
[Install guide](https://voyager7.stackflip.dev/download.html) ·
[Docs](https://voyager7.stackflip.dev/)

> **Status:** 1.0.0. Runs interactively on 64-bit Windows 7 SP1 (Hook + Scraper) and Windows 10
> 1809+ (ConPTY), with tabs, splits, Ghostty configuration and CLI actions, native Settings and
> Inspector windows, and a Windows installer. `standalone-min` stays under the 5,000,000-byte
> budget, checked in CI on the shipped file (see [docs/guides/size.md](docs/guides/size.md)),
> and `Voyager7-Setup.exe` is about 16.2 MB. Packages are unsigned; see
> [Licensing and signing](#licensing-and-signing).

## Goal

- Run on **64-bit Windows 7 SP1** (x64 only) without VxKex, Cygwin, or a system-wide shim.
- Use **libghostty-vt** as the VT engine and run natively on **Windows 10 1809+** via ConPTY
  from the same binary.
- Be noticeably better than ConEmu on Windows 7: faster output and correct modern VT
  programs. Nushell on Windows 7 scrolls, rewraps and keeps a usable prompt in Voyager7; in
  ConEmu 230724 its viewport jumps and its output stalls (see [Performance](#performance)).
- Be **100% compatible with Ghostty** on Windows. Every Ghostty config loads without errors
  today; [docs/ghostty-compatibility.md](docs/ghostty-compatibility.md) tracks the rest.
- Stay **small, fast, and standalone** in the mould of [File Pilot](docs/guides/filepilot.md):
  one executable, in-box system DLLs only, zero idle CPU, one instanced draw call per frame.
- Later: Linux (`wgpu`) and macOS ports.

## Getting started

For step-by-step setup, download
[**Voyager7-Setup.exe**](https://github.com/StackFlip/Voyager7/releases/latest/download/Voyager7-Setup.exe)
and see [docs/download.md](docs/download.md). Release packages can also be built from source with
`cargo xtask package` into `dist/` (see [docs/install.md](docs/install.md) for silent-install
flags, sidecars, and `+version --full`):

- **Installer (`Voyager7-Setup.exe`):** per-user install to `%LOCALAPPDATA%\Programs\Voyager7`
  with optional sidecar fonts (Cascadia Mono, Noto Color/Mono Emoji, Symbols Nerd Font 3.4.0,
  ANAKRON 8x12), Start menu shortcut, user `PATH`, Explorer "Open in Voyager7" menu, and
  bundled ConPTY on Windows 10 1809+.
- **Portable (`voyager7-<version>-win64.zip`):** extract and run `voyager7.exe`. Keep
  `voyager7.com` beside it for synchronous CLI output in cmd and PowerShell, along with the
  optional `fonts/` folder and license notices.
- **Bare executable (`voyager7-<version>-win64-standalone-min.exe`):** no bundled fonts or
  ConPTY; falls back to Consolas and installed system fonts.

On first run, Voyager7 creates a commented config template at `%APPDATA%\Voyager7\config`
(it also reads `config.ghostty` if present). Press `Ctrl+,` for the Settings window,
`Ctrl+Shift+P` for the Command Palette, or run `voyager7 +version` and
`voyager7 +show-config --default --docs` from a shell.

## Features

- **[Configuration, themes and CLI](docs/configuration.md):** Ghostty configuration superset
  (`v7-*` extensions), 822 built-in themes (`+list-themes`), native Settings editor, and
  Ghostty `+action` CLI including `+ssh`.
- **[Tabs and titles](docs/tabs-and-titles.md):** File Pilot-style GPU tab strip (native
  caption on Windows 10, native Aero caption on Windows 7), per-tab taskbar thumbnails, and
  manual tab/window/split titles.
- **[Shell profiles and drag-and-drop](docs/shell-profiles.md):** automatic detection of
  installed shells and WSL distributions, Windows Terminal JSON fragments, taskbar jump list,
  and shell-aware path quoting when dropping files.
- **[Splits](docs/splits.md):** horizontal and vertical splits with independent Backends,
  zoom, resize overlay, per-split search, and Ghostty key bindings.
- **[Quick terminal](docs/quick-terminal.md):** edge-docked drop-down terminal bound with
  `global:` hotkeys or `voyager7 +toggle-quick-terminal`.
- **[Keyboard selection, URLs and moving tabs](docs/keyboard-selection-and-urls.md):**
  `adjust_selection`, block selection, Mark mode (`Ctrl+Shift+M`), rich HTML/RTF clipboard
  copy, Ctrl+click links, and tab tear-off/drag.
- **[Kitty graphics](docs/kitty-graphics.md):** inline, file, and shared-memory images,
  Unicode placeholders, and animation on bundled ConPTY and the Windows 7 Hook.
- **[Right-to-left text and complex scripts](docs/adr/0007-paragraph-bidi-policy.md):**
  per-row implicit BiDi reordering (UAX #9) with logical cursor and selection mapping, Arabic
  joining and shaping across cells, combining marks, and per-cluster fallback fonts (`v7-bidi`,
  `v7-bidi-base`). Levels resolve per row rather than across wrapped paragraphs, BiDi escape
  sequences are not implemented yet, and mixed Arabic/Latin paragraphs stay left-to-right under
  `auto` ([known limits in ADR 0007](docs/adr/0007-paragraph-bidi-policy.md#consequences)).
- **[Toasts, progress and notifications](docs/notifications.md):** clipboard/reload tooltips,
  OSC 9;4 progress bars and taskbar progress, OSC 133 command-finish alerts, and configurable
  bell.
- **[80- and 132-column mode](docs/column-modes.md):** DECCOLM (`ESC[?40h`, `ESC[?3h`/`?3l`)
  window and console resizing on ConPTY and Windows 7.
- **[Default terminal](docs/default-terminal.md):** native default-terminal registration on
  Windows 10 22H2/11 and optional Explorer hook (`v7-defterm.dll`) on Windows 7 to 10.

## Performance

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
[build notes](scripts/perf-terminal/RESULTS.md).

## Ghostty compatibility

Every Ghostty config file loads; keys Voyager7 does not apply yet produce a warning, never an
error. On Windows today: 111 of 171 applicable config keys (65%), 69 of 83 keybind actions (83%)
and all 19 CLI `+actions` (100%). The full table and the plan to reach 100% are in
[docs/ghostty-compatibility.md](docs/ghostty-compatibility.md).

## Documentation

The documentation site is <https://voyager7.stackflip.dev>, built from `docs/`. Full index:
[docs/README.md](docs/README.md). Vocabulary is fixed in [GLOSSARY.md](GLOSSARY.md).

- [Architecture](docs/architecture.md): the Windows console problem, Backend/VT/Renderer
  pipeline, layer choices, and engineering notes.
- [Design decisions](docs/design-decisions.md): why x64-only, `no_std`, cosmic-text, D3D11,
  sidecar fonts, and in-process hooks with a scraper fallback.
- [Roadmap](docs/roadmap.md): the nine completed steps, post-roadmap work, and open questions
  (antivirus coexistence with the Hook; end-to-end WSL verification).
- [Known limits and FAQ](docs/known-limits.md): Windows 7 limits, kitty graphics cursor
  caveat, APC Glyph Protocol status, unverified areas, and Plink notes.
- [Download and install](docs/download.md): quick Windows download and setup guide;
  see [Installer flags and packaging](docs/install.md) for Setup, portable ZIP,
  `standalone-min`, silent switches, sidecar fonts, `+version --full`, and forcing the
  Windows 7 Backend.
- [Configuration and CLI](docs/configuration.md): config files, `window-theme`, `theme`,
  Settings editor, all `v7-*` keys, and `+action` CLI commands.
- [References and prior art](docs/references.md): Microsoft console documentation and prior
  art read for design lessons.
- [Architecture decision records](docs/adr/): ADRs 0001 to 0021.
- [Guides](docs/guides/): [STYLE.md](docs/guides/STYLE.md),
  [testing.md](docs/guides/testing.md), [dependencies.md](docs/guides/dependencies.md),
  [terminal-rendering.md](docs/guides/terminal-rendering.md), [size.md](docs/guides/size.md),
  [memory.md](docs/guides/memory.md), [emoji-sidecars.md](docs/guides/emoji-sidecars.md),
  [filepilot.md](docs/guides/filepilot.md), [references.md](docs/guides/references.md), and
  [test-results.md](docs/guides/test-results.md).

## Acknowledgements

Thanks to [cosmic-text](https://github.com/pop-os/cosmic-text), which serves as Voyager7's
`no_std` Text Engine on every platform, including Windows 7. It gives Voyager7 OpenType shaping
through HarfRust (including Arabic joining and complex-script shaping), glyph and color-emoji
rasterization through swash, and font database and fallback handling over our loaded fonts.

Voyager7 is also built on [Ghostty](https://github.com/ghostty-org/ghostty): `libghostty-vt`
is the VT engine, and Ghostty defines the configuration, theme, and `+action` CLI model.

## Licensing and signing

Voyager7's own code is MIT-licensed; see [LICENSE](LICENSE). Bundled components (libghostty-vt,
Ghostty data, ConPTY sidecars, Rust crates, and sidecar fonts) keep their own licences; see
[licenses/](licenses/) ([Distribution.txt](licenses/Distribution.txt),
[README.md](licenses/README.md)) and the `NOTICE` file shipped with release packages (the standalone executable prints the same
texts with `voyager7 +show-licenses`). Windows
release packages are unsigned, so SmartScreen may warn on first run.
