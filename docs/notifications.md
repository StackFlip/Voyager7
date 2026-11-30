# Toasts, progress and notifications

## Toasts and progress

As in Ghostty on Linux, copying shows a "Copied to clipboard" toast near the
bottom of the window for three seconds, with a × to dismiss it. It appears for
every copy to the system clipboard: the copy key binding, the context menu,
right-click copy, `copy-on-select = clipboard` or `both`, and programs that
write it with OSC 52 (Claude Code's auto-copy, for example). `copy-on-select =
true` stands for Ghostty's selection clipboard and shows no toast. A successful
reload shows "Reloaded the configuration". `app-notifications` controls both,
with Ghostty's syntax (`no-clipboard-copy`, `false`, ...). The toast is drawn
like a Windows tooltip, in the system's own visual style and tooltip font, so it
matches each Windows version and theme, including Classic and High Contrast. It
never takes focus or keystrokes; hovering it pauses its timer. Each window
shows one toast at a time: a new message replaces it at once and the same
message restarts its timer, so a burst of copies leaves one toast that goes
away three seconds after the last copy. (Ghostty on Linux queues them
instead.) It fades in and
out unless Windows' animation or tooltip-fade settings are off.

Programs report progress with OSC 9;4 (`ESC ] 9 ; 4 ; state ; percent ST`, the
ConEmu and Windows Terminal protocol): 0 removes it, 1 sets a percentage, 2 is
an error, 3 is indeterminate and 4 is paused. A thin bar along the top of the
terminal shows it: the percentage fills the bar, no percentage bounces a
segment back and forth, error is red and paused is amber. A report the program
stops updating disappears after 15 seconds, as in Ghostty; a hard reset (RIS)
removes it. Background tabs show their progress as a line along the bottom of
the tab, and the taskbar button mirrors it (`v7-taskbar-progress`).
`progress-style = false` ignores all of it.

## Command-finish notifications and the bell

As in Ghostty, Voyager7 can tell you when a long command finishes. Shells mark
each command with OSC 133 (`C` when it starts, `D` with its exit code when it
ends), and Voyager7 times them per split. The keys are Ghostty's, with its
defaults:

- `notify-on-command-finish = never|unfocused|always` (default `never`):
  `unfocused` only when that split doesn't have the keyboard focus.
- `notify-on-command-finish-action = bell,no-notify` (default): ring the bell,
  show a desktop notification, or both (`notify` alone keeps the bell, as in
  Ghostty; `no-bell,notify` for the notification only).
- `notify-on-command-finish-after = 5s` (default): only commands that ran
  longer, in Ghostty's duration syntax (`1m30s`, `250ms`).
- **Notify on Next Command Finish** in the terminal's right-click menu turns
  it on for the next command in that split only, whatever
  `notify-on-command-finish` says; it shows a check mark while on. As in
  Ghostty it still uses the action and the 5 s minimum, so with the defaults it
  rings the bell (taskbar flash and 🔔 in the title) and shows no desktop
  notification; add `notify` to `notify-on-command-finish-action` for one. Ghostty has no key binding or palette entry
  for it, so neither has Voyager7.

The notification reads like Ghostty's: "Command Succeeded" or "Command Failed"
and "Command took 1m 5s 230ms and exited with code 2." It is a notification
area balloon on Windows 7 and a toast on Windows 10 and 11. As in Ghostty, each
split keeps up to 64: a full split drops its first one, and the same text again
replaces the earlier one. A split's notifications all go when you focus that
split, when you click one of them (which shows that tab and split), and when
the split or window closes; one sent to a focused split goes after three
seconds. On Windows 10 and 11 each toast stays in the Action Center until then
and is removed from it when its notification goes. Windows pops up one toast at
a time for Voyager7's icon and drops one cut short by the next, so a
notification that comes while another is on screen pops up when that one has
gone (about six seconds); one withdrawn while it waits never shows. Windows 7
shows one balloon at a time and has no Action Center, so a new notification
replaces the balloon on screen. The notification-area icon stays while any
notification is outstanding; its tooltip and a click on it are the newest
one's.

The bell rings for BEL (Ctrl+G; at most every 100 ms) and for finished
commands. `bell-features` has Ghostty's defaults, which make no sound:
`attention` flashes the taskbar button until the window is activated, and
`title` puts "🔔 " before the tab title until that split has the focus (on
Windows 7 only in the tab: the native title bar and taskbar can't draw emoji
there and would show a box). For a sound, add it to the defaults:

- `bell-features = system` plays Windows' "Default Beep" sound (Control Panel,
  Sound, Sounds).
- `bell-features = audio` with `bell-audio-path = C:\sounds\bell.wav` plays a
  WAV, MP3 or WMA file at `bell-audio-volume` (0 to 1, default 0.5). As in
  Ghostty, a relative path is relative to the config file that sets it, `~/`
  is your profile folder, and a leading `?` makes a missing file no error.

`border` is accepted but does nothing yet.

What sends the marks:

| Shell | Windows 10 and 11 (ConPTY) | Windows 7 (hook) |
|---|---|---|
| cmd | Voyager7's shell integration: `D` in `PROMPT`, `C` when Enter submits the line. cmd can't report an exit code, so it says "Command Finished" and "Command took 3s." | Nothing (no shell integration on Windows 7) |
| Windows PowerShell, pwsh | Voyager7's shell integration, with the exit code (the native program's, else 1 for a failure). `C` needs PSReadLine. | Nothing |
| Nushell | Its own OSC 133 (`shell_integration.osc133`, on by default) | The same, through the hook |
| bash, zsh, fish (also over ssh) | Only if their prompt sends OSC 133 (Ghostty's shell integration isn't installed by Voyager7) | The same |

The bundled ConPTY forwards `C` and `D` but drops the prompt marks `A` and
`B`. Inbox ConPTY (`v7-conpty = system`) places all of them out of order, so
Voyager7 keeps only `C` and `D` there.
