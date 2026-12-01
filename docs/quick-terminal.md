# Quick terminal

![The quick terminal dropped down from the top of the Windows 7 desktop](images/demo-quick-terminal.png)

Ghostty's quick terminal: a drop-down terminal that slides in from an edge of
the screen, over other windows, when you press its key in any program, and
slides away when you press it again
([ADR 0021](adr/0021-quick-terminal.md)). It has no key by default, as in
Ghostty; bind one with the `global:` prefix:

```
keybind = global:ctrl+backquote=toggle_quick_terminal
```

- It is a full Voyager7 window without a title bar: tabs (the tab row follows
  `window-show-tab-bar`), splits, search and menus all work. Hiding it keeps
  its tabs and programs running; closing its last tab closes it, and the
  next toggle opens a new one. Its programs see `GHOSTTY_QUICK_TERMINAL=1`.
- It never shows in the taskbar or Alt+Tab, and stays above other windows.
  It takes the keyboard when it shows and gives it back to the window you
  were in when it hides.
- `quick-terminal-position` (`top`, `bottom`, `left`, `right`, `center`),
  `quick-terminal-size` (`40%`, `500px`, or two values such as
  `50%,800px`), `quick-terminal-screen` (`main` is the primary monitor,
  `mouse` the one under the pointer) and `quick-terminal-animation-duration`
  (seconds, `0` for none) work as in Ghostty. With "Show animations in
  Windows" off it appears at once; Windows 7 without Aero slides it too.
- `quick-terminal-autohide = true` hides it when you switch to another
  program (Ghostty's default outside macOS is `false`).
  `quick-terminal-keyboard-interactivity = none` keeps it from ever taking
  the keyboard. `quick-terminal-space-behavior` and the `gtk-` keys are
  accepted and have no effect on Windows.
- `voyager7 +toggle-quick-terminal [--class=CLASS]` toggles it from a
  shortcut, a script or another hotkey program, and starts Voyager7 if it
  is not running.
- A `global:` key another program (or another Voyager7 started with a
  different `--class`) already uses can't be registered: Voyager7 says so
  once in a toast and the binding still works inside Voyager7's windows.
  `global:` works for other actions too: `new_window`, `quit`,
  `close_all_windows` and `reload_config` from anywhere; any other action
  in the Voyager7 window in front.
