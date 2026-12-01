# Splits

![A Voyager7 tab split three ways: Nushell on the left, cmd and Windows PowerShell stacked on the right](images/demo-splits.png)

A tab can hold several terminals side by side or stacked, as in Ghostty. Each
split is its own terminal with its own shell: on Windows 10 its own ConPTY, on
Windows 7 its own Hook and Scraper agent. The actions, keys, settings and their
defaults are Ghostty's:

| Action | Default key (Ghostty on Linux) |
|---|---|
| `new_split:right`, `new_split:down` | Ctrl+Shift+O, Ctrl+Shift+E |
| `new_split:left`, `new_split:up`, `new_split` (`auto`) | none |
| `goto_split:previous`, `goto_split:next` | Ctrl+Super+[, Ctrl+Super+] |
| `goto_split:left`, `:right`, `:up`, `:down` | Ctrl+Alt+arrows |
| `resize_split:left,10` and the other directions | Ctrl+Super+Shift+arrows, and Alt+Shift+arrows (Windows) |
| `toggle_split_zoom` | Ctrl+Shift+Enter |
| `equalize_splits`, `close_surface` | none |

Windows 10 and later keep Win+Ctrl+arrows for virtual desktops, so Voyager7
also binds Windows Terminal's Alt+Shift+arrows to `resize_split`. Like
Ghostty's, they are `performable:`: without splits the keys reach the program.

The ☰ menu has Ghostty's **Split** submenu (Change Title…, Split Up, Split
Down, Split Left, Split Right) and the Command Palette lists Ghostty's split
commands. The terminal's right-click menu is Ghostty's: Copy, Paste, Notify on Next Command
Finish; Clear,
Reset; **Split** (as above, plus Close Split), **Tab** (Change Tab Title…, New
Tab, Close Tab), **Window** (Change Window Title…, New Window, Close Window);
**Config** (Open Configuration, Settings…, Reload Configuration); then
Voyager7's Command Palette and Application Menu…. A new split is half of the focused one, starts in its working
directory (`split-inherit-working-directory`) at its font size, and takes the
focus. `new_split:auto` splits along the longer side.

- **Focus.** Keys go to the focused split. Clicking a split focuses it;
  `focus-follows-mouse = true` focuses the split under the pointer. The mouse
  wheel scrolls the split under the pointer. `goto_split` wraps around at the
  edges; its default keys are `performable:` as in Ghostty, so with nowhere
  to go they reach the program instead. `adjust_selection`,
  `copy_url_to_clipboard` and search act on the focused split: each split
  keeps its own search, and the window's find bar shows the focused one's.
- **Look.** Unfocused splits are dimmed with `unfocused-split-fill` (default:
  the background) at `unfocused-split-opacity` (default 0.7) and draw a hollow
  cursor. Dividers are one pixel of `split-divider-color` (default: a fifth
  of the way from the background to the foreground, so a clear grey line on
  dark and light themes alike); drag one to resize, a few pixels either side
  of the line work.
- **Resize overlay.** When a split or the window changes size, each resized
  split shows its grid size ("80 x 24") for `resize-overlay-duration`
  (default 750ms), as in Ghostty. `resize-overlay = after-first` (default)
  skips a split's first size, `always` shows it too, `never` turns it off;
  `resize-overlay-position` is `center` (default), `top-left`, `top-center`,
  `top-right`, `bottom-left`, `bottom-center` or `bottom-right`. While the
  window edge is dragged the grid follows on release, and so does the label.
- **Zoom.** `toggle_split_zoom` shows the focused split alone and marks the
  tab "🔍". Moving to another split ends the zoom, unless
  `split-preserve-zoom = navigation`.
- **Closing.** `close_surface` or the program exiting closes a split, and
  focus moves to the previous one. Closing the last split closes the tab;
  `close_tab` (Ctrl+Shift+W) closes the tab with all its splits.
- **Titles, progress, thumbnails.** The tab shows the focused split's title. A
  tab's progress mark and taskbar progress combine its splits. The tab's
  taskbar thumbnail shows all its splits.
