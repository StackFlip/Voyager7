# Win7 app run: plan

Status: approved 2026-11-20; build under test is main d53786b or later. Runs after the Win10 Tier-M run (build/apps/win10/REPORT.md) and once the owner has finished using the Win7 VM. Section 6 is filled in from the Win10 results before the run starts.

## 1. Why Win7 needs its own run

Win10 results don't carry over. The VT parser and the renderer are shared, so pure drawing results (glyphs, colours, widths, emoji) transfer. The transport does not. On Win7, apps reach Voyager7 through the hook DLL and the scraper, not through ConPTY:

| Area | Win10 (ConPTY) | Win7 (hook + scraper) |
|---|---|---|
| Output | ConPTY VT stream | hook VT ring (`v7-win7-vt`, on by default) plus scraped console cells |
| Input | VT input to ConPTY | `WriteConsoleInputW` key events |
| Replies (CPR, DA, OSC 10/11) | through ConPTY | typed back as key events |
| Resize | ConPTY resize | resize barrier (NATIVE_PAUSED / VT_PAUSED) |
| 32-bit apps | same as 64-bit | WOW64: scraper only, raw escapes shown (documented limit) |

So every Win7 app gets its own run, including apps that passed on Win10. Each Win10 failure attributed to the renderer is retested first, to see whether it reproduces.

## 2. Build and environment

- Voyager7: the zip package from the HEAD at run time, at `C:\v7\apps7-<sha>\` with the `fonts\` sidecar. Record the voyager7.exe SHA-256. Default config, with `v7-win7-vt = true` (the default).
- Second pass for apps that failed: the same build with `v7-win7-vt = false`, to separate VT-path bugs from scraper-path bugs.
- MSVC-built apps need the Visual C++ 2015–2022 x64 runtime (`vcruntime140.dll`). Win10 has it since the owner installed it on 2026-11-19. Win7 doesn't; the owner approved installing it on 2026-11-20. Use the newest official redistributable that still installs on Win7 SP1, and record version and hash.
- Disposable fixture as in the research doc, section 1, at `C:\v7\apps7\fixture\`.
- Freeze every app artifact: version, official URL, SHA-256. No winget on Win7 (research doc). Use portable archives under `C:\v7\apps7\` (Defender exclusion scope is irrelevant on Win7, but stay in `C:\v7`).
- VM rules as usual:
  - wrap guest calls in `flock build/vm.lock`
  - never resume, suspend or reboot a VM
  - stop at the logon screen
  - no security or power changes
  - don't touch Program Files\Voyager7 or the owner's windows.

## 3. App list, Win7 lane

Taken from the research doc's ranked table: Win7 route Y, P or P?, plus the owner's Nushell fork. Versions are the documented last-Win7 releases where known.

| # | App | Win7 artifact | Smoke source | Win7-specific stress |
|---:|---|---|---|---|
| 1 | cmd | inbox | §3.1 | cooked input, code pages (`chcp 65001`), x86 child under x64, Ctrl+C |
| 2 | Windows PowerShell 2.0 | inbox | §3.2 | RawUI, progress bars, `Read-Host` |
| 3 | Windows PowerShell 5.1 | WMF 5.1 (owner approved 2026-11-20), installed only after the 2.0 pass. The 2.0 engine stays available as `powershell -version 2` | §3.2 | PSReadLine 2.0 under the hook |
| 3b | PowerShell 7 | the newest PowerShell 7 release that officially supports Win7 SP1 (verify), portable zip under `C:\v7\apps7\` | §3.2 | PSReadLine, progress, `$PSStyle` |
| 4 | Git Bash | Git for Windows **2.46.2** (last Win7), PortableGit | §3.4 | MSYS pty boundary, native children, `less` |
| 5 | Nushell | owner fork cc0bd086+ (`C:\v7\nushell-fork\`) | §3.12 | Reedline, tables, completion menu, Ctrl+R |
| 6 | Far Manager 3 x64 and x86 | official 7z, newest that starts on Win7 | §3.15 | rectangles, buffers, mouse, editor, viewer; the x86 build checks WOW64 |
| 7 | Vim console (`vim.exe`) | official zip | §3.16 | API vs VT, alternate screen, resize |
| 8 | Cygwin Bash | runtime **3.4.10**, frozen packages | §3.6 | console/pty boundary, ncurses (`nano`, `less`) |
| 9 | Clink | official zip, frozen | §3.8 | a second injector coexisting with our hook |
| 10 | less | from Git 2.46.2 | §3.34 | alternate screen, search, wrap |
| 11 | Plink | PuTTY release that runs on Win7 (verify) | §3.45 | tab paste, remote VT |
| 12 | Windows Telnet client | inbox, if the feature is already on; otherwise skip | table row 49 | old buffer API |
| 13 | Classic Win32 console sample | `tests/win7/` probes | table row 50 | OEM code page, rectangles, bitness |
| 14 | bottom 0.15.0 | official release (fixes Win7 startup) | §3.35 | live graphs, old-Windows fallback |
| 15 | fzf | the last release that runs on Win7; 0.65.2 ended support, so verify whether 0.65.2 or 0.65.1 is the last that starts | research doc fzf section | inline and full-screen modes, preview |
| 16 | vttest | via Cygwin | table | VT replies, BCE, DECALN |
| 17 | Midnight Commander | Cygwin 3.4.10-1 plus mc 4.8.31-1 from Cygwin's 2024-01-30 "circa" snapshot; hashes in build/fixes/mc/NOTES.md | §3.22 | panels, F-keys, mouse, subshell, resize. Launch with clean XDG variables or `MC_PROFILE_ROOT`. Reuse build/fixes/mc/smoke2.py |

Rows 1-8 are the must-run core. Rows 9-16 follow if time allows; record "skipped: reason" otherwise.

## 4. Claude Code, Codex and other Win10-only TUIs over SSH

They can't run natively on Win7: Node dropped Win7, and Codex's Rust target needs Win10. Run them on a remote host over SSH from inside Voyager7 on Win7. This still exercises Voyager7's Win7 hook path with a heavy remote TUI stream.

- Client: Plink (row 11), or a Win32-OpenSSH release that runs on Win7 (verify), launched inside Voyager7.
- Remote host: the Linux host (owner decision 2026-11-20), using the owner's own logged-in Claude Code and Codex there. Serve SSH from a user-level, temporary `sshd` bound to the libvirt bridge (192.168.122.1, high port), key-only, with its own authorized-keys file outside `~/.ssh`. Stop it and delete the throwaway key when the run ends.
- Scope: start each app, a short read-only prompt in a scratch directory, resize, scrollback, and clean exit. No commands that change files outside the scratch directory.

## 5. Per-app procedure

1. Start at 80×25 and follow the research doc's smoke steps for the app.
2. Resize to 40 and to 120 columns while it is running, then scroll back after it exits.
3. After exit: check the prompt, cursor, input modes and colours are restored, and no raw `\e[` is on screen.
4. On failure:
   - Compare with the same app in plain conhost. That is the Win7 ground truth: no Windows Terminal exists on Win7.
   - Rerun with `v7-win7-vt = false`.
   - Write a minimal repro.
   - Attribute the failure to the hook VT path, the scraper, the renderer, or the app.
5. Save screenshots to `build/apps/win7/<app>/`. The report goes in `build/apps/win7/REPORT.md`, with the same table format as the Win10 report.

Report-only: bugs are fixed afterwards, test-first, one commit each, after the owner sees the list.

## 6. Carried over, updated 2026-11-20

Fixed on main since the draft; retest each on Win7 where it applies:
- vttest exit (976e531), typed and pasted non-BMP input (90a16bd, b806981), Yazi Kitty placeholders (46bbcfa), DECCOLM window fit on ConPTY (6ea4f66), Win7 UTF-8 `type` (d3d48fa), Win7 resize after a VT-owned cmd (c83a584), Nushell prompt drawn low when started from a scrolled cmd (d53786b).
- PowerShell progress-bar residue is PowerShell's own bug (also in Windows Terminal). Check PS 2.0, 5.1 and 7 anyway.
- First key lost after a resize in Cygwin/MSYS bash is a Cygwin bug (Windows Terminal too). Expect it; don't count it against Voyager7.
- Not Voyager7: cmd compound code-page mojibake, Vim emoji replacement glyphs, fzf inline preview residue, mc segfault from harness XDG variables, OSC 10/11 dropped by MSYS (build/palette/NOTES.md).
- Harness: plain conhost is the only Win7 reference; prove the harness can drive it before the run. Hold `build/win7-desktop.lock` per case; other agents share the Win7 desktop.

## 7. Owner decisions (2026-11-20)

1. SSH target: the Linux host, with the owner's own Claude Code and Codex (section 4).
2. PowerShell: keep 2.0, add WMF 5.1 after the 2.0 pass, and add the newest PowerShell 7 that supports Win7.
3. VC++ runtime on Win7: approved.
4. One app-run agent on Win7; fix agents share the desktop through `build/win7-desktop.lock`.
