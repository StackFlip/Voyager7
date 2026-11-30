# Voyager7

A terminal emulator for 64-bit Windows 7 and later, built in Rust on
[libghostty-vt](https://github.com/ghostty-org/ghostty) and Direct3D 11.

> **Status:** 1.0.0. Runs interactively on 64-bit Windows 7 SP1 (Hook + Scraper) and Windows 10
> 1809+ (ConPTY), with tabs, splits, Ghostty configuration and CLI actions, native Settings and
> Inspector windows, and a Windows installer. Current builds: 1,180 active workspace tests,
> `standalone-min` at 4,916,736 bytes (budget 5,000,000 bytes; see
> [docs/guides/size.md](docs/guides/size.md)), and `Voyager7-Setup.exe` at about 16.2 MB.
> Packages are unsigned, and source-code licensing is pending (see
> [Licensing and signing](#licensing-and-signing)).

## Goal

- Run on **64-bit Windows 7 SP1** (x64 only) without VxKex, Cygwin, or a system-wide shim.
- Use **libghostty-vt** as the VT engine and run natively on **Windows 10 1809+** via ConPTY
  from the same binary.
- Stay **small, fast, and standalone** in the mould of [File Pilot](docs/guides/filepilot.md):
  one executable, in-box system DLLs only, zero idle CPU, one instanced draw call per frame.
- Later: Linux (`wgpu`) and macOS ports.

## Getting started

Release packages are built with `cargo xtask package` into `dist/` (see
[docs/install.md](docs/install.md) for silent-install flags, sidecars, and `+version --full`):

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

- **Configuration, themes and CLI:** Ghostty configuration superset (`v7-*` extensions),
  821 built-in themes (`+list-themes`), native Settings editor, and Ghostty `+action` CLI
  including `+ssh` — [docs/configuration.md](docs/configuration.md).
- **Tabs and titles:** File Pilot-style GPU tab strip (native caption on Windows 10, native
  Aero caption on Windows 7), per-tab taskbar thumbnails, and manual tab/window/split titles —
  [docs/tabs-and-titles.md](docs/tabs-and-titles.md).
- **Shell profiles and drag-and-drop:** automatic detection of installed shells and WSL
  distributions, Windows Terminal JSON fragments, taskbar jump list, and shell-aware path
  quoting when dropping files — [docs/shell-profiles.md](docs/shell-profiles.md).
- **Splits:** horizontal and vertical splits with independent Backends, zoom, resize overlay,
  per-split search, and Ghostty key bindings — [docs/splits.md](docs/splits.md).
- **Quick terminal:** edge-docked drop-down terminal bound with `global:` hotkeys or
  `voyager7 +toggle-quick-terminal` — [docs/quick-terminal.md](docs/quick-terminal.md).
- **Keyboard selection, URLs and moving tabs:** `adjust_selection`, block selection, Mark mode
  (`Ctrl+Shift+M`), rich HTML/RTF clipboard copy, Ctrl+click links, and tab tear-off/drag —
  [docs/keyboard-selection-and-urls.md](docs/keyboard-selection-and-urls.md).
- **Kitty graphics:** inline, file, and shared-memory images, Unicode placeholders, and
  animation on bundled ConPTY and the Windows 7 Hook —
  [docs/kitty-graphics.md](docs/kitty-graphics.md).
- **Toasts, progress and notifications:** clipboard/reload tooltips, OSC 9;4 progress bars
  and taskbar progress, OSC 133 command-finish alerts, and configurable bell —
  [docs/notifications.md](docs/notifications.md).
- **80- and 132-column mode:** DECCOLM (`ESC[?40h`, `ESC[?3h`/`?3l`) window and console
  resizing on ConPTY and Windows 7 — [docs/column-modes.md](docs/column-modes.md).
- **Default terminal:** native default-terminal registration on Windows 10 22H2/11 and
  optional Explorer hook (`v7-defterm.dll`) on Windows 7–10 —
  [docs/default-terminal.md](docs/default-terminal.md).

## Documentation

Full index: [docs/README.md](docs/README.md). Vocabulary is fixed in [GLOSSARY.md](GLOSSARY.md).

- [Architecture](docs/architecture.md): the Windows console problem, Backend/VT/Renderer
  pipeline, layer choices, and engineering notes.
- [Design decisions](docs/design-decisions.md): why x64-only, `no_std`, cosmic-text, D3D11,
  sidecar fonts, and in-process hooks with a scraper fallback.
- [Roadmap](docs/roadmap.md): the nine completed steps, post-roadmap work, and open questions
  (antivirus coexistence with the Hook; end-to-end WSL verification).
- [Known limits and FAQ](docs/known-limits.md): Windows 7 limits, kitty graphics cursor
  caveat, APC Glyph Protocol status, unverified areas, and Plink notes.
- [Installing Voyager7](docs/install.md): Setup, portable ZIP, `standalone-min`, silent
  switches, sidecar fonts, `+version --full`, and forcing the Windows 7 Backend.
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

## Licensing and signing

<!-- TODO(owner): licence -->

Voyager7's original source code does not have a licence yet; the release distribution grants no
licence to it. Third-party notices for libghostty-vt, Ghostty data, ConPTY sidecars, Rust
crates, and bundled fonts are in [licenses/Distribution.txt](licenses/Distribution.txt) and
[licenses/README.md](licenses/README.md). Windows release packages are currently unsigned, so
SmartScreen may warn on first run.
