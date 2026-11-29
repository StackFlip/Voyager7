---
status: accepted
date: 2026-11-07
owner-approved: true
---

# The CLI is a one-way superset of pinned Ghostty

The rule in ADR 0009 applies to action invocations too: `ghostty +action
[options]` is recognized as `voyager7 +action [options]`. Implemented behavior
uses upstream names and plain output conventions. Recognizing an action does
not claim its feature exists: unsupported actions and options return a nonzero
status with `not supported yet in Voyager7`. They never enter GUI startup.
`-h` and `--help` print per-action help and return zero even for pending actions.
`--version`, `-h` and `--help` also work globally. Value options use `--key=value`,
as in pinned Ghostty's parser. Unknown input is diagnosed, never panicked on.

`scripts/gen-ghostty-cli.py` extracts the factual action/option inventory from
`src/cli/ghostty.zig` and action Options structs (including manually parsed
explain-config flags). Regenerate after updating the vendor pin. It extracts
config and keybind documentation and X11 color names from that same pin, without
copying Zig parsing, dispatch or playback logic. Documentation and all 235 boo
frames are zlib compressed; decompression is bounded. See `licenses/README.md`
and the MIT notice next to the data.

| Action | State |
| --- | --- |
| `+version` | Implemented; Ghostty's layout; `--full` adds Windows bug-report facts (below) |
| `+help` | Implemented; our own Windows help for the program and every action |
| `+list-fonts` | Implemented; discovery family/style/bold/italic filters |
| `+list-keybinds` | Implemented; today's four copy/paste keyboard bindings |
| `+list-themes` | Implemented; Ghostty's preview and flags in any Windows console (ADR 0015) |
| `+list-colors` | Implemented; generated pinned X11 names, plain output |
| `+list-actions` | Implemented; copy_to_clipboard and paste_from_clipboard |
| `+ssh` | Pending |
| `+ssh-cache` | Pending |
| `+edit-config` | Implemented; create APPDATA/Voyager7/config, EDITOR or Notepad |
| `+show-config` | Implemented; default, changes-only, docs, no-pager |
| `+explain-config` | Implemented; positional, option, keybind, no-pager; own v7-bidi docs |
| `+validate-config` | Implemented; config-file or default paths, includes, local value checks |
| `+show-face` | Implemented; cp/string, style, presentation, real discovery candidates and cmap |
| `+crash-report` | Pending |
| `+boo` | Implemented temporarily at the owner's explicit request; remove later |
| `+new-window` | Implemented; class-selected local IPC, detached startup fallback |
| `+new-tab` | Implemented; focused-window IPC, detached startup fallback |
| `+toggle-quick-terminal` | Pending |

`show-config` describes Voyager7's implemented effective defaults, not imagined
support for every Ghostty setting. Unsupported configured keys remain visible
with diagnostics. `--default` skips files, overrides changes-only, and prints
all implemented defaults. Changes-only defaults true, as upstream. Scalar entries
use the last value; empty resets restore defaults. `--docs` comments are upstream
text, which can describe capabilities Voyager7 has not yet implemented.
Validation returns nonzero for unknown/unsupported keys, invalid local values,
and unreadable includes; unsupported Ghostty values cannot be fully validated.
`--no-pager` and `--plain` are accepted: output is always plain and never paged.
`list-keybinds --docs` is accepted and currently has no effect, matching the pin.
The old `--list-fonts REPORT` and `+show-config REPORT` extensions remain.

CLI output attaches to the parent console, never allocates a console, preserves
inherited file/pipe handles, uses Unicode console writes and UTF-8 byte writes
for redirection, and never reads stdin or injects keystrokes into a parent prompt.
The executable retains its GUI subsystem. Interactive cmd may display its next
prompt before a GUI program finishes; `start /wait` is the Windows mechanism
when synchronous prompt ordering is required. Scripts and pipelines wait normally.
This OS limitation cannot be fixed by attaching after process startup.

`+version` keeps upstream's shape (`src/cli/version.zig`): `Voyager7
<version>`, a blank line, then titled blocks of `  - label : value` rows.
Voyager7 adds a commit row to Version and replaces the GTK rows with Windows
ones. Plain `+version` prints Version and Build Config (Rust, build mode, Text
Engine, a device-only D3D11 probe for hardware/WARP, libghostty-vt's own
`ghostty_build_info` with the Ghostty pin and Zig version), as upstream does.
`+version --full`, a Voyager7 option, adds Windows (product, release and
build.UBR, edition, architecture, composition, theme, DPI), Backend (the one a
new Surface would get, `v7-conpty`, the default terminal) and Install
(installer registration or package flavour, recorded Choices against the
files present, config files); those facts are gathered only for `--full`.
Every row, the Version block included, pads its label to the longest label in
the printed report, so all colons share one column (upstream hand-pads only
its later blocks). Any other argument is an error. It reads only, spawns
nothing at run time (build facts come from build scripts), and prints paths
relative to `%LOCALAPPDATA%`, `%APPDATA%` or `%USERPROFILE%` with any other
`\Users\<name>` masked. It emits no OSC 8 link, unlike upstream on a TTY,
because Windows 7 conhost would print it raw. The palette's
`v7_copy_version_info` copies the `--full` text. The issue template asks for
`+version --full`.

The temporary animation player has one dispatch arm and its own module and data;
no global playback state. A redirected stream gets one complete cycle without
delays or escape sequences. A console loops at about 30 fps until Escape or
Ctrl+C. It needs a console large enough for the 100 by 41 art. Platform code owns
safe console cursor/input wrappers; Rust playback is entirely our own.

`cargo xtask vm-cli` builds, checks Win7 imports, then runs real cmd.exe scripts
through win7vm.py on both guests, using the VM lock internally. It checks help
for every action, implemented invocations, unknown actions/options, validation
errors, redirection, pipes, and PowerShell redirection. See the status document
for measured executable size and acceptance results.


Step 6 Part A replaces the fixed copy/paste inventories: `+list-keybinds` reports
the application's effective table (`--default` skips files), and `+list-actions`
reports all seven implemented/reserved dispatch actions. See the
[Part A inventory](../step6a-2026-11-07.md).
