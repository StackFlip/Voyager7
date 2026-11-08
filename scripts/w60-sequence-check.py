#!/usr/bin/env python3
"""W60: check the 6x6 open/type/scroll contact sheets for card/palette mismatch.

In every 800x600 tile, find the card's left border on a row through the list
and its lowest row on a column inside the straight bottom edge, then require
that the lowest non-background row is the card's border (the palette never
extends past its card) and that the bounding-box corner is not border (rounded).
Classic is expected to report square corners (no card there).
Usage: scripts/w60-sequence-check.py SHEET.png [...]  (prints one line per sheet)
"""
import sys
from PIL import Image


def close(a, b, tol=6):
    return all(abs(x - y) <= tol for x, y in zip(a, b))


def check(path):
    sheet = Image.open(path).convert('RGB')
    heights, bad, missing = [], [], 0
    for index in range(36):
        tile = sheet.crop(((index % 6) * 800, (index // 6) * 600, (index % 6) * 800 + 800, (index // 6) * 600 + 600))
        back = tile.getpixel((790, 300))
        y = 120
        left = next((x for x in range(30, 300) if not close(tile.getpixel((x, y)), back, 20)), None)
        if left is None:
            missing += 1  # palette not open in this frame (before open / after close)
            continue
        border = tile.getpixel((left, y))
        # From inside the terminal (above the window frame), the lowest row that is
        # not terminal background (a soft shadow stays
        # within 12 levels of it) under the card's straight bottom edge.
        column = left + 20
        bottom = next((yy for yy in range(560, y, -1) if not close(tile.getpixel((column, yy)), back, 12)), None)
        if bottom is None:
            bad.append((index, 'no bottom'))
            continue
        heights.append(bottom)
        # A palette sticking out of its card would be the lowest row instead,
        # in its surface colour; the card's lowest row is its border.
        if not close(tile.getpixel((column, bottom)), border, 12):
            bad.append((index, 'palette below card'))
        # Rounded: the card's bounding-box corner is (nearly) background.
        if close(tile.getpixel((left, bottom)), border, 12):
            bad.append((index, 'square corner'))
    print(f'{path}: frames with palette {36 - missing}, card bottoms seen {sorted(set(heights))}, mismatches {bad}')
    return not bad


ok = all([check(p) for p in sys.argv[1:]])
raise SystemExit(0 if ok else 1)
