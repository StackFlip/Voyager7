# Voyager7

A terminal emulator for 64-bit Windows 7 and later, built in Rust on
[libghostty-vt](https://github.com/ghostty-org/ghostty) and Direct3D 11.

<div class="v7-download">
<div class="v7-actions">
<a class="v7-btn v7-btn-primary" href="https://github.com/StackFlip/Voyager7/releases/latest/download/Voyager7-Setup.exe">
<svg class="v7-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M8 1.5a.75.75 0 0 1 .75.75v6.69l2.22-2.22a.75.75 0 1 1 1.06 1.06l-3.5 3.5a.75.75 0 0 1-1.06 0l-3.5-3.5a.75.75 0 1 1 1.06-1.06l2.22 2.22V2.25A.75.75 0 0 1 8 1.5ZM2.75 13a.75.75 0 0 0 0 1.5h10.5a.75.75 0 0 0 0-1.5H2.75Z"/></svg>
Download for Windows
</a>
<a class="v7-btn v7-btn-secondary" href="download.html">Install guide &amp; other downloads</a>
</div>
<p class="v7-download-meta">64-bit Windows 7 SP1 and later · Voyager7-Setup.exe (about 16 MB) · <a href="https://github.com/StackFlip/Voyager7/releases">All releases</a> · <a href="https://github.com/StackFlip/Voyager7">Source on GitHub</a></p>
</div>

Version 1.0.0 runs interactively on 64-bit Windows 7 SP1 (Hook + Scraper) and
Windows 10 1809+ (ConPTY), with tabs, splits, Ghostty configuration and CLI
actions, native Settings and Inspector windows, and a Windows installer.
Packages are unsigned, so SmartScreen may warn on first run.

## Goal

- Run on **64-bit Windows 7 SP1** (x64 only) without VxKex, Cygwin, or a system-wide shim.
- Use **libghostty-vt** as the VT engine and run natively on **Windows 10 1809+** via ConPTY
  from the same binary.
- Be noticeably better than ConEmu on Windows 7: faster output and correct modern VT
  programs. Nushell on Windows 7 scrolls, rewraps and keeps a usable prompt in Voyager7; in
  ConEmu 230724 its viewport jumps and its output stalls (see [Performance](performance.md)).
- Be **100% compatible with Ghostty** on Windows. Every Ghostty config loads without errors
  today; [Ghostty compatibility](ghostty-compatibility.md) tracks the rest.
- Stay **small, fast, and standalone** in the mould of [File Pilot](guides/filepilot.md):
  one executable, in-box system DLLs only, zero idle CPU, one instanced draw call per frame.
- Later: Linux (`wgpu`) and macOS ports.

## Getting started

For step-by-step setup, see [Download and install](download.md). There are three
packages (see [Installer flags and packaging](install.md) for silent-install flags,
sidecars, and `+version --full`):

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
`voyager7 +show-config --default --docs` from a shell. Every key is in the
[configuration reference](reference/config.md).

## Screenshots

The same cmd window in each, so only the window itself changes. Click a picture
to see it full size.

<div class="v7-viewer" data-kind="windows">
<div class="v7-controls">
<div class="v7-tabs" role="tablist" aria-label="Windows version">
<button type="button" role="tab" data-os="win10" aria-selected="true">Windows 10</button>
<button type="button" role="tab" data-os="win7" aria-selected="false">Windows 7</button>
</div>
<div class="v7-tabs v7-subtabs v7-away" role="tablist" aria-label="Windows 7 theme">
<button type="button" role="tab" data-theme="aero" aria-selected="true">Aero</button>
<button type="button" role="tab" data-theme="basic" aria-selected="false">Basic</button>
<button type="button" role="tab" data-theme="classic" aria-selected="false">Classic</button>
</div>
</div>
<div class="v7-viewer-body">
<div class="v7-tabs v7-side" role="tablist" aria-label="Tab bar" aria-orientation="vertical">
<button type="button" role="tab" data-bar="tabs" aria-selected="true">Tabs</button>
<button type="button" role="tab" data-bar="no-tabs" aria-selected="false">No tabs</button>
</div>
<figure class="v7-stage">
<div class="v7-frame">
<img src="images/win10-tabs.png" alt="Voyager7 on Windows 10 running cmd, with the tab bar">
<span class="v7-hint" aria-hidden="true">Click to enlarge</span>
</div>
<figcaption><code>window-show-tab-bar = always</code>, the default.</figcaption>
</figure>
</div>
</div>

## In use

<div class="v7-viewer" data-kind="pictures">
<div class="v7-controls">
<div class="v7-tabs" role="tablist" aria-label="Picture">
<button type="button" role="tab" data-shot="demo-nushell" data-alt="Nushell on Windows 7 in Voyager7, listing files as a table" data-caption="Nushell on Windows 7." aria-selected="true">Nushell</button>
<button type="button" role="tab" data-shot="demo-arabic" data-alt="The Universal Declaration of Human Rights in Arabic, shown right to left with joined letters" data-caption="Arabic, right to left (shaped by cosmic-text)." aria-selected="false">Arabic</button>
<button type="button" role="tab" data-shot="demo-splits" data-alt="Voyager7 with four tabs and a split tab: Nushell, cmd and Windows PowerShell side by side" data-caption="Tabs, shell profiles and splits." aria-selected="false">Splits</button>
<button type="button" role="tab" data-shot="demo-kitty" data-alt="The kitty graphics demo in Voyager7 on Windows 7" data-caption="Kitty graphics on Windows 7." aria-selected="false">Kitty graphics</button>
<button type="button" role="tab" data-shot="demo-truecolor" data-alt="The truecolor demo: smooth gray, red, green, blue and rainbow ramps" data-caption="24-bit colour." aria-selected="false">Truecolor</button>
<button type="button" role="tab" data-shot="demo-nostalgia" data-alt="cmd in the Windows console on the left and in Voyager7 with the ANAKRON bitmap font on the right" data-caption="The old console look: conhost (left), Voyager7 with &lt;code&gt;v7-nostalgia = true&lt;/code&gt; (right). It uses the bundled ANAKRON 8x12 bitmap font, so it looks the same everywhere; &lt;code&gt;v7-nostalgia-font = terminal&lt;/code&gt; picks Windows&#x27; own Terminal raster font instead." aria-selected="false">Nostalgia</button>
</div>
</div>
<figure class="v7-stage">
<div class="v7-frame">
<img src="images/demo-nushell.png" alt="Nushell on Windows 7 in Voyager7, listing files as a table">
<span class="v7-hint" aria-hidden="true">Click to enlarge</span>
</div>
<figcaption>Nushell on Windows 7.</figcaption>
</figure>
</div>

## Features

- **[Configuration, themes and CLI](configuration.md):** Ghostty configuration superset
  (`v7-*` extensions), 822 built-in themes (`+list-themes`), native Settings editor, and
  Ghostty `+action` CLI including `+ssh`.
- **[Tabs and titles](tabs-and-titles.md):** File Pilot-style GPU tab strip (native
  caption on Windows 10, native Aero caption on Windows 7), per-tab taskbar thumbnails, and
  manual tab/window/split titles.
- **[Shell profiles and drag-and-drop](shell-profiles.md):** automatic detection of
  installed shells and WSL distributions, Windows Terminal JSON fragments, taskbar jump list,
  and shell-aware path quoting when dropping files.
- **[Splits](splits.md):** horizontal and vertical splits with independent Backends,
  zoom, resize overlay, per-split search, and Ghostty key bindings.
- **[Quick terminal](quick-terminal.md):** edge-docked drop-down terminal bound with
  `global:` hotkeys or `voyager7 +toggle-quick-terminal`.
- **[Keyboard selection, URLs and moving tabs](keyboard-selection-and-urls.md):**
  `adjust_selection`, block selection, Mark mode (`Ctrl+Shift+M`), rich HTML/RTF clipboard
  copy, Ctrl+click links, and tab tear-off/drag.
- **[Kitty graphics](kitty-graphics.md):** inline, file, and shared-memory images,
  Unicode placeholders, and animation on bundled ConPTY and the Windows 7 Hook.
- **[Right-to-left text and complex scripts](adr/0007-paragraph-bidi-policy.md):**
  per-row implicit BiDi reordering (UAX #9) with logical cursor and selection mapping, Arabic
  joining and shaping across cells, combining marks, and per-cluster fallback fonts (`v7-bidi`,
  `v7-bidi-base`). Levels resolve per row rather than across wrapped paragraphs, BiDi escape
  sequences are not implemented yet, and mixed Arabic/Latin paragraphs stay left-to-right under
  `auto` ([known limits in ADR 0007](adr/0007-paragraph-bidi-policy.md#consequences)).
- **[Toasts, progress and notifications](notifications.md):** clipboard/reload tooltips,
  OSC 9;4 progress bars and taskbar progress, OSC 133 command-finish alerts, and configurable
  bell.
- **[80- and 132-column mode](column-modes.md):** DECCOLM (`ESC[?40h`, `ESC[?3h`/`?3l`)
  window and console resizing on ConPTY and Windows 7.
- **[Default terminal](default-terminal.md):** native default-terminal registration on
  Windows 10 22H2/11 and optional Explorer hook (`v7-defterm.dll`) on Windows 7 to 10.

## Acknowledgements

Thanks to [cosmic-text](https://github.com/pop-os/cosmic-text), which serves as Voyager7's
`no_std` Text Engine on every platform, including Windows 7. It gives Voyager7 OpenType shaping
through HarfRust (including Arabic joining and complex-script shaping), glyph and color-emoji
rasterization through swash, and font database and fallback handling over our loaded fonts.

Voyager7 is also built on [Ghostty](https://github.com/ghostty-org/ghostty): `libghostty-vt`
is the VT engine, and Ghostty defines the configuration, theme, and `+action` CLI model.

## License

Voyager7's own code is MIT-licensed; see
[LICENSE](https://github.com/StackFlip/Voyager7/blob/main/LICENSE). Bundled components
(libghostty-vt, Ghostty data, ConPTY sidecars, Rust crates, and sidecar fonts) keep their own
licences; see [licenses/](https://github.com/StackFlip/Voyager7/tree/main/licenses) and the
`NOTICE` file shipped with release packages. The standalone executable prints the same texts
with `voyager7 +show-licenses`.
