# Step 7/8 research: the Windows 7 Backend

2026-11-10. Research only; nothing here has been run on the VMs. Prior art was read for
design lessons (winpty `7e59fe2`, ConEmu `c8cebb921`, microsoft/terminal `188822fa5`); no
code is copied. "Unverified" means I found no source and it needs the spike.

## Short answer

There is no fourth transport on Windows 7. A console program's output can be caught in
exactly three places: in the client before it leaves the process (a hook), on the LPC
channel to conhost (undocumented, and reachable only by the same injection), or in
conhost's grid after the fact (scraping). So hook-over-scraper is the right shape, and the
README's rejection of a ConPTY backport holds.

What can be better than winpty and ConEmu is how the two layers are used. Neither of them
does these three things, and together they are the recommendation:

1. **The Hook is the stream source and the clock**, not a patch kit. It pushes VT bytes,
   exact line-feed counts and dirty notices, and can block a writer (back-pressure).
2. **The Scraper is clocked by console WinEvents**, not a timer, and only reads rows that
   something said changed.
3. **Reads are synchronized through the Hook** (a shared lock around resize), so the
   Scraper needs neither winpty's console freeze nor blind unfrozen reads.

## Prior art and where it breaks

| Project | What it does | Where it breaks, and why |
|---|---|---|
| **winpty** | Agent in a hidden console; polls the buffer every 25 ms (`setPollInterval(25)` in [Agent.cc](https://github.com/rprichard/winpty/blob/master/src/agent/Agent.cc)), diffs, emits VT. No hook. | Snapshots lose intermediate states ([Cygwin list, 2012](https://sourceware.org/pipermail/cygwin/2012-September/204930.html)). Before Windows 10 it must *freeze* the console with a fake Select-All to count scrolled lines, because a read is capped by a ~32 KB buffer before Windows 8 and an out-of-range read crashes the caller ([Scraper.cc](https://github.com/rprichard/winpty/blob/master/src/agent/Scraper.cc), [WindowsBugCrashReader.cc](https://github.com/rprichard/winpty/blob/master/misc/WindowsBugCrashReader.cc)). Wide cells read back differently under raster and TrueType fonts ([font-notes.txt](https://github.com/rprichard/winpty/blob/master/misc/font-notes.txt)). Colours capped at 16; VT from the child is never seen. Its own notes list "try the screen reader API to eliminate polling" as a TODO that was never done ([Notes.txt](https://github.com/rprichard/winpty/blob/master/misc/Notes.txt)). |
| **ConEmu + ConEmuHk** | Server process (ConEmuC) reads the real console on a refresh thread; hook DLL in every child fixes console bugs and interprets ANSI by calling the Console API. | The picture still comes from the scraped grid, so the ceiling is conhost: 16 colours, no real VT. The hook is large ("a large amount of Windows API functions"), adds lag per process start, conflicts with other injectors and crashes on exit in some setups ([ConEmuHk](https://conemu.github.io/en/ConEmuHk.html), [FAQ](https://conemu.github.io/en/FAQ-9.html)). Needs two DLLs for 32/64-bit. It tried WinEvents: the server's event thread is commented out, with a note that "in some cases neither `UPDATE_SIMPLE` nor `UPDATE_REGION` fires", for example Esc at a cmd prompt ([ConsoleMain.cpp](https://github.com/Maximus5/ConEmu/blob/master/src/ConEmuCD/ConsoleMain.cpp)). |
| **Console2 / ConsoleZ** | Hidden console; a DLL injected into the shell reads the buffer and shares it. | Same snapshot model ([same Cygwin thread](https://sourceware.org/pipermail/cygwin/2012-September/204930.html)); works for display because it only shows snapshots and never has to produce a stream. Internals beyond that are unverified here. |
| **Inbox ConPTY (pre-passthrough)** | conhost re-renders its own grid to VT from inside, with dirty tracking and the console lock. | Even with perfect synchronization, deriving a stream from a grid loses information. Our own measurement: inbox ConPTY kept 196–215 of 240 rows in resize storms, the newer one kept all ([ADR 0012](../adr/0012-optional-modern-conpty.md)). The lesson is to take the stream at the source whenever there is one. |

Two Windows 7 facts shape everything below:

- **Console handles are not kernel handles.** Before Windows 8 they are fake values
  (`0x3, 0x7, 0xb…`) that "the functions in `kernel32.dll` detect" and turn into LPC calls
  to csrss/conhost ([win32-console-docs](https://github.com/rprichard/win32-console-docs)).
  So `kernel32` is a complete choke point: `NtWriteFile` never sees a console write.
- **conhost is started by csrss and reached over an ALPC port** named
  `\RPC Control\ConsoleLPC-…`, with a shared section for data
  ([Mandiant](https://cloud.google.com/blog/topics/threat-intelligence/monitoring-windows-console-activity-part-one)).
  The driver path (`\Device\ConDrv`) that ConPTY relies on arrives in Windows 8.

## Approaches assessed

| Approach | Works on Win7 x64? | Fidelity | Latency / CPU | Robustness | Injection / AV | 32-bit children | Effort |
|---|---|---|---|---|---|---|---|
| **A. Polling scraper** (current step 7) | Yes (winpty) | Grid only, 16 colours, scroll counts guessed | 1 poll interval; never idle | Read races; freeze or crash risk | None | Free | Low |
| **B. WinEvent-clocked scraper** | Probably; hidden-window behaviour unverified | Same as A | Near-push; zero idle CPU | Events are hints (gaps, see below) | None | Free | Low on top of A |
| **C. Client hook on kernel32 console exports** | Yes (ConEmu) | Full VT for VT apps; exact scroll counts | Push | Per-process; misses conhost-side echo | Yes | Needs an i686 DLL and a helper | Medium |
| **D. Hook deeper (ntdll / ALPC messages)** | Technically, in-process only | No gain over C | — | Undocumented message layouts | Same as C | Same | High; breaks "from Microsoft docs" |
| **E. Replacement console server** | No user-mode route | — | — | — | — | — | — |
| **F. Redirected pipes (+ hook for API users)** | Yes | Good for pure stream tools | Push | Shells and TUIs see "not a console" | Needs C anyway | — | Low, narrow |
| **G. Debugger API interception** | Yes | Same as C | 2 context switches per call | Blocks the user's own debugger | Looks worse to AV | Works | High |
| **H. AppInit_DLLs / shim engine** | Yes, system-wide, admin | Same as C | — | Loads into every process on the machine | Worst | Separate key | Rejected by the "no system-wide shim" goal |

Notes on the ones that need an argument.

**B. Console WinEvents.** `SetWinEventHook` with `EVENT_CONSOLE_CARET..END_APPLICATION`
exists since Windows 2000/XP. `UPDATE_REGION` carries the start and end `COORD` of the
change, `UPDATE_SIMPLE` the cell plus its character and attribute, `CARET` the cursor
position, `UPDATE_SCROLL` a dx/dy
([Console WinEvents](https://learn.microsoft.com/en-us/windows/console/console-winevents)).
Constraints from the docs:

- Console events are always delivered **out of context**, queued, in order, on the thread
  that registered, which must pump messages
  ([SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook)).
  That makes them asynchronous: by the time the callback runs the buffer may have moved on.
  The 2012 claim that reading the console from the callback deadlocks applies to
  synchronous delivery; out of context it should not, and ConEmu did read there. Unverified
  on Win7.
- Hooks are scoped to "the current desktop". winpty hides its console on a separate window
  station; with WinEvents the listener must sit on the same desktop as the hidden console
  window, so the agent that owns the console should register the hook.
- Microsoft warns that registering "is a global activity and will significantly impact
  performance of all command-line applications". Modern conhost batches for this reason and
  calls `NotifyWinEvent` "very slow"
  ([AccessibilityNotifier.cpp](https://github.com/microsoft/terminal/blob/main/src/host/AccessibilityNotifier.cpp)).
  Whether passing conhost's PID as `idProcess` contains the cost on Win7 is unverified.
- **Scroll events cannot replace diffing.** The same file notes that `UPDATE_SCROLL` counts
  viewport scrolls and buffer scrolls as one thing, "making the information carried by the
  event completely useless". Win7's behaviour is unverified, and an asynchronous delta
  cannot be matched to a later snapshot anyway.
- Events are incomplete (ConEmu's Esc example). So they are a wake-up and a dirty hint,
  with a slow safety poll only while a child is producing output.

Whether a hidden (`SW_HIDE`) Win7 console raises them at all is **unverified** and is the
spike. NVDA's legacy console mode relies on them for visible consoles (same source file).

**C. Client hook.** Because of the fake handles, hooking the `kernel32` console exports
plus `WriteFile`/`ReadFile` catches everything a normal process can do; Go, Rust, MSVC and
Cygwin runtimes all end up there. What the hook cannot see is anything conhost draws by
itself: during a cooked `ReadConsole` (cmd.exe, PowerShell 2 without PSReadLine) the line
editor and its echo run inside conhost with no client call. So a hook alone is never
enough on Win7, and the Scraper is a permanent partner, not a temporary fallback.

**E. Replacement console server.** Verified as the README says. csrss launches the system
`conhost.exe`; there is no documented way to name another server, and the client side is
`kernel32` speaking LPC. The only user-mode ways in are replacing a system file (ruled out)
or redirecting the client from inside each process, which is approach C or D under another
name. Injecting into our own hidden conhost is possible in principle (same user) but would
depend on unexported internals; rejected.

**F. Pipes.** With pipes `GetConsoleMode` fails, so programs turn off colour, switch to
block buffering, and shells lose line editing. Making them believe otherwise is a hook.
Keep pipes only for children known to be pure VT streams (ssh), as the README already says.

**32-bit children.** The Scraper path is bitness-blind. The Hook needs an `i686` build of
the DLL; that is a small `no_std` Rust DLL with no libghostty in it, so the x64-only
decision does not block it. An x64 process cannot use its own `LoadLibraryW` address in a
WOW64 child, so cross-bitness injection needs a tiny helper exe per architecture (ConEmu
ships two DLLs for the same reason). Until that exists, 32-bit children simply run on the
Scraper.

## Recommendation: Hook as clock and stream, event-driven reconciling Scraper

One hidden console per Surface, owned by a small agent process (reads happen there, so a
bad read cannot take down the UI). Then:

1. **Scraper, event-clocked.** Keep step 7's pure diff. Replace the timer with WinEvents as
   wake-ups and dirty-row hints, coalesced to at most one read per frame. A slow poll runs
   only while output is active, to cover missed events. Idle cost is zero.
2. **Hook, small and three-purpose.** Hook `SetConsoleMode`/`GetConsoleMode`,
   `WriteConsoleA/W`, `WriteFile`, `SetConsoleScreenBufferSize`, `CreateProcess*`.
   - *VT stream:* accept `ENABLE_VIRTUAL_TERMINAL_PROCESSING`; forward those bytes straight
     to libghostty-vt. This is the only path above 16 colours.
   - *Clock and scroll counter:* for ordinary writes, call through to conhost, then post a
     sequence-numbered notice with the line-feed count. The Scraper reads on the notice, so
     scrollback is exact without freezing or sync markers.
   - *Back-pressure and read lock:* if unread lines approach the buffer height, the hook
     blocks the writer briefly; resize takes a lock shared with the Scraper. This closes
     the README's open question about unfrozen reads for hooked processes; unhooked ones
     keep clamp-and-recheck.
3. **Arbitration.** Rows written through the VT stream are owned by the stream; the Scraper
   skips them until the process leaves VT mode or exits.

Why this and not "full Hook with our own grid" now: it keeps conhost as the single truth
for everything the Console API can read back, so there is no second console model to get
wrong, and each piece degrades to plain scraping if injection fails.

**Top risks**

1. WinEvents may not fire for a hidden console on Win7, or may flood. Fallback is adaptive
   polling clocked by the Hook; the design survives, idle-zero only for hooked children.
2. Two writers into one terminal (VT stream and Scraper). Programs that emit VT and then
   ask conhost for the cursor position will get a stale answer unless the hook answers
   from terminal state. This is the hardest part and needs its own spike.
3. Antivirus and other injectors. Suspended-process injection is a classic heuristic and
   the alpha is unsigned. I found no vendor list for ConEmuHk; this stays an open question.
   Mitigation is structural: the Hook is optional per child.
4. Conflicting evidence on the out-of-range read crash (ConEmu says it appeared in Win7,
   winpty could not reproduce it there). Clamp, lock, and keep reads in the agent.

## Smallest spike (describe only)

One `no_std` probe exe on the Win7 VM, no hook DLL, about a day:

1. Start `cmd.exe` in a new console with `SW_HIDE`; attach; register an out-of-context
   WinEvent hook for `0x4001..0x4007` three ways (`idProcess` = 0, cmd's PID, conhost's
   PID); pump messages; log every event with a QPC timestamp.
2. Drive it with `WriteConsoleInput` and record, per scenario, the events seen and the
   delay from cause to callback: typed characters and Enter; Esc at the prompt (ConEmu's
   gap); `cls`; `dir /s` of a large tree; a helper that calls `WriteConsoleOutput`,
   `ScrollConsoleScreenBuffer`, `SetConsoleScreenBufferSize` and switches the active
   screen buffer; a known number of line feeds against the `UPDATE_SCROLL` deltas.
3. From the callback, do clamped `ReadConsoleOutputW` reads while `dir /s` runs. Record
   deadlocks, crashes, and the largest read that succeeds.
4. Time `dir /s` in this console and in an unrelated visible one, with and without the
   hook registered.

**Proves it:** events arrive for the hidden console, echo latency is under one frame,
reads in the callback are safe, and the cost to other consoles is small. **Kills B:** no
events when hidden, or a measurable slowdown of unrelated consoles. Either way steps 7 and
8 keep their order; only the Scraper's clock changes.
