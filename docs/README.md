# Documentation

- [adr/](adr/): architecture decision records, 0001 to 0021. Start here for why things are the way they are.
- [guides/](guides/): documents kept current.
  - [STYLE.md](guides/STYLE.md): TigerStyle adapted for Voyager7, enforced by lints.
  - [testing.md](guides/testing.md): the seams, the golden rules and the alpha budgets.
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
