#!/usr/bin/env python3
"""Measure W54 captures and compare the same DWM frame over the same wallpaper.

Usage: python3 scripts/border-w54-measure.py build/border-w54/final
Writes edge-table.txt and four-corners.png; exits nonzero on a border mismatch.
Pillow is needed only on the host, never in the shipped application.
"""
from collections import Counter
import json
from pathlib import Path
import sys
from PIL import Image, ImageDraw

base = Path(sys.argv[1])
rows = json.loads((base / 'metrics.json').read_text(encoding='utf-8-sig'))
rows = {r['name']: r for r in rows}

def edges(row):
    im = Image.open(base / (row['name'] + '.png')).convert('RGB')
    f = row['frame']
    l, t, r, b = [f[k] for k in ['left', 'top', 'right', 'bottom']]
    coords = [[(x, t) for x in range(l + 30, r - 30)],
              [(l, y) for y in range(t + 40, b - 30)],
              [(r - 1, y) for y in range(t + 40, b - 30)],
              [(x, b - 1) for x in range(l + 30, r - 30)]]
    return [[im.getpixel(p) for p in line] for line in coords]

lines = ['Modal RGB at EXTENDED_FRAME_BOUNDS (top, left, right, bottom).',
         'Exclude 30 px corners horizontally / 40 px caption vertically.',
         'Maximized has no DWM border: samples are application content.']
for r in rows.values():
    modes = [Counter(e).most_common(1)[0][0] for e in edges(r)]
    lines.append(f"{r['name']:24} active={r['active']} attr20={r['dark']} RGB={modes}")
failed = False
for state in ['active', 'inactive', 'snap']:
    a, b = [rows[app + '-' + state] for app in ['voyager', 'terminal']]
    assert a['frame'] == b['frame'], 'Comparison requires identical frame coordinates'
    diffs = [sum(x != y for x, y in zip(aa, bb)) for aa, bb in zip(edges(a), edges(b))]
    lines.append(f'{state}: differing edge pixels T/L/R/B = {diffs}')
    failed |= any(diffs)
    f = a['frame']
    l, t, r, btm = [f[k] for k in ['left', 'top', 'right', 'bottom']]
    perimeter = ([(x, y) for x in range(l, r) for y in [t, btm-1]]
                 + [(x, y) for x in [l, r-1] for y in range(t+1, btm-1)])
    ia, ib = [Image.open(base / (row['name'] + '.png')).convert('RGB') for row in [a, b]]
    diff = sum(ia.getpixel(p) != ib.getpixel(p) for p in perimeter)
    lines.append(f'{state}: full perimeter including corners: {diff}/{len(perimeter)} differing pixels')
    failed |= diff != 0
(base / 'edge-table.txt').write_text('\n'.join(lines) + '\n')
print('\n'.join(lines))
out = Image.new('RGB', (768, 444), (80, 80, 80))
draw = ImageDraw.Draw(out)
for j, app in enumerate(['voyager', 'terminal']):
    r = rows[app + '-active']
    f = r['frame']
    l, t, rr, bb = [f[k] for k in ['left', 'top', 'right', 'bottom']]
    im = Image.open(base / (r['name'] + '.png'))
    for i, (x, y) in enumerate([(l, t), (rr-1, t), (l, bb-1), (rr-1, bb-1)]):
        out.paste(im.crop((x-12, y-12, x+12, y+12)).resize((192, 192), Image.Resampling.NEAREST), (i*192, j*222+30))
        draw.text((i*192+3, j*222+8), app + ' ' + ['TL', 'TR', 'BL', 'BR'][i], fill='white')
out.save(base / 'four-corners.png')
raise SystemExit(int(failed))
