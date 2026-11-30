# CLI acceptance, 2026-11-07

All 19 pinned action names are generated from vendor. Both Windows 7 SP1 and
Windows 10 run the same executable through real cmd.exe scripts using
`cargo xtask vm-cli`; it invokes scripts/win7vm.py with the shared VM lock.
Both `build/vm-cli/win7.log` and `win10.log` end with `ALL CLI CHECKS PASSED`.
Every action also passes both `--help` and `-h`; `+version --help` shows help,
while `--version` still wins over every other argument.

| Action | State | Evidence on both guests |
| --- | --- | --- |
| `+version` | Implemented | `Voyager7 0.0.0`, exit 0 |
| `+help` | Implemented | `Usage: voyager7 [+action] [options]`, described actions, pending marked, exit 0 |
| `+show-config` | Implemented | `v7-bidi = implicit`, documented defaults and changes-only=false, exit 0 |
| `+validate-config` | Implemented | valid file exit 0; `config error: v7-bidi: invalid value: invalid`, exit 1 |
| `+explain-config` | Implemented | font-size and copy_to_clipboard vendor docs; own v7-bidi, v7-bidi-base and v7-conpty docs, exit 0 |
| `+edit-config` | Implemented | EDITOR stub exits 0; APPDATA/Voyager7/config creation checked |
| `+list-fonts` | Implemented | Consolas family with Regular, Bold, Italic filters, exit 0; legacy report succeeds |
| `+show-face` | Implemented | decimal 65 and hex 0x41: `U+41 « A » found in face “Consolas Regular”.`; bold string resolves Consolas Bold |
| `+list-colors` | Implemented | `red = #ff0000`, exit 0; data generated from pinned rgb.txt |
| `+list-keybinds` | Implemented | `keybind = ctrl+insert=copy_to_clipboard` and all four current copy/paste bindings |
| `+list-actions` | Implemented | `copy_to_clipboard`, `paste_from_clipboard`, own docs, exit 0 |
| `+boo` | Temporary implementation | all 235 frames redirected; `dir` reports 980,076 bytes on each VM, exit 0 |
| `+list-themes` | Pending | `Voyager7: +list-themes: not supported yet in Voyager7`, exit 1 |
| `+new-window` | Implemented | Class-selected local IPC; starts instance if missing; see W47 ledger |
| `+new-tab` | Implemented | Active-window IPC; starts instance if missing; see W47 ledger |
| `+toggle-quick-terminal` | Pending | `Voyager7: +toggle-quick-terminal: not supported yet in Voyager7`, exit 1 |
| `+crash-report` | Pending | `Voyager7: +crash-report: not supported yet in Voyager7`, exit 1 |
| `+ssh-cache` | Pending | `Voyager7: +ssh-cache: not supported yet in Voyager7`, exit 1 |
| `+ssh` | Pending | `Voyager7: +ssh: not supported yet in Voyager7`, exit 1 |

Unknown actions and options, missing option values, invalid bools and invalid
Unicode scalars return 1. cmd pipelines and PowerShell redirected output expose
`Voyager7 0.0.0`. The suite also checks generated red-color content and minimum
animation output size, rather than accepting exit status alone.

Interactive animation playback, Notepad closing, and interactive cmd prompt
ordering are not automated. The exe remains GUI-subsystem: attaching cannot make
interactive cmd wait retroactively. Use `start /wait` when synchronous prompt
ordering is needed. No console allocation, stdin read or injected Return is used.

Compressed assets: config documentation 49,243 bytes, keybind documentation
7,500 bytes, boo frames 69,251 bytes, action help 4,519 bytes. The binary has no font data added by this
change. MIT attribution is in licenses/README.md and beside the generated data.

Each CLI commit passes cargo xtask lint and cargo test --workspace in an exported
copy of its staged source, excluding concurrent uncommitted work. Goldens remain
pixel-identical and their approved files are untouched. The Windows import gate
passes with no forbidden CRT or known post-Win7 imports. Size measurements are
recorded below after the final release build.

Baseline: **3,330,560 bytes**. Isolated CLI implementation: **3,550,720 bytes**
(**+220,160**). Final staged build including concurrent committed main changes:
**3,556,352 bytes** (**+225,792** overall); budget **5,000,000 bytes**, leaving
1,443,648 bytes. The latter is the executable used by the final VM suite.
Logs: build/cli-final-lint.log, cli-final-tests.log, cli-size-final.log,
cli-vm-final.log and vm-cli/{win7,win10}.log. A final shared-checkout lint attempt
was blocked by formatting in the other agent's uncommitted discovery.rs; the
exact staged source passes both required gates. No unrelated source was changed.

Integration rerun after the matching font change landed in 543705f: the shared
checkout passes `cargo xtask lint`, `cargo test --workspace`, `cargo xtask size`
and `cargo xtask vm-cli`. Both guests again report `ALL CLI CHECKS PASSED` and
Win7 imports are clean. The assembled executable is **3,579,904 bytes**,
**+249,344 bytes** over the 3,330,560-byte baseline, leaving **1,420,096 bytes**
below the 5 MB budget. This includes the concurrent backend/font work; the
isolated CLI measurement above separates its cost. Logs are
build/cli-shared-final-{lint,tests,size,vm}.log. The intermediate missing
refresh_emoji integration was resolved by the other agent's font commit.

The namespace migration was rechecked on both guests: all three `v7-` keys
appear with their defaults and extension documentation in `+show-config --docs`;
CLI overrides and `+explain-config` succeed. Unprefixed `bidi`, `bidi-base` and
`conpty` fail validation as unknown keys and no longer have extension docs.

## Help text

`+help`, `--help` and `-h` print Ghostty's help structure with Voyager7
content: usage, what a bare launch does on Windows, `--key=value` examples, the
config file location, option discovery, today's `-e` behavior, `v7-` keys and
an aligned action list with one-line summaries. Every action's `--help`
describes our implementation, including where it differs from Ghostty; the
seven pending actions are marked "(not yet supported)" and describe the
planned behavior. The text is Voyager7's own, in scripts/voyager7-cli-help.txt;
scripts/gen-ghostty-cli.py compresses it to cli/data/action-docs.z (13,331 to
4,519 bytes). xtask tests check that the blob matches its source, that every
inventory action has help, the top-level usage line, the pending markers and
that every line fits in 80 columns.

`cargo xtask vm-cli` now also pushes voyager7.com. On both guests, cmd and
PowerShell run `voyager7.com +help`, `--help`, `+list-fonts --help` and
`+new-tab --help`; each output must equal the host render byte for byte, and
cmd prints it into the log. The help's own examples
(`--background=#1e1e2e --palette=1=#f38ba8 --copy-on-select=clipboard ...`)
are applied by `+show-config` with no diagnostics. Both logs end with
`ALL CLI CHECKS PASSED`; Win7 imports are clean. Release executable:
**3,656,704 bytes**, **+4,096** over the 3,652,608-byte build of the previous
commit. Logs: build/help-{lint,tests,size,vm}.log and vm-cli/{win7,win10}.log.

W47 (2026-11-08): +new-window and +new-tab now use logon/class-selected local
IPC, including through voyager7.com. Their current options and limitations are
in scripts/voyager7-cli-help.txt; acceptance and measurements are recorded in
docs/history/tabs-w47-2026-11-08.txt. Historical pending-action counts above describe
the original CLI delivery; five actions remain pending after W47.
