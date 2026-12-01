# Voyager7

A terminal emulator for 64-bit Windows 7 and later, built in Rust on
[libghostty-vt](https://github.com/ghostty-org/ghostty) and Direct3D 11.

Version 1.0.0 runs interactively on 64-bit Windows 7 SP1 (Hook + Scraper) and
Windows 10 1809+ (ConPTY), with tabs, splits, Ghostty configuration and CLI
actions, native Settings and Inspector windows, and a Windows installer.
Packages are unsigned, so SmartScreen may warn on first run.

Download it from the [releases page](https://github.com/StackFlip/Voyager7/releases),
then see [Install](install.md). The source is on
[GitHub](https://github.com/StackFlip/Voyager7).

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

There are three packages (see [Install](install.md) for silent-install flags, sidecars, and
`+version --full`):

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

<!-- SCREENSHOTS: delete this line and the last one when docs/images has the files.

## Screenshots

The same cmd window in each, so only the window itself changes.

### Windows 10

<div class="v7-gallery">
<figure>
<a href="images/win10-no-tabs.png"><img src="images/win10-no-tabs.png" alt="Voyager7 on Windows 10 running cmd, without a tab bar" loading="lazy"></a>
<figcaption>One tab with <code>window-show-tab-bar = auto</code>: no tab bar.</figcaption>
</figure>
<figure>
<a href="images/win10-tabs.png"><img src="images/win10-tabs.png" alt="Voyager7 on Windows 10 running cmd, with the tab bar" loading="lazy"></a>
<figcaption><code>window-show-tab-bar = always</code>, the default.</figcaption>
</figure>
</div>

### Windows 7: Aero

<div class="v7-gallery">
<figure>
<a href="images/win7-aero-no-tabs.png"><img src="images/win7-aero-no-tabs.png" alt="Voyager7 on Windows 7 with the Aero theme running cmd, without a tab bar" loading="lazy"></a>
<figcaption>One tab with <code>window-show-tab-bar = auto</code>: no tab bar.</figcaption>
</figure>
<figure>
<a href="images/win7-aero-tabs.png"><img src="images/win7-aero-tabs.png" alt="Voyager7 on Windows 7 with the Aero theme running cmd, with the tab bar" loading="lazy"></a>
<figcaption><code>window-show-tab-bar = always</code>, the default.</figcaption>
</figure>
</div>

### Windows 7: Basic

<div class="v7-gallery">
<figure>
<a href="images/win7-basic-no-tabs.png"><img src="images/win7-basic-no-tabs.png" alt="Voyager7 on Windows 7 with the Windows 7 Basic theme running cmd, without a tab bar" loading="lazy"></a>
<figcaption>One tab with <code>window-show-tab-bar = auto</code>: no tab bar.</figcaption>
</figure>
<figure>
<a href="images/win7-basic-tabs.png"><img src="images/win7-basic-tabs.png" alt="Voyager7 on Windows 7 with the Windows 7 Basic theme running cmd, with the tab bar" loading="lazy"></a>
<figcaption><code>window-show-tab-bar = always</code>, the default.</figcaption>
</figure>
</div>

### Windows 7: Classic

<div class="v7-gallery">
<figure>
<a href="images/win7-classic-no-tabs.png"><img src="images/win7-classic-no-tabs.png" alt="Voyager7 on Windows 7 with the Windows Classic theme running cmd, without a tab bar" loading="lazy"></a>
<figcaption>One tab with <code>window-show-tab-bar = auto</code>: no tab bar.</figcaption>
</figure>
<figure>
<a href="images/win7-classic-tabs.png"><img src="images/win7-classic-tabs.png" alt="Voyager7 on Windows 7 with the Windows Classic theme running cmd, with the tab bar" loading="lazy"></a>
<figcaption><code>window-show-tab-bar = always</code>, the default.</figcaption>
</figure>
</div>

SCREENSHOTS -->

## In use

<div class="v7-gallery">
<figure>
<a href="images/demo-nushell.png"><img src="images/demo-nushell.png" alt="Nushell on Windows 7 in Voyager7, listing files as a table" loading="lazy"></a>
<figcaption>Nushell on Windows 7.</figcaption>
</figure>
<figure>
<a href="images/demo-arabic.png"><img src="images/demo-arabic.png" alt="The Universal Declaration of Human Rights in Arabic, shown right to left with joined letters" loading="lazy"></a>
<figcaption>Arabic, right to left (shaped by cosmic-text).</figcaption>
</figure>
<figure>
<a href="images/demo-splits.png"><img src="images/demo-splits.png" alt="Voyager7 with four tabs and a split tab: Nushell, cmd and Windows PowerShell side by side" loading="lazy"></a>
<figcaption>Tabs, shell profiles and splits.</figcaption>
</figure>
<figure>
<a href="images/demo-kitty.png"><img src="images/demo-kitty.png" alt="The kitty graphics demo in Voyager7 on Windows 7" loading="lazy"></a>
<figcaption>Kitty graphics on Windows 7.</figcaption>
</figure>
<figure>
<a href="images/demo-truecolor.png"><img src="images/demo-truecolor.png" alt="The truecolor demo: smooth gray, red, green, blue and rainbow ramps" loading="lazy"></a>
<figcaption>24-bit colour.</figcaption>
</figure>
<figure>
<a href="images/demo-nostalgia.png"><img src="images/demo-nostalgia.png" alt="cmd in the Windows console on the left and in Voyager7 with the ANAKRON bitmap font on the right" loading="lazy"></a>
<figcaption>The old console look: conhost (left), Voyager7 with <code>v7-nostalgia = true</code> (right). It uses the bundled ANAKRON 8x12 bitmap font, so it looks the same everywhere; <code>v7-nostalgia-font = terminal</code> picks Windows' own Terminal raster font instead.</figcaption>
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
