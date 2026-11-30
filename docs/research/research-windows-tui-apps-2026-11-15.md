# Windows shells and TUI compatibility inventory

Research date: **2026-11-15**. Target: Voyager7/libghostty-vt, Win7 hidden-conhost/scraper/hook and Win10/11 ConPTY. This is a proposed acceptance inventory, **not executed test results**. No VMs were used. ConEmu was reference only; none of its code or files was copied into the repository.

## 1. Summary

The first fifteen coverage priorities are cmd, Windows PowerShell, PowerShell 7, Git Bash/MSYS2, Cygwin Bash, WSL, Far Manager, Vim, Neovim, PSReadLine, fzf, Nushell, OpenSSH, Claude Code and Codex. They are not a claim about the fifteen most-used Windows applications. Add the other must-pass cases below, especially Gemini CLI, prompt renderers, native monitors, tmux and explicit API/protocol probes.

There is no public census of Windows TUI users. GitHub stars measure cross-platform attention, not installations. Built-in shells need high priority regardless of stars; Far's modest repository count understates its importance to the Win7 backend. Popularity and unique-feature coverage therefore determine separate rankings and test tiers.

Important findings:

- **Git for Windows 2.46.2** is the final Win7/8 release. Its FAQ and requirements page disagree about the current minimum Windows version; use the stricter requirements page for current downloads. [Requirements](https://gitforwindows.org/requirements.html), [FAQ](https://gitforwindows.org/faq.html).
- **Cygwin 3.4.10** is the final Win7/8 runtime, not the version of every package. MSYS2's last Win7 installer is **2022-10-28**; compatible runtime plus archived installer does not guarantee current packages work. [Cygwin](https://cygwin.com/), [MSYS2 support](https://www.msys2.org/docs/windows_support/).
- **fzf 0.65.2** explicitly ends Win7 support. [Release](https://github.com/junegunn/fzf/releases/tag/v0.65.2).
- Modern toolchain baselines matter: Rust 1.78's ordinary Windows targets and Go 1.21 raised their minimum to Win10. Alternative targets/builds can differ. An application release date does not establish its final compatible binary. [Rust](https://blog.rust-lang.org/2024/02/26/Windows-7/), [Go](https://go.dev/doc/go1.21).
- **bottom 0.15.0**, released 2026-10-31, specifically fixes Win7/8 startup failures involving bracketed paste and old-Windows underline support. Validate the actual downloaded artifact before promising compatibility. [Release](https://github.com/ClementTsang/bottom/releases/tag/0.15.0).
- **Zellij now documents native Windows ZIP/MSI builds**. Test `zellij.exe` inside Voyager7, alongside WSL, rather than its separate terminal window. [Install](https://zellij.dev/documentation/installation.html).
- GUI gVim, PuTTY, mintty and DOSBox render their own windows. Successful launch does not test Voyager7's renderer. Use console Vim, Plink and direct Bash. [ConEmu distinction](https://conemu.github.io/en/ThirdPartyProblems.html).

### Evidence and limitations

**All GitHub counts below were retrieved on 2026-11-15**, directly through `GET /repos/{owner}/{repo}`, field `stargazers_count`. Repository links identify each primary source. They are snapshots across all platforms, not unique Windows users. [API documentation](https://docs.github.com/en/rest/repos/repos#get-a-repository).

The [2025 Stack Overflow survey](https://survey.stackoverflow.co/2025/technology/) reports Bash/Shell **48.7%**, PowerShell **23.2%**, among all respondents to its language question. That supports broad exposure, not interactive-shell market share. The [2026 survey](https://survey.stackoverflow.co/2026/) includes those technologies but has different highlighted respondent subsets; do not directly compare its headline figures. No precise cmd/Far/SSH share is asserted.

No comparable primary public install-count dataset was established for winget/Scoop. Their manifests prove availability, not usage; Chocolatey downloads include upgrades/repeats and are not unique installations. No package-manager counts are fabricated here. Ordering within exposure bands is an informed estimate, not measured Windows market share.

**Last Win7: unknown** means no authoritative application-specific endpoint was established. It is an explicit research gap, not a support claim. A compatibility manifest, third-party download badge or pre-2024 release date is insufficient. Freeze a runnable artifact and its dependencies/hash before final tests. This report does not establish exact last-compatible versions for every project.

Prefer portable upstream archives for Win7. Winget is a Win10/11 route, **never Win7**; Scoop/Chocolatey have separate host prerequisites. Do not update frozen MSYS2/Cygwin installations indiscriminately. [Winget](https://learn.microsoft.com/en-us/windows/package-manager/winget/), [Scoop](https://github.com/ScoopInstaller/Install#prerequisites), [Chocolatey](https://docs.chocolatey.org/en-us/choco/setup/).

### Feature and fixture conventions

Feature lists are **test targets inferred from app behavior/backend**, not proof every build emits every protocol. Trace conditional features. Native Windows and Unix builds can use completely different paths.

- **API:** cooked `ReadConsole`, `ReadConsoleInput` keys/mouse/resize, `WriteConsoleA/W`, rectangular `WriteConsoleOutputA/W`, cursor/attribute setters, active buffers, fills and `ScrollConsoleScreenBuffer`. App success alone does not prove each function was exercised.
- **VT:** SGR, positioning/erase/scroll/margins/replies. **ALT:** alternate screen. **M:** mouse. **BP:** bracketed paste. **C:** indexed/truecolor when configured. **U:** Unicode width/combining/emoji. **R:** resize/redraw and separately scrollback/reflow.
- **OSC:** 0/2 title, 7 cwd, 8 hyperlinks, 52 clipboard, 133 shell markers, ConEmu 9;9 cwd. Configured shell hooks, not a shell name alone, determine OSC behavior. **SYNC:** synchronized output (usually mode 2026). **KBD:** kitty keyboard. **IMG:** sixel/kitty graphics when negotiated.

Prepare a disposable fixture **outside the source checkout**: two-commit Git repo, changed text, 500 numbered UTF-8 lines, Markdown/URL/code block, PNG, names with spaces/Arabic/CJK/combining `é`/emoji and a long unbroken string. Test ordinary font and Nerd Font separately. Missing glyphs are different from width defects. Mutations below apply only to this fixture.

Every smoke step has an expected result. Default 80×25, resize narrow/wide, then exit; prompt, cursor, input modes and colors must recover. Live-screen redraw is not scrollback reflow. [API vs VT](https://learn.microsoft.com/en-us/windows/console/classic-vs-vt), [low-level console functions](https://learn.microsoft.com/en-us/windows/console/low-level-console-output-functions).

## 2. Ranked master table

Bands: **A** ubiquitous/system/common Windows workflow; **B** substantial cross-platform audience; **C** specialist/alternative/legacy. Estimated exposure bands are ordered; positions within bands are approximate. Stars guide B, with related families kept together. Low-ranked Unix tools can still be ubiquitous remotely. **M/S/NH:** must/should/nice-to-have. **Y:** native Windows route; **P:** pinned legacy route; **?:** historical candidate, endpoint unknown; **U:** Unix layer/WSL/SSH route; **N:** no supported native route. “10/11” does not mean every old Win10 build. ConPTY starts at 1809; modern WSL installation commands require 2004+.

| Rank | App/workflow | Band; GitHub stars on 2026-11-15 | Win7 | Win10/11 | Tier | Distinct stress |
|---:|---|---|:---:|:---:|:---:|---|
| 1 | cmd | A; OS component | Y | Y | M | Cooked input, CP, scroll |
| 2 | Windows PowerShell 2–5.1 | A; OS/WMF | P | Y (5.1) | M | API, progress, RawUI |
| 3 | Git Bash | A; bundled Bash | P | Y | M | MSYS/native children |
| 4 | PowerShell 7 | A; [56,182](https://github.com/PowerShell/PowerShell) | P? | Y | M | PSReadLine, VT, children |
| 5 | OpenSSH | A; inbox/Unix ports | P/U | Y | M | Remote PTY, replies |
| 6 | WSL/Linux TUIs | A; [34,387](https://github.com/microsoft/WSL) | N | Y | M | Full Linux VT route |
| 7 | PSReadLine | A; [4,395](https://github.com/PowerShell/PSReadLine) | P | Y | M | Multiline/predictions |
| 8 | Vim console | A; [41,342](https://github.com/vim/vim) | Y | Y | M | API vs Unix VT |
| 9 | Far panels/editor/shell | A legacy; [2,264](https://github.com/FarGroup/FarManager) | P | Y | M | Rectangles/buffers/mouse |
| 10 | Cygwin Bash | A/B; runtime | P | Y | M | Console/pty boundary |
| 11 | MSYS2 Bash | A/B; distribution | P | Y | M | Runtime translation |
| 12 | Claude Code | B; [155,716](https://github.com/anthropics/claude-code) | N | Y | M | Streaming, paste/cancel |
| 13 | Codex CLI | B; [135,333](https://github.com/openai/codex) | N | Y | M | Rust TUI, replies |
| 14 | Gemini CLI | B; [108,838](https://github.com/google-gemini/gemini-cli) | N | Y | M | Node/Ink redraw |
| 15 | Neovim | B; [103,658](https://github.com/neovim/neovim) | P? | Y | M | ALT/BP/cursor/OSC 52 |
| 16 | fzf | B; [84,207](https://github.com/junegunn/fzf) | P | Y | M | Inline/ALT/preview |
| 17 | lazygit | B; [83,901](https://github.com/jesseduffield/lazygit) | ? | Y | M | Panels/editor handoff |
| 18 | ripgrep | B; [69,958](https://github.com/BurntSushi/ripgrep) | ? | Y | M | SGR/U/scroll integrity |
| 19 | bat | B; [61,261](https://github.com/sharkdp/bat) | ? | Y | M | Color/pager composition |
| 20 | Starship | B; [60,736](https://github.com/starship/starship) | ? | Y | M | Prompt width/right prompt |
| 21 | tmux | B; [50,314](https://github.com/tmux/tmux) | U/P | U | M | Nested terminal |
| 22 | Helix | B; [46,896](https://github.com/helix-editor/helix) | ? | Y | S | KBD/BP/cursor |
| 23 | Yazi | B; [43,408](https://github.com/sxyazi/yazi) | ? | Y | M | Preview/IMG fallback |
| 24 | Nushell | B; [41,017](https://github.com/nushell/nushell) | N (upstream); Y via [owner fork](https://github.com/MrPancakes39/nushell) | Y | M | Reedline/tables |
| 25 | Zellij | B; [36,071](https://github.com/zellij-org/zellij) | N | Y/U | S | Native and WSL panes |
| 26 | btop | B; [35,405](https://github.com/aristocratos/btop) | U/? | U | M (WSL) | SYNC/live graphs |
| 27 | delta | B; [32,736](https://github.com/dandavison/delta) | ? | Y | S | RGB/OSC 8/pager |
| 28 | micro | B; [29,897](https://github.com/zyedidia/micro) | ? | Y | S | tcell/API vs VT |
| 29 | glow | B; [28,039](https://github.com/charmbracelet/glow) | ? | Y | S | Markdown/wrapping |
| 30 | eza | B; [23,909](https://github.com/eza-community/eza) | ? | Y | S | OSC 8/icons |
| 31 | Oh My Posh | B; [23,757](https://github.com/JanDeDobbeleer/oh-my-posh) | ? | Y | M | Multiline/right prompt |
| 32 | gitui | B; [22,659](https://github.com/gitui-org/gitui) | ? | Y | S | Fullscreen diff |
| 33 | nnn | B; [22,121](https://github.com/jarun/nnn) | U/? | U | NH | POSIX/plugins |
| 34 | mosh | B; [14,666](https://github.com/mobile-shell/mosh) | U/? | U | S | Prediction/reconnect |
| 35 | bottom | B; [14,194](https://github.com/ClementTsang/bottom) | P? | Y | M | Old-Windows fallback |
| 36 | tig | B; [13,381](https://github.com/jonas/tig) | U/P | U | S | ncurses/pager |
| 37 | broot | B; [13,159](https://github.com/Canop/broot) | ? | Y | S | Tree/optional IMG |
| 38 | xonsh | C; [9,702](https://github.com/xonsh/xonsh) | ? | Y | S | prompt-toolkit |
| 39 | lf | C; [9,599](https://github.com/gokcehan/lf) | ? | Y | S | tcell/children |
| 40 | htop | C Windows subset; [8,459](https://github.com/htop-dev/htop) | U/? | U | S | ncurses/graphs |
| 41 | Elvish | C; [6,397](https://github.com/elves/elvish) | ? | Y | NH | Completion/history modes |
| 42 | Clink | C; [5,600](https://github.com/chrisant996/clink) | P | Y | M | Coexisting injection |
| 43 | NTop (gsass1) | C; [1,500](https://github.com/gsass1/NTop) | ? | Y | M | Native API monitor |
| 44 | less | A/B Unix; no star proxy | P/U | Y/U | M | ALT/search/wrap |
| 45 | nano | A/B Linux; no star proxy | U/P | U | S | ncurses shortcuts |
| 46 | Emacs -nw | C terminal subset; no star proxy | P? | Y/U | S | Meta/raw input |
| 47 | Midnight Commander | C Windows subset; no star proxy | U/P | U | S | Panels/subshell/mouse |
| 48 | Plink | C/admin; no star proxy | P? | Y | M | API/tab paste/remote VT |
| 49 | Windows Telnet | C; OS component | Y | Y | S | Old buffer/API behavior |
| 50 | Classic console/DOS | C; no aggregate count | P | P | M Win32/NH DOS | OEM/rectangles/bitness |
| 51 | Microsoft Edit (modern) | B/new; [14,775](https://github.com/microsoft/edit) | N | Y | S | Simple native editor |
| — | vttest | Test suite | U/P | U | M | VT/replies/BCE |
| — | ConEmu reference cases | Test inventory | Y* | Y* | M | Independent API/VT cases |
| — | Windows Terminal tests | Test inventory | ?* | Y* | M | Unicode/API/VT |

`*` Equivalent protocol cases can run on both backends; upstream binaries/scripts have their own runtime/build requirements. Lower placement of less/nano is categorical, not evidence of fewer global users than every starred app.

Measured attention only, thousands of stars, 2026-11-15:

```mermaid
xychart-beta
    x-axis [Claude, Codex, Gemini, Neovim, fzf, lazygit, ripgrep, bat, Starship, tmux]
    y-axis "Stars (thousands; all platforms)" 0 --> 160
    bar [155.716,135.333,108.838,103.658,84.207,83.901,69.958,61.261,60.736,50.314]
```

## 3. Per-app details and smoke scenarios

### 3.1 cmd.exe

**OS/install:** inbox Win7/10/11; last Win7 is its OS-serviced executable, not a separate package. Cover x86 child under x64. **Stress:** cooked API input/history/overwrite, code pages, title, Ctrl+C, scroll/R. [Microsoft reference](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/cmd).

1. Start `cmd /d`, run `ver`, `echo BEFORE`, `title V7-cmd`, `cd` → version/path print and title changes.
2. Edit a command longer than two rows using Home/End, Ctrl+arrows, Backspace, Insert and F7 → history/caret remain aligned.
3. `for /l %i in (1,1,500) do @echo %i`; resize during output → every numbered row retained without duplicates.
4. Switch CP437/65001, display corresponding fixture; Ctrl+C `ping -t 127.0.0.1` → encoding correct, one usable prompt; restore original CP.

### 3.2 Windows PowerShell 2.0–5.1

**OS/install:** Win7 ships 2.0; matching WMF installers provide 3.0, 4.0, 5.0 and **5.1, the final release**. Install prerequisites/.NET matching each WMF. Win10/11 normally provide 5.1; optional PS2 is absent from current systems. Historical engine testing needs frozen separate environments; `-Version 2` does not simulate PS3/4/5. [WMF](https://learn.microsoft.com/en-us/powershell/scripting/windows-powershell/wmf/overview), [version history](https://learn.microsoft.com/en-us/powershell/scripting/install/powershell-support-lifecycle).

| Engine | Win7 lane | Win10/11 lane |
|---|---|---|
| 2.0 | Inbox/original prerequisites | Historical optional engine only if present |
| 3.0 | WMF 3.0 | Historical fixture only |
| 4.0 | WMF 4.0 | Historical fixture only |
| 5.0 | WMF 5.0 | Historical fixture only |
| 5.1 | WMF 5.1 on SP1 with prerequisites | Inbox |

**Stress:** API/RawUI colors/cursor/title, progress overwrites, cooked input; PSReadLine separately on applicable engines.

1. `powershell -NoProfile`; print `$PSVersionTable` → engine matches intended lane.
2. `Write-Host RED -ForegroundColor Red`; `$Host.UI.RawUI.WindowTitle='V7-PS'` → color/title correct, default text recovers.
3. `1..100 | % { Write-Progress -Activity V7 -PercentComplete $_; Start-Sleep -Milliseconds 20 }`; resize, then `Write-Progress -Activity V7 -Completed` → no erased unrelated rows or stranded progress.
4. Edit wrapped command, recall history, list directory and Ctrl+C a long command → usable prompt. Repeat with compatible PSReadLine loaded and record the difference.

### 3.3 PowerShell 7

**OS/install:** current Win10/11 MSI/ZIP or `winget install Microsoft.PowerShell`. **Win7: the 7.0 announcement explicitly lists it**; **7.0.13** (final 7.0 patch) is a historical candidate, not evidence that every later line fails. The actual last runnable Win7 version across all PowerShell 7 lines/prerequisites remains **unknown** here; do not label 7.0.13 the universal endpoint. [7.0.13](https://github.com/PowerShell/PowerShell/releases/tag/v7.0.13), [install](https://learn.microsoft.com/en-us/powershell/scripting/install/installing-powershell-on-windows), [7.0 OS announcement](https://devblogs.microsoft.com/powershell/announcing-powershell-7-0/).

**Stress:** PSReadLine, C/U/R, native-child transitions, newer `$PSStyle`, configured OSC shell hooks.

1. `pwsh -NoProfile`; print version/OS → intended host starts.
2. Import PSReadLine; edit/recall multiline pipeline → wrap/cursor/history agree.
3. Run colored output, Git diff and Vim → each returns with correct modes/colors.
4. Resize during progress/streaming, Ctrl+C → no duplicate prompt or stranded rows; test `$PSStyle` only where available.

### 3.4 Git Bash

**OS/install:** installer/PortableGit ZIP; Win10/11 `winget install Git.Git`. **Last Win7: 2.46.2**. Run `bin/bash.exe --login -i` inside Voyager7; `git-bash.exe` normally launches another terminal. [Requirements](https://gitforwindows.org/requirements.html), [downloads](https://gitforwindows.org/).

**Stress:** readline/BP, MSYS/native mixing, U/C/R, signals, profile-configured title/cwd.

1. Launch Bash; `pwd`, `tty`, `git --version` → correct installation/start directory/route.
2. Ctrl+R, Ctrl+A/E and multiline paste → input remains editable without unintended execution in BP mode.
3. `cmd.exe /d /c ver`, then Vim/less → both native/MSYS children accept input and restore shell.
4. Run `yes V7`, interrupt and resize → prompt responds promptly without duplicate echo or stuck raw mode.

### 3.5 MSYS2 Bash

**OS/install:** current x64 installer Win10 1809+/11. **Last Win7 installer 2022-10-28**; archived compatible packages/runtime needed; runtime 3.5 dropped Win7 in May 2024. No single final version for a rolling distribution. [Policy](https://www.msys2.org/docs/windows_support/), [terminals](https://www.msys2.org/docs/terminals/).

**Stress:** console vs pty translation, AppKeys, native MinGW children, M/BP/C/U/R.

1. Use console launcher, e.g. `msys2_shell.cmd -defterm -no-start -msys`; record `MSYSTEM`, `uname`, `tty` → no separate mintty.
2. Repeat supported MINGW64/UCRT64 environments → correct PATH/toolchain.
3. Run MC/less; click/scroll/search/resize → usable input and screen restoration.
4. Run native Windows child; Ctrl+C Unix loop → prompt/echo recover.

### 3.6 Cygwin Bash

**OS/install:** official `setup-x86_64.exe`, select shell/ncurses/OpenSSH. **Last Win7 runtime 3.4.10**; freeze separately versioned packages. Current Win10/11 route. [Cygwin](https://cygwin.com/), [archive guidance](https://cygwin.com/install.html).

**Stress:** API translation vs pty VT, ALT/M/BP/U/R, native interop/signals.

1. Start `C:\cygwin64\bin\bash.exe --login -i`; record `uname -a`, `tty` → runtime/route known.
2. Paste/edit wrapped Unicode input and recall history → no lost text or width drift.
3. Run MC, Vim, less; resize/mouse-scroll → each app and original screen correct.
4. Ctrl+C `sleep 60`, then native cmd child → cancellation/interop work, echo remains correct.

### 3.7 WSL and Linux TUIs

**OS/install:** Win10/11, **no Win7 version**. Later provision `wsl --install -d Ubuntu` (Win10 2004+/11); old builds have manual paths. Cover WSL1/2 separately if claimed. [Microsoft install](https://learn.microsoft.com/en-us/windows/wsl/install), [interop](https://learn.microsoft.com/en-us/windows/wsl/filesystems).

**Stress:** Linux tty/terminfo/raw state, VT replies, ALT/M/BP/C/U/R, shell OSC and nesting. Windows hook injection cannot cover Linux processes.

1. Start `wsl.exe -d Ubuntu`; record Windows `wsl -l -v`, Linux `locale`, `stty -a`, TERM → actual version/UTF-8 route known.
2. Run Linux Vim/less/htop/MC → keyboard/mouse/screens work end-to-end.
3. Print color/Unicode fixture and numbered stream while resizing → no eaten escapes or missing rows.
4. Launch `cmd.exe /c ver`, return, then tmux/AI CLI → interop preserves modes.
5. `sleep 60`, Ctrl+Z, `fg`, Ctrl+C → job control works and one prompt returns.

### 3.8 Clink (line editor/prompt host)

**OS/install:** official ZIP/setup; `scoop install clink` or `winget install --id chrisant996.Clink -e` on modern Windows. Win7 is a relevant documented old-Windows path; **no final cutoff found**, freeze tested build. It extends cmd, not a separate interpreter. [Overview](https://chrisant996.github.io/clink/), [manual](https://chrisant996.github.io/clink/clink.html).

**Stress:** injection coexistence, Readline/API, completion popup, BP/U/R, multiline prompts, optional script OSC.

1. Clean cmd, `clink inject` → version identified, no deadlock/crash with Voyager7 hook.
2. Complete fixture path with Tab/Ctrl+Space → menu/selection placed correctly.
3. Ctrl+R, multiline paste, Ctrl+arrow edits → no duplicate echo or width drift.
4. Multiline prompt, resize and Far launch/exit → both hooks/editor remain usable.

### 3.9 PSReadLine

**OS/install:** bundled module or `Install-Module PSReadLine -Scope CurrentUser`; pinned module can be unpacked manually. Historical versions support PS3+; current documentation requires PS5.1+. **Last Win7 module unknown**; qualify against WinPS 5.1/.NET. PS2 uses its own editor. [Project](https://github.com/PowerShell/PSReadLine), [docs](https://learn.microsoft.com/en-us/powershell/module/psreadline/about/about_psreadline).

**Stress:** API/VT mixed redraw, multiline/BP where implemented, prediction, C/U/R, Emacs/Vi bindings.

1. Import and `Get-Module PSReadLine` → correct version.
2. Edit/undo multiline array/pipeline at beginning/middle/end → caret/text agree.
3. Ctrl+Space completion and history search; predictions if supported → menus/ghost text erase cleanly.
4. Paste Unicode into unfinished expression, resize/cancel, repeat Vi mode → no early execution or stale mode/cursor.

### 3.10 Oh My Posh

**OS/install:** native Windows binary/installer, `winget install JanDeDobbeleer.OhMyPosh`; fixture profile only. Win10/11; **last Win7 unknown** (modern Go baseline). [Install](https://ohmyposh.dev/docs/installation/windows), [configuration](https://ohmyposh.dev/docs/configuration/general).

**Stress:** C/U/R, icons, multiline/right/transient prompt, configured shell OSC.

1. Initialize documented theme in fixture PowerShell → one correctly segmented prompt.
2. Enter Git fixture/change cwd → path/status update without stale cells.
3. Type through right prompt, wrap and resize → right prompt yields/repositions, caret stays correct.
4. Success/failure/Ctrl+C and Unicode paste → status/width correct; repeat ordinary/Nerd fonts.

### 3.11 Starship

**OS/install:** native ZIP/MSI, `winget install Starship.Starship`; shell-specific initialization. Win10/11; **last Win7 unknown**; manifest is insufficient evidence. [Guide](https://starship.rs/guide/), [source](https://github.com/starship/starship).

**Stress:** nonprinting prompt accounting, U/C/R, multiline/right prompts, Git shell hooks.

1. Initialize separately in PowerShell/Bash → one prompt, no startup error.
2. Enter Git fixture and Unicode path → segments align with actual cwd.
3. Edit wrapped command with Home/End/history, resize → no prompt fragments/cursor drift.
4. Run failure/interrupt → status updates and next prompt resets colors.

### 3.12 Nushell (required)

**OS/install:** Win10/11 ZIP/MSI, `winget install Nushell.Nushell` or `scoop install nu`. **Win7: no supported release identified**. Older translated docs explicitly exclude Win7/8.1; do not infer an old compatible build. **Win7 lane (owner decision 2026-11-15): test the owner's Win7 fork, [MrPancakes39/nushell](https://github.com/MrPancakes39/nushell), with the same scenarios below; record the fork commit and build hash. Win10/11 keep testing upstream Nushell.** [Install](https://www.nushell.sh/book/installation.html), [OS note](https://www.nushell.sh/de/book/installation.html), [Reedline](https://github.com/nushell/reedline).

**Stress:** Reedline raw input/BP, completion, Unicode tables, C/U/R, multiline prompt/hooks.

1. `nu --no-config-file`; `version`, `ls | first 5` → clean host/table borders.
2. Complete/edit `ls | where size > 1kb`, recall history → selection/caret remain in input.
3. Enter multiline list with combining/CJK/emoji strings → tables and input agree on width.
4. Resize open completion menu; launch/quit editor/pager → no stale popup or leaked mode.

### 3.13 xonsh

**OS/install:** `python -m pip install 'xonsh[full]'`, current Win10/11. Win7 requires Python 3.8-era stack; **final xonsh/prompt-toolkit combination unknown**. Python 3.9 drops Win7. [Install](https://xon.sh/install.html), [platforms](https://xon.sh/platform-issues.html), [Python support](https://docs.python.org/3.9/using/windows.html).

**Stress:** prompt-toolkit/API vs VT fallback, multiline Python, BP/U/R, completion.

1. `xonsh --no-rc --shell-type prompt-toolkit` → clean identified host.
2. Enter Python for-block and shell command → continuation/mode switching correct.
3. Complete Unicode path, edit wrapped history → menu/caret align.
4. Paste multiline input, resize/Ctrl+C → clean cancellation, no partial accidental execution.

### 3.14 Elvish

**OS/install:** official Windows binary archive; Win10/11. **Last Win7 unknown**, qualify Go toolchain/artifact. [Downloads](https://elv.sh/get/), [guide](https://elv.sh/learn/).

**Stress:** completion/history/location modes, U/C/R, raw input.

1. Start clean fixture home; `put hello` → usable prompt/output.
2. Complete fixture path → menu and chosen result correct.
3. Select history/location entry → selected text/path appears without menu residue.
4. Edit long Unicode command, resize/Ctrl+C → correct caret and clean prompt.

### 3.15 Far Manager: panels, editor, viewer, command line

**OS/install:** official ZIP/7z/MSI; Win7/10/11. Pin Far 3.x x86/x64; **final Win7 build cutoff unknown**. Far1/2 are separate legacy Win32 fixtures, not DOS. [Downloads](https://farmanager.com/download.php?l=en), [project](https://github.com/FarGroup/FarManager), [manual](https://github.com/FarGroup/FarManager/blob/master/far/FarEng.hlf.m4).

**Stress:** rectangular API updates, mouse records, R, active buffers, cursor/attributes, OEM/Unicode, child launches. Its command line invokes configured command processor; ConEmu plugins are separate.

1. `far /p /m` → clean panels with continuous borders; normal plugins tested later.
2. Arrows/Tab/click/double-click/wheel/select → correct panel/row/modifiers.
3. F3 view/F4 edit/search/insert Unicode/save disposable copy → text/caret/status correct.
4. Ctrl+O, `cmd /d /c dir`, return → output retained and panels repaint.
5. Resize during scroll, quit; repeat x86 on x64 → no stale rectangles, bitness failure or hidden cursor.

### 3.16 Vim / console binary from gVim distribution

**OS/install:** official installer/ZIP including **vim.exe**; upstream manual covers Win7/8/10/11, **no final Win7 cutoff documented**. GUI gvim.exe does not test terminal rendering. [Windows manual](https://github.com/vim/vim/blob/master/runtime/doc/os_win32.txt), [downloads](https://www.vim.org/download.php).

**Stress:** native API vs Unix VT, buffers/ALT, M/BP/C/U/R, cursor and child shell.

1. `vim -Nu NONE -n fixture.txt`; `:set mouse=a number` → grid/mouse correct.
2. Insert/paste Unicode, Backspace/Delete, switch modes → distinct keys/cursor states work.
3. Split/scroll/resize → both windows/status redraw fully.
4. `:!echo V7-child`, return, `:q!` → previous screen/modes restored; repeat Unix build separately.

### 3.17 Neovim

**OS/install:** Win10/11 ZIP/MSI, `winget install Neovim.Neovim`. Install page says Win8+, support tiers prefer Win10 2004+. **Win7 candidate: 0.5.0**; 0.6.0 notes remove Win7 and indicate breaking changes also entered 0.5.1. Qualify historical asset first. [Install](https://neovim.io/doc/install/), [support](https://neovim.io/doc/user/support.html), [0.6 notes](https://github.com/neovim/neovim/releases/tag/v0.6.0).

**Stress:** ALT/BP/M/C/U/R, cursor/query replies, OSC52 configured clipboard, SYNC where emitted; plugin KBD/IMG separate.

1. `nvim --clean fixture.txt`; `:set mouse=a termguicolors` → color/mouse work without plugins.
2. Paste multiline Unicode in Insert; switch modes → no delimiter text/mapping mistakes.
3. Split, `:terminal`, run command/resize → nested terminal/status stay correct.
4. Configured OSC52 controlled clipboard test, exit → policy/modes correct, replies never leak as file text.

### 3.18 micro

**OS/install:** native archive, `winget install zyedidia.micro` / `scoop install micro`. Win10/11; **last Win7 unknown**, qualify old Go/tcell artifact. Upstream distinguishes native Windows support from unsupported MinGW/Cygwin use. [README](https://github.com/zyedidia/micro).

**Stress:** tcell/API vs VT, M/BP/C/U/R, clipboard/function keys.

1. `micro fixture.txt` → status/syntax correct.
2. Insert/paste/select Unicode with mouse → text/highlight widths agree.
3. Ctrl+F search, Ctrl+S disposable save, resize → shortcuts/redraw correct.
4. Ctrl+Q/reopen → file round-trips, shell recovers; WSL is separate lane.

### 3.19 Helix

**OS/install:** Windows ZIP plus runtime or `scoop install helix`; Win10/11. **Last Win7 unknown**, current Rust baseline applies. [Install](https://docs.helix-editor.com/install.html), [terminal compatibility](https://github.com/helix-editor/helix/wiki/Terminal-Support).

**Stress:** ALT/M/BP/C/U/R, cursor/focus and KBD negotiation/fallback.

1. `hx fixture.txt` with clean config → runtime/syntax load (missing runtime is setup failure).
2. Select/edit Unicode/paste multiline/switch modes → selection/cursor correct.
3. Picker/split/mouse scroll/resize → overlays/status erase correctly.
4. Compare Tab/Ctrl+I/modified keys with extended keyboard enabled/disabled, quit → documented fallback and mode reset work.

### 3.20 nano

**OS/install:** WSL `apt install nano`, MSYS2 `pacman -S nano`, Cygwin setup package. **Last Win7 package unknown**, use frozen runtime; no universal upstream native Windows endpoint. [GNU nano](https://www.nano-editor.org/), [manual](https://www.nano-editor.org/dist/latest/nano.html).

**Stress:** ncurses ALT, Ctrl keys, optional M, BP/U/R.

1. `nano -m fixture.txt` → file/help bar align.
2. Ctrl+W search/edit Unicode → correct search/caret.
3. Paste multiline/mouse/resize → no accidental shortcut or displaced bar.
4. Ctrl+O save copy, Ctrl+X → confirmations work and shell restores.

### 3.21 Emacs -nw

**OS/install:** GNU Windows archive/installer; WSL/Cygwin alternatives. Windows FAQ discusses Win7+ builds; **no authoritative final Win7 cutoff found**. Freeze exact build/DLLs. [FAQ](https://www.gnu.org/software/emacs/manual/html_mono/efaq-w32.html), [download](https://www.gnu.org/software/emacs/download.html).

**Stress:** API vs Unix VT, Ctrl/Meta/AltGr, ALT/M/C/U/R, splits.

1. `emacs -Q -nw fixture.txt` → mode line/minibuffer correct.
2. Unicode edit/Ctrl+S search/Alt+X → keys not swallowed by terminal shortcuts.
3. Ctrl+X 2 split/scroll/resize → windows/modelines repaint.
4. Save disposable file with Ctrl+X Ctrl+S, exit Ctrl+X Ctrl+C → prompts and shell state recover.

### 3.22 Midnight Commander

**OS/install:** WSL `apt install mc`, MSYS2 `pacman -S mc`, Cygwin package. Native community ports are separate. **Last Win7 package unknown**, archived runtime required. [Project](https://midnight-commander.org/), [source](https://github.com/MidnightCommander/mc).

**Stress:** ncurses ALT/M/C/U/R, F/Alt keys, subshell switch.

1. `mc` → panels/F-key bar aligned.
2. Tab/click/wheel/F3 → coordinates and keys correct.
3. F4 edit disposable copy, Ctrl+O subshell → panels/output retained.
4. Resize/F10 → full redraw and restored shell; compare MSYS2 and WSL.

### 3.23 Yazi

**OS/install:** Win10/11 ZIP, `winget install sxyazi.yazi` / `scoop install yazi`; install optional preview dependencies. Use Git for Windows file.exe per upstream recommendation. **Last Win7 unknown**. [Install](https://yazi-rs.github.io/docs/installation/), [images](https://yazi-rs.github.io/docs/image-preview/).

**Stress:** ALT/M/BP/C/U/R, image detection/kitty/sixel, editor handoff; basic navigation must work without graphics.

1. `yazi` in fixture → names/columns/MIME detection correct.
2. Navigate/filter/select CJK/emoji names by keyboard/mouse → highlight matches file.
3. Preview text/Markdown/PNG, resize → image or documented text fallback, no raw payload.
4. Open console editor/return/quit → graphics removed and modes restored.

### 3.24 broot

**OS/install:** native Windows release/installer; Win10/11; **last Win7 unknown**. [Install](https://dystroy.org/broot/install/), [source](https://github.com/Canop/broot).

**Stress:** ALT/M/C/U/R, fuzzy tree, shell integration, optional kitty image preview.

1. `broot` in fixture → tree/status correct.
2. Filter Unicode path/expand-collapse → selected item accurate.
3. Open preview/click/scroll/resize → synchronized preview and intact tree.
4. Use documented shell directory-change integration → selected cwd applied once, screen restores; IMG only if negotiated.

### 3.25 lf

**OS/install:** official Windows ZIP / `scoop install lf`, WSL package. Win10/11; **last Win7 unknown**, qualify old Go binary. [Upstream](https://github.com/gokcehan/lf).

**Stress:** tcell API/VT, ALT/M/C/U/R, raw keys, external previews/editors; no built-in image assumption.

1. `lf` in fixture → columns/current file visible.
2. Navigate/select/filter Unicode names → paths/selection agree.
3. Configured preview/editor/return/resize → correct child/UI handoff.
4. Quit, repeat mouse-enabled configuration → no leaked mode and correct row selection.

### 3.26 nnn

**OS/install:** POSIX app; WSL package/source reliable. Cygwin/MSYS2 routes conditional on actual port/package; not an established native Win32 release. **Last Win7 package unknown**. [Upstream build/portability guide](https://github.com/jarun/nnn).

**Stress:** ncurses ALT/M/U/R, contexts/plugins, editor handoff.

1. Run in WSL fixture → listing/status correct.
2. Filter Unicode names/switch context → path and selection retained.
3. Open editor/preview plugin, return/resize → intact UI, no duplicated keys.
4. Quit with/without documented cwd wrapper → wrapper behavior distinguished from ordinary exit.

### 3.27 htop

**OS/install:** WSL `apt install htop`; Unix-layer ports must be checked in their package catalog. No upstream native Win32 baseline; **last Win7 port/package unknown**. [Project](https://github.com/htop-dev/htop), [site](https://htop.dev/).

**Stress:** ncurses ALT/M/C/U/R, live graphs, F-keys/search.

1. Start in WSL → CPU/memory/process fields refresh (WSL/Linux metrics, not all Windows processes).
2. Change sort/filter known harmless process → displayed selection matches filter.
3. Mouse-select/help/resize → bars/menu bounded and readable.
4. Quit without killing processes → cursor/colors/prompt restore.

### 3.28 btop

**OS/install:** upstream explicitly does not plan native Windows support; use WSL package/Linux binary. btop4win is a separate port. **Last native Win7: none**. [Upstream/configuration](https://github.com/aristocratos/btop).

**Stress:** ALT/M/C/U/R, braille/block graphs, **SYNC** on/off, selective repaint.

1. Start WSL btop → live graphs/headings aligned.
2. Sort/select process/open menu → overlay erases cleanly.
3. Repeated resize, compare configured synchronized output enabled/disabled → no frozen/partial frame.
4. Quit during updates → SYNC/ALT cleanup and visible cursor at prompt.

### 3.29 bottom (`btm`)

**OS/install:** Win10/11 ZIP/MSI, `winget install Clement.bottom`, `scoop install bottom`, `choco install bottom`. **Win7: 0.15.0 upstream-evidenced candidate**, with specific Win7/8 fixes; validate asset loader/runtime. No final cutoff established. [README](https://github.com/ClementTsang/bottom), [release](https://github.com/ClementTsang/bottom/releases/tag/0.15.0).

**Stress:** Rust/crossterm monitor, ALT/M/C/U/R, graph widths, unsupported-mode fallback.

1. Clean-config `btm` → no startup panic, especially Win7.
2. Navigate widgets/filter process → independent graphs/selection correct.
3. Resize tiny and restore/basic display → no out-of-bounds redraw/crash.
4. Exit during refresh → cursor/input recover; record unsupported BP/underline behavior.

### 3.30 NTop (`gsass1/NTop`)

**OS/install:** native Windows portable release, `winget install gsass1.NTop`, `scoop install ntop`, `choco install ntop.portable`. Win10/11; **last Win7 unknown**. This is not ntop's network analyzer. [Project](https://github.com/gsass1/NTop).

**Stress:** native API screen/cursor/input, colors/box drawing/R; trace before attributing a specific API call.

1. `ntop.exe` → Windows processes refresh.
2. Vi navigation/sort/filter per help → highlighted process/stats agree.
3. Resize/help/return → no stale rectangles/blank screen.
4. Quit without killing processes → parent screen/cursor restored.

### 3.31 lazygit

**OS/install:** Windows ZIP, `winget install JesseDuffield.lazygit` / `scoop install lazygit`; Win10/11. **Last official Win7 unknown**; current Go binary not assumed compatible. Issue #5223 advertises community modified-toolchain binaries, not official support. [Project](https://github.com/jesseduffield/lazygit), [Win7 discussion](https://github.com/jesseduffield/lazygit/issues/5223).

**Stress:** ALT/M/C/U/R, popups, editor/pager handoff, diff redraw.

1. Run in disposable Git fixture → file/branch/commit panels populated.
2. Scroll diff/stage/unstage → highlights and Git state agree.
3. Help/configured console editor/return → overlays and UI restore.
4. Resize/cancel dialog/quit → no leaked mouse/raw modes; no push needed.

### 3.32 gitui

**OS/install:** Windows ZIP / `scoop install gitui`; Win10/11; **last Win7 unknown**, modern Rust baseline applies. [Project](https://github.com/gitui-org/gitui).

**Stress:** Rust fullscreen backend, ALT/C/U/R, diffs/panes/popups; M where implemented.

1. Run in Git fixture → status/log populated.
2. Stage/unstage hunk → exact selected changes reflected.
3. Help/log/details/resize → dialogs and borders repaint fully.
4. Cancel/quit → modes restored; no network action needed.

### 3.33 tig

**OS/install:** WSL `apt install tig`, MSYS2 `pacman -S tig`, Cygwin package if available. **Last Win7 package unknown**, frozen runtime. [Manual](https://jonas.github.io/tig/), [source](https://github.com/jonas/tig).

**Stress:** ncurses ALT/C/U/R, subviews, pager/editor.

1. `tig` in Git fixture → graph/messages align.
2. Open commit/scroll/search diff → correct selected hunk.
3. Status/stage views/resize → panels/headers redraw.
4. Quit, repeat `git log -p | tig` → stdin and interactive modes work, prompt restores.

### 3.34 less

**OS/install:** bundled Git for Windows less; Cygwin/MSYS2/WSL packages, separate native ports. Win7 use pinned Git 2.46.2/runtime package; **last standalone less unknown**. [Upstream](https://www.greenwoodsoftware.com/less/), [FAQ](https://greenwoodsoftware.com/less/faq.html).

**Stress:** ALT restore, raw keys, `-R` ANSI pass-through, U/R/horizontal scroll, optional M.

1. `less -R fixture.txt` → line endings/text correct.
2. Search `/`, n/N, PageUp/Down, horizontal movement → correct location.
3. Resize colored piped stream → proper wrapping, no literal SGR with `-R`.
4. Quit/repeat `less -X` → normal ALT and deliberate no-ALT behavior distinguished.

### 3.35 bat

**OS/install:** Windows ZIP, `winget install sharkdp.bat` / `scoop install bat`; Win10/11; **last Win7 unknown**. [Project/options](https://github.com/sharkdp/bat).

**Stress:** truecolor/SGR, Unicode borders/numbers, pager/R; primarily stream output itself.

1. `bat --paging=never --color=always fixture.txt` → syntax/numbers/borders align.
2. Long Unicode lines at narrow width → wrap/truncate according to options.
3. `bat --paging=always fixture.txt` → less accepts keys/exits normally.
4. Redirect without forced color → no unwanted terminal controls; prompt colors reset.

### 3.36 fzf

**OS/install:** native ZIP/MSI, `winget install junegunn.fzf` / `scoop install fzf`; WSL alternative. **Final Win7: 0.65.2**. [Changelog](https://github.com/junegunn/fzf/blob/master/CHANGELOG.md), [release](https://github.com/junegunn/fzf/releases/tag/v0.65.2).

**Stress:** inline/ALT, M/BP/C/U/R, preview child and shell quoting.

1. Pipe fixture names to `fzf --multi` → selected paths returned exactly.
2. Repeat `--height 40% --border` → surrounding shell text intact.
3. Add shell-appropriate preview, paste query/resize → preview/selection correct, paths quoted properly.
4. Esc/Ctrl+C cancellation vs Enter acceptance → no stranded mouse mode/prompt rows; repeat PowerShell/Bash.

### 3.37 ripgrep

**OS/install:** Windows ZIP, `winget install BurntSushi.ripgrep.MSVC` / `scoop install ripgrep`; WSL package. **Last Win7 unknown**, manifest is not proof. [Project](https://github.com/BurntSushi/ripgrep), [manifest](https://github.com/BurntSushi/ripgrep/blob/master/pkg/windows/Manifest.xml).

**Stress:** SGR/U, optional configured hyperlinks in supporting version, scroll integrity/interrupt; no ALT editor expected.

1. `rg -n --color=always V7 fixture-directory` → correct colored matches/numbers.
2. Search CJK/combining content and spaced filenames → no split glyph/mangled path.
3. Many matches/resize/Ctrl+C → output ordered, no terminal hang.
4. Pipe normal auto-color output → destination has clean text without accidental escapes.

### 3.38 delta

**OS/install:** Windows ZIP, `winget install dandavison.delta` / `scoop install delta`; Win10/11; **last Win7 unknown**. [Project](https://github.com/dandavison/delta), [manual](https://dandavison.github.io/delta/).

**Stress:** RGB, Unicode borders, side-by-side/pager/R, **OSC8** when configured.

1. `git diff | delta --paging=never` → additions/deletions/colors correct.
2. Enable side-by-side/numbers, resize/rerun → dimensions and wide cells correct.
3. Enable documented hyperlinks/format → target matches visible file/link.
4. Pager search/quit → colors/modes restore; missing pager separately classified.

### 3.39 eza

**OS/install:** now documents native Windows ZIP, `winget install eza-community.eza` / `scoop install eza`; Win10/11; **last Win7 unknown**. Avoid outdated Unix-only claim. [Install](https://github.com/eza-community/eza/blob/main/INSTALL.md), [project](https://github.com/eza-community/eza).

**Stress:** SGR/icons/U, tree/columns, **OSC8** via `--hyperlink`.

1. `eza -la --color=always` → columns/metadata align.
2. Tree/icons listing → correct branch/icon widths.
3. `--hyperlink` fixture link → visible text and destination correct.
4. Resize/rerun and redirect auto-color → width follows terminal, plain output clean.

### 3.40 glow

**OS/install:** Windows ZIP, `winget install charmbracelet.glow` / `scoop install glow`; Win10/11; **last Win7 unknown**, modern Go baseline. [Upstream](https://github.com/charmbracelet/glow).

**Stress:** Markdown C/U/R, pager/TUI ALT, URLs (not necessarily OSC8).

1. `glow fixture.md` → headings/code/lists readable.
2. `glow -p fixture.md` → pager scroll/search/exit work.
3. Resize with long URL/wide text → no overlap/raw escape text.
4. Directory TUI if present, open/quit → modes and original screen recover.

### 3.41 Claude Code

**OS/install:** official native Windows 10+ installer/WinGet or WSL Linux install. Current docs favor native install; npm is an older/deprecated route where still documented. Git for Windows needed for relevant native workflows. **Win7: none supported**. [Setup](https://code.claude.com/docs/en/setup), [project](https://github.com/anthropics/claude-code).

**Stress:** streaming/spinners, multiline/BP/U/R, cancellation/dialogs; capture version-dependent ALT/SYNC/title/OSC rather than assume.

1. Launch with authorized existing login in fixture → welcome/composer readable; credentials omitted from captures.
2. `/help`, navigate/dismiss menu → correct selection and restored input.
3. Paste multiline read-only request explaining fixture; ask long Markdown response → streaming preserves transcript/composer.
4. Resize/interruption/exit → no duplicate transcript or stranded spinner/cursor. Repeat native/WSL; no calls were executed in this research.

### 3.42 Codex CLI

**OS/install:** Windows release or `npm install -g @openai/codex`, Linux CLI in WSL. CLI differs from desktop app; current native sandbox/WSL documented. **Win7: none supported**; qualify exact minimum Win10 build. [Source/install](https://github.com/openai/codex), [Windows](https://developers.openai.com/codex/windows/).

**Stress:** Rust TUI, BP/U/R, reply/keyboard negotiation, diff/approval panels, scrollback/ALT settings, SYNC if emitted.

1. Start authenticated read-only fixture session → composer/status correct.
2. `/help`/available selectors → navigate/dismiss without residue.
3. Multiline Unicode request/long answer → wraps/streaming do not overlap.
4. Resize/cancel/exit, alternate-screen setting if available → prompt/history/modes restore. Native/WSL separate; sandbox failure is not automatically renderer failure.

### 3.43 Gemini CLI

**OS/install:** Win10/11 with current required Node, `npm install -g @google/gemini-cli`, or documented prebuilt route; WSL alternative. **Win7: none supported**. Record actual Node/package engine requirements rather than assume Node18/20 forever. [Install](https://geminicli.com/docs/get-started/installation/), [source](https://github.com/google-gemini/gemini-cli).

**Stress:** Node/Ink redraw, BP/multiline/C/U/R, menus, long response; version-dependent ALT/mouse.

1. Start authorized existing login → welcome/composer readable.
2. `/help`/theme/settings → correct focus and dismissal.
3. Paste multiline Unicode read-only file request → streaming/input regions remain distinct.
4. Resize/cancel/exit → no progress residue/raw keys; repeat native/WSL.

### 3.44 OpenSSH client

**OS/install:** optional Windows Client on Win10 1809+/11; Git/Cygwin/MSYS2 clients separate. **Win7:** pinned Git2.46.2/Cygwin 3.4.10 client; **no universal final OpenSSH version across ports**. Current inbox package is not Win7 support. [Microsoft](https://learn.microsoft.com/en-us/windows-server/administration/openssh/openssh_install_firstuse), [portable upstream](https://www.openssh.com/portable.html).

**Stress:** raw mode/remote PTY/replies, ALT/M/BP/C/U/R, signals and remote OSC.

1. `ssh -V`; `ssh -tt fixture-host` → correct client/interactive session; keys/host prerequisite.
2. Remote `stty size`, resize/repeat → dimensions propagate.
3. Remote Vim/less/tmux, mouse/paste → replies/modes survive PTY route.
4. Interrupt remote sleep/logout, cancel another connection → local echo/cursor restored.

### 3.45 Plink

**OS/install:** standalone plink.exe or PuTTY MSI. Win10/11; Win7 candidate, **no monotonic final compatible release established**. FAQ notes old-OS support can regress/return (0.83 runs XP where 0.82 did not); testing promise covers security-supported systems. GUI PuTTY is separate. [Download](https://www.chiark.greenend.org.uk/~sgtatham/putty/latest.html), [FAQ](https://www.chiark.greenend.org.uk/~sgtatham/putty/faq.html), [manual](https://the.earth.li/~sgtatham/putty/latest/htmldoc/Chapter7.html).

**Stress:** API input/output, tabs/multiline paste, PTY keys/VT/R.

1. `plink -ssh -t fixture-host` with prepared trusted key → readable prompt.
2. Paste tab-containing multiline text into remote editor → exact tabs/text, no spurious controls.
3. Remote Vim/arrows/F-keys/resize → input/dimensions correct.
4. Exit and separately Ctrl+C connection → local prompt/echo recover.

### 3.46 mosh

**OS/install:** WSL Linux package plus remote mosh-server; upstream Cygwin guidance, MSYS2 only if verified port. **No native Win7; final Win7 Unix-layer package unknown**. [Site](https://mosh.org/), [source](https://github.com/mobile-shell/mosh).

**Stress:** prediction/UTF-8, resize/reconnect reconciliation. State transport is not byte-transparent SSH; arbitrary OSC/graphics may not pass.

1. Connect prepared host with SSH/UDP → UTF-8 prompt works.
2. Type/edit rapidly/run command → prediction converges correctly.
3. Later controlled connection interruption/resize/reconnect → no duplicated text, state catches up.
4. Normal exit and documented emergency `Ctrl+^` then `.` separately → local terminal recovers. No network disruption performed here.

### 3.47 Windows Telnet

**OS/install:** optional TelnetClient OS feature on Win7/10/11; last Win7 its OS version. Use disposable local endpoint. [Microsoft](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/telnet), [historic ConEmu bugs](https://conemu.github.io/en/MicrosoftBugs.html).

**Stress:** legacy buffer/API, input/code pages/R; do not require SSH's resize semantics without protocol negotiation.

1. Start telnet/help → prompt/input visible.
2. Connect prepared local service → banner/echo once.
3. Tabs/Backspace/numbered output/resize → console stable; protocol-dependent behavior recorded.
4. Ctrl+] close/quit, launch x86 child → original buffer/input remain usable.

### 3.48 Classic Win32 console tools, Norton-style managers and games

**OS/install:** distinguish Win32 Far1/2/old console games from **16-bit DOS Norton Commander/EDIT**. Win7 x86 may provide NTVDM; x64 Windows cannot run 16-bit programs natively; Win11 has no x86 client edition. DOSBox uses its own renderer. **Last Win7 versions are app-specific, no aggregate cutoff**. [Microsoft limitations](https://learn.microsoft.com/en-us/troubleshoot/windows-client/application-management/x64-windows-not-support-16-bit-programs), [ConEmu DOSBox](https://conemu.github.io/en/DosBox.html).

Use legal Far1.75/2.x archives plus known source-built Win32 console game (e.g. OneLoneCoder console-engine demo), not unidentified abandonware. [Engine source reference](https://github.com/OneLoneCoder/videos/blob/master/ConsoleGameEngine/olcConsoleGameEngine.h). **Stress:** CP437/borders, attributes, rectangles/WriteConsoleOutput, ReadConsoleInput/repeats/key-up, cursor/R/bitness.

1. Start archived Far/OEM settings → continuous borders, no mojibake.
2. Win32 game movement/hold/release → correct repeat/key-up, stable grid.
3. Resize/minimize/restore/quit → no stale rectangles/hidden cursor; fixed-size app limitation recorded separately.
4. Only on later separately provisioned x86 NTVDM, run legal DOS EDIT/Norton → documented success/unsupported result; DOSBox picture gets no renderer credit.

### 3.49 tmux under WSL/MSYS2/Cygwin

**OS/install:** WSL `apt install tmux`, MSYS2 `pacman -S tmux`, Cygwin package. **Last Win7 package unknown**; archived runtime. Upstream Unix-oriented; native third-party ports separate. [Upstream](https://github.com/tmux/tmux), [MSYS2 package](https://packages.msys2.org/packages/tmux).

**Stress:** nested terminfo, ALT/M/BP/C/U/R, configured OSC52/passthrough/SYNC. Outer/inner TERM differ appropriately.

1. `tmux -L v7test -f /dev/null new-session` → isolated clean server/status.
2. Split both directions, Vim/numbered stream, resize → all panes bounded/correct dimensions.
3. Enable documented mouse, scroll copy mode/paste → focus and boundaries correct.
4. Detach/reattach/exit panes/server → shell preserved. WSL/MSYS2 separate; OSC52/passthrough requires explicit config.

### 3.50 Zellij

**OS/install:** native Win10/11 ZIP/MSI or WSL Linux binary/package. Launch zellij.exe inside Voyager7; zellij-terminal.exe opens another renderer. MSYS2 Bash launching native binary does not establish a POSIX port. **No Win7 support documented**. [Install](https://zellij.dev/documentation/installation.html), [config](https://zellij.dev/documentation/configuration.html).

**Stress:** nested ALT/M/BP/C/U/R, key modes, clipboard; extensions version-dependent.

1. Clean session inside Voyager7 → panes/status drawn by Voyager7.
2. Split Vim/shell, switch modes/paste → shortcut ownership/focus correct.
3. Resize/history/new tab → bounded redraw/history intact.
4. Detach/reattach where supported/exit → shell modes recover. Repeat WSL and record native ConPTY dependence.

### 3.51 Microsoft Edit (modern)

**OS/install:** Windows ZIP / `winget install Microsoft.Edit`; modern Win10/11 build requirements, **no supported Win7 build identified**. Not DOS EDIT.COM. [Microsoft project](https://github.com/microsoft/edit).

**Stress:** native simple editor, menus/M/U/R.

1. `edit fixture.txt` with verified modern executable path → intended editor.
2. Edit/select Unicode/search/menu → caret/shortcuts/menu correct.
3. Resize/long-line scroll → no overwritten status.
4. Save disposable copy/quit/reopen → text round-trips, shell restores.

### 3.52 vttest

**OS/install:** upstream source/Unix packages WSL/MSYS2/Cygwin. Win7 compatible archived build; **last package unknown**. Record release/patch date rather than assume semantic version. [Upstream](https://invisible-island.net/vttest/), [manual](https://invisible-island.net/vttest/manpage/vttest.html).

**Stress:** VT cursor/margins/origin/erase/BCE/scroll/charsets, keyboard/replies. Not exhaustive modern OSC/kitty/SYNC testing.

1. Correct TERM/size, basic cursor/scroll tests → reference diagrams align.
2. Color/BCE/erase/insert/delete → expected regions/colors retained.
3. Keyboard/reports/mouse applicable to advertised capabilities → valid replies, none leak into shell.
4. Exit/resize/rerun → modes recover; unsupported historical DEC features recorded separately.

### 3.53 ConEmu reference cases

**OS/install:** own independently generated protocol/API cases on both backends; no universal final Win7 test-suite version. Cmd/PowerShell emit compatible independent fixtures. Upstream files inspected externally only. [Reference](https://conemu.github.io/en/AnsiEscapeCodes.html).

1. Generate 16/256/RGB swatches → distinct expected colors.
2. Erase/scroll/ALT with shell markers → markers restore, output complete.
3. Own UTF-8/UTF-16/API Unicode text → exact text and width agree.
4. Title/cwd/key/mouse probes → correct metadata/events without raw escapes or ConEmu dependency.

### 3.54 Windows Terminal test scripts/tools

**OS/install:** externally inspect/build pinned Microsoft tools with their prerequisites; many are build targets, not installed Terminal features. **Last Win7 toolset unknown**; independent equivalent probes can use old compatible runtimes. [Inventory](https://github.com/microsoft/terminal/tree/main/src/tools), [VT scripts](https://github.com/microsoft/terminal/tree/main/src/tools/vttests), [host tests](https://github.com/microsoft/terminal/tree/main/src/host/ut_host).

**Stress:** Unicode/VT/API/rendering depending on tool; host-internal unit tests do not automatically test another terminal.

1. Inspect pinned `vttests/test-unicode.py`, `burrito.py`, dependencies/options → purpose/runtime recorded before execution.
2. Run suitable Unicode/animation cases → glyph widths/text retention/redraw correct.
3. Build/use `vtapp`, `RenderingTests`, `U8U16Test`, `ansi-color/ansi-color.cmd` where applicable → expected API/VT text/attributes.
4. Compare stock host/Voyager7 matched size/encoding, exit → reproducible backend classification; passing a color script is not passing Microsoft's entire suite.

## 4. ConEmu

### 4.1 Scope and compatibility reading map

Used the [documentation table of contents](https://conemu.github.io/en/TableOfContents.html), linked compatibility pages, add-on inventory and changelog. Scope is terminal/app compatibility, launch/environment/input/output/encoding/integration and historical failure modes, not unrelated UI preferences or site administration. Historical ConEmu defects/workarounds are not claims about today's Windows or Voyager7. Private switches, hooks and plugin ABI are not portable standards.

| Topic / primary source | Coverage | What Voyager7 should test |
|---|---|---|
| [Console application](https://conemu.github.io/en/ConsoleApplication.html), [terminal vs shell](https://conemu.github.io/en/TerminalVsShell.html), [WinAPI](https://conemu.github.io/en/WinApi.html) | Process/host/API distinctions | Actual executable, bitness and transport; shell brand does not identify output path. |
| [Tasks](https://conemu.github.io/en/Tasks.html), [default tasks](https://conemu.github.io/en/DefaultTasks.html), [startup directory](https://conemu.github.io/en/StartupDir.html) | Command line/env/toolchain discovery | Quoted paths, startup cwd, profiles, login/non-login and x86/x64; no ConEmu switches passed to Voyager7 apps. |
| [Git](https://conemu.github.io/en/GitForWindows.html) | Git/Bash startup | Direct Bash and Git/editor/pager subprocess chain. |
| [Cygwin/MSYS](https://conemu.github.io/en/CygwinMsys.html), [ANSI](https://conemu.github.io/en/CygwinAnsi.html) | Runtime can consume ANSI before renderer | Console-attached vs pty route, detect quantization/preprocessing rather than blame parser. |
| [Connector](https://conemu.github.io/en/CygwinMsysConnector.html), [terminal modes](https://conemu.github.io/en/TerminalModes.html) | Raw VT/runtime adapter, AppKeys/input | CSI vs SS3 arrows, mouse records vs VT bytes; connector is not mintty's renderer. |
| [WSL](https://conemu.github.io/en/BashOnWindows.html) | Old WSL1 bridges/WSL2 breakage/arrows/truecolor | Native wsl.exe first, correct version/replies/size; obsolete bridge workaround is not current requirement. |
| [Child GUI](https://conemu.github.io/en/ChildGui.html) | PuTTY/mintty embedding uses their renderer/input | No rendering credit for gVim/PuTTY/mintty/Notepad window embedding. |
| [Far plugins](https://conemu.github.io/en/ConEmuFarPlugin.html) | Panels/editor/output tabs, drag/drop, TrueMod/Colorer/graphics | Baseline Far without ConEmu DLLs; optional integrations tracked separately. |
| [Vim](https://conemu.github.io/en/VimXterm.html) | Native/Unix colors, Backspace and wheel | API/native vs VT, BS/Delete, mouse and ALT restoration. |
| [Unicode](https://conemu.github.io/en/UnicodeSupport.html), [fonts](https://conemu.github.io/en/Fonts.html) | Glyphs/wide/combining and font limits | Separate transport/width/fallback; historical limitations are not goals. |
| [Cwd](https://conemu.github.io/en/ShellWorkDir.html), [PowerShell prompt](https://conemu.github.io/en/PowershellPrompt.html), [cmd prompt](https://conemu.github.io/en/CmdPrompt.html) | Cwd/prompt discovery, nonprinting escapes, posh-git | Long-line editing and metadata after cwd/failure/nested shell; OSC9;9 differs from 9;12. |
| [Title](https://conemu.github.io/en/TabVsTitle.html), [links](https://conemu.github.io/en/FileLineDetector.html), [progress](https://conemu.github.io/en/Progress.html) | Titles/detected URLs/progress integration | API vs OSC title; heuristic vs OSC8 links; visual vs metadata progress. |
| [Selection](https://conemu.github.io/en/TextSelection.html), [paste](https://conemu.github.io/en/SettingsPaste.html), [mouse](https://conemu.github.io/en/UsingMouse.html), [keys](https://conemu.github.io/en/KeyboardShortcuts.html) | Input ownership, newline/paste, modifiers | Shift-selection vs app mouse, CRLF/tabs/BP, AltGr/F-keys and selection during output. |
| [Alternative buffer](https://conemu.github.io/en/AlternativeBuffer.html), [clear screen](https://conemu.github.io/en/ClearScreen.html) | Fullscreen/shell content/history | cls/Ctrl+L/ED2/ED3 and ALT have deliberate distinct history behavior. |
| [Hooks](https://conemu.github.io/en/ConEmuHk.html), [default terminal](https://conemu.github.io/en/DefaultTerminal.html) | Injection, children, conflicts | Lifecycle/bitness/nested children and Clink coexistence. |
| [KeyEvents](https://conemu.github.io/en/KeyEvents.html), [ANSI logs](https://conemu.github.io/en/AnsiLogFiles.html), [logs](https://conemu.github.io/en/LogFiles.html) | Native events vs Unix bytes/captures | Preserve both events and VT; screenshot cannot prove key-up/reply/API semantics. |
| [DOSBox](https://conemu.github.io/en/DosBox.html) | DOS vs native execution/rendering | Real Win32 legacy fixtures; correctly classify 16-bit unsupported cases. |

### 4.2 Listed apps, shells and integrations

Core families are **Far, cmd, Windows PowerShell/PowerShell Core, Git Bash, Cygwin/MSYS/MSYS2, WSL and Vim**; all have individual cases above. **mintty, PuTTY, wsltty** are alternate terminal/embedding arrangements. Additional integrations include **Clink, PSReadLine, posh-git, Cmder, TCC/TCC-LE/Take Command, Visual Studio developer prompts and Chocolatey**. [Index](https://conemu.github.io/en/TableOfContents.html), [Cmder](https://conemu.github.io/en/cmder.html), [TCC insert/overwrite](https://conemu.github.io/en/TccInsertOverwrite.html).

ANSI examples mention **Hiew, 256colors2.pl, ANSI art and compiler diagnostic highlighting**. Far's plugin list includes **FarColorer, PanelColorer, Background, Underlines, Panel Views, FarHints, PictureView and Multimedia Viewer**. These identify integration surfaces, not present popularity or required ConEmu ABI compatibility. [ANSI examples](https://conemu.github.io/en/AnsiEscapeCodes.html), [plugins](https://conemu.github.io/en/ConEmuFarPlugin.html).

Additional integration details (all final Win7 versions below remain **unknown**, unless independently qualified):

| Integration / install / feature stress | Three-step smoke with expected results |
|---|---|
| **Cmder:** portable bundle, pin bundled Git/Clink independently; initialize its shell inside Voyager7. Win10/11/current host requirements, archived Win7 candidate. [Upstream](https://github.com/cmderdev/cmder). API/readline/prompt/child stress. | 1. Run cmd initialization → one prompt. 2. Git completion/history → no doubled hooks/output. 3. Console Vim/return → clean state. Bundled ConEmu itself is not test surface. |
| **posh-git:** module in compatible PowerShell, Win7 host/version dependent. [Upstream](https://github.com/dahlbyk/posh-git). Prompt/Git/width/OSC hooks. | 1. Import fixture module → prompt loads. 2. Change repo status/cwd → segments update. 3. Wrap/edit/resize → caret and hidden sequences accounted for. |
| **TCC/TCC-LE:** vendor installer/archived freeware, version-specific Windows minimum. [Vendor](https://jpsoft.com/). API/insert/overwrite/title. | 1. Start identified build → prompt works. 2. Toggle Insert/edit wrapped line → matching cursor/overwrite state. 3. Child/exit → title/input restored. |
| **Visual Studio prompt:** installed build-tools batch/PS initialization; legacy VS needed on Win7. [Microsoft](https://learn.microsoft.com/en-us/visualstudio/ide/reference/command-prompt-powershell). Environment/compiler output/children. | 1. Initialize correct tools → PATH/version correct. 2. Compile disposable hello-world → readable diagnostics. 3. Cancel/exit → complete scrollback and usable input. |
| **Chocolatey:** CLI/package-manager, not shell. Installer host/.NET requirements; archived Win7 combination requires qualification. [Setup](https://docs.chocolatey.org/en-us/choco/setup/). Progress/colors/children. | 1. `choco --version` → identified CLI. 2. Supported nonmutating help/list query → output/progress readable. 3. Resize/exit → prompt intact. Install subprocess tests only in disposable environment later. |
| **Hiew:** licensed vendor portable console hex editor, Windows/version dependent. [Vendor](https://www.hiew.ru/). Fixed-grid/API/function keys. | 1. Open disposable binary → aligned hex grid. 2. Navigate/change display mode/resize → no corruption. 3. Exit without saving → shell/cursor restored. |
| **Far plugin family:** matching plugin/Far/bitness; Win7 depends on each artifact. API/color/custom integrations. [List](https://conemu.github.io/en/ConEmuFarPlugin.html). | 1. Load ordinary FarColorer → base coloring. 2. Edit/scroll Unicode → correct redraw. 3. Disable/return → baseline restored. ConEmu-private thumbnails/background/TrueMod optional unless an adapter is implemented. |

### 4.3 ANSI/VT files and what to reproduce independently

Inventory checked in upstream [Addons](https://github.com/Maximus5/ConEmu/tree/master/Release/ConEmu/Addons), [WSL examples](https://github.com/Maximus5/ConEmu/tree/master/Release/ConEmu/wsl), [AnsiDbg](https://github.com/Maximus5/ConEmu/tree/master/src/AnsiDbg). **References only: generate own fixtures; do not copy their files/code.**

| Reference | What it covers | Voyager7 test |
|---|---|---|
| `AnsiColors16.ans` | Standard ANSI color map | Independently enumerate base/bright FG×BG, defaults/reset. |
| `AnsiColors16t.ans` | Annotated color map and shell emission instructions | Same color combinations plus own labels through cmd/PS/native writes; not a 24-bit test. |
| `AnsiColors256.ans` | SGR38;5/48;5 indexed palette | Own 0–255 foreground/background pattern; compare index identity. |
| `AnsiColors24bit.ps1` | RGB gradient and active-buffer positioning, mixes console access/VT | Own RGB emitter under old/current PS; resize/history round-trip must retain captured VT color. |
| `wsl/256colors2.pl` | Unix-route extended-color pattern | Own indexed/RGB pattern on WSL/legacy runtime; detect preprocessing/quantization. |
| `utf-8-test.cmd` | CP65001 multilingual/full-width/arrows/scripts | Own corpus plus UTF16/API, combining/emoji/ZWJ additions; compare text and cells. |
| `SetEscChar.cmd` (doc helper) | Produces ESC for batch emission | Own compatible emitter; actual 0x1B, not literal caret/bracket. |
| `RevokeMouseInput.ps1` | Changes console mouse input mode | Own flag/QuickEdit toggles then Far/MC; right receiver still gets mouse. |
| `git_sample.cmd`, `ChocolateyAbout.cmd` | Integration examples | Independently test child/pager/editor and nonmutating package-manager output. |
| `src/AnsiDbg`, `Release/UnitTests/AnsiColors256.ans` | ANSI diagnostics/additional palette fixture | Inspect intended case, write own minimal reproduction; directory name does not imply full conformance suite. |

### 4.4 ANSI escape documentation: compatibility checklist

[ANSI reference](https://conemu.github.io/en/AnsiEscapeCodes.html) covers cursor/save/reset, insert/delete/erase/scroll, colors, replies/margins, ALT, AppKeys, mouse/focus/BP/cursor styles, titles and private OSC. It documents extended-color restrictions outside the working area. Use that as regression inspiration, not an acceptable ceiling for Voyager7's preserved raw VT.

Independently test:

1. Cursor/margins/origin/wrap, insert/delete/BCE/reverse-index/save/reset at edge cells and split writes.
2. Base/bright/indexed/RGB plus attribute reset after scrolling/selection/resize/ALT. API-only 16-color attributes cannot convey colors never supplied.
3. DA/DSR/CPR and advertised size/title replies, exact bytes/bounds/routing; replies are input, never transcript text.
4. Modes47/1047/1048/1049, DECCKM, visibility/shape, BP/focus/mouse variants, including coordinates beyond column223.
5. Title/cwd/prompt/progress separately. ConEmu **OSC9;9 is cwd**, **9;12 is prompt position**; neither is OSC133. Modern OSC7/8/52/133 need their own tests. [Cwd](https://conemu.github.io/en/ShellWorkDir.html), [progress](https://conemu.github.io/en/Progress.html).
6. Invalid/fragmented/interleaved sequences, BEL/ST termination and API text mixed with VT. Unsupported private actions must neither print garbage nor execute accidental commands.

ConEmu private OSC includes macros/host actions. Inventory those as optional/private features; compatibility does not require arbitrary output-triggered execution. [ANSI execution settings](https://conemu.github.io/en/SettingsANSI.html). Use each protocol's own primary reference for modern behavior: [xterm](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html), [kitty keyboard](https://sw.kovidgoyal.net/kitty/keyboard-protocol/), [kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/), [Ghostty VT](https://ghostty.org/docs/vt).

### 4.5 Known problem apps and compatibility lessons

| Primary evidence | Historical issue/apps | Independent regression |
|---|---|---|
| [Microsoft bugs](https://conemu.github.io/en/MicrosoftBugs.html) | Win7 ReadConsoleOutput crash, Git rebase/Vim/diff, Far update | Repeated editor start/exit during Git workflow and resize; safe scrape bounds across buffer changes. |
| Same page | Win7 cross-process buffer corruption: Telnet, x86 apps, Tunnelier stermc.exe, Aurora | Mixed x86/x64 console children, active buffer changes/close, intact parent. |
| Same page | Win10 spurious resize after scroll; black-on-black attributes; cursor geometry | Distinguish window-origin scroll from size change; resize colored/fullscreen content, verify attributes/caret. |
| Same page | Broken input/tab paste (Plink), chcp hangs, delayed Ctrl+C including Erlang shell | Exact tab/Unicode input; CP change while reading; cancel child without signal arriving at next prompt. |
| [Cygwin/MSYS](https://conemu.github.io/en/CygwinMsys.html) | Vim/less/man clears shell on exit; MC mouse differs from mintty; stripped ANSI | Console-vs-pty, ALT restoration, MOUSE_EVENT_RECORD-vs-VT reporting. |
| [Vim](https://conemu.github.io/en/VimXterm.html) | Build-specific color, BS acts as Delete, wheel | Clean then configured native/Unix Vim; no permanent remap masking a terminal encoding defect. |
| [Third-party](https://conemu.github.io/en/ThirdPartyProblems.html), [bare shells](https://conemu.github.io/en/FaqPlainShell.html) | Profiles/plugins/size/env/CP change outcomes | Stock host with same args/env/size; cmd /d, PS -NoProfile, Far /p /m before integrations. |
| [Hook notes](https://conemu.github.io/en/ConEmuHk.html) | Other injectors, ANSICON/MacType/Intel Pin, NVIDIA CoProcManager; process creation overhead | Controlled hook/bitness/coexistence/lifecycle; compatibility separate from performance benchmark. |
| [Cygwin heap](https://conemu.github.io/en/CygwinHeap.html), [AppHelp](https://conemu.github.io/en/AppHelp.html) | Loader/address space/OS shim failures | Preserve DLL/build/error, reproduce ordinary host; not parser bugs by default. |
| [WSL](https://conemu.github.io/en/BashOnWindows.html) | Old bridge breaks WSL2, arrows/24-bit path | Native wsl.exe, explicit CSI/SS3, size and RGB after transport changes. |
| [FAQ10](https://conemu.github.io/en/FAQ-10.html) | Real-console font/size limits; Far active-child detection | Small/large grids, hidden-console raster/TrueType where applicable, Far executing-child state. |
| [Changelog](https://conemu.github.io/en/Whats_New.html) | LF, Vim/Far launch, Unicode keys, prompt logs/shutdown fixes | One own minimal reproduction per failure family; not proof of current defects/popularity. |

Specialist historic Aurora/Tunnelier/Erlang fixtures have **unknown final Win7 versions**. If legal artifacts are later available, use three steps: clean/versioned launch → documented input/resize/child transition without crash → exit/cancel restores parent. They are nice-to-have, not reasons to delay common apps.

## 5. Test plan

### 5.1 Tiers by OS

Must-pass combines exposure and unique-feature coverage. Unsupported executables do not become Win7 requirements. Candidates first need a frozen runnable artifact; otherwise record an explicit environment exclusion and keep equivalent feature probes.

| Tier | Win7 scraper/hook | Win10/11 ConPTY |
|---|---|---|
| **Must-pass** | cmd x86/x64; WinPS 2/3/4/5.0/5.1 in separately provisioned lanes; applicable PSReadLine; Far 3 panels/editor/command line plus legacy Far; native Vim; Clink; Git Bash 2.46.2; Cygwin 3.4.10 Bash; frozen MSYS2 Bash; bundled less; fzf 0.65.2; compatible OpenSSH/Plink; NTop compatible candidate; bottom 0.15.0 candidate; Win32 API game/tool; **Nushell via the owner's Win7 fork (MrPancakes39/nushell)**; independent API/VT/ConEmu/Unicode probes; vttest through compatible Unix route | cmd x86/x64; WinPS 5.1/PSReadLine; current PS 7; Git Bash/MSYS2/Cygwin; Far/Vim/Neovim; **Nushell**; Clink/OhMyPosh/Starship; less/fzf/rg/bat; lazygit; Yazi basic/graphics negotiation; bottom/NTop; OpenSSH/Plink; **Claude Code/Codex/Gemini CLI native and WSL**; WSL TUIs/**tmux/btop**; independent API/VT/protocol/ConEmu/Microsoft probes |
| **Should-pass** | pwsh 7.0.x/Neovim 0.5.0 candidates; Emacs/nano/MC/tig via frozen runtime; Telnet; micro/lazygit/lf/glow/prompts if compatible artifacts established | Helix/micro/Emacs/nano/MC/broot/lf/gitui/tig/delta/eza/glow/htop; **Zellij native+WSL**; mosh/Telnet/modern Microsoft Edit; posh-git/Cmder/dev prompt/Chocolatey read-only output; tmux MSYS2/Cygwin |
| **Nice-to-have** | Legacy nnn/mosh/Elvish/xonsh builds; Hiew/TCC/Aurora/Tunnelier/Erlang; 16-bit DOS only on separately available x86 NTVDM; optional Far plugins | nnn/Elvish/xonsh; TCC/Hiew/historical problem apps; optional Far plugins; extra WSL shells/distributions |

For unqualified NTop/bottom Win7 binaries, the **native monitor/API feature path stays mandatory** via Far/API probes; named app is environment-blocked, not falsely passed. Archived runtime suites do not authorize forcing current packages onto Win7.

### 5.2 Execution matrix

1. **OS/backend:** Win7 SP1 x64 + x64/WOW64 children; Win10 oldest advertised ConPTY build plus recent deployment; Win11 current deployment. Win7x86 only if advertised or explicit DOS support desired. Record exact OS/update/Voyager7 commit/ConPTY provider.
2. **Identity/route:** app/hash/architecture, compiler/runtime/module/profile, cwd/font/CP/locale/TERM/COLORTERM, native API/native VT/MSYS-Cygwin console/pty/WSL/SSH. Different routes are not equivalent just because app names match.
3. **Size/lifecycle:** 80×25/larger/tiny/restore, resize during output, minimize/restore, exit/crash/cancel, foreground/child/grandchild. No performance benchmark required here.
4. **Input:** UTF8/UTF16, AltGr/non-US/dead keys/IME, modifiers/F/navigation/repeat/key-up, Ctrl+C/Break, CRLF/tabs/BP, selection/app mouse/focus.
5. **Output:** multiple buffers of scroll, edge cells/wide/combining/emoji/ZWJ/RTL corpus, split encoding/escape writes, stdout/stderr, cursor/margins/ALT. Native attribute and raw VT color tests separate.
6. **Compositions:** shell→TUI→editor/pager→shell; Bash→cmd/Far; WSL→native child; SSH→tmux→editor; prompt renderer+PSReadLine or Clink in applicable host. Establish each layer before nesting.

### 5.3 Explicit feature gates

| Feature | Real workload | Independent assertion |
|---|---|---|
| Cooked/API input | cmd/WinPS2/Far/Vim/NTop | ReadConsole/ReadConsoleInput traced/probed; modifiers/key-up/mouse/resize/echo/flags correct. |
| Rectangles/scroll/buffers | Far/Vim/Win32 game | WriteConsoleOutputA/W, WriteConsoleOutputCharacter, attributes/fills, ScrollConsoleScreenBuffer, create/activate/close buffer, SetConsoleWindowInfo. Screen plus scroll-event/history evidence. |
| VT/ALT/BCE | WSL Vim/less/MC/vttest | Valid modes/replies, shell restored, ALT redraw never pollutes history. |
| C/U/reflow | Prompts/bat/rg/editor/Microsoft Unicode tools | Exact text/width, no lost/duplicate numbered lines, preserved truecolor for captured VT. |
| BP/cursor/focus/M | PSReadLine/Reedline/Helix/Neovim/fzf | Negotiated framing/coordinates/styles, cleanup after exit/crash. |
| Title/cwd | cmd/PS/configured Bash/Nu | API and OSC0/2 separate; OSC7 URI vs OSC9;9 quoted path; intended cwd source used for new tab. |
| OSC8 | Configured delta/eza | Correct target/text across wrap; clean unsupported-route fallback. |
| OSC52 | Configured Neovim/tmux/SSH | Controlled clipboard fixture/policy/base64/termination; remote/local distinguished. |
| OSC133/9;12 | Explicit shell integration | Prompt/command/output boundaries for success/failure/interrupt/multiline; not inferred from title/cwd. |
| SYNC2026 | btop/emitting TUI versions | Begin/end, timeout/recovery if applicable, aborted/crashed writers; never frozen terminal. |
| Kitty keyboard | Helix/emitting clients | Negotiation/reset/modifiers/repeat/release, legacy fallback; no reply text entering buffers. |
| Sixel/kitty graphics | Configured Yazi/broot or own fixture | Advertise implemented capability only; render/place/delete/resize or clean text fallback. Ordinary Far/bat need not emit images. |
| Nested terminal | tmux/Zellij/SSH/mosh | Outer/inner capabilities recorded; identify intentional filtering/passthrough at correct layer. |

API probes are essential: app lists cannot guarantee each legacy function is used, nor can screenshots prove transient scroll preservation. Win7 high-color/OSC expectations apply to captured VT writes; API-only apps cannot communicate colors/metadata they never emitted. VT success does not prove cooked-input/rectangular scraper correctness.

### 5.4 Acceptance records and acquisition gaps

Per run record **PASS / FAIL / UNSUPPORTED FEATURE / ENVIRONMENT BLOCKED / NOT RUN**, version/hash/configuration, scenario/expectation/observation, screen evidence, raw VT or structured input where relevant and post-exit state. Reference stock conhost/Windows Terminal/Unix terminal with matched settings; specifications define correctness, reference behavior helps diagnosis. Font/missing DLL/installer/server/login/OS failure is not automatically Voyager7 rendering failure.

Before execution, resolve unknown endpoints through legal artifact acquisition, import/runtime inspection, normal-host launch and frozen hashes/dependencies. Research confirmed several crucial endpoints but **did not establish an authoritative last Win7 release for every independent app**; gaps are explicit. Modern unsupported apps receive Win10/11 native/WSL/SSH tests; Win7 equivalent probes preserve feature coverage without inventing OS support.

Stop-ship: crash/hang, lost input, silent scroll/output loss, persistent post-exit mode/screen corruption, broken basic Unicode editing, unusable common shell/TUI, falsely advertised capabilities causing app failure. Optional graphics/extended keyboard may be unsupported only with correct discovery/fallback. No app/fixture installation, VM use, implementation edits, commit, branch or push occurred during this research.
