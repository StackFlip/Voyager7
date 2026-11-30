# Voyager7

A modern terminal emulator for Windows 7 and later, built on
[libghostty-vt](https://github.com/ghostty-org/ghostty).

> **Status:** alpha, not publicly released yet (packages are unsigned and licensing is pending;
> see [licenses/Distribution.txt](licenses/Distribution.txt)). All nine roadmap steps are done:
> Voyager7 runs interactively on 64-bit Windows 7 SP1 (Hook + Scraper) and Windows 10 1809+
> (ConPTY), with tabs, Ghostty configuration and CLI actions, native Settings and Inspector
> windows, and a Windows installer. Current builds: 1,180 active workspace tests, `standalone-min`
> at 4,916,736 bytes (budget 5,000,000 bytes; see [docs/guides/size.md](docs/guides/size.md)), and
> `Voyager7-Setup.exe` at about 16.2 MB.
> Decisions live in [docs/adr/](docs/adr/); vocabulary is fixed in [GLOSSARY.md](GLOSSARY.md).

## Goal

- Runs on **64-bit Windows 7 SP1** (x64 only) without VxKex, Cygwin, or any system-wide shim.
- Uses **libghostty-vt** as its VT engine.
- Is noticeably better than ConEmu on Windows 7: faster rendering, modern VT handling, and less
  fragile console interception.
- The same binary runs fully on **Windows 10 1809+** by using ConPTY there.
- Is **small, fast, and standalone**, in the way [File Pilot](docs/guides/filepilot.md) is: one
  executable, in-box system DLLs only, zero idle CPU, one draw call per frame.
- Later: Linux and macOS ports.

## The core problem

A terminal has three parts:

1. a **renderer** that draws the screen,
2. a **VT engine** that turns bytes like `ESC[31m` into screen state, and
3. a **source of that byte stream**.

On Unix the kernel pty supplies part 3 for free. On Windows, native programs such as `cmd.exe`
and PowerShell do not write bytes. They call the Console API (`SetConsoleCursorPosition`,
`WriteConsoleOutput`, `ReadConsoleInput`) against a cell grid inside `conhost.exe`. Something has
to translate grid activity into bytes and keystrokes into console input events.

On Windows 10 1809 and later, **ConPTY** is that Backend. Windows 7 has no ConPTY and cannot
get one: ConPTY depends on the `condrv.sys` driver and on kernelbase routing that Windows 7 lacks.
Voyager7 therefore supplies its own Backends. libghostty-vt sits downstream of the Backend and
cannot replace it.

## Architecture

```
child (cmd, pwsh, tools)
  │  Console API calls, WriteFile/WriteConsole bytes
  ▼
[Hook, in the child]  ── raw VT bytes ─────────────┐
  │ unhooked / unknown calls                        │
  ▼                                                 │
hidden Win7 console  ── Scraper (diff → VT) ───────┤
                                                    ▼
                                            libghostty-vt  ──snapshot──▶  frame builder ──▶ D3D11 / WARP
                                                    ▲                        ▲
keystrokes ── encoded by libghostty-vt ─────────────┘                 cosmic-text glyph atlas
              → KEY_EVENT records into hidden console / Hook
```

On Windows 10 1809+, ConPTY replaces the whole left side. Voyager7 loads it at runtime with
`GetProcAddress("CreatePseudoConsole")`, or uses a bundled `conpty.dll` and `OpenConsole.exe`.

| Layer | Choice | Decision |
|---|---|---|
| Application language | Rust, stable. Every crate shipped on Windows is `no_std` plus `alloc`. | [ADR 0002](docs/adr/0002-rust-for-the-application.md), [ADR 0004](docs/adr/0004-no-std-on-windows.md) |
| VT engine | libghostty-vt, built with Zig for a `win7` target floor, linked as a static library through its C API | step 1 |
| Text Engine | cosmic-text on every platform, as a `no_std` crate; our own font discovery feeds it | [ADR 0001](docs/adr/0001-cosmic-text-as-text-engine.md) |
| Renderer | One portable frame builder and glyph atlas; Direct3D 11 at feature level 10_0+ with WARP fallback on Windows; wgpu on Linux and macOS later | [ADR 0003](docs/adr/0003-gpu-backends.md) |
| Window and platform | Win32 directly, our own platform layer; no C runtime at all: our own entry point, heap allocator and memory routines | [ADR 0004](docs/adr/0004-no-std-on-windows.md) |
| Backends on Windows 7 | The Hook (in-process, forwards VT bytes) with the Scraper underneath as a fallback | step 7, 8 |
| Backend on 1809+ | ConPTY | step 5 |
| Inspector | A native Win32 window showing live Surface, Backend, mode, input, I/O and cell diagnostics | step 6 |
| Memory | Allocate at initialization and reconfiguration only; every buffer capped | [ADR 0005](docs/adr/0005-allocation-policy.md) |

## Design decisions

| Decision | Reason |
|---|---|
| Do not backport ConPTY | It needs `condrv.sys` plus kernelbase routing. The driver is proprietary, and on Windows 7 the console client is hard-wired to ALPC. |
| Do not write a kernel driver | No Windows 7 process would ever call it. Intercepting ALPC means kernel hooking, and new Windows 7 x64 kernel drivers can no longer be signed in an acceptable way. |
| Do not depend on VxKex | VxKex lets unmodified Windows 10 binaries run on Windows 7. We control our own binary, so we target a Windows 7 floor and late-bind newer APIs. |
| Do not build on Cygwin | Cygwin's last Windows 7 release is 3.4.10, and native programs would still need a Backend. |
| x64 only, no 32-bit build | 32-bit builds hit upstream layout and overflow limits in libghostty-vt (an overflow in the snapshot decoder, and tests that assume 64-bit sizes). 32-bit Windows 7 is out of scope. Decided 2026-11-05. |
| Use in-process hooks with a scraper fallback | Hooking is the only Windows 7 design whose ceiling is not Windows 7's conhost. The scraper catches anything the hooks miss. |
| Rust, not Zig or C | Zig is pre-1.0 and breaks each release. Rust is stable, is where cosmic-text and wgpu live, and gives thread safety where the Backend, VT state and Renderer meet. Decided 2026-11-05. |
| `no_std` on Windows, stable toolchain | Rust's std needs Windows 10; the Windows 7 targets are tier 3 and nightly-only. `no_std` plus `alloc` builds on stable for the ordinary gnu target and imports nothing we did not call. Spikes on 2026-11-05 proved both routes; see the ADR. |
| cosmic-text everywhere, about 1.4 MB | One Text Engine with one set of metrics on all platforms, Arabic handled well, our emoji fixes carried over, and color glyphs rasterized by swash where Windows 7's DirectWrite cannot. |
| D3D11 on Windows, wgpu elsewhere | wgpu has no D3D11 backend and D3D12 and Vulkan do not fit Windows 7 hardware. D3D11 with WARP covers old Intel GPUs, VMs and Remote Desktop. |
| Patches stay local | Windows 7 patches to Ghostty and Zig, and any C API additions we need, are carried in `patches/` and not upstreamed. |
| Fonts ship as sidecar files | No font is embedded in the exe. A `fonts` folder beside it is loaded if present, and Setup offers each font group as an optional component (checked by default): Cascadia Mono (default family on Windows 7 and 10, monospace Arabic designed by Mohamad Dakak since release 2106.17, SIL OFL), Noto Color Emoji and Noto Emoji (SIL OFL, providing color emoji on Windows 7 and a final fallback for newer emoji), Symbols Nerd Font 3.4.0 (MIT, the symbols font Ghostty embeds), and ANAKRON 8x12 (SIL OFL 1.1, for `v7-nostalgia`). Without the folder, Voyager7 falls back to Consolas, installed fonts, and Windows' Terminal raster font for nostalgia. |

## Roadmap

Order agreed 2026-11-05. Each step was built test-first per [docs/guides/testing.md](docs/guides/testing.md).

1. **libghostty-vt on Windows 7.** Done 2026-11-04, test queue closed 2026-11-05. Builds
   for `x86_64-windows.win7-gnu` with the patches in `patches/`, and the C harness and
   Ghostty's own lib-vt suite pass on a real Windows 7 SP1 VM (7,119 passed, 0 failed). The
   wait/wake, memory-reset and out-of-memory probes pass. See
   [docs/guides/test-results.md](docs/guides/test-results.md) and [tests/win7/REPORT.md](tests/win7/REPORT.md).

2. **Foundations.** Done 2026-11-06. Cargo workspace (`v7-core`, `v7-text`, `v7-vt`,
   `v7-platform-windows`, `v7-gpu-d3d11`, `v7-backend-conpty`, `v7-backend-scraper`,
   `v7-hook`, `voyager7`, `xtask`, plus later `v7-tab-strip`, `voyager7-console` and
   `voyager7-setup`), Nix shell with stable Rust and `x86_64-pc-windows-gnu`, Zig as the
   Windows linker, CRT-free static libghostty-vt, `no_std` cosmic-text, lints from
   [docs/guides/STYLE.md](docs/guides/STYLE.md), and the Windows 7 / Universal CRT import checker.

3. **Text Engine, font discovery, cell geometry.** Done 2026-11-06. CPU-only and tested on
   Linux with approved PNG goldens (seams 5 and 6): the
   [renderer acceptance checks](docs/guides/terminal-rendering.md#renderer-acceptance-checks) for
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

9. **Alpha.** Done 2026-11-07 (Windows 7 Backend joined 2026-11-15). Ghostty-style
   `key = value` config, selection and clipboard, wheel scrollback, the `fonts` sidecar
   folder, native Windows packaging (`Voyager7-Setup.exe`, portable ZIP, `standalone-min`),
   and the budgets in [docs/guides/testing.md](docs/guides/testing.md#alpha-budgets).

### Beyond the initial roadmap

- **Done:** tabs with a File Pilot-style GPU strip (native Windows 10 caption host and
  Windows 7 glass chrome); Ghostty configuration superset and CLI `+action` superset
  ([ADR 0009](docs/adr/0009-config-superset-of-ghostty.md),
  [ADR 0010](docs/adr/0010-cli-superset-of-ghostty.md)); ☰ app menu, Command Palette, About,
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
  the [kitty graphics protocol](#kitty-graphics) (images, placeholders, animation);
  Ghostty's window keys (`window-padding-*`, `window-width`/`-height`,
  `window-position-*`, `window-decoration`, `window-step-resize`,
  `window-new-tab-position`, `background-opacity`, `background-blur`),
  `confirm-close-surface`, `window-save-state` and `undo`.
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

## Kitty graphics

Programs can show images with the
[kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/), as in
Ghostty ([ADR 0017](docs/adr/0017-kitty-graphics.md)): PNG, RGB and RGBA, zlib
compression, placement at a cell or relative to another image, scaling to cells,
cropping, z-order below the cell backgrounds, below the text or above it, Unicode
placeholders (U+10EEEE), deletes, and animation. Images scroll
with their text, stay with their screen (main or alternate) and are redrawn after a
resize. Ghostty's `image-storage-limit` (bytes per screen, default 320000000) caps the
memory; `0` turns the protocol off. Images can be sent inline, as a file, as a temporary
file (in `%TMP%`, named `*tty-graphics-protocol*`) or by shared memory, which on Windows
is a named file mapping (`CreateFileMappingW`), as in WezTerm.

Where images work:

| Backend | Images | Why |
|---|---|---|
| Windows 10+, bundled ConPTY (default) | yes | OpenConsole 1.25 passes APC through |
| Windows 10+, `v7-conpty = system` | no | inbox conhost has no APC parser: it prints the data as text and answers no query |
| Windows 7, x64 programs that write VT (checked: cmd's `type` and a native test tool) | yes | the hook streams their output to libghostty-vt |
| Windows 7, programs the Scraper reads (32-bit, MSYS/Cygwin, `v7-win7-vt = false`) | no | only console cells reach Voyager7 |

A program detects support with a query (`a=q`): it gets an answer only where images
work. Try `tests\visual\demo.bat kitty-graphics` and `kitty-animation`, or Yazi's
preview on Windows 10.

## Known limits

- **Kitty graphics and the console host.** On Windows the console host between the
  program and Voyager7 does not know that an image moved the cursor (`a=T` or `a=p`
  without `C=1`). On Windows 7 the next text can start where the console's cursor is,
  as many rows higher as the image moved the cursor down. Programs that place images with `C=1`, or move the
  cursor themselves, as Yazi does, are not affected.

- **APC Glyph Protocol (`ESC _ 25a1 ; ... ESC \`).** libghostty-vt's Glyph Protocol is still
  compiled in and enabled: Voyager7 answers the support query (`ESC _ 25a1 ; s ESC \`) with
  `fmt=glyf` and accepts Private Use Area glyph registrations, but the Renderer does not draw
  registered glyphs yet (and libghostty-vt has no C API to read them). Printing a registered
  codepoint draws whatever normal font or built-in sprite covers it, or the primary font's
  missing-glyph fallback (`.notdef`) when none does. The protocol may be turned off (saving
  about 47 KB; see [docs/guides/size.md](docs/guides/size.md#size-hunt-2026-11-27)) or implemented later.

### On Windows 7

- Native programs that use the Console API are limited to 16 colours and the API's mouse support.
  Only programs that emit VT get the full experience.
- Each Surface needs its own Backend process or hidden console.
- The scraper path still polls. Only the hooks turn polling into push.
- 32-bit (WOW64) children fall back to the Scraper; x64 programs that emit VT (such as
  Win32-OpenSSH) get the full libghostty-vt experience through the Hook.

## Engineering notes

- [Decisions](docs/adr/): one short ADR per hard-to-reverse choice.
- [Style](docs/guides/STYLE.md): TigerStyle adapted for Voyager7, enforced by lints.
- [Testing](docs/guides/testing.md): the seams, the golden rules, and the alpha budgets.
- [Dependencies](docs/guides/dependencies.md): the allowlist with a reason per crate.
- [Terminal rendering gotchas](docs/guides/terminal-rendering.md): lessons from the COSMIC border,
  Powerline, and emoji fixes, with Windows 7 constraints and renderer acceptance checks.
- [File Pilot](docs/guides/filepilot.md): native rendering and performance observations.
- [Reference checkouts](docs/guides/references.md): the local clones we read and what each is for.

## References

Primary source for the Windows 7 Backends (the Scraper and the Hook):

- [Microsoft Docs: Console reference](https://learn.microsoft.com/en-us/windows/console/console-reference)
  covers the console functions, structures, and the `CONSOLE_SCREEN_BUFFER_INFOEX` and
  `INPUT_RECORD` semantics.
- [Microsoft Docs: Pseudoconsoles](https://learn.microsoft.com/en-us/windows/console/pseudoconsoles)
  for the ConPTY backend.

Prior art. We read these for design lessons only. Voyager7 does not fork them or copy code from
them.

- [microsoft/terminal](https://github.com/microsoft/terminal): `src/winconpty`, `src/host`, and
  `dep/Console`
- [winpty](https://github.com/rprichard/winpty): `src/agent`
- [ConEmuHk](https://conemu.github.io/en/ConEmuHk.html)
- [Ghostty on Windows discussion](https://github.com/ghostty-org/ghostty/discussions/2563)
- [Paneflow's libghostty-vt integration on Windows](https://paneflow.dev/blog/libghostty-windows)

Fetch the pinned, SHA-256-verified font and ConPTY sidecars with `cargo xtask sidecar`
(requires `curl` and Python 3). Copy `build/sidecar/fonts/` beside `voyager7.exe` as
`fonts/`, including `LICENSE`, `NotoEmoji-OFL.txt`, `NotoEmoji-Mono-OFL.txt`,
`SymbolsNerdFont-LICENSE.txt`, and `ANAKRON-OFL.txt` (ANAKRON for `v7-nostalgia` is copied
from `crates/v7-text/data/`). The default family is Cascadia Mono, then Consolas,
then the fallback chain; `--font PATH` explicitly selects a different primary.
Fonts and downloaded archives stay in ignored `build/` storage.
See [the font manifest](docs/guides/emoji-sidecars.md) for upstream pins, hashes, formats
and the monochrome version difference from Ghostty.

Configuration loads `%APPDATA%\Voyager7\config`, then `config.ghostty`.
When neither exists, Voyager7 creates `config` from Ghostty's commented
template, adapted (it sets nothing; it points at `voyager7 +show-config
--default --docs`, Ghostty's option docs, this README and the reload key), as
Ghostty does at start-up; Open configuration file and Settings' Apply start a
missing file from it too. An existing file is never overwritten.
Use `--config PATH` to select another file and `--key=value` for Ghostty-style
overrides. All pinned Ghostty keys are accepted; unsupported settings warn.
Ghostty's `window-theme` sets the theme of Voyager7's own windows (Settings,
the Inspector, About, the command palette, menus, prompts, notices and title
bars; never the terminal's colours): `auto` (default) is dark when the
configured `background` is dark (Ghostty's luminance test), so the default is
dark; `system` follows Windows' app mode (Windows 10 1809 and later, live when
it changes; light on Windows 7); `light` and `dark` force one; `ghostty` acts
as `auto` (Ghostty's terminal-coloured header bar is Linux-only, and the
Windows 10 tab strip already takes the terminal's colours). Dark is fully dark
on Windows 7 too: Voyager7 draws its own buttons, check boxes, drop-downs,
field frames and scroll bars there; the native Windows 7 caption stays native.
Under `light` or `dark`, a tab strip whose terminal background has the other
brightness takes Windows' neutral title-bar colours instead. High Contrast
always uses the system colours. A reload restyles open windows. Settings
offers Automatic (`auto`), Windows theme, Dark and Light; `ghostty` still
works in the file and shows as Automatic.

Ghostty's `theme` works as in Ghostty ([ADR 0016](docs/adr/0016-themes.md)):
a theme name, an absolute path, or `light:NAME,dark:NAME`, which follows
Windows' app mode and switches live when it changes (Windows 7 is always
light). Names are looked up in the `themes` folder beside the configuration
(`%APPDATA%\Voyager7\themes`, Ghostty's `~/.config/ghostty/themes`), then in
the collection built into `voyager7.exe`: the 819 themes Ghostty v1.4.0 ships
plus Windows Terminal's Campbell and Campbell Powershell. A theme file is
Ghostty configuration (it cannot set `theme` or `config-file`), and every
colour key in your configuration overrides the theme, wherever it is. `voyager7
+list-themes` previews them all interactively in cmd, PowerShell or Voyager7
(Windows 7 conhost included), or lists them with `--plain`, `--path` and
`--color=light|dark|all`.

Settings (Ctrl+,) keeps the compact Key / Value / Source list with a filter and
adds a category tree on its left (Appearance, Font, Window, Tabs, Splits,
Keybinds, Profiles, Notifications, Clipboard, Mouse, Terminal, and All
settings, which is every key). The tree only filters the list; the filter
searches the chosen category (or every key under All settings), and while it
has text each category shows how many keys match. The selected key gets a
typed editor: a colour has a swatch, its hex value and Pick colour… (Windows'
colour picker); a choice is a drop-down of its valid values; a boolean is a
check box; a number or duration has a spin button (font size by a point,
durations by a second, 50 ms below one second); a repeatable key (keybind,
palette, font-feature, v7-profile-order) is an ordered list edited like
Windows' Path dialog (New, Edit, Delete, Move Up, Move Down, the selected entry
in a field below), and `font-family` adds a list of installed fonts,
fixed-pitch first, with a preview. Reset to default, Apply, Reload
configuration and Open configuration file work as before; the Default terminal
choice stays in the command bar.
Voyager7-only options start with `v7-` (unprefixed extension names are unknown
keys; CLI forms like `--v7-bidi=off` also work). Run `voyager7 +explain-config
<key>` for any option's description:

- `v7-tab-animations` (`true` | `false`, default `true`): animate tab opening,
  scrolling and reordering. Windows reduced motion also disables them.
- `v7-taskbar-progress` (`true` | `false`, default `true`): show program
  progress on the Windows taskbar button, following the active tab or the most
  urgent background tab. Disabled when `progress-style` is `false`.
- `v7-title-progress` (`true` | `false`, default `true`): show progress bars
  when a program puts a percentage in the window title, such as `[35%]` or
  `{35%}`. Disabled when `progress-style` is `false`.
- `v7-taskbar-tabs` (`true` | `false`, default `true`): show a separate Windows
  taskbar thumbnail for each tab when a window has two or more tabs. Requires
  Windows desktop composition (Aero on Windows 7).
- `v7-window-save-scrollback` (`true` | `false`, default `true`): keep each
  terminal's recent output in saved window state (`window-save-state`) and show
  it again when the window comes back. At most 512 KiB per terminal and 16 MiB
  in all, in `%LOCALAPPDATA%\Voyager7\session`, read once and then deleted.
- `v7-nostalgia` (`true` | `false`, default `false`): draw terminal text with a
  crisp bitmap font scaled in whole pixels, like the classic Windows console.
  Missing characters fall back to normal fonts. For conhost's colors too, set
  `background = 000000` and `foreground = c0c0c0`.
- `v7-nostalgia-font` (`anakron` | `terminal`, default `anakron`): pick the
  bitmap font for `v7-nostalgia`: the bundled
  [ANAKRON](https://github.com/molarmanful/ANAKRON) 8x12 font
  (`fonts/anakron-8x12.v7bf.z`, SIL OFL 1.1) or Windows' classic Terminal
  raster font. Falls back to the other if one is unavailable.
- `v7-bidi` (`implicit` | `off`, default `implicit`): reorder right-to-left
  text (such as Arabic and Hebrew) automatically, or use `off` for logical
  order.
- `v7-bidi-base` (`auto` | `ltr` | `rtl`, default `auto`): base reading
  direction for bidirectional text when `v7-bidi` is `implicit`.
- `v7-conpty` (`auto` | `bundled` | `system` | `scraper`, default `auto`):
  choose the backend that runs console programs. On Windows 10+, `auto` and
  `bundled` prefer bundled ConPTY before Windows ConPTY, `system` uses Windows
  ConPTY only, and `scraper` forces the Windows 7 Scraper. Restart to apply.
- `v7-win7-vt` (`true` | `false`, default `true`): interpret ANSI/VT color and
  formatting codes on Windows 7. Set to `false` to read only the plain console
  buffer (for troubleshooting). Applies to new tabs; ignored on Windows 10+.
- `v7-legacy-default-colors` (`true` | `false`, default `true`): fix default
  text and background colors for older PowerShell (PSReadLine) prompts on
  bundled ConPTY.
- `v7-clipboard-paste-trim` (`true` | `false`, default `true`): when the
  clipboard holds one line and a line break after it, paste the line without
  the break, so a copied command does not run at once (Windows Terminal's
  `trimPaste`). A trimmed line needs no paste confirmation.
- `v7-profiles`, `v7-profile-detect`, `v7-profile-fragments`,
  `v7-default-profile`, `v7-profile-order`,
  and the profile-file keys `v7-profile-name`, `v7-profile-icon`,
  `v7-profile-tab-color`, `v7-profile-elevate`, `v7-profile-hidden`,
  `v7-profile-path-style`: see [Shell profiles](#shell-profiles) below.

`voyager7 +show-config PATH` writes loaded entries and diagnostics to a UTF-8
report and exits. See [ADR 0009](docs/adr/0009-config-superset-of-ghostty.md) for
implemented selection, mouse and clipboard settings and Voyager7 extensions.
Color settings `background`, `foreground`, `palette`, `cursor-color`, `cursor-text`,
`selection-foreground` and `selection-background` use Ghostty syntax and defaults
(background #282c34, foreground #ffffff). See ADR 0009 for the palette and precedence.

The CLI recognizes all pinned Ghostty `+action` names. Use `+help` or
`+action --help`; pending features exit with a clear unsupported diagnostic.
`voyager7 +ssh user@host` runs ssh (Windows 10's OpenSSH from PATH, or
`--ssh=<path>`, such as Git for Windows' or a portable Win32-OpenSSH on
Windows 7), forwards `COLORTERM`, `TERM_PROGRAM` and `TERM_PROGRAM_VERSION`,
and installs Ghostty's `xterm-ghostty` terminfo on the first connection to each
host, as `ghostty +ssh` does; `TERM` is `xterm-256color` where that fails.
`+ssh-cache` lists and edits the hosts already set up
(`%LOCALAPPDATA%\Voyager7\ssh_cache`). With `shell-integration-features =
ssh-env,ssh-terminfo`, PowerShell's `ssh` goes through `+ssh`.
`+show-config` now prints to stdout with `--default`, `--changes-only` and
`--docs`. The temporary `+boo` animation and generated documentation contain
MIT data from Ghostty; see [licenses](licenses/README.md) and
[ADR 0010](docs/adr/0010-cli-superset-of-ghostty.md).

## Tab and window titles

A tab shows the title its program sets (OSC 0/2, cmd's `title`), and the window
caption and taskbar button show the active tab's. You can rename them by hand,
with Ghostty's title actions:

- **Change Tab Title…** (`prompt_tab_title`): in the ☰ menu, the Command
  Palette, and first in a tab's right-click menu as **Change Title…**.
- **Change Window Title…** (`prompt_window_title`): in the ☰ menu and the
  palette. It changes only the caption and the taskbar button.
- **Change Terminal Title…** (`prompt_surface_title`): in the palette.

The palette (Ctrl+Shift+P) matches a search by its whole phrase first, then by
its words in any order, so "change title" lists all three.

Each one opens a small dialog with the current title selected. Enter or OK
applies the title, and Esc or Cancel leaves it unchanged. Leave it blank to
restore the default title. As in Ghostty, a title you set this way stays when
the program sets new titles, until you clear it. Underneath, the program's own
title keeps updating, so `v7-title-progress` still reads `[N%]` from it. A tab
title wins over a terminal title. **Change Terminal Title…** renames the focused
split (see [Splits](#splits)); the ☰ menu's Split submenu has it as **Change
Title…**.

Key bindings use Ghostty's syntax. None is bound by default:

```
keybind = ctrl+shift+e=prompt_tab_title
keybind = ctrl+alt+1=set_tab_title:Build: release
keybind = ctrl+alt+0=set_tab_title:
keybind = ctrl+alt+2=set_window_title:Logs
keybind = ctrl+alt+3=set_surface_title:scratch
```

The text after the colon is taken as written, and empty clears the title.
`set_surface_title:` works differently: it sets the title as if the program had
set it, so the program's next title replaces it. `copy_title_to_clipboard`
copies the terminal title you set, else the program's.

## Keyboard selection, URLs and moving tabs

These Ghostty actions work as they do in Ghostty:

- `adjust_selection:DIRECTION` moves the end of the current selection:
  `left`, `right` (to the next cell with text, skipping empty cells and
  wrapping lines; a space a program wrote counts as text), `up`, `down`,
  `page_up`, `page_down`, `home`, `end` (the start of the scrollback, the
  end of the last line with text), `beginning_of_line` and `end_of_line`. The view scrolls to keep the end in sight. Without a
  selection it does nothing. Shift+Left/Right/Up/Down are bound to it with
  Ghostty's `performable:` flag: they extend a selection when there is one,
  and otherwise reach the program as usual. Shift+Home/End/PgUp/PgDn keep
  scrolling the view, as in Ghostty on Linux and Windows.
- Block selection: drag with Alt (Windows Terminal, ConEmu) or Ctrl+Alt
  (Ghostty on Linux) held to select a block of columns, such as one column
  of `ps` or `git log` output. Copying gives one line per row, with trailing
  spaces trimmed as `clipboard-trim-trailing-spaces` says; a wide character
  or emoji on the block's edge is copied whole. With mouse reporting on, hold
  Shift too. The block is of logical columns: on a row that bidi reorders
  (Arabic, Hebrew) the highlighted cells are where those columns are drawn,
  and the copy is exactly the highlighted cells, in logical order.
- Mark mode (`v7_toggle_mark_mode`, Ctrl+Shift+M, **Toggle Mark Mode** in the
  palette; Windows Terminal's key) selects from the keyboard. It starts with
  one cell at the cursor (or keeps the selection), drawn with a box. Arrows,
  Home/End and PgUp/PgDn move the mark; with Shift they extend the selection
  as `adjust_selection` does, Ctrl+Left/Right go by word, Ctrl+Home/End to
  the screen's corners, and Alt with Shift extends a block. Enter copies and
  leaves mark mode, Esc cancels, and any key that reaches the program leaves
  it. Other key bindings keep working.
- `copy_to_clipboard` takes Ghostty's formats. `mixed` (the default, on
  Ctrl+Shift+C, the menus and right-click) puts HTML (`CF_HTML`) and RTF
  beside the plain text, with the cell colours, bold, italic, underline and
  strikethrough in the terminal font, so a paste into Word, Outlook or
  WordPad keeps them; text in the terminal's default colours takes the
  document's own, as Ghostty does. `plain` copies text only, `vt` text with
  its escape sequences, and `html` the HTML markup (as text and as
  `CF_HTML`, with the default colours). A selection over 1 MiB is copied as
  plain text only.
- `copy_url_to_clipboard` (**Copy URL to Clipboard** in the palette) copies
  the link the mouse is hovering with Ctrl held (see Links below), so as in
  Ghostty it works from a Ctrl binding, for example
  `keybind = performable:ctrl+u=copy_url_to_clipboard`.
- `move_tab_to_new_window` (**Move Tab to New Window** in the palette) moves
  the active tab into a new window. Its program keeps running and its screen,
  scrollback, title and font size come along; a tab with splits moves with
  all of them, its focus and its zoom. With one tab it does nothing,
  as in Ghostty.
- Dragging a tab out of the tab bar does the same with the mouse, as in
  Windows Terminal and Ghostty's GTK tabs. Once the pointer is a little
  above or below the tab bar, or outside the window, the tab opens in a new
  window under the pointer, and that window follows the pointer until you
  let go. Over another Voyager7 window's tabs or title bar, that window's
  tab bar opens a gap where the tab would go (and appears if it was hidden,
  as Ghostty's GTK tab bars do); let go there and the tab joins that window.
  Press Esc while dragging and everything goes back where it was. Dragging
  a window's only tab moves the window, and drops it into another window
  the same way; so does dragging a one-tab window by its title bar onto
  another window's tabs or title bar (as Chrome's windows do). Anywhere
  else a title-bar drag stays a normal window move, with Aero Snap and drag
  to maximize. Dragging along the tab bar still reorders tabs; the "+"
  stays after the tabs meanwhile, as in Windows Terminal and Chrome, and
  slides when a tab leaves or a gap opens.
- Hold Ctrl while dragging a tab to copy it instead, as File Pilot's tabs
  do. The original stays where it is, the pointer shows Windows' copy
  cursor, and along the tab bar a copy of the tab with a "+" badge follows
  the pointer to the gap it would take; out of the tab bar nothing tears off
  while Ctrl is held. Pressing or releasing Ctrl switches between moving
  and copying at any time. A running program can't be copied, so the copy
  is a new tab, started as `new_tab` starts one: the configured command
  (not a program started inside the tab later, such as `nu` typed at a
  `cmd` prompt), in the dragged tab's working directory when
  `tab-inherit-working-directory` allows
  (dropped outside every window: a new window there, under
  `window-inherit-working-directory`).

Links work as in Ghostty. Hold Ctrl over a URL (found as Ghostty's default
link pattern finds URLs with a scheme: `https://`, `mailto:`, `file:`,
`ssh://` and the others, without a trailing `.` or `,`) or an OSC 8 hyperlink:
it is underlined (doubly over text that is already underlined; an OSC 8 link
everywhere on the screen it appears) and the pointer becomes a hand.
Ctrl+click opens it with the program Windows has registered for it; the
click selects nothing. Without Ctrl, clicks select as usual, and a double
click on a URL selects the whole URL. While a program reads the mouse,
Ctrl+Shift does what Ctrl does (unless `mouse-shift-capture` gives Shift to
the program) and a plain Ctrl+click goes to the program. A link opens at once,
as in Ghostty on Linux: whatever its scheme, with the program Windows has
registered for it, and a `file:` link or a path in its application. Ghostty on
Linux opens files with `xdg-open`, which never runs a program and never
reaches another computer for a `file:` link; Windows' "open" would do both, so
to keep that meaning Voyager7 does not open a target Windows would run (a file
type such as `.exe`, `.bat`, `.cmd`, `.ps1`, `.lnk` or `.msi`, or a name
without a file type that is not a folder, which Windows would look up as a
program) or a file on another computer (`file://server/…`, `\\server\…`), and
offers to copy it instead. This is the Windows equivalent of `xdg-open`, not
an extra check. A macOS build would follow Ghostty's stricter macOS rules
(web and mail links open, other schemes ask first). `link-url = false` turns URL detection off and
`link-osc8 = false` OSC 8 hyperlinks. Not yet: Ghostty's file-path matches
(`/tmp/x`, `src/main.rs`), `link` rules of your own (Ghostty cannot set them
either) and `link-previews` (the URL shown in a corner while hovering).

None of the three is bound by default except the Shift+arrows. The
`performable:` prefix works on any binding: the key reaches the program
whenever the action has nothing to do, as in the `copy_url_to_clipboard`
example above. As in Ghostty, the
tab keys Ctrl+Shift+Left/Right, Ctrl+PgUp/PgDn, Ctrl+Shift+PgUp/PgDn and
Alt+1 to Alt+9 are performable by default, so they reach the program when
there is no other tab to go to. Ghostty also makes Ctrl+Shift+C and
Ctrl+Shift+V performable; Voyager7 does not, because without a selection
Ctrl+Shift+C would reach a Windows console program as Ctrl+C and stop it. The
`global:` prefix works too (see [Quick terminal](#quick-terminal)); `all:` and
`unconsumed:` are not supported yet. `goto_tab:N` past the last tab goes to the last tab, as in Ghostty.
## Shell profiles

On Windows, Voyager7 lists the shells you have installed, as Windows Terminal
and VS Code do ([ADR 0013](docs/adr/0013-shell-profiles.md)). The ▾ beside +
lists them; Settings, the Command Palette and About stay in the ☰ menu. Click a
profile for a new tab, Shift+click for a new window, Alt+click for a split
(Shift+Enter and Alt+Enter from the keyboard). Ctrl+Shift+1
to 9 open the first nine, and Ctrl+Shift+Space opens the ▾ list. The palette's **New Tab…** and **Split…** list them
too, and so do the Tab and Split submenus of the terminal's right-click menu.
Each tab shows its profile's icon. A profile with `v7-profile-tab-color` fills
its whole tab, as Windows Terminal does: the active tab in the colour, other
tabs in a darker, muted shade (lighter while hovered), with black or white
text, whichever contrasts more.

Voyager7 finds Command Prompt, Windows PowerShell, PowerShell 7 (MSI, Store,
scoop and dotnet installs), Git Bash, Nushell, MSYS2, Cygwin and your WSL
distributions. It reads only files and the registry and starts nothing. +,
Ctrl+Shift+T and new windows use the default profile, which is Command Prompt
unless you set Ghostty's `command` or `v7-default-profile`.

Your own profiles are Ghostty configuration files in a `profiles` folder
beside the configuration (`%APPDATA%\Voyager7\profiles\Work.ghostty`). Voyager7
loads a profile's file after the main configuration, for that profile's tabs:

```
# profiles\Work.ghostty
command = pwsh.exe -NoLogo
working-directory = D:\work
title = Build
v7-profile-icon = C:\Program Files\PowerShell\7\pwsh.exe
v7-profile-tab-color = #2d6cdf
v7-profile-elevate = true
```

A profile file can set `command`, `working-directory`, `title`,
`shell-integration`, `theme` and the colour keys (`background`, `foreground`,
`palette`, `cursor-*`, `selection-*`, `search-*`), plus Voyager7's `v7-profile-name`, `v7-profile-icon`,
`v7-profile-tab-color`, `v7-profile-elevate` (run as Administrator, in an
Administrator window) and `v7-profile-hidden`. A file named like an installed
shell overrides it, for example `Git Bash.ghostty` with `v7-profile-hidden =
true`. Without `command`, a profile runs the main configuration's. A
profile's theme and colours apply to its own tabs and splits, over the main
configuration's colours; other tabs keep theirs. Font and other appearance
keys stay application-wide for now and are reported in a profile file.

Like Windows Terminal, a detected PowerShell older than 7 (Windows
PowerShell of any version, such as 2.0 on Windows 7 or 5.1, and PowerShell
Core 6) uses the Campbell Powershell theme, unless it is the default profile.
The version comes from its install folder or its file version; nothing is
started. This applies only while neither your configuration nor that
profile's file sets `theme` or a colour key. Every other profile (Command
Prompt, PowerShell 7 and later, Git Bash, …) uses Ghostty's colours, so
on Windows 7 a cmd tab is in Ghostty's colours and a Windows PowerShell tab
in Campbell Powershell.

Apps also give Windows Terminal profiles, icons and colour schemes in JSON
fragments; Ubuntu's Store package, for one, gives its distribution Ubuntu's
purple scheme. On Windows 10 and later Voyager7 reads them too, read only:
the `Fragments` folders under `%LOCALAPPDATA%` and `%ProgramData%\Microsoft\Windows
Terminal`, and the fragments of each WSL distribution's package. A fragment's
scheme becomes the default theme of the profile it names, by the same rules
as Campbell Powershell above; a fragment's new profiles join the list
(merged with detected ones by name, without duplicates) and its `hidden`
is respected. An Ubuntu distribution without a fragment uses the built-in
Ubuntu theme. Settings tags each profile with its default theme and where
it comes from ("Ubuntu · WSL"); `v7-profile-fragments = false` turns fragments off. See ADR 0019.
In the main file, `v7-default-profile`, `v7-profile-order` (repeatable) and
`v7-profile-detect` shape the list, and `v7-profiles = false` turns profiles
off, which is the default on Linux and macOS. Settings (Ctrl+,) has a
Profiles category that edits all of this and writes the files for you.
`voyager7 +validate-config` checks every profile file; `--v7-profile=NAME`
starts Voyager7, `+new-tab` or `+new-window` with a profile.

Right-click Voyager7's taskbar button (or its Start menu entry) for a jump
list of your visible profiles, with their icons, and **New window**. Each
opens a new window with that profile in the running Voyager7 (or starts
one), as a taskbar launch does. The list is written when Voyager7 starts and
again when a reload or the Settings profile editor changes it; the
uninstaller removes it. It works on Windows 7 to 11, unless Windows' "Show
recently opened items in Jump Lists" is off.

### Dropping files and text

Drop files or folders from Explorer onto a terminal and Voyager7 pastes their
paths, separated by spaces, written for the shell of the split under the
pointer (which takes focus, as a click would). Drop text and it pastes the
text. Either way it is a paste: Ghostty's paste protection asks before
multi-line text runs in a shell without bracketed paste, and bracketed paste
applies when the program asked for it. Explorer's drag shows "Paste path",
and a drop is always a copy, so nothing is moved or deleted.

| Shell (from the profile's command) | `C:\Users\me\a b.txt` becomes |
| --- | --- |
| Command Prompt | `"C:\Users\me\a b.txt"`; a `%` is pasted as `"^%"` so `%NAME%` never expands |
| PowerShell (Windows PowerShell, 7+) | `'C:\Users\me\a b.txt'`, every kind of single quote doubled |
| Nushell | `'C:\Users\me\a b.txt'` (backticks or an escaped `"…"` when the name has `'`) |
| WSL (`wsl.exe`, Windows' `bash.exe`) | `'/mnt/c/Users/me/a b.txt'`; `\\wsl$\Ubuntu\home\me` is `/home/me` |
| Cygwin | `'/cygdrive/c/Users/me/a b.txt'` |
| MSYS2, Git Bash | `'/c/Users/me/a b.txt'` |
| anything else | `"C:\Users\me\a b.txt"` |

Paths without spaces or special characters are pasted unquoted. A profile can
choose the style with `v7-profile-path-style = auto | windows | cmd |
powershell | nushell | wsl | cygwin | msys2 | mingw` (`mingw` is `C:/…`),
for example an `ssh` profile with `wsl`. A shell you start inside another
one (WSL from cmd) gets the profile's style. With delayed expansion turned
on (`cmd /v:on`), `!` in a name can still expand in cmd.

An elevated (Administrator) Voyager7 cannot receive drops from programs that
are not elevated: Windows' User Interface Privilege Isolation blocks them. Like
other Win32 programs, it still accepts files dropped from Explorer there (the
older `WM_DROPFILES`), with the same quoting; text cannot be dropped on it.

## Splits

A tab can hold several terminals side by side or stacked, as in Ghostty. Each
split is its own terminal with its own shell: on Windows 10 its own ConPTY, on
Windows 7 its own Hook and Scraper agent. The actions, keys, settings and their
defaults are Ghostty's:

| Action | Default key (Ghostty on Linux) |
|---|---|
| `new_split:right`, `new_split:down` | Ctrl+Shift+O, Ctrl+Shift+E |
| `new_split:left`, `new_split:up`, `new_split` (`auto`) | none |
| `goto_split:previous`, `goto_split:next` | Ctrl+Super+[, Ctrl+Super+] |
| `goto_split:left`, `:right`, `:up`, `:down` | Ctrl+Alt+arrows |
| `resize_split:left,10` and the other directions | Ctrl+Super+Shift+arrows, and Alt+Shift+arrows (Windows) |
| `toggle_split_zoom` | Ctrl+Shift+Enter |
| `equalize_splits`, `close_surface` | none |

Windows 10 and later keep Win+Ctrl+arrows for virtual desktops, so Voyager7
also binds Windows Terminal's Alt+Shift+arrows to `resize_split`. Like
Ghostty's, they are `performable:`: without splits the keys reach the program.

The ☰ menu has Ghostty's **Split** submenu (Change Title…, Split Up, Split
Down, Split Left, Split Right) and the Command Palette lists Ghostty's split
commands. The terminal's right-click menu is Ghostty's: Copy, Paste, Notify on Next Command
Finish; Clear,
Reset; **Split** (as above, plus Close Split), **Tab** (Change Tab Title…, New
Tab, Close Tab), **Window** (Change Window Title…, New Window, Close Window);
**Config** (Open Configuration, Settings…, Reload Configuration); then
Voyager7's Command Palette and Application Menu…. A new split is half of the focused one, starts in its working
directory (`split-inherit-working-directory`) at its font size, and takes the
focus. `new_split:auto` splits along the longer side.

- **Focus.** Keys go to the focused split. Clicking a split focuses it;
  `focus-follows-mouse = true` focuses the split under the pointer. The mouse
  wheel scrolls the split under the pointer. `goto_split` wraps around at the
  edges; its default keys are `performable:` as in Ghostty, so with nowhere
  to go they reach the program instead. `adjust_selection`,
  `copy_url_to_clipboard` and search act on the focused split: each split
  keeps its own search, and the window's find bar shows the focused one's.
- **Look.** Unfocused splits are dimmed with `unfocused-split-fill` (default:
  the background) at `unfocused-split-opacity` (default 0.7) and draw a hollow
  cursor. Dividers are one pixel of `split-divider-color` (default: a fifth
  of the way from the background to the foreground, so a clear grey line on
  dark and light themes alike); drag one to resize, a few pixels either side
  of the line work.
- **Resize overlay.** When a split or the window changes size, each resized
  split shows its grid size ("80 x 24") for `resize-overlay-duration`
  (default 750ms), as in Ghostty. `resize-overlay = after-first` (default)
  skips a split's first size, `always` shows it too, `never` turns it off;
  `resize-overlay-position` is `center` (default), `top-left`, `top-center`,
  `top-right`, `bottom-left`, `bottom-center` or `bottom-right`. While the
  window edge is dragged the grid follows on release, and so does the label.
- **Zoom.** `toggle_split_zoom` shows the focused split alone and marks the
  tab "🔍". Moving to another split ends the zoom, unless
  `split-preserve-zoom = navigation`.
- **Closing.** `close_surface` or the program exiting closes a split, and
  focus moves to the previous one. Closing the last split closes the tab;
  `close_tab` (Ctrl+Shift+W) closes the tab with all its splits.
- **Titles, progress, thumbnails.** The tab shows the focused split's title. A
  tab's progress mark and taskbar progress combine its splits. The tab's
  taskbar thumbnail shows all its splits.

## Quick terminal

Ghostty's quick terminal: a drop-down terminal that slides in from an edge of
the screen, over other windows, when you press its key in any program, and
slides away when you press it again
([ADR 0021](docs/adr/0021-quick-terminal.md)). It has no key by default, as in
Ghostty; bind one with the `global:` prefix:

```
keybind = global:ctrl+backquote=toggle_quick_terminal
```

- It is a full Voyager7 window without a title bar: tabs (the tab row follows
  `window-show-tab-bar`), splits, search and menus all work. Hiding it keeps
  its tabs and programs running; closing its last tab closes it, and the
  next toggle opens a new one. Its programs see `GHOSTTY_QUICK_TERMINAL=1`.
- It never shows in the taskbar or Alt+Tab, and stays above other windows.
  It takes the keyboard when it shows and gives it back to the window you
  were in when it hides.
- `quick-terminal-position` (`top`, `bottom`, `left`, `right`, `center`),
  `quick-terminal-size` (`40%`, `500px`, or two values such as
  `50%,800px`), `quick-terminal-screen` (`main` is the primary monitor,
  `mouse` the one under the pointer) and `quick-terminal-animation-duration`
  (seconds, `0` for none) work as in Ghostty. With "Show animations in
  Windows" off it appears at once; Windows 7 without Aero slides it too.
- `quick-terminal-autohide = true` hides it when you switch to another
  program (Ghostty's default outside macOS is `false`).
  `quick-terminal-keyboard-interactivity = none` keeps it from ever taking
  the keyboard. `quick-terminal-space-behavior` and the `gtk-` keys are
  accepted and have no effect on Windows.
- `voyager7 +toggle-quick-terminal [--class=CLASS]` toggles it from a
  shortcut, a script or another hotkey program, and starts Voyager7 if it
  is not running.
- A `global:` key another program (or another Voyager7 started with a
  different `--class`) already uses can't be registered: Voyager7 says so
  once in a toast and the binding still works inside Voyager7's windows.
  `global:` works for other actions too: `new_window`, `quit`,
  `close_all_windows` and `reload_config` from anywhere; any other action
  in the Voyager7 window in front.

## Toasts and progress

As in Ghostty on Linux, copying shows a "Copied to clipboard" toast near the
bottom of the window for three seconds, with a × to dismiss it. It appears for
every copy to the system clipboard: the copy key binding, the context menu,
right-click copy, `copy-on-select = clipboard` or `both`, and programs that
write it with OSC 52 (Claude Code's auto-copy, for example). `copy-on-select =
true` stands for Ghostty's selection clipboard and shows no toast. A successful
reload shows "Reloaded the configuration". `app-notifications` controls both,
with Ghostty's syntax (`no-clipboard-copy`, `false`, ...). The toast is drawn
like a Windows tooltip, in the system's own visual style and tooltip font, so it
matches each Windows version and theme, including Classic and High Contrast. It
never takes focus or keystrokes; hovering it pauses its timer. Each window
shows one toast at a time: a new message replaces it at once and the same
message restarts its timer, so a burst of copies leaves one toast that goes
away three seconds after the last copy. (Ghostty on Linux queues them
instead.) It fades in and
out unless Windows' animation or tooltip-fade settings are off.

Programs report progress with OSC 9;4 (`ESC ] 9 ; 4 ; state ; percent ST`, the
ConEmu and Windows Terminal protocol): 0 removes it, 1 sets a percentage, 2 is
an error, 3 is indeterminate and 4 is paused. A thin bar along the top of the
terminal shows it: the percentage fills the bar, no percentage bounces a
segment back and forth, error is red and paused is amber. A report the program
stops updating disappears after 15 seconds, as in Ghostty; a hard reset (RIS)
removes it. Background tabs show their progress as a line along the bottom of
the tab, and the taskbar button mirrors it (`v7-taskbar-progress`).
`progress-style = false` ignores all of it.

### Command-finish notifications and the bell

As in Ghostty, Voyager7 can tell you when a long command finishes. Shells mark
each command with OSC 133 (`C` when it starts, `D` with its exit code when it
ends), and Voyager7 times them per split. The keys are Ghostty's, with its
defaults:

- `notify-on-command-finish = never|unfocused|always` (default `never`):
  `unfocused` only when that split doesn't have the keyboard focus.
- `notify-on-command-finish-action = bell,no-notify` (default): ring the bell,
  show a desktop notification, or both (`notify` alone keeps the bell, as in
  Ghostty; `no-bell,notify` for the notification only).
- `notify-on-command-finish-after = 5s` (default): only commands that ran
  longer, in Ghostty's duration syntax (`1m30s`, `250ms`).
- **Notify on Next Command Finish** in the terminal's right-click menu turns
  it on for the next command in that split only, whatever
  `notify-on-command-finish` says; it shows a check mark while on. As in
  Ghostty it still uses the action and the 5 s minimum, so with the defaults it
  rings the bell (taskbar flash and 🔔 in the title) and shows no desktop
  notification; add `notify` to `notify-on-command-finish-action` for one. Ghostty has no key binding or palette entry
  for it, so neither has Voyager7.

The notification reads like Ghostty's: "Command Succeeded" or "Command Failed"
and "Command took 1m 5s 230ms and exited with code 2." It is a notification
area balloon on Windows 7 and a toast on Windows 10 and 11. As in Ghostty, each
split keeps up to 64: a full split drops its first one, and the same text again
replaces the earlier one. A split's notifications all go when you focus that
split, when you click one of them (which shows that tab and split), and when
the split or window closes; one sent to a focused split goes after three
seconds. On Windows 10 and 11 each toast stays in the Action Center until then
and is removed from it when its notification goes. Windows pops up one toast at
a time for Voyager7's icon and drops one cut short by the next, so a
notification that comes while another is on screen pops up when that one has
gone (about six seconds); one withdrawn while it waits never shows. Windows 7
shows one balloon at a time and has no Action Center, so a new notification
replaces the balloon on screen. The notification-area icon stays while any
notification is outstanding; its tooltip and a click on it are the newest
one's.

The bell rings for BEL (Ctrl+G; at most every 100 ms) and for finished
commands. `bell-features` has Ghostty's defaults, which make no sound:
`attention` flashes the taskbar button until the window is activated, and
`title` puts "🔔 " before the tab title until that split has the focus (on
Windows 7 only in the tab: the native title bar and taskbar can't draw emoji
there and would show a box). For a sound, add it to the defaults:

- `bell-features = system` plays Windows' "Default Beep" sound (Control Panel,
  Sound, Sounds).
- `bell-features = audio` with `bell-audio-path = C:\sounds\bell.wav` plays a
  WAV, MP3 or WMA file at `bell-audio-volume` (0 to 1, default 0.5). As in
  Ghostty, a relative path is relative to the config file that sets it, `~/`
  is your profile folder, and a leading `?` makes a missing file no error.

`border` is accepted but does nothing yet.

What sends the marks:

| Shell | Windows 10 and 11 (ConPTY) | Windows 7 (hook) |
|---|---|---|
| cmd | Voyager7's shell integration: `D` in `PROMPT`, `C` when Enter submits the line. cmd can't report an exit code, so it says "Command Finished" and "Command took 3s." | Nothing (no shell integration on Windows 7) |
| Windows PowerShell, pwsh | Voyager7's shell integration, with the exit code (the native program's, else 1 for a failure). `C` needs PSReadLine. | Nothing |
| Nushell | Its own OSC 133 (`shell_integration.osc133`, on by default) | The same, through the hook |
| bash, zsh, fish (also over ssh) | Only if their prompt sends OSC 133 (Ghostty's shell integration isn't installed by Voyager7) | The same |

The bundled ConPTY forwards `C` and `D` but drops the prompt marks `A` and
`B`. Inbox ConPTY (`v7-conpty = system`) places all of them out of order, so
Voyager7 keeps only `C` and `D` there.

## 80- and 132-column mode

Applications can enable DECCOLM with DEC private mode 40. With ConPTY, the active
tab fits the window to 80 or 132 columns while keeping the current row count.
A hard reset forwarded by ConPTY returns from 132-column mode to 80. The
Windows 10 inbox provider can consume the reset and omit screen alignment
output. The bundled provider forwards both. The window fits as many whole
cells as the monitor work area allows. Maximised, snapped and interactively
resized windows keep their bounds. The terminal retains the requested width
and the viewport can clip it.

A background tab updates its terminal grid without resizing the shared window.
Switching tabs preserves the window size. A manual window resize fits all tab
grids to the new dimensions.

On Windows 7, DECCOLM written as VT through the hook (for example `type` of a
file with `ESC[?40h ESC[?3h`) widens the window the same way. The console agent
resizes its hidden console to match before it applies later output, as a
window resize does, so `mode con` and programs that read the console size see
132 columns. RIS from 132 columns and `ESC[?3l` return it to 80. Programs that
draw through the console API, including Cygwin on Windows 7, which emulates
escape sequences itself and drops DECCOLM as plain conhost does, stay at 80
columns. With `v7-win7-vt = false` the sequence is shown as text.

## Default terminal

On Windows 11 and Windows 10 22H2, Settings > **Default terminal** makes
Voyager7 the terminal that console programs open in when started from Run,
Explorer or the Start menu, like Windows Terminal's "Default terminal
application". The choices are Let Windows decide, Windows Console Host,
Voyager7 and, when installed, Windows Terminal. The setting is per user, is
written only when you pick an entry, and uninstalling Voyager7 puts back what
was there before. Each console opens in a new Voyager7 window. Windows hands
the console to Microsoft's OpenConsole first, so Voyager7 needs the newer
ConPTY component (installed by default) or Windows Terminal. "Let Windows
decide" means the console window on Windows 10 and Windows Terminal on
Windows 11. Unpackaged programs cannot appear in Windows Terminal's or
Windows Settings' own lists. Because of that, Windows Terminal's Settings
shows "Let Windows decide" while Voyager7 is the default and writes it back
on any Save, which takes the default away from Voyager7. Voyager7's Settings
always shows the real current default and says when another app changed it;
pick Voyager7 again to get it back. See
[ADR 0014](docs/adr/0014-default-terminal.md).

Windows 7, 8.1 and older Windows 10 builds have no such setting. There,
Settings > **Default terminal** offers Windows Console Host and **Voyager7
(hook)**: Voyager7 then loads a small hook (`v7-defterm.dll`) into Explorer
at logon (a per-user Run entry, no administrator), and console programs that
Explorer starts (Run box, Start menu, double-click) open in a Voyager7 tab
instead of a console window. The program's exit code still reaches whoever
started it, and if Voyager7 cannot open, the program runs in a normal
console window. Some antivirus programs report or block loading a DLL into
Explorer; then consoles keep opening in console windows. Programs run as
administrator, and those started by other programs than Explorer, keep
their console window. `v7-default-terminal-exclude = far.exe, game.exe`
names programs that always keep theirs. Choosing Windows Console Host (or
uninstalling) removes the Run entry and unloads the hook. The DLL comes with
the Setup and the ZIP; standalone-min needs it beside `voyager7.exe`. See
[ADR 0015](docs/adr/0015-default-terminal-hook.md).

## Windows alpha packages

Build release packages with `cargo xtask package` (Rust, Zig, LLVM resource tools,
Python 3 and curl). Outputs go to `dist/`:

- Run `Voyager7-Setup.exe` for a per-user install, defaulting to
  `%LOCALAPPDATA%\Programs\Voyager7`. Fonts, a Start menu shortcut and user PATH
  are enabled by default. The Nerd Font symbols component (Symbols
  Nerd Font 3.4.0, the symbols font Ghostty embeds) is checked by default too, so prompt icons from fish, starship
  and the like render with no config change; untick it to leave it out. The
  Nostalgia pixel font component (ANAKRON, for `v7-nostalgia`) is checked by
  default as well. On Windows 10 build 17763 or later, the recommended
  modern console host is enabled too. "Add 'Open in Voyager7' to the Explorer
  context menu" (checked by default) adds "Open in Voyager7" to the menu of a
  folder, a folder's or the desktop's background, a drive and a library's
  background; it opens a Voyager7 window in that folder (on Windows 11 under
  "Show more options", see [ADR 0018](docs/adr/0018-explorer-context-menu.md)).
  Updates retain your choices and settings.
  Uninstall through Programs and Features / Apps & Features; settings are kept
  unless you explicitly select their removal. Alpha packages are unsigned.
- Extract `voyager7-<version>-win64.zip` to use the portable package. Keep
  `voyager7.com` beside `voyager7.exe`, the optional `fonts/` directory, and the
  included license notices. `fonts/SymbolsNerdFont-Regular.ttf` adds Nerd Font symbols;
  delete it to fall back to system fonts for them. `fonts/anakron-8x12.v7bf.z`
  is the nostalgia pixel font; without it nostalgia uses Terminal. The modern `conpty.dll` and `OpenConsole.exe` are
  optional Windows 10 1809+ sidecars; older Windows uses its supported backend.
- `voyager7-<version>-win64-standalone-min.exe` is the bare executable, without
  bundled fonts or ConPTY. The standalone-full executable is still pending.

Use `voyager7 +version` through the `.com` helper for synchronous cmd and
PowerShell output, exit codes, pipes and redirection.

`voyager7 +version` (or `--version`) prints, in Ghostty's `+version` layout,
the version, channel and commit, and the build config: the Rust toolchain,
build mode, cosmic-text, the D3D11 device the Renderer would get (hardware or
WARP, feature level, adapter), and libghostty-vt with its Ghostty pin, patch
count and Zig version. `voyager7 +version --full` adds what a bug report needs:
the Windows product, release, build.UBR, edition, architecture, DWM
composition, theme (Aero, Basic or Classic on Windows 7) and DPI; the Backend
a new tab would start with (bundled OpenConsole or system ConPTY, or the
Windows 7 Hook and Scraper), `v7-conpty` and the default terminal; and the
install: installer scope, portable ZIP or standalone-min, each installer
checkbox against the files actually beside the exe, and the configuration
files in use. It only reads (registry, files, one device-only D3D11 probe),
starts no process, and prints paths relative to `%LOCALAPPDATA%`, `%APPDATA%`
or `%USERPROFILE%`, so the output can be pasted into an issue as is. The
Command Palette's "Copy Version Info to Clipboard"
(`v7_copy_version_info`) copies the `--full` text. Ordinary `voyager7` GUI
startup returns immediately. CLI actions also support Nushell and Git Bash,
including mintty pipes. Direct exe CLI use still supports `start /wait`.
New shells see the installer-updated PATH; already-open shells retain their
existing environment.

Silent install: `Voyager7-Setup.exe /S`, optionally followed by a quoted
`"/D=C:\path to\Voyager7"`, `/nofonts`, `/noemoji`, `/noshortcut`, `/nopath`,
`/noconpty`, `/nocontextmenu`, `/nonerdfont` to leave out the Nerd Font symbols (`/nerdfont` adds them back),
or `/noanakron` to leave out the nostalgia pixel font (`/anakron` adds it back). Silent uninstall: `uninstall.exe /S`; add `/settings` only to
remove the known user config files too. See
[ADR 0011](docs/adr/0011-windows-packaging.md) for scope and alpha limits.

The Windows 7 Backend can be forced for testing with `v7-conpty = scraper`
(`--v7-conpty=scraper`). It is selected automatically when the system ConPTY
API is absent. It runs a private agent mode of the same executable, with a hidden
console per Surface, and injects `v7-hook.dll` into x64 children so console and VT
output stream directly while the Scraper handles 32-bit (WOW64) and unhooked children
(or all output when `v7-win7-vt = false` or the hook DLL is unavailable). Pure scraping
without the hook can lose output that leaves the retained console buffer between polls.

## FAQ

### Over Plink on Windows 7, why do Right arrow, the remote size and Ctrl+C misbehave?

That is how Plink 0.85 works on a Windows 7 console, and plain conhost shows the same
three things:

- Plink reads the console with `ReadFile` and only processed input (mode `0x1`). Arrow
  keys produce no characters that way, so Right never reaches the remote shell.
- Plink asks for an 80×24 terminal and never sends a new size. Run
  `stty rows R cols C` after login.
- With processed input, Ctrl+C is a `CTRL_C_EVENT` for every program on the console.
  Plink exits, and a batch file that started it asks "Terminate batch job (Y/N)?".

Win32-OpenSSH's `ssh.exe` reads raw input with window events in Voyager7: arrows, Ctrl+C
and resizes reach the remote side. In plain Windows 7 conhost it cannot, because it
needs a console with VT support.
