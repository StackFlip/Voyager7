#!/usr/bin/env python3
"""W72: compare Voyager7's Aero caption with Notepad's, pixel for pixel.

  scripts/w72-analyse.py diff A.png B.png [x0:x1 ...]   rows that differ, columns x0:x1 excluded
  scripts/w72-analyse.py text A.png ax B.png bx [rows]   title text strip of A at ax against B at bx

Coordinates are window coordinates: the probe's shots of restored windows start
16 px above and left of the window (scripts/w72-probe.ps1 Shot); maximized shots
start at the screen origin (pass --max).
"""
import sys
from PIL import Image


def load(path):
    return Image.open(path).convert('RGB')


def origin(args):
    return (0, 0) if '--max' in args else (16, 16)


def diff(a, b, exclude, top, bottom, args):
    ox, oy = origin(args)
    pa, pb = a.load(), b.load()
    width = min(a.size[0], b.size[0]) - ox - (16 if ox else 0)
    total = 0
    for y in range(top, bottom):
        n, first, last, worst = 0, None, None, 0
        for x in range(0, width):
            if any(x0 <= x < x1 for x0, x1 in exclude):
                continue
            ca, cb = pa[x + ox, y + oy], pb[x + ox, y + oy]
            d = max(abs(ca[i] - cb[i]) for i in range(3))
            if d:
                n += 1
                first = x if first is None else first
                last = x
                worst = max(worst, d)
        total += n
        if n:
            print(f'  row {y:3d}: {n:4d} px differ, x {first}..{last}, max {worst}')
    print(f'  total {total} px differ in rows {top}..{bottom - 1}'
          + (f' (excluding x {exclude})' if exclude else ''))
    return total


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    flags = [a for a in sys.argv[1:] if a.startswith('--')]
    rows = next((a[7:] for a in flags if a.startswith('--rows=')), '0:31')
    top, bottom = map(int, rows.split(':'))
    if args[0] == 'diff':
        exclude = [tuple(map(int, s.split(':'))) for s in args[3:]]
        diff(load(args[1]), load(args[2]), exclude, top, bottom, flags)
    elif args[0] == 'text':
        a, ax, b, bx = load(args[1]), int(args[2]), load(args[3]), int(args[4])
        width = int(args[5]) if len(args) > 5 else 120
        ox, oy = origin(flags)
        pa, pb = a.load(), b.load()
        n, worst, total = 0, 0, 0
        for y in range(top, bottom):
            for x in range(width):
                ca, cb = pa[ax + x + ox, y + oy], pb[bx + x + ox, y + oy]
                d = max(abs(ca[i] - cb[i]) for i in range(3))
                total += d
                if d:
                    n += 1
                    worst = max(worst, d)
        print(f'  text strip {width} px x rows {top}..{bottom - 1}: {n} px differ, '
              f'max {worst}, mean {total / (width * (bottom - top)):.2f}')


if __name__ == '__main__':
    main()
