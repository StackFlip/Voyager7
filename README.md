# Voyager7

A modern terminal emulator for Windows 7 and later, built on
[libghostty-vt](https://github.com/ghostty-org/ghostty).

> **Status:** pre-alpha. libghostty-vt builds for Windows 7 and passes its test corpus there
> (see [docs/test-results.md](docs/test-results.md)); no terminal yet. This README records the goal and the design
> decisions made so far.

## Goal

- Runs on **64-bit Windows 7 SP1** (x64 only) without VxKex, Cygwin, or any system-wide shim.
- Uses **libghostty-vt** as its VT engine.
- Is noticeably better than ConEmu on Windows 7: faster rendering, modern VT handling, and less
  fragile console interception.
- The same binary runs fully on **Windows 10 1809+** by using ConPTY there.

## The core problem

A terminal has three parts:

1. a **renderer** that draws the screen,
2. a **VT engine** that turns bytes like `ESC[31m` into screen state, and
3. a **source of that byte stream**.

On Unix the kernel pty supplies part 3 for free. On Windows, native programs such as `cmd.exe`
and PowerShell do not write bytes. They call the Console API (`SetConsoleCursorPosition`,
`WriteConsoleOutput`, `ReadConsoleInput`) against a cell grid inside `conhost.exe`. Something has
to translate grid activity into bytes and keystrokes into console input events.

On Windows 10 1809 and later, **ConPTY** is that translator. Windows 7 has no ConPTY and cannot
get one: ConPTY depends on the `condrv.sys` driver and on kernelbase routing that Windows 7 lacks.
Voyager7 therefore supplies its own translator. libghostty-vt sits downstream of the translator and
cannot replace it.

## Architecture

```
child (cmd, pwsh, tools)
  │  Console API calls, WriteFile/WriteConsole bytes
  ▼
[hook DLL in child]  ── raw VT bytes ──────────────┐
  │ unhooked / unknown calls                        │
  ▼                                                 │
hidden Win7 console  ── scraper agent (diff→VT) ───┤
                                                    ▼
                                            libghostty-vt  ──snapshot──▶  D3D11 renderer
                                                    ▲
keystrokes ── encoded by libghostty-vt ─────────────┘
              → KEY_EVENT records into hidden console / hook
```

On Windows 10 1809+, ConPTY replaces the whole left side. Voyager7 loads it at runtime with
`GetProcAddress("CreatePseudoConsole")`, or uses a bundled `conpty.dll` and `OpenConsole.exe`.

| Layer | Choice |
|---|---|
| VT engine | libghostty-vt, built with Zig for a `win7` target floor |
| Window and renderer | Win32, Direct3D 11, and a DirectWrite glyph atlas, all in-box on Windows 7. Each frame snapshots the VT state and draws it. |
| Translator on Windows 7 | An in-process hook DLL that forwards VT bytes directly, with our own screen scraper underneath as a fallback |
| Translator on 1809+ | ConPTY |

## Design decisions

| Decision | Reason |
|---|---|
| Do not backport ConPTY | It needs `condrv.sys` plus kernelbase routing. The driver is proprietary, and on Windows 7 the console client is hard-wired to ALPC. |
| Do not write a kernel driver | No Windows 7 process would ever call it. Intercepting ALPC means kernel hooking, and new Windows 7 x64 kernel drivers can no longer be signed in an acceptable way. |
| Do not depend on VxKex | VxKex lets unmodified Windows 10 binaries run on Windows 7. We control our own binary, so we target a Windows 7 floor and late-bind newer APIs. |
| Do not build on Cygwin | Cygwin's last Windows 7 release is 3.4.10, and native programs would still need a translator. |
| x64 only, no 32-bit build | 32-bit builds hit upstream layout and overflow limits in libghostty-vt (an overflow in the snapshot decoder, and tests that assume 64-bit sizes). 32-bit Windows 7 is out of scope. Decided 2026-11-05. |
| Use in-process hooks with a scraper fallback | Hooking is the only Windows 7 design whose ceiling is not Windows 7's conhost. The scraper catches anything the hooks miss. |

## Roadmap

1. **libghostty-vt on Windows 7.** ✅ Done 2026-11-04. Builds for `x86_64-windows.win7-gnu` with
   the patches in `patches/`, and the C harness passes the corpus on a real Windows 7 SP1 VM,
   matching Linux byte for byte. See
   [docs/test-results.md](docs/test-results.md).

   **Next up (test queue, before step 2):**
   - [x] **Wait/wake stress test on the VM.** Many threads hammering the SRW-lock and
     condition-variable replacement for `RtlWaitOnAddress` (`patches/zig/0001-*`,
     `src/lib/tinyio/windows.zig`): wake-one versus wake-all counts, timeouts (relative and
     absolute), no lost wakeups, and a waiter freed while another thread wakes it.
   - [x] **Memory reset under pressure.** Exercise the `DiscardVirtualMemory` replacement in
     `src/terminal/mem.zig`: memory released with `MEM_RESET` stays usable afterwards, and
     the zero-required path really reads back zero.
   - [x] **Scrollback and inactive-screen coverage.** Done 2026-11-05 (`VT-HARNESS 2`, 40
     cases, passing on Win7). The dump now covers scrollback. libghostty-vt's public
     C API has no getters for the inactive screen or the saved cursor, so the dump marks them
     `unavailable public-api`; those are covered indirectly by restore cases such as 1049 and
     DECRC.

   - [x] **Recommit failure under forced commit exhaustion.** Verified 2026-11-05 on
     Win7 x64 with a 64 MiB per-process Job Object quota and a competing allocator
     thread. The old decommit/recommit zero mode really failed (prompt panic). Zero mode
     was then changed to zero the bytes and `MEM_RESET` while staying committed, and the
     same quota test now passes: no commit charge is ever released, so nothing can fail;
     see [the OOM report](tests/win7/REPORT.md#recommit-failure-under-a-process-memory-quota).

   Verified 2026-11-05: both runtime probes pass, and Ghostty's full lib-vt suite passes on
   Win7 x64 (7,119 passed, 70 skipped, 0 failed). See [the runtime report](tests/win7/REPORT.md).
   An x86 run found 24 failures, including an upstream 32-bit overflow in the snapshot decoder.
   That run led to the x64-only decision.

2. **Renderer.** Build the Win32, D3D11, and DirectWrite loop and drive it from a file of VT
   bytes, with no pty yet. Use the [terminal rendering acceptance checks](docs/terminal-rendering.md#renderer-acceptance-checks)
   for font metrics, pixel alignment, emoji fallback, and color glyphs; the VT corpus alone
   cannot validate the rendered result.
3. **Scraper backend.** Our own implementation, written from Microsoft's Console API
   documentation, with no forked code. It reads the hidden console with `ReadConsoleOutputW`
   and `GetConsoleScreenBufferInfoEx`, polls at an adaptive interval rather than a fixed timer,
   clamps every read to the buffer without freezing the console, diffs line by line, and emits
   VT output with full colour and attributes.
4. **ConPTY backend.** Load ConPTY at runtime behind the same pty interface.
5. **Minimal hook DLL.** Detour `SetConsoleMode`, `WriteConsoleA/W`, and `WriteFile` on console
   handles and forward raw bytes to the terminal. Propagate the DLL to child processes through
   `CreateProcess`.
6. **Full hook DLL.** Grow it to cover the full Console API, with our own grid semantics and the
   scraper kept underneath.

## Open questions

- ~~Does libghostty-vt, through Zig's standard library, stay within Windows 7 APIs?~~ Not as shipped
  (it needs Win8 wait/wake and `DiscardVirtualMemory`); yes with `patches/`. Verified 2026-11-04.
- Are unfrozen console reads safe on Windows 7 if every region is clamped to the buffer size?
- Does the hook DLL coexist with common antivirus on a stock Windows 7 SP1 machine?

## Known limits on Windows 7

- Native programs that use the Console API are limited to 16 colours and the API's mouse support.
  Only programs that emit VT get the full experience.
- Each tab needs its own translator process or hidden console.
- The scraper path still polls. Only the hooks turn polling into push.
- SSH sessions and Cygwin-pty sessions get the full libghostty-vt experience regardless.

## Engineering notes

- [Terminal rendering gotchas](docs/terminal-rendering.md): lessons from the COSMIC border,
  Powerline, and emoji fixes, with Windows 7 constraints and renderer acceptance checks.
- [File Pilot](docs/filepilot.md): native rendering and performance observations.

## References

Primary source for the translator layers (the scraper and the hook DLL):

- [Microsoft Docs: Console reference](https://learn.microsoft.com/en-us/windows/console/console-reference)
  covers the console functions, structures, and the `CONSOLE_SCREEN_BUFFER_INFOEX` and
  `INPUT_RECORD` semantics.
- [Microsoft Docs: Pseudoconsoles](https://learn.microsoft.com/en-us/windows/console/pseudoconsoles)
  for the ConPTY backend.

Prior art. We read these for design lessons only. Voyager7 does not fork them or copy code from
them.

- [microsoft/terminal](https://github.com/microsoft/terminal): `src/winconpty`, `src/host`, and
  `dep/Console`
- [winpty](https://github.com/rprichard/winpty): `src/agent`
- [ConEmuHk](https://conemu.github.io/en/ConEmuHk.html)
- [Ghostty on Windows discussion](https://github.com/ghostty-org/ghostty/discussions/2563)
- [Paneflow's libghostty-vt integration on Windows](https://paneflow.dev/blog/libghostty-windows)
