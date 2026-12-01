# Changelog

All notable changes to Voyager7 are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.0] - 2026-12-01

The first public release: a terminal emulator for 64-bit Windows 7 SP1 and later, built in Rust
on libghostty-vt and Direct3D 11. Documentation: https://voyager7.stackflip.dev

### Added

- One executable for Windows 7 SP1 (Hook and Scraper Backend) and Windows 10 1809+ (ConPTY),
  using in-box system DLLs only.
- Three packages: `Voyager7-Setup.exe` (per-user install with optional sidecar fonts, Start
  menu shortcut, user `PATH` and Explorer "Open in Voyager7"), the portable
  `voyager7-1.0.0-win64.zip`, and `voyager7-1.0.0-win64-standalone-min.exe` (under 5,000,000
  bytes). `SHA256SUMS` lists their hashes.
- Ghostty configuration superset with `v7-*` extensions, 822 built-in themes, native Settings
  and Inspector windows, and the Ghostty `+action` CLI, including `+ssh`.
- Tabs with a GPU tab strip and per-tab taskbar thumbnails, splits with independent Backends,
  and a quick terminal on `global:` hotkeys.
- Shell profiles for detected shells and WSL distributions, Windows Terminal JSON fragments, a
  taskbar jump list, and shell-aware quoting for dropped files.
- Keyboard selection, Mark mode, block selection, rich HTML and RTF copy, and Ctrl+click links.
- Kitty graphics (inline, file and shared-memory images, Unicode placeholders, animation) and
  the kitty keyboard protocol.
- Right-to-left text and complex scripts: per-row implicit BiDi, Arabic joining and shaping,
  combining marks, and per-cluster fallback fonts.
- Toasts, OSC 9;4 progress with taskbar progress, OSC 133 command-finish alerts, and a
  configurable bell.
- 80- and 132-column mode (DECCOLM) on ConPTY and on Windows 7.
- Default terminal registration on Windows 10 22H2 and 11, and an optional Explorer hook
  (`v7-defterm.dll`) on Windows 7 to 10.
- Performance on the GPU-less test VMs (pre-release build `25df8c8`, 50 MB source fixture):
  rendered in 8.6 s on Windows 7 (n=3; conhost 54.8 s, n=1), and on Windows 10 rendered in
  12.9 s in the one completed full-sequence run and accepted by the console in 16.6 s across
  three fresh burst-only trials, with 73 MiB summed working set (76.6 MiB private) for one tab
  and 174 MiB (136.2 MiB private) for ten.
- Ghostty compatibility: every Ghostty config file loads, and keys not applied yet warn instead
  of failing. On Windows, 111 of 171 applicable config keys, 69 of 83 keybind actions and all
  19 CLI `+actions` work today; see https://voyager7.stackflip.dev/ghostty-compatibility.html
- Licensing: Voyager7's own code is MIT. Bundled components (libghostty-vt, ConPTY, Rust
  crates, sidecar fonts) keep their own licences: Setup and the portable ZIP include `LICENSE`
  and `NOTICE`, and the standalone executable carries the same texts built in, printed by a
  built-in licence command. Packages are unsigned, so SmartScreen may warn on first run.

[Unreleased]: https://github.com/StackFlip/Voyager7/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/StackFlip/Voyager7/releases/tag/v1.0.0
