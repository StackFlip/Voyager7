# Roadmap

Order agreed 2026-11-05. Each step was built test-first per [guides/testing.md](guides/testing.md).

1. **libghostty-vt on Windows 7.** Done 2026-11-04, test queue closed 2026-11-05. Builds
   for `x86_64-windows.win7-gnu` with the patches in `patches/`, and the C harness and
   Ghostty's own lib-vt suite pass on a real Windows 7 SP1 VM (7,119 passed, 0 failed). The
   wait/wake, memory-reset and out-of-memory probes pass. See
   [guides/test-results.md](guides/test-results.md) and [tests/win7/REPORT.md](https://github.com/StackFlip/Voyager7/blob/main/tests/win7/REPORT.md).

2. **Foundations.** Done 2026-11-06. Cargo workspace (`v7-core`, `v7-text`, `v7-vt`,
   `v7-platform-windows`, `v7-gpu-d3d11`, `v7-backend-conpty`, `v7-backend-scraper`,
   `v7-hook`, `voyager7`, `xtask`, plus later `v7-tab-strip`, `voyager7-console` and
   `voyager7-setup`), Nix shell with stable Rust and `x86_64-pc-windows-gnu`, Zig as the
   Windows linker, CRT-free static libghostty-vt, `no_std` cosmic-text, lints from
   [guides/STYLE.md](guides/STYLE.md), and the Windows 7 / Universal CRT import checker.

3. **Text Engine, font discovery, cell geometry.** Done 2026-11-06. CPU-only and tested on
   Linux with approved PNG goldens (seams 5 and 6): the
   [renderer acceptance checks](guides/terminal-rendering.md#renderer-acceptance-checks) for
   borders, Powerline, emoji presentation and fallback, sizes, scales, and bidi. Discovery
   walks the font folders, the registry Fonts key and the `fonts` sidecar folder; fallback
   order is configured family (default Cascadia Mono from the sidecar, then Consolas), user
   fallback list, the optional Symbols Nerd Font sidecar for Nerd Font symbols (as Ghostty
   embeds), platform per-script list, any installed font, other sidecar fonts last. Explicit
   families and system emoji preference win; Noto sidecars are last resorts. Windows 7 uses
   Noto Color before monochrome symbols when no system color emoji font exists.

4. **Renderer.** Done 2026-11-06. Win32 window, D3D11 backend with the feature-level chain
   and WARP fallback, and the frame builder. One instanced draw per pass, verified with WARP
   offscreen checks on the Windows 7 and Windows 10 VMs (seam 7).

5. **ConPTY Backend and input.** Done 2026-11-06. `CreatePseudoConsole` behind the Backend
   interface (with optional bundled `conpty.dll` and `OpenConsole.exe`), key and mouse
   encoding through libghostty-vt (seam 4). First interactive terminal, on Windows 10.

6. **Inspector.** Done 2026-11-07 (extended 2026-11-08). A native Win32 window showing
   screen and cursor state, Backend details, modes, keyboard and terminal I/O logs, cell
   inspection (codepoints, colors, font choice), and Surface info.

7. **Scraper.** Done 2026-11-11 (diff oracle 2026-11-10). Our own implementation from
   Microsoft's Console API documentation: reads the hidden console in clamped chunks with
   `ReadConsoleOutputW` and `GetConsoleScreenBufferInfoEx`, polls adaptively, diffs line by
   line, and emits VT with full attributes. The diff is a pure function tested on Linux with
   libghostty-vt as the oracle (seam 2).

8. **Hook.** Done 2026-11-11 (wired into the Windows 7 Backend 2026-11-15). A `no_std`,
   kernel32-only x64 DLL (`v7-hook.dll`) that intercepts console writes and mode calls via
   IAT patching, forwards raw VT bytes through a bounded ring, propagates through
   `CreateProcess`, and falls back to the Scraper for 32-bit (WOW64) or unhooked children.
   Validated on the Windows 7 and Windows 10 VMs (seam 3).

9. **Packaging and first release.** Done 2026-11-07 (Windows 7 Backend joined 2026-11-15). Ghostty-style
   `key = value` config, selection and clipboard, wheel scrollback, the `fonts` sidecar
   folder, native Windows packaging (`Voyager7-Setup.exe`, portable ZIP, `standalone-min`),
   and the budgets in [guides/testing.md](guides/testing.md#budgets).

## Beyond the initial roadmap

- **Done:** tabs with a File Pilot-style GPU strip (native Windows 10 caption host and
  Windows 7 glass chrome); Ghostty configuration superset and CLI `+action` superset
  ([ADR 0009](adr/0009-config-superset-of-ghostty.md),
  [ADR 0010](adr/0010-cli-superset-of-ghostty.md)); ☰ app menu, Command Palette, About,
  and native Settings editor; keybinding, scrolling, and per-tab font-size actions; manual
  titles (`prompt_*_title`, `set_*_title`); native tooltip toasts and OSC 9;4 progress
  (top bar, background tab marks, taskbar button, and ConEmu title percentages); Setup
  installer with optional font components plus portable ZIP and `standalone-min` builds
  (`standalone-full` remains pending); 80- and 132-column mode (DECCOLM); nostalgia pixel
  font mode (`v7-nostalgia`, with the ANAKRON sidecar or Windows' Terminal raster font);
  Symbols Nerd Font icons with Ghostty's constraints; per-tab Aero Peek taskbar thumbnails
  (`v7-taskbar-tabs`); Ghostty splits (`new_split`, `goto_split`, `toggle_split_zoom`,
  `resize_split`, `equalize_splits`), each split with its own Backend; search in the screen
  and scrollback (`start_search` and its find bar); `adjust_selection`,
  `copy_url_to_clipboard` and `move_tab_to_new_window`; Windows 7 SSH and TUI fixes; and
  the [kitty graphics protocol](kitty-graphics.md) (images, placeholders, animation);
  Ghostty's window keys (`window-padding-*`, `window-width`/`-height`,
  `window-position-*`, `window-decoration`, `window-step-resize`,
  `window-new-tab-position`, `background-opacity`, `background-blur`),
  `confirm-close-surface`, `window-save-state` and `undo`.
- **Next: 100% Ghostty compatibility on Windows.** The remaining config keys and keybind
  actions, most visible first (bold and italic font families, `bold-is-bright`,
  `minimum-contrast`, `faint-opacity`, startup `maximize`/`fullscreen`, the `adjust-*` metrics,
  `font-codepoint-map`, `wait-after-command`, key tables and `key-remap`, background images and
  custom shaders), are listed in [ghostty-compatibility.md](ghostty-compatibility.md#goal-100-compatibility-on-windows).
- **Deferred:** Linux (`wgpu`) and macOS ports.
- **Dropped:** CRT/scanline shader.

## Open questions

- ~~Does libghostty-vt, through Zig's standard library, stay within Windows 7 APIs?~~ Not as shipped
  (it needs Win8 wait/wake and `DiscardVirtualMemory`); yes with `patches/`. Verified 2026-11-04.
- ~~Are unfrozen console reads safe on Windows 7 if every region is clamped to the buffer size?~~
  Yes, with clamped chunked reads (requests above ~52 KB fail cleanly with
  `ERROR_NOT_ENOUGH_MEMORY`) and a resize barrier; validated on Windows 7 SP1 (2026-11-10,
  2026-11-15).
- Does the hook DLL coexist with common antivirus on a stock Windows 7 SP1 machine?
- Do WSL tabs work end to end? Not verified yet: on the test VM, WSL 2 fails to start under
  nested virtualization and the WSL 1 Ubuntu never finished its first-run setup. Still to
  check inside a real distribution: the Ubuntu colour scheme and icon from its Windows
  Terminal fragment, starting in a `\\wsl.localhost\` or Linux folder (`wsl.exe --cd`), the
  `WSLENV` variables (`COLORTERM`, `TERM_PROGRAM`), and dropped paths becoming `/mnt/c/…`.
