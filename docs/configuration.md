# Configuration and CLI

Every key, with its default and full description, is in the
[configuration reference](reference/config.md), and every keybind action in the
[keybind action reference](reference/actions.md). Both pages are generated from
the documentation built into `voyager7.exe`, which `+explain-config`,
`+show-config --docs` and `+list-actions --docs` print.

## Configuration files and themes

![voyager7 +list-themes: the theme list beside a live preview of Unikitty](images/demo-themes.png)

Configuration loads `%APPDATA%\Voyager7\config`, then `config.ghostty`.
When neither exists, Voyager7 creates `config` from Ghostty's commented
template, adapted (it sets nothing; it points at `voyager7 +show-config
--default --docs`, Ghostty's option docs, the README and the reload key), as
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

Ghostty's `theme` works as in Ghostty ([ADR 0016](adr/0016-themes.md)):
a theme name, an absolute path, or `light:NAME,dark:NAME`, which follows
Windows' app mode and switches live when it changes (Windows 7 is always
light). Names are looked up in the `themes` folder beside the configuration
(`%APPDATA%\Voyager7\themes`, Ghostty's `~/.config/ghostty/themes`), then in
the collection built into `voyager7.exe`: the 819 themes Ghostty v1.4.0 ships
plus Windows Terminal's Campbell, Campbell Powershell and Vintage. A theme file is
Ghostty configuration (it cannot set `theme` or `config-file`), and every
colour key in your configuration overrides the theme, wherever it is. `voyager7
+list-themes` previews them all interactively in cmd, PowerShell or Voyager7
(Windows 7 conhost included), or lists them with `--plain`, `--path` and
`--color=light|dark|all`.

## Settings editor

![The Settings window showing All settings with their values and sources](images/demo-settings.png)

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

## Voyager7 options (`v7-*`)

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
  raster font. Falls back to the other if one is unavailable. ANAKRON looks the
  same on every Windows version; `terminal` is the exact look of the Windows
  console on that machine.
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
- `v7-default-terminal-exclude` (comma-separated program file names, default
  empty): programs that keep their own console window when Voyager7 is the
  default terminal through its Explorer hook (`v7-defterm.dll` on Windows 7,
  8.1 and older Windows 10), such as `far.exe, game.exe`. Read when the hook
  starts (at logon, or when choosing Voyager7 (hook) in Settings); see
  [Default terminal](default-terminal.md).
- `v7-profiles`, `v7-profile-detect`, `v7-profile-fragments`,
  `v7-default-profile`, `v7-profile-order`,
  and the profile-file keys `v7-profile-name`, `v7-profile-icon`,
  `v7-profile-tab-color`, `v7-profile-elevate`, `v7-profile-hidden`,
  `v7-profile-path-style`: see [Shell profiles](shell-profiles.md).

`voyager7 +show-config PATH` writes loaded entries and diagnostics to a UTF-8
report and exits. See [ADR 0009](adr/0009-config-superset-of-ghostty.md) for
implemented selection, mouse and clipboard settings and Voyager7 extensions.
Color settings `background`, `foreground`, `palette`, `cursor-color`, `cursor-text`,
`selection-foreground` and `selection-background` use Ghostty syntax and defaults
(background #282c34, foreground #ffffff). See ADR 0009 for the palette and precedence.

## CLI actions

All 19 pinned Ghostty CLI `+action` commands are implemented (see
[Ghostty compatibility](ghostty-compatibility.md)). Use `+help` or
`+action --help` for each command's options.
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
MIT data from Ghostty; see [licenses](https://github.com/StackFlip/Voyager7/blob/main/licenses/README.md) and
[ADR 0010](adr/0010-cli-superset-of-ghostty.md).
