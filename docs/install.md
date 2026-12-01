# Installer flags and packaging

Looking for the quick download and setup guide? See [Download and install](download.md).

## Windows packages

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
  "Show more options", see [ADR 0018](adr/0018-explorer-context-menu.md)).
  Updates retain your choices and settings.
  Uninstall through Programs and Features / Apps & Features; settings are kept
  unless you explicitly select their removal. Packages are unsigned.
- Extract `voyager7-<version>-win64.zip` to use the portable package. Keep
  `voyager7.com` beside `voyager7.exe`, the optional `fonts/` directory, and the
  included license notices. `fonts/SymbolsNerdFont-Regular.ttf` adds Nerd Font symbols;
  delete it to fall back to system fonts for them. `fonts/anakron-8x12.v7bf.z`
  is the nostalgia pixel font; without it nostalgia uses Terminal. The modern `conpty.dll` and `OpenConsole.exe` are
  optional Windows 10 1809+ sidecars; older Windows uses its supported backend.
- `voyager7-<version>-win64-standalone-min.exe` is the bare executable, without
  bundled fonts or ConPTY. The standalone-full executable is still pending.

## CLI startup and version info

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

## Silent install and uninstall

Silent install: `Voyager7-Setup.exe /S`, optionally followed by a quoted
`"/D=C:\path to\Voyager7"`, `/nofonts`, `/noemoji`, `/noshortcut`, `/nopath`,
`/noconpty`, `/nocontextmenu`, `/nonerdfont` to leave out the Nerd Font symbols (`/nerdfont` adds them back),
or `/noanakron` to leave out the nostalgia pixel font (`/anakron` adds it back). Silent uninstall: `uninstall.exe /S`; add `/settings` only to
remove the known user config files too. See
[ADR 0011](adr/0011-windows-packaging.md) for packaging scope and limits.

## Sidecar fonts

Fetch the pinned, SHA-256-verified font and ConPTY sidecars with `cargo xtask sidecar`
(requires `curl` and Python 3). Copy `build/sidecar/fonts/` beside `voyager7.exe` as
`fonts/`, including `LICENSE`, `NotoEmoji-OFL.txt`, `NotoEmoji-Mono-OFL.txt`,
`SymbolsNerdFont-LICENSE.txt`, and `ANAKRON-OFL.txt` (ANAKRON for `v7-nostalgia` is copied
from `crates/v7-text/data/`). The default family is Cascadia Mono, then Consolas,
then the fallback chain; `--font PATH` explicitly selects a different primary.
Fonts and downloaded archives stay in ignored `build/` storage.
See [the font manifest](guides/emoji-sidecars.md) for upstream pins, hashes, formats
and the monochrome version difference from Ghostty.

## Forcing the Windows 7 Backend

The Windows 7 Backend can be forced for testing with `v7-conpty = scraper`
(`--v7-conpty=scraper`). It is selected automatically when the system ConPTY
API is absent. It runs a private agent mode of the same executable, with a hidden
console per Surface, and injects `v7-hook.dll` into x64 children so console and VT
output stream directly while the Scraper handles 32-bit (WOW64) and unhooked children
(or all output when `v7-win7-vt = false` or the hook DLL is unavailable). Pure scraping
without the hook can lose output that leaves the retained console buffer between polls.
