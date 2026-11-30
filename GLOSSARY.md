# Voyager7

A terminal emulator for 64-bit Windows 7 and later, built on libghostty-vt, with
Linux and macOS ports planned after the Windows release is stable. This glossary
fixes the words used in code, docs, and discussion.

## Language

**Backend**:
A source of VT bytes for a Surface and the sink for its input. The Windows
Backends are ConPTY, the Scraper, and the Hook.
_Avoid_: translator, byte source, pty layer

**ConPTY**:
The Backend that uses Windows 10 1809+'s pseudoconsole.

**Scraper**:
The Windows 7 Backend that reads a hidden console's cell grid and emits the
difference as VT bytes.
_Avoid_: agent, winpty-style agent

**Hook**:
The Windows 7 Backend that lives inside the child process, intercepts Console API
calls, and forwards VT bytes directly. The Scraper runs underneath it as a fallback.
_Avoid_: hook DLL (as a concept; the file is still a DLL), ConEmuHk-style injection

**Surface**:
One terminal instance: its own libghostty-vt state and its own Backend. A window
can hold multiple Surfaces across tabs and splits.
_Avoid_: tab, pane, session, terminal (when the instance is meant)

**Profile**:
A named way to start a Surface: a command line with its starting directory,
icon, tab title, tab colour and elevation. Profiles are detected (installed
shells) or configured with the `v7-profile-*` keys (ADR 0013).
_Avoid_: shell (when the named launch is meant), preset

**Renderer**:
The part that turns a Surface snapshot into a frame on screen.

**Inspector**:
A window that shows the live state of a Surface and the Renderer for debugging.
_Avoid_: debug panel, devtools

**Text Engine**:
The component that shapes a run of text into glyphs and rasterizes glyphs into
bitmaps. Voyager7's Text Engine is cosmic-text.
_Avoid_: font stack, shaper (alone), rasterizer (alone)
