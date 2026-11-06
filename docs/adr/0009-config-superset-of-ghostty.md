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
CLI `--key=value` uses the same keys. Legacy bidi CLI forms remain supported.

Diagnostics go to the existing stderr/debug output. `voyager7 +show-config PATH`
writes the loaded entries and diagnostics into a reviewable UTF-8 file and exits.
This alpha report is an input replay, not a full dump of effective defaults.
Startup limits are 128 includes, 1 MiB per file and 4096 entries/diagnostics.

Voyager7 extensions are documented here rather than masquerading as Ghostty
settings: `bidi = implicit|off` (default implicit) and
`bidi-base = auto|ltr|rtl` (default auto), per ADR 0007. Future extensions must
have descriptive kebab-case names and document their defaults and interaction
with Ghostty equivalents.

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
