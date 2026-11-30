# Spikes

Throwaway build experiments kept for reference. Nothing here ships. Each directory is
a self-contained crate; build artifacts are not committed.

| Directory | Question | Answer (2026-11-05) |
|---|---|---|
| `cosmic-text-no-std` | Can cosmic-text be built `no_std` as a C-ABI staticlib for Windows 7 on stable Rust? | Yes. Zero Windows imports, about 1.4 MB added to the exe. Basis for `v7-text`. |
| `rust-std-win7` | Can a std Rust app target Windows 7 with nightly and `-Zbuild-std`? | Yes, msvcrt-only imports, 360 KB. Kept as the escape hatch; see ADR 0004. The `tools/` notes record the linker setup; the MinGW toolchain out-links were nix store paths and are not committed. |

Repeat commands are in each crate's files and in `docs/plans/plan-2026-11-05.md`.
