#!/usr/bin/env python3
"""W60: count contact-sheet frames whose area below the palette's bottom border
still shows old palette pixels (light rows under the lowest 151-grey border pixel
of a list column). Same rule for the square W59 palette and the W60 card.
Usage: scripts/w60-stale-count.py SHEET.png [...]"""
import sys
from PIL import Image

total = 0
for path in sys.argv[1:]:
    sheet = Image.open(path).convert('RGB')
    stale = []
    for i in range(36):
        tile = sheet.crop(((i % 6) * 800, (i // 6) * 600, (i % 6) * 800 + 800, (i // 6) * 600 + 600))
        column = [tile.getpixel((137, y)) for y in range(60, 560)]
        borders = [k for k, p in enumerate(column) if p == (151, 151, 151)]
        if borders and sum(1 for p in column[borders[-1] + 1:] if min(p) > 200) > 5:
            stale.append(i)
    total += len(stale)
    print(f'{path}: stale frames {stale}')
print('total', total)
