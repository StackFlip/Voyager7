# File Pilot as a reference for a small, fast native executable

[File Pilot](https://filepilot.tech/) is a closed-source Windows file manager by Vjekoslav
Krajačić (Voidstar). Its v0.8.5 executable is 2,585,680 bytes, it targets 64-bit Windows 7 and
later, and it draws its whole UI with its own GPU renderer. Those constraints match Voyager7's
closely, so this document records how File Pilot gets there and what we should copy.

Sources: static inspection of `FPilot.exe` v0.8.5 (Ghidra through REA, PE parsing, disassembly)
and the developer's published notes, checked 2026-11-05. The executable was never run, so this
document contains **no runtime measurements** (startup, idle CPU, RAM, GPU). Each claim is marked:

- **Observed**: seen in the binary.
- **Published**: stated by the developer.
- **Inference**: our engineering reading of the above.

## Summary

The small size comes from native code plus a purpose-built UI that leans on DLLs Windows already
ships. It does not come from compression or an asset bundle. The speed has specific causes:
sleeping when idle, batching draw calls, bulk directory queries, background work, change
notifications, caching, and arena-style allocation. "Written in C" is not the explanation on its
own; the explanation is how much work it avoids.

## Architecture

**Published.** The program is C with an in-house platform layer, UI framework, containers, memory
primitives, UTF-8 strings, and math. It has two renderers, D3D11 and OpenGL, and D3D11 has been
the Windows default since v0.7.1. The UI is immediate-mode: each update describes the interface
from current state, with no retained widget tree. The only external library it names is
`stb_sprintf.h`.
([architecture](https://filepilot.handmade.network/),
[IMGUI reply](https://news.ycombinator.com/item?id=43100774),
[v0.7.1](https://filepilot.tech/starlog/2026-03-16-v0.7.1))

**Observed.** The binary names `Program.c`, `WinMain.c`, `Voidstar.h`, and
`WinFontRasterizer.cpp`. That points to mostly C, with C++ only where Windows text APIs need it.

```text
Windows events ──▶ application state ──▶ renderer (D3D11 / OpenGL) ──▶ display
                        ▲
   file APIs, directory jobs, change notifications, cached icons/thumbnails/previews
```

## Where the bytes go

**Observed.** Raw file ranges, including section padding:

| Part | Bytes | Share |
|---|---:|---:|
| `.text` (machine code) | 2,191,872 | 84.8% |
| `.rdata` (constants, strings, imports) | 186,880 | 7.2% |
| `.rsrc` (5 icons, manifest, version, 1 data blob) | 147,968 | 5.7% |
| `.pdata` (unwind metadata) | 37,376 | 1.4% |
| Certificate table | 12,368 | 0.5% |
| `.data` | 8,192 | 0.3% |
| PE headers | 1,024 | <0.1% |
| **Total** | **2,585,680** | 100% |

- There are 269 static imports across 16 DLLs (windowing, filesystem, shell, fonts, graphics) and
  no delay-import table. Some APIs are also resolved at runtime.
- There is no image atlas for widgets. The embedded shaders draw rectangles with corner radii,
  borders, gradients, dashed outlines, and texture sampling, so a rounded button costs a few
  floats per instance instead of a bitmap per size and state.
- **Inference.** Almost all of the file is the application's own code. The rest of the work is
  done by system DLLs that every process shares. The download size tells you nothing about the
  working set.

## Why it is responsive

### 1. Sleep when idle

**Observed** (`0x140203790`, diagnostic name `Win_WaitForMessages`): calls
`MsgWaitForMultipleObjectsEx` with zero handles and `INFINITE` timeout on one path. The UI thread
blocks until input or a posted message arrives. Immediate mode does not imply redrawing at 60 Hz.

### 2. Many shapes per draw call

**Observed** (`0x140079800`, OpenGL path): uploads `count × 72` bytes of per-shape records, then
calls `glDrawArraysInstanced(…, 4, count)`. The vertex shader derives quad corners from
`gl_VertexID`, so there is no vertex buffer for geometry, only instance data. Whether the D3D11
backend does the same was not checked, though it is likely.

### 3. Bulk directory queries

**Observed** (`0x1401e81c0`): recursive enumeration uses `FindFirstFileExW` with
`FindExInfoBasic` (skips 8.3 short names) and `FIND_FIRST_EX_LARGE_FETCH` (bigger kernel buffer),
then `FindNextFileW`. Discovered subdirectories go to a job queue in batches of 16.

**Published.** Indexing uses ordinary Windows APIs. Direct NTFS MFT reading is still listed as
future work on the [roadmap](https://filepilot.tech/roadmap), so the speed is not an
Everything-style MFT scan.

### 4. Keep slow work off the interaction path

**Observed** (`0x14020a4b0`): creates a Windows thread pool and queues callbacks into internal job
queues. **Published** ([v0.8.1](https://filepilot.tech/starlog/2026-07-15-v0.8.1)): metadata runs
as background tasks. Fixes in that release stopped thumbnails from delaying view changes. This
reduces latency; it does not make disks faster.

### 5. React to changes, reuse expensive results

**Observed** (`0x1401ec6c0`, `Win_DirWatcherProc`): overlapped `ReadDirectoryChangesW` with a
32 KiB buffer, waits on events, and posts a message to wake the UI thread. The UI updates
incrementally instead of rescanning.
**Published** ([v0.7.1](https://filepilot.tech/starlog/2026-03-16-v0.7.1)): icons, thumbnails,
and previews go into a configurable cache, and previews are decoded at window size rather than
full resolution.

### 6. Control allocation in hot code

**Observed** (`0x140112280`): the job queue reuses freed records. Otherwise it allocates by
bumping an aligned offset in a region and calls `VirtualAlloc` to commit more when needed.
**Inference:** this is an arena or free-list pattern that avoids general-heap bookkeeping for
small, short-lived records.

## Lessons for Voyager7

These map the observations onto the architecture in the [README](../README.md). They are design
guidance, not decisions.

| File Pilot does | Voyager7 equivalent |
|---|---|
| UI thread blocks in `MsgWaitForMultipleObjectsEx(INFINITE)` | Block on window messages plus the PTY/scraper pipe handles. Draw only when VT state is dirty or input arrives. A blinking cursor is a timer, not a render loop. |
| One instanced draw per batch, geometry derived from vertex ID | One instanced D3D11 draw per frame for cells: a per-cell record (glyph atlas index, fg, bg, flags) and the corners from `SV_VertexID`. Backgrounds, cursor, and selection go in the same pass. |
| Shapes drawn by shader, not bitmaps | Use shader geometry for backgrounds, selections, cursors, and decorations. Preserve the selected font's glyphs, including borders and Powerline symbols; see [terminal rendering gotchas](terminal-rendering.md). |
| Cached, display-sized assets | Glyph atlas filled on demand at the current font size and DPI and kept between frames. Rasterize each glyph once. |
| Background jobs for slow work | Child I/O, scraping, and VT parsing never run on the UI thread. The renderer takes a snapshot under a short lock. |
| Change notifications instead of polling | The hook DLL pushes bytes. The scraper falls back to polling only when it has to, and backs off when the console is idle. |
| Arena and free-list allocation | Per-frame scratch arena for draw records. Reserve large regions and commit on demand, which is already relevant to the Win7 commit/OOM work in `tests/win7/`. |
| Few static deps, all in-box DLLs | Only Win7 in-box DLLs (`d3d11`, `dxgi`, `dwrite`, `user32`, `kernel32`). Use `GetProcAddress` for anything newer (ConPTY). No CRT-heavy or framework dependencies. |
| Small resources section | One icon, a manifest (DPI awareness, Win7 `supportedOS` GUID), and a version block. Shaders compiled ahead of time into `.rdata`, with no runtime `d3dcompiler` dependency. |

Checklist when evaluating a change:

1. Does the idle path still block? Idle CPU should be about 0%.
2. Is the frame still one draw call (or a small constant number) regardless of grid size?
3. Did a new static import appear? Is it in-box on Win7 SP1?
4. Did `.text` or `.rsrc` grow by more than the feature justifies? Check with a section dump.
5. Does any slow operation (I/O, font fallback, scraping) now run on the UI thread?

## Limits of this evidence

- No benchmark was run. Speed claims here are mechanisms, not measurements.
- On-disk size is not RAM. Heaps, stacks, GPU textures, and loaded DLLs all add to it. The
  developer also documents fixing COM-library and directory-watcher memory leaks
  ([v0.8.4](https://filepilot.tech/starlog/2026-08-26-v0.8.4)).
- Decompiled logic is approximate. Indirect calls and recovered types are incomplete, and only one
  traversal path and the OpenGL draw path were verified at the instruction level.
- Custom UI has costs: input handling, accessibility, text shaping, and IME all have to be written
  by hand. For a terminal, text and IME are the expensive parts.
- File Pilot is closed source ([FAQ](https://filepilot.tech/pricing)). Nothing here comes from
  its source, and nothing should be copied from its binary. Use it as prior art only, in the same
  way as winpty and ConEmu.

## Further reading

- [File Pilot: Inside the Engine, BSC 2025](https://www.youtube.com/watch?v=bUOOaXf9qIM) (not yet reviewed)
- [Why File Pilot compiles in 3 seconds, Wookash Podcast](https://www.youtube.com/watch?v=Ww26eO1WeGQ)
  (architecture and memory from [23:08](https://www.youtube.com/watch?v=Ww26eO1WeGQ&t=1388s))
- [Hanselminutes #1030: File Pilot and a return to fast UIs](https://hanselminutes.com/1030/vjekoslav-krajai-on-file-pilot-and-a-return-to-fast-uis)

Inspected binary SHA-256: `ab5e7bbfa50872225f24856697ef7341a58e51a5e521435ba0dfeeb8ab3b2676`.
The full HTML explanation and the raw research notes are kept locally in `.scratch/` (gitignored).
