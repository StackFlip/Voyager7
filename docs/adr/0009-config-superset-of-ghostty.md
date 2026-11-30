---
status: accepted
date: 2026-11-06
owner-approved: true
---

# Configuration is a superset of pinned Ghostty

Compatibility is one-way: Ghostty configuration files are accepted by Voyager7;
Voyager7 files need not load in Ghostty. Implemented equivalents use Ghostty's
names, values, meaning and defaults. Unknown keys warn; known keys without an
implementation produce one `not supported yet` diagnostic per key. Neither is a
fatal error. The factual inventory is generated from pinned Config.zig fields
and compatibility aliases by `scripts/gen-ghostty-keys.py`; no parser code is
copied. Regenerate when updating the vendor pin.

On Windows load `%APPDATA%\Voyager7\config`, then `config.ghostty`. Ghostty uses
`$XDG_CONFIG_HOME/ghostty/config`, then `config.ghostty`; Voyager7 deliberately
uses the Windows roaming application data directory and its own product name.
`--config PATH` selects an explicit file instead. Relative `config-file` paths
are relative to their containing file; CLI include paths use the working
directory. Includes are deferred until after the defining configuration, in
insertion order, with duplicate/cycle detection. Tilde-prefixed include paths
use `%USERPROFILE%` on Windows. `?` suppresses missing-file
diagnostics. Empty values reset implemented scalar settings; repeatable entries
are preserved in order. Comments occupy whole lines, so `#RRGGBB` is a value.
CLI `--key=value` uses the same keys. The documented space-separated bidi CLI
forms are `--v7-bidi VALUE` and `--v7-bidi-base VALUE`. The developer override `--no-bidi` remains unchanged.

Like Ghostty, Voyager7 writes a commented template (Ghostty's
`config-template`, adapted: Voyager7's path, CLI, README and reload key) to
`%APPDATA%\Voyager7\config` at start-up when neither default file exists,
and Open configuration file and Settings' Apply start a missing file from it.
It sets nothing and is never written over an existing file
(`v7_core::config_template`, owner request 2026-11-29).

`window-theme` is implemented with Ghostty's values, default and `auto` rule
(dark unless the configured background's perceived luminance is above one
half) for Voyager7's own windows: Settings, the Inspector, About, the command
palette, menus, prompts, notices and title bars (`v7_core::window_theme`,
owner decision 2026-11-29: "it's the app UI theme, so reuse Ghostty's key").
`system` follows Windows' app mode (`AppsUseLightTheme`, live on
`WM_SETTINGCHANGE` "ImmersiveColorSet"; Windows 10 1809 and later, light
before). `ghostty` behaves as `auto`: Ghostty's terminal-coloured header bar
is Linux-only, and the Windows 10 tab strip already takes the terminal
colours; under `light` or `dark` a strip whose terminal background has the
other brightness takes neutral title-bar colours. Dark is drawn by Voyager7
on every Windows version (custom-drawn buttons, check boxes and headers,
painted drop-down and spin faces, field frames and its own scroll bars),
because Windows 7 has no dark control theme; Windows 10 1809+ adds dark DWM
title bars and dark native menus. The native Windows 7 caption is unchanged.
High Contrast overrides the theme. Settings offers three of the values
(Automatic, Windows theme, Dark, Light; owner 2026-11-29); all five parse,
and `ghostty` shows as Automatic.

Diagnostics go to the existing stderr/debug output. `voyager7 +show-config PATH`
writes the loaded entries and diagnostics into a reviewable UTF-8 file and exits.
This alpha report is an input replay, not a full dump of effective defaults.
Startup limits are 128 includes, 1 MiB per file and 4096 entries/diagnostics.

Every Voyager7-only configuration key must start with `v7-`, reserving Ghostty's
key namespace for Ghostty semantics. The generated Ghostty inventory must not
contain any `v7-` keys; tests enforce both rules against the implemented inventory.
CLI config forms use the same names. No unprefixed legacy aliases are accepted:
`bidi`, `bidi-base` and `conpty` are unknown keys under the normal warning policy.

Voyager7 extensions are `v7-bidi = implicit|off` (default implicit),
`v7-bidi-base = auto|ltr|rtl` (default auto), per ADR 0007, and
`v7-conpty = auto|bundled|system` (default auto), per ADR 0012. Future extensions
include `v7-legacy-default-colors = true|false` (default true), which rewrites
only the adjacent separate SGR 37 then SGR 40 pair for the active bundled
provider. Empty resets to true; system fallback preserves bytes. Extensions
must use descriptive kebab-case names after `v7-` and document their defaults
and interaction with Ghostty equivalents. If Ghostty later adds an equivalent
key, accept Ghostty's key with Ghostty's semantics and keep ours as an alias.
A Ghostty key with different semantics must retain those semantics independently
of the Voyager7 extension.

`v7-win7-vt = true|false` defaults to true and resets to true on an empty
value. It interprets escape sequences from hooked Windows 7 console writes
without altering the application's reported console mode. False is
scraper-only: the hook never takes VT ownership, so a request to enable VT
output reaches Win7 conhost and fails there as it does natively, and the
scraper shows native cells. The hook keeps its input, resize, title and
directory duties. Reload applies the policy to new tabs. ConPTY and the
Windows 10 scraper are unaffected. See the
[Windows 7 backend notes](https://github.com/StackFlip/Voyager7/blob/main/docs/research/win7-backend-2026-11-11.md#default-vt-output-on-windows-7).

`v7-nostalgia = true|false` defaults to false and resets to false on an empty
value. True draws the terminal with a bitmap font on an integer pixel grid, for
the look of the classic Windows console (owner decision 2026-11-22; it replaces
`v7-font-antialias`, the thresholded-outline mode, which is removed with no
alias). Ghostty has no equivalent key: `freetype-load-flags = monochrome` only
thresholds outlines, the look the owner rejected, so it stays unsupported.

`v7-nostalgia-font = anakron|terminal` defaults to `anakron` and resets to it
on an empty value. `anakron` is ANAKRON 8x12 (SIL OFL 1.1, molarmanful/ANAKRON
at 6308ba7), packed from the pinned BDF by `cargo xtask anakron` into
`crates/v7-text/data/` (8,610 bytes compressed). Like every other font it is a
sidecar, not compiled in (owner decision 2026-11-22, the "Fonts ship as sidecar
files" rule): `fonts/anakron-8x12.v7bf.z` with `fonts/ANAKRON-OFL.txt`, the
optional "Nostalgia pixel font (ANAKRON)" setup component (category 5, checked
by default), carried by the ZIP and not by standalone-min, and named in NOTICE.
It is read only when nostalgia turns on. `terminal` reads
the system "Terminal" raster font through GDI at start-up (face, raster type,
OEM charset, fixed pitch and exact 8x12 metrics are verified, so a silent
substitution is rejected). If the requested font is unavailable (the ANAKRON
file missing or corrupt, or no exact Terminal strike) the other one draws and
Voyager7 says so once in the debug log and in the Inspector; with neither,
nostalgia stays off (`v7_text::nostalgia::choose`).

The cell is the font's 8x12 times a scale step `k = round(font-size / 12 * DPI /
96)` (at least 1), a pure function of font size and DPI, so font-size actions
step it. Nothing is resampled by a fraction: bitmap glyphs, sprites and
fallback glyphs are drawn on the 8x12 grid and every pixel becomes a `k`x`k`
block. Characters the bitmap font lacks are shaped as usual (bidi, Arabic
joining and cell-fit stretching are unchanged) at the size where the fallback
face's ascent plus descent spans the 12-pixel cell, thresholded on or off
(`alias::alias_mask`), widened to the bitmap font's stem weight, and enlarged
by `k`. Joining scripts keep device resolution from `k = 2`, where they read
much better; at `k = 1` they are not widened, which would fill the counters of
letters like meem at about 12 pixels. Colour emoji are unchanged. Bold and italic use the same bitmap
glyphs. Underline, strikethrough and the bar/underline cursor are whole font
pixels thick.

Box drawing, blocks, shades and Powerline: when the bitmap font has the whole
sprite range (ANAKRON has all 164), its own glyphs draw them. They join
seamlessly and look more designed than the sprites at 8x12 (staggered 25%/75%
shades as on VGA, distinct dash patterns, more open double lines); see the
comparison sheet in the nostalgia goldens test. A strike that lacks part of the
range (the Terminal font has only the CP437 subset) leaves the whole range to
Voyager7's sprites, drawn on the 8x12 base grid and enlarged, so lines from two
designs never meet. Window chrome (tab strip, caption) is unchanged. A colour
preset and a CRT shader are not part of it (owner decision). On 2026-11-27 the owner
approved the 1x/2x/3x reference images (`tests/golden/nostalgia-mixed-x*.png`),
kept Arabic at 1x on the bitmap grid, chose no 8514oem 10x20 strike for
125-150% scale, and kept the sprites for the whole range with the Terminal font.

Ghostty's `app-notifications` (`clipboard-copy`, `config-reload`, its
packed-struct syntax) and `progress-style` are implemented with Ghostty's
semantics. Two extensions refine `progress-style` and are off whenever it is
false: `v7-taskbar-progress = true|false` mirrors progress on the taskbar
button (`ITaskbarList3`, the Windows equivalent of a dock badge Ghostty lacks
on Linux), and `v7-title-progress = true|false` reads ConEmu's title
percentage, accepted only as a `[N%]` or `{N%}` (N from 0 to 100) at the start
or end of the title, set apart from the rest by whitespace; an OSC 9;4 report wins over it.
Both default to true and reset to true on an empty value.
`v7-taskbar-tabs = true|false` (default true, empty resets to true) gives each
tab its own taskbar thumbnail (`ITaskbarList3::RegisterTab` proxies, the
Windows counterpart of Ghostty's macOS native tabs in the Window menu) once a
window has two or more tabs; a window with one tab keeps Windows' own
whole-window thumbnail, peek and button progress. Background tabs' thumbnails
draw the hollow cursor of an unfocused window. It needs desktop composition
and changes nothing on the Windows 7 Basic and Classic themes. A Ghostty
`copy-on-select = true` targets the selection clipboard, which Windows lacks;
Voyager7 copies to the system clipboard there without the copy toast, which
`clipboard` and `both` show as in Ghostty.

`notify-on-command-finish`, `notify-on-command-finish-action`,
`notify-on-command-finish-after` and `bell-features` follow Ghostty's GTK
surface (`commandFinished`, `setBellRinging`) with its values, defaults and
text. Windows has no notification daemon, so a notification is a
notification-area balloon (Windows 7) that Windows 10 and 11 show as a toast.
Voyager7 tracks them as GTK's `desktop_notifications.zig` does
(`v7_core::desktop_notifications`): up to 64 per surface, the same text
replacing its earlier entry, a full surface dropping its first, three seconds
for one sent while focused, and all of a surface's withdrawn, including their
Action Center toasts, when it gets the focus or closes. `attention` is
`FlashWindowEx`. `system` is `MessageBeep` (Windows' "Default Beep", as GTK's
`gdk_surface_beep` is the desktop's alert sound). `audio` plays
`bell-audio-path` at `bell-audio-volume` (clamped to 0..1) through MCI's
`DirectShow` device, which takes WAV, MP3 and WMA where GTK's media stream
takes whatever GStreamer can play; the path resolves as Ghostty's `Path`
(relative to its config file, `~/`, optional `?`). `border` is accepted but
not acted on yet. Before Windows 10 the native caption and taskbar draw a box
for 🔔 and 🔍, so the title marks stay in the tab strip only there. Differences from Ghostty: a command whose shell sent no
exit code (cmd) gets Ghostty's "Command Finished" text instead of "exited with
code 0". An icon shows one balloon at a time. Windows 10 drops the toast of
a balloon cut short by the next one, so there each notification waits for the
previous pop-up to time out (`NIN_BALLOONTIMEOUT`, about six seconds) and every
one reaches the Action Center. Windows 7 has no Action Center: a new
notification replaces the balloon on screen while the others stay tracked
under the icon, whose tooltip and click are the newest one's. Windows doesn't
say which toast was clicked: Voyager7 takes the newest notification whose
toast has left the Action Center, else the balloon's. And toasts can only be
found by their text, so two windows showing the same text at once can remove
each other's toast.

Splits use Ghostty's keys with Ghostty's semantics and defaults:
`unfocused-split-opacity` (0.7, clamped to 0.15..1), `unfocused-split-fill`
(unset: the background), `split-divider-color`, `focus-follows-mouse`
(false), `split-inherit-working-directory` (true) and `split-preserve-zoom`
(`no-navigation`), implemented in `v7_core::splits`. Ghostty leaves an unset
`split-divider-color` to the platform: GTK draws its window chrome colour,
macOS darkens the background (8 % when light, 40 % when dark), which all but
vanishes on a dark background. Windows has no such chrome colour, so Voyager7
mixes a fifth of the foreground into the background: a clear one-pixel line,
lighter than a dark background and darker than a light one (the owner asked
on 2026-11-27 for a divider at least as visible as Ghostty's on Linux).
`resize-overlay` (`after-first`), `resize-overlay-position` (`center`) and
`resize-overlay-duration` (750ms, Ghostty's duration syntax) are implemented
in `v7_core::resize_overlay`: a resized surface shows its grid size,
"80 x 24", in a small label for that long. `after-first` skips a surface's
first size and `always` shows it too, as Ghostty documents (its GTK and macOS
front ends also wait a moment after creation before either shows anything).

As a Windows addition to Ghostty's Linux defaults, `alt+shift+arrow_*` are
also bound to `resize_split:<direction>,10` (`performable:`), Windows
Terminal's keys: Windows 10 and later reserve Win+Ctrl+arrows, so Ghostty's
`super+ctrl+shift+arrow_*`, which stay bound, may never arrive. The terminal
context menu is Ghostty's GTK `context_menu_model` (Copy, Paste; Clear,
Reset; Split, Tab and Window submenus; Config), followed by Voyager7's Command
Palette and Application Menu…, with Ghostty's "Notify on Next Command Finish".

## Search

Ghostty's search actions are implemented with its semantics: `start_search`
(default `ctrl+shift+f`), `end_search` (default `escape`), `search_selection`,
`navigate_search:next|previous` and `search:TEXT`, on libghostty-vt's own search
(`search.h`), so matching is Ghostty's: byte-exact except ASCII letters, across
soft wraps, over scrollback and both screens. `search-foreground`,
`search-background`, `search-selected-foreground` and
`search-selected-background` take Ghostty's defaults and `cell-foreground` /
`cell-background`. Keybinds accept Ghostty's `performable:` prefix; Ghostty's
search defaults use it, so Escape reaches the program unless a search or the
find bar is open. The find bar follows Ghostty's GTK overlay (top right, "n/m",
Enter/Shift+Enter, Esc). Deliberate differences: `end_search` also acts while
the bar is open without a needle (Ghostty passes that Escape on as well); F3
navigates like Enter (Windows convention); the bar cannot be dragged to another
corner; `search:TEXT` shows its text in an open bar. Each split has its own
search, as each Ghostty surface does; Voyager7 has one find bar per window,
which shows and edits the focused split's search.

## Selection and clipboard policy

This decision supersedes ADR 0008's defaults and clearing policy. Selection is
anchored to content through terminal mutations; typing data or starting IME
composition clears it by default, output alone does not. Pruned content must
never silently select replacement text. Reset and screen switches clear selection, following the VT engine. Erasing cells in place preserves row anchors and
copy returns their current contents (empty after a full erase). Pruning either
endpoint invalidates the whole selection, including copy. Selection clear on copy defaults false. Copy uses Ghostty's trim
policy and word boundaries (including U+0000). Note that the pinned default
boundary set contains `:`, so a complete Windows drive path is not a single
word under that exact default; the requested whole-drive-path example conflicts
with the default and needs an owner decision.

Block (rectangular) selection is libghostty-vt's rectangle selection. A drag
with Alt (Windows Terminal, ConEmu, Ghostty on macOS) or Ctrl+Alt (Ghostty
on Linux and Windows) held starts one; with mouse reporting on, Shift must
be held too, as in Ghostty. Copy is Ghostty's formatter: one line per row,
`clipboard-trim-trailing-spaces` applied, a wide character on either edge
copied whole, and the highlight follows it (a wide cell is highlighted when
either of its cells is in the block). The block is of logical columns, the
grid's own order, as the BiDi recommendation's logical selection and
libghostty-vt's pins are. Its corners are the cells under the pointer by the
same hit test as a stream selection, so on a row that bidi reorders the
highlighted cells sit where those logical columns are drawn and may not form
a rectangle; the copy is exactly the highlighted cells, in logical order.
Rows that are left to right (tables, the alternate screen, prompts) are
unaffected.

Mark mode (`v7_toggle_mark_mode`, default Ctrl+Shift+M, which pinned
Ghostty does not bind) is Windows Terminal's keyboard selection. Ghostty has
`adjust_selection` but no way to start a selection from the keyboard. It
starts with one cell at the cursor, at the viewport's first cell when the
cursor is scrolled out of view, or keeps an existing selection; a box inside
the selection's end shows the mark. While marking, its keys come before key
bindings: arrows, Home/End, PgUp/PgDn move the mark (arrows by one cell);
with Shift they extend through `adjust_selection` (Ghostty's semantics), with
Ctrl+Left/Right by word (`selection-word-chars`), Ctrl+Home/End to the
screen's corners, and with Alt as a block. Enter copies (`mixed`), Esc
cancels; both leave mark mode and clear the selection, as conhost and Windows
Terminal do. Other bindings keep working; a key that reaches the program, a
mouse selection or a cleared selection ends mark mode.

`copy_to_clipboard` takes Ghostty's `plain`, `vt`, `html` and `mixed`
(default). `mixed` puts `CF_HTML` and RTF beside `CF_UNICODETEXT`; both are
built from Ghostty's `vt` selection format with the terminal's current
palette (the C API's HTML emits CSS palette variables, which word processors
ignore), use `<span>`s, `<br>` and non-breaking spaces rather than
`white-space`, and name the configured font, then Cascadia Mono and Consolas.
As in Ghostty's `mixed`, default foreground and background are left to the
document; `html` keeps them and puts the markup on the clipboard as text as
well as `CF_HTML`, since Windows has no HTML-only paste into plain text.
Selections whose `vt` text exceeds 1 MiB are copied as plain text only.

`v7-clipboard-paste-trim = true|false` (default true, empty resets) is
Windows Terminal's `trimPaste` and ConEmu's `isAutoTrimSingleLine`; Ghostty
has no equivalent. Text that is one line followed only by whitespace holding
a line break is pasted as that line (its own trailing spaces kept). It applies
before paste protection, so such a line needs no confirmation, and in
bracketed paste mode too: the break would only be inserted there, but it is
never wanted.

Size cost of block selection, mark mode, formatted copy and the paste trim:
32,256 bytes (`cargo xtask size`, 5,312,000 on main 9eba872, 5,344,256 with
them).

Adopt Ghostty defaults for mouse reporting, shift capture, scroll multipliers,
copy-on-select, paste protection and application clipboard access. Windows has
no primary selection: `primary` has no effect, `both` uses the clipboard.
Discrete wheel deltas are multiples of 120, finer deltas use the precision
multiplier, with fractional movement accumulated. Unsafe paste requires a
Windows 7 compatible confirmation dialog unless protection is disabled or
bracketed-paste mode is considered safe. Ctrl+C always reaches the application;
Ctrl+Shift+C/Ctrl+Insert copy and Ctrl+Shift+V/Shift+Insert paste.

The deliberate default exception is `right-click-action = copy-or-paste`.
`context-menu` is accepted with a not-supported diagnostic and temporarily acts
as copy-or-paste. Other supported actions are copy, paste and ignore.

## Implemented interaction defaults

| Key | Default |
| --- | --- |
| `selection-clear-on-typing` | `true` |
| `selection-clear-on-copy` | `false` |
| `selection-word-chars` | Pinned Ghostty delimiter set described above, plus U+0000 |
| `mouse-scroll-multiplier` | `discrete:3,precision:1` |
| `mouse-shift-capture` | `false` |
| `mouse-reporting` | `true` |
| `copy-on-select` | `none` |
| `clipboard-trim-trailing-spaces` | `true` |
| `clipboard-paste-protection` | `true` |
| `clipboard-paste-bracketed-safe` | `true` |
| `clipboard-write` | `allow` |
| `clipboard-read` | `ask` |
| `clipboard-write-limit-bytes` | `67108864` (OSC 5522 only; `unlimited` accepted) |
| `right-click-action` | `copy-or-paste` (deliberate deviation) |
| `link-url` | `true` (Ctrl+hover finds URLs) |
| `link-osc8` | `true` (Ctrl+hover finds OSC 8 hyperlinks) |
| `v7-clipboard-paste-trim` | `true` (Voyager7 extension) |

Ctrl+click opens a link with Ghostty's Linux behaviour on Windows and Linux
builds (owner decision 2026-11-27): at once, any scheme, no confirmation and
no blocked list. Ghostty's `xdg-open` never runs a program and never reaches
another computer for a `file:` link, so on Windows, where `ShellExecute`
"open" does both, Voyager7 keeps that meaning by not opening local targets
Windows would run (executable file types, or a name without a type that is
not an existing folder) or files on another computer, and offers to copy them.
Ghostty's stricter macOS `UntrustedURL` policy (`v7_core::link::untrusted`)
is compiled only for macOS builds (and host tests).

The existing packaged font choice remains Cascadia Mono, then Consolas (README
and ADR 0001). Font configuration keys remain accepted but unsupported in this
migration; this does not change that existing application default.

## Implementation status

The syntax/inventory/report foundation, bidi adapters, local interaction settings,
tracked selection anchors and protected paste are implemented. Clipboard actions
allocate explicitly per transaction, bounded by queried source/output sizes and
checked allocation failure, replacing the former 1 MiB/16 KiB caps. This is an
explicit allocation-policy exception for user clipboard transactions. Desktop
acceptance is tracked in the status document. Application clipboard callbacks
now support text/plain system clipboard reads and writes with consent policies.
The C API does expose terminal-owned tracked selections, grid refs and selection
formatting, so anchoring does not require a vendor patch. The 64 MiB upstream
clipboard-write limit applies to Kitty OSC 5522, not OSC 52 (which has a separate
escape-sequence limit); preserve that distinction in implementation.

## Color configuration

`background`, `foreground`, repeatable `palette = N=COLOR`, `cursor-color`,
`cursor-text`, `selection-foreground` and `selection-background` are implemented.
The pinned Ghostty Config has background **#282c34**, foreground **#ffffff**;
all four cursor/selection options default unset. Cursor fill then follows the
terminal foreground, cursor text the terminal background, and selection uses
inverted window foreground/background. Explicit `cell-foreground` and
`cell-background` values follow each displayed cell, including inverse video.
An OSC 12 cursor override takes precedence over configuration.

Colors accept Ghostty's hex forms (RGB/RRGGBB, optional #; # also permits
RRRGGGBBB/RRRRGGGGBBBB), X11 names, rgb: and rgbi: notation. Palette indices accept
decimal and 0b/0o/0x prefixes. Repeated palette entries update individual indices;
last wins for a repeated index. Empty values reset the corresponding scalar or
whole palette. Invalid values warn and retain the last valid value. Includes
and CLI overrides keep the existing deferred include order.

Foreground/background, palette and literal cursor defaults use public
libghostty-vt default-color options 11–14. OSC 10/11/4 queries, overrides and
110/111/104 resets therefore operate on configured defaults, rather than injected
SGR or OSC sequences. Selection and cursor-text/cell references are renderer
policy; there is no public VT option for them. `+show-config --default` reports
all 256 palette entries; effective reports merge palette entries by index.
`+explain-config` uses the credited pinned Ghostty documentation.

Palette 0–15: 1d1f21, cc6666, b5bd68, f0c674, 81a2be, b294bb, 8abeb7, c5c8c6,
666666, d54e53, b9ca4a, e7c547, 7aa6da, c397d8, 70c0b1, eaeaea. Indices 16–231
use the RGB cube with component levels 0,95,135,175,215,255; 232–255 use gray
8+10*(index-232). `palette-generate` defaults false upstream and stays unsupported,
as do `theme`, `palette-harmonious`, `bold-color` and the other color keys.

Sources (pin c7f68a7f48c6a5b357689eb8c2328bc2dab5d8ed):
[Config.zig](https://github.com/ghostty-org/ghostty/blob/c7f68a7f48c6a5b357689eb8c2328bc2dab5d8ed/src/config/Config.zig),
[color.zig](https://github.com/ghostty-org/ghostty/blob/c7f68a7f48c6a5b357689eb8c2328bc2dab5d8ed/src/terminal/color.zig),
[renderer defaults](https://github.com/ghostty-org/ghostty/blob/c7f68a7f48c6a5b357689eb8c2328bc2dab5d8ed/src/renderer/generic.zig).
All parsing, configuration and rendering code is ours. Factual values and X11
names retain the MIT credit in licenses/Ghostty-MIT.txt.


## Step 6 Part A update

Keybindings, transactional reload, live font configuration and the native system
menu are now wired into the application. See [Part A](https://github.com/StackFlip/Voyager7/blob/main/docs/history/step6a-2026-11-07.md)
for the grammar, action/default table and live/restart inventory. The approved
Ctrl+, default opens `v7_open_settings`, now implemented by the native
[Part B Settings editor](https://github.com/StackFlip/Voyager7/blob/main/docs/history/step6b-2026-11-07.md).
Errors appear in a nonactivating native diagnostic window. As in Ghostty,
an invalid value, or a non-optional `config-file` (or `--config` file) that
cannot be read, never stops startup or a reload, whether it comes from the
main file, an include or the CLI: the key keeps its previous value and the
problem is listed in the "Configuration applied with warnings" notice when
the window opens. The Settings editor still refuses to save one, and
`+validate-config` still fails on one. Inspector toggle is
reserved as a bindable no-op until Part C. The former statement that all font
keys are unsupported is superseded for font-family/font-size/font-feature.

## Window keys on Windows (2026-11-30)

Ghostty's window keys apply with Ghostty's values and defaults
(`v7_core::window_config`). Where Ghostty documents a key for one platform
only, Voyager7 maps it to the nearest Windows behaviour:

- `window-padding-x`/`-y` are points scaled by the display DPI and floored, as
  in Ghostty, so the default 2 is 2 pixels at 100% (the fixed 4 physical pixels
  before had no recorded reason and did not scale). `window-padding-balance`
  and `window-padding-color` (`extend`, `extend-always`) follow Ghostty's
  `size.zig` and renderer; `extend` does not know prompt rows. A reload applies
  new padding to open terminals too (Ghostty: new terminals only).
- `window-position-x`/`-y` (Ghostty: macOS only) place every new window that
  does not open under the pointer, kept on a monitor's work area, as are
  `window-width`/`-height` windows larger than the screen.
- `window-decoration = none` opens a window without caption or border
  (`WS_POPUP`); `client` and `server` are `auto`.
- `window-step-resize` (Ghostty: macOS only) snaps `WM_SIZING` to whole cells.
- `background-opacity` composes the client's alpha (the whole client is DWM
  frame); `background-blur` blurs behind on Windows 10 and later (accent
  policy) and on Windows 7 Aero, whose glass always blurs; without it Windows
  7 uses an empty blur-behind region. Without desktop composition (Windows 7
  Basic and Classic) the window stays opaque. In a see-through window split
  dividers show what is behind.
- `confirm-close-surface` asks unless every program a close ends has exited or
  sits at a shell prompt (OSC 133); without shell integration the process tree
  decides (a program that is not a shell, or a shell with a child). It never
  asks when Windows ends the session, as Ghostty does not at logout.
- `window-save-state`: `default` saves when Windows ends the session (shut
  down, restart, sign out) and on a Restart Manager restart, the Windows
  counterpart of macOS saving a terminated app; `always` also saves on quit;
  `never` saves nothing and deletes what was saved. The state is per `class`,
  in `%LOCALAPPDATA%\Voyager7\session\CLASS\`, read once at the next plain
  start. `v7-window-save-scrollback` adds each terminal's recent output, which
  Ghostty does not keep and Windows Terminal does.
- `undo` (Ghostty: macOS only) reopens the tabs or window closed last within
  `undo-timeout`, their programs still running; it has no default key, as on
  Linux. Closing a split and `redo` are not undone.

Not applied, as they have no Windows counterpart or belong to other work:
`window-vsync`, `window-colorspace` (macOS), `window-subtitle`,
`window-titlebar-background`, `window-titlebar-foreground` (GTK), and
`window-title-font-family` (the tab strip and caption fonts are the window
chrome's).
