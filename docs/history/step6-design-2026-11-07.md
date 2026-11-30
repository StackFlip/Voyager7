# Step 6 design pass: notice, Settings and Terminal Inspector

The three Step 6 windows now share the setup dialog's native look
(`crates/v7-platform-windows/src/look.rs`): the system message font from
`NONCLIENTMETRICS`, layout in dialog units derived from it, a 12pt main
instruction in the task-dialog blue, semibold section headings with hairline
rules, white content over a gray command bar, and system colors throughout. Under
high contrast the blue and red become window text and selections use the system
highlight. Fonts scale with system DPI, so the layout does too. Monospace text
uses Consolas, then Cascadia Mono, then Courier New. No images were added; icons
are the shared system icons.

Lists are owner-drawn standard list boxes with an optional common-controls v6
header (`grid.rs`). They keep keyboard navigation, accessible row text (fields are
tab-separated item strings) and every `LB_*` message the acceptance probes use.
Selected rows use a soft tint of the highlight color, as Explorer does; focus cues
follow the keyboard. The header class is registered by loading `comctl32.dll` at
run time, so the executable gains no static import.

## Configuration notice

A captionless card pinned to the terminal's top-right client corner. It follows
the terminal when it moves or resizes. It still never takes activation or focus:
`WS_EX_NOACTIVATE`, `SW_SHOWNOACTIVATE` and now `MA_NOACTIVATE`, with painted,
hit-tested actions instead of focusable buttons. The class and window text are
unchanged.

- Warning icon and heading “Configuration not applied”, then “The last working
  configuration is still active.”
- One entry per rejected line, up to five, then “And N more.”: the key in
  semibold; `Invalid value "huge". Expected a size in points, such as 12.`; and
  `C:\…\config, line 3` in gray. Config entries now record their source line
  (`Config::lines`, `Config::location`), and `settings_editor::expected` phrases
  the expected form per key.
- A hint with the actual reload shortcut from the active bindings.
- Gray command area with “Open configuration file” (the same system-menu command)
  and “Dismiss”, plus a close glyph.
- After a successful reload, warnings (ignored keys, unsupported actions) and the
  `v7-conpty` restart requirement use an information card. A failure from another
  action names that action, such as “Paste failed”.

## Settings

Left: “Filter:” and the key list with Key, Value and Source columns. Color values
show a swatch; repeatable values show an entry count; empty and reset values are
gray (“Not set”, “Default”). Source is the file name, “Default” or “Command
line”; the full path appears in the detail pane. A dot marks staged changes, with
a legend under the list; `v7-conpty` carries a “(restart)” note.

Right: the key as the heading, its source path, the reflowed documentation (a
scroll bar only when needed), then one editor:

| Key kind | Editor |
| --- | --- |
| Boolean or enumeration | Drop-down list |
| Color | One-line edit with a live swatch |
| Other scalar | One-line edit |
| `palette`, `keybind`, `font-family`, `font-feature` | “Entries, one per line” editor (monospace) |

A hint under the editor describes valid values. An Apply error replaces it inline
with an error icon and red text. “Reset to default” sits with the editor. The
command bar holds Reload configuration and Open configuration file on the left,
and Apply (default button, disabled until something is staged) and Close on the
right. Tab order follows reading order. Mnemonics: Filter, Value/Entries, Reset to
default, Reload, Open, Apply. Escape and Close confirm before discarding edits.

## Terminal Inspector

A gray navigation pane (Screen, Backend, Modes, Keyboard, Terminal I/O, Cells, Surface Info) and
a white content pane with the panel name, a one-sentence description and the
panel's rows. Producers now return data rather than debug strings: `v7-vt` returns
`ScreenReport`/`CellReport`, ConPTY returns `Report`, and the panels are built
with the portable row protocol in `v7_core::inspector_view`.

- Screen: Grid, Cursor and Screen sections in words (“59 columns × 13 rows”,
  “Visible”, “100% (96 DPI)”), then Input, Mouse and Display mode tables with
  the mode number (`?2004`, ANSI `4`) and an On/Off indicator.
- Backend: Provider, Modules (paths in monospace), Child process and
  Compatibility sections.
- Cells: position, text, codepoints, width in words (“Narrow, 1 column”),
  foreground and background swatches with resolved hex and source (“RGB #FF5F5F”,
  “Palette index 2”, “Default”), underline style by name, attributes as On/Off,
  the hyperlink, and the font with its coverage probe.
- Keyboard: a table of time, event, key (`key_x (VK 58, scan 2D)`), modifiers,
  text, matched action, encoding and the exact bytes in hex.
- Terminal I/O: a table of time, direction, decoded sequence (“CUP 3;23 · Cursor
  position”, “DECSET 2004 · Bracketed paste”, “Text (5 bytes)”) and the raw bytes
  in caret notation (`ESC[?2004h`, `^M`).

Pause capture and Clear appear on the Keyboard and Terminal I/O panels they
affect. Both still apply to both histories, as the description says. Event tables
stay scrolled to the newest row unless the user has scrolled away.

## Behavior intentionally unchanged

The staging model, validation, conflict check, atomic save and live reload path;
every probe-visible control ID (Settings 1, 100–108; Inspector 100–103); the
discard prompts and their titles; the 10 Hz Inspector refresh cap and its
update-only-when-changed rule; no Inspector state, capture or timer while closed;
the notice's class, window text and non-activation; the CLI's `+validate-config`
messages. Enter applies only while Apply is enabled, matching the disabled button.

## Probes and evidence

The Part C probe reads panel rows with `LB_GETCOUNT`/`LB_GETTEXT` instead of the
former edit's `WM_GETTEXT`. Its assertions match the new fields, and several are
stricter (resolved and source color together, exact encoded byte at the end of
the key row, a numeric process ID). Part B adds checks for the disabled and
enabled Apply button, the list row's short source label, the editor chosen for
scalar, repeatable and enumerated keys, and the inline error's full wording.
Part A adds a real mouse click on the notice and checks that the terminal stays
in the foreground.

`nix develop -c flock build/vm.lock python3 scripts/step6-design-shots.py`
captures window-cropped screenshots from both real desktops into
`build/step6-design/`. Win7 has no ConPTY, so it has no live Inspector shots.

Gates (`build/step6-design/gates.json` and logs): lint, 218 workspace tests,
size, Win7 imports, vm-smoke, vm-cli and the Part A, B and C desktop acceptance
on both guests all pass. No approved golden changed. Standalone-min is
**3,876,864 bytes**, **+72,192 bytes (+1.90%)** over Part C's 3,804,672, below
5,000,000. Final process inventories on both guests show no Voyager7 or Notepad
processes and no probe or design scheduled tasks.
