# Known limits

- **Kitty graphics and the console host.** On Windows the console host between the
  program and Voyager7 does not know that an image moved the cursor (`a=T` or `a=p`
  without `C=1`). On Windows 7 the next text can start where the console's cursor is,
  as many rows higher as the image moved the cursor down. Programs that place images with `C=1`, or move the
  cursor themselves, as Yazi does, are not affected.

- **APC Glyph Protocol (`ESC _ 25a1 ; ... ESC \`).** libghostty-vt's Glyph Protocol is still
  compiled in and enabled: Voyager7 answers the support query (`ESC _ 25a1 ; s ESC \`) with
  `fmt=glyf` and accepts Private Use Area glyph registrations, but the Renderer does not draw
  registered glyphs yet (and libghostty-vt has no C API to read them). Printing a registered
  codepoint draws whatever normal font or built-in sprite covers it, or the primary font's
  missing-glyph fallback (`.notdef`) when none does. The protocol may be turned off (saving
  about 47 KB; see [guides/size.md](guides/size.md#size-hunt-2026-11-27)) or implemented later.

## On Windows 7

- Native programs that use the Console API are limited to 16 colours and the API's mouse support.
  Only programs that emit VT get the full experience.
- Each Surface needs its own Backend process or hidden console.
- The scraper path still polls. Only the hooks turn polling into push.
- 32-bit (WOW64) children fall back to the Scraper; x64 programs that emit VT (such as
  Win32-OpenSSH) get the full libghostty-vt experience through the Hook.
- When a tab's program cannot be found, no message is shown: the tab or first window closes, and
  for a new tab the rest of the app keeps running.
- `vttest` test 1 (cursor movements) draws wrong under Cygwin.

## Unverified areas

Two open questions from [roadmap.md](roadmap.md#open-questions) have not been verified yet:

- **Antivirus coexistence with the Hook.** Whether `v7-hook.dll` coexists with common antivirus
  on a stock Windows 7 SP1 machine has not been tested.
- **WSL tabs end to end.** Not verified in a running distribution yet (nested virtualization
  blocked WSL 2 on the test VM, and WSL 1 Ubuntu did not finish first-run setup), including
  Ubuntu's fragment colour scheme and icon, `wsl.exe --cd` in `\\wsl.localhost\` or Linux
  folders, `WSLENV` forwarding (`COLORTERM`, `TERM_PROGRAM`), and dropped paths becoming
  `/mnt/c/…`.

## Questions

### Over Plink on Windows 7, why do Right arrow, the remote size and Ctrl+C misbehave?

That is how Plink 0.85 works on a Windows 7 console, and plain conhost shows the same
three things:

- Plink reads the console with `ReadFile` and only processed input (mode `0x1`). Arrow
  keys produce no characters that way, so Right never reaches the remote shell.
- Plink asks for an 80×24 terminal and never sends a new size. Run
  `stty rows R cols C` after login.
- With processed input, Ctrl+C is a `CTRL_C_EVENT` for every program on the console.
  Plink exits, and a batch file that started it asks "Terminate batch job (Y/N)?".

Win32-OpenSSH's `ssh.exe` reads raw input with window events in Voyager7: arrows, Ctrl+C
and resizes reach the remote side. In plain Windows 7 conhost it cannot, because it
needs a console with VT support.
