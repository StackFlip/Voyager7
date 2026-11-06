---
status: superseded
date: 2026-11-06
---

Superseded by [ADR 0009](0009-config-superset-of-ghostty.md).

# Alpha selection belongs to the visible snapshot

Selection stores an inclusive logical cell range in the visible snapshot. Any
Backend output, forwarded keyboard event, viewport scroll, or grid resize clears
it. Pixel-only resizing preserves it. Tracking selections through reflow and
history would require stable anchors plus content invalidation; clearing instead
prevents copying text different from what the user selected. This deliberately
also clears selection when output affects another row. Selection does not scroll
automatically when a drag leaves the grid. Captured motion and releases clamp
to the nearest grid cell so application button releases are never lost outside
the client area; release outside ends the drag.

Hit testing uses the row's visual-to-logical map after subtracting the physical
padding. Backgrounds are highlighted at each selected logical cell's visual
position; copying walks logical cells, skips wide-cell spacers, joins soft wraps,
keeps hard breaks as CRLF, and trims trailing spaces at hard breaks and the end.
Double-click words are Unicode alphanumeric/underscore runs; triple-click lines
span the visible soft-wrap chain. A paragraph beginning outside the viewport can
only be selected through its visible rows.

Shift overrides application reporting for local selection. Ctrl+Shift+C copies;
Ctrl+C copies and clears an existing selection and otherwise reaches the app.
Ctrl+Shift+V (and the existing Shift+Insert) use the bounded Ghostty paste path.
Right click copies and clears a selection, otherwise pastes. Clipboard conversion
is bounded to 1 MiB UTF-8 for copying; the existing paste path retains its 16 KiB
limit. Wheel steps scroll three rows, accumulating fractional Windows wheel ticks;
alternate-screen scrolling sends arrows only when DEC mode 1007 is active.
