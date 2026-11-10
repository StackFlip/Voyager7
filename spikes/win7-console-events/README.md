# Console WinEvent spike (2026-11-10)

Own Rust implementation from Microsoft's Console and SetWinEventHook documentation.
No winpty or ConEmu code. Standalone `no_std` + `alloc`, x64 GNU target, existing
Win7 linker and project memory routines; only kernel32/user32 imports.

From the repository root:

```
nix develop -c cargo build --offline --manifest-path spikes/win7-console-events/Cargo.toml --release --target x86_64-pc-windows-gnu
WIN7VM_DOMAIN=win7 flock /home/sal/dev/Voyager7/build/vm.lock python3 scripts/s7-run.py win7 build/s7/win7 focused
python3 scripts/s7-analyse.py build/s7/win7
```

The runner checks an Active interactive session, creates a LeastPrivilege
InteractiveToken scheduled task, and uses only `C:\v7\s7`. It does not send desktop
keystrokes or activate windows. The probe injects console input records directly.
The same exe's `--helper` mode explicitly attaches to the test console. QPC clocks are comparable
between processes. Read requests and returned rectangles are logged separately.
Use `focused` for scenarios, `cost` for persistent-console timings, or omit the
mode for the full seven-pair independent-console matrix plus target timings.
Pass mode names without leading hyphens (the PowerShell launcher adds them).

Raw CSV records (no header):

- ARGS: exact native command line
- SOURCE: source PID, image-query success, executable image
- TARGET: hook registered, scope, repetition, elapsed QPC ticks, completion boolean
- META: frequency, pid, tick count, QPC
- CONSOLE: AttachConsole success, cmd PID, window owner PID, HWND, visibility
- HOOK: index (0 global, 1 cmd PID, 2 conhost source PID after discovery), PID, flags, handle, last error
- CAUSE: scenario, QPC just before the operation
- E: scenario, hook index, callback QPC, QPC minus scenario cause, event,
  HWND, idObject, idChild, source thread ID, event's millisecond timestamp
- READ: scenario, callback boolean, requested width/height, API return, last error
  (meaningful only on failure), duration ticks, returned right/bottom, start QPC
- API (helper): operation, API return, last error
- BENCH: visible, hook registered, scope (0 all three, 1 cmd, 2 conhost source),
  repetition, elapsed QPC ticks, child exit code

Callback reads are capped at the first 200 global callbacks during `dir /s`.
Timing callbacks suppress disk logging and reads. Benchmark order alternates per
repetition; timings include process and console creation and teardown.
