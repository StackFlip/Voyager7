# Documentation

## Overview and architecture

- [architecture.md](architecture.md): the Windows console problem, Backend/VT/Renderer pipeline, layer choices, and engineering notes.
- [design-decisions.md](design-decisions.md): why x64-only, `no_std`, cosmic-text, D3D11, sidecar fonts, and Hook + Scraper.
- [roadmap.md](roadmap.md): completed roadmap steps, subsequent features, and open questions.
- [known-limits.md](known-limits.md): known limits, Windows 7 caveats, unverified areas, and FAQ.
- [references.md](references.md): primary Microsoft Console API sources and prior art.

## Using Voyager7

- [install.md](install.md): Windows packages (Setup, portable ZIP, `standalone-min`), silent switches, sidecar fonts, `+version --full`, and forcing the Windows 7 Backend.
- [ghostty-compatibility.md](ghostty-compatibility.md): exact Ghostty compatibility status on Windows (config keys, keybind actions and CLI actions).
- [configuration.md](configuration.md): config files, `window-theme`, themes, Settings editor, `v7-*` options, and CLI actions.
- [tabs-and-titles.md](tabs-and-titles.md): tab, window, and split titles and title key bindings.
- [shell-profiles.md](shell-profiles.md): shell detection, profile files, Windows Terminal fragments, jump list, and file/text drag-and-drop.
- [splits.md](splits.md): splits, focus, resize overlay, zoom, and actions.
- [quick-terminal.md](quick-terminal.md): drop-down quick terminal and `global:` key bindings.
- [keyboard-selection-and-urls.md](keyboard-selection-and-urls.md): `adjust_selection`, block selection, Mark mode, clipboard formats, URLs/OSC 8 links, and moving/copying tabs.
- [kitty-graphics.md](kitty-graphics.md): kitty graphics protocol support and Backend matrix.
- [notifications.md](notifications.md): tooltip toasts, OSC 9;4 progress, OSC 133 command-finish notifications, and the bell.
- [column-modes.md](column-modes.md): 80- and 132-column mode (DECCOLM).
- [default-terminal.md](default-terminal.md): default terminal registration on Windows 10/11 and the Explorer hook on older Windows.

## Engineering records and guides

- [adr/](adr/): architecture decision records, 0001 to 0021. Start here for why things are the way they are.
- [guides/](guides/): documents kept current.
  - [STYLE.md](guides/STYLE.md): TigerStyle adapted for Voyager7, enforced by lints.
  - [testing.md](guides/testing.md): the seams, the golden rules and the budgets.
  - [test-results.md](guides/test-results.md): recorded test runs.
  - [dependencies.md](guides/dependencies.md): the allowlist, with a reason per crate.
  - [terminal-rendering.md](guides/terminal-rendering.md): rendering lessons and acceptance checks.
  - [size.md](guides/size.md): executable size and VT throughput.
  - [memory.md](guides/memory.md): idle memory and visible-grid storage.
  - [emoji-sidecars.md](guides/emoji-sidecars.md): the bundled font manifest.
  - [filepilot.md](guides/filepilot.md): File Pilot as the reference for a small, fast executable.
  - [references.md](guides/references.md): the local reference checkouts and what each is for.
- [plans/](plans/): dated plans and status snapshots.
- [research/](research/): dated investigations and spikes (Windows 7 backend, hook, ConPTY parity,
  latency, AltGr, TUI compatibility).
- [history/](history/): dated work logs from the build-up (window chrome, tabs, Step 6, design
  passes). Kept as a record; code comments cite some of them.
- [test-results/](test-results/): raw results referenced from `guides/test-results.md`.
