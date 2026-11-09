#!/usr/bin/env python3
"""W68: overview sheet of the shield captures.
  scripts/w68-overview.py   -> build/w68/overview.png, build/w68/zoom.png
Reads build/w68/raw/<run>/<domain>-<name>.png from scripts/w68-probe.ps1 runs.
"""
import pathlib
from PIL import Image, ImageDraw
R = pathlib.Path('build/w68/raw')
OUT = pathlib.Path('build/w68')

def img(run, name):
    for d in ('win10', 'win7'):
        p = R / run / f'{d}-{name}.png'
        if p.exists():
            return Image.open(p).convert('RGB')
    return None

def label(im, text, h=16):
    out = Image.new('RGB', (im.width, im.height + h), (255, 255, 255))
    out.paste(im, (0, h))
    ImageDraw.Draw(out).text((3, 2), text, fill=(0, 0, 0))
    return out

def stack(images, gap=6, horizontal=False):
    images = [i for i in images if i is not None]
    if not images:
        return None
    w = sum(i.width for i in images) + gap * (len(images) - 1) if horizontal else max(i.width for i in images)
    h = max(i.height for i in images) if horizontal else sum(i.height for i in images) + gap * (len(images) - 1)
    out = Image.new('RGB', (w, h), (255, 255, 255))
    p = 0
    for i in images:
        out.paste(i, (p, 0) if horizontal else (0, p))
        p += (i.width if horizontal else i.height) + gap
    return out

def crop(run, name, box, z=2):
    a = img(run, name)
    if a is None:
        return None
    c = a.crop(box)
    return label(c.resize((c.width * z, c.height * z), Image.NEAREST), f'{run} {name}')

rows = []
W10 = (8, 8, 300, 50)
for theme in ['dark', 'light']:
    rows.append(stack([crop('win10-final-elevated', f'{theme}-elevated-{s}', W10) for s in
                       ['rest', 'shield-hover', 'menu-hover', 'menu-pressed']], horizontal=True))
    rows.append(stack([crop('win10-final-elevated', f'{theme}-elevated-{s}', W10) for s in
                       ['menu-focus', '2tabs', 'inactive']] +
                      [crop('win10-final-elevated', f'{theme}-elevated-max', (0, 0, 292, 42))], horizontal=True))
    rows.append(stack([crop('win10-final-normal', f'{theme}-normal-rest', W10),
                       crop('win10-before-elevated', f'{theme}-before-rest', W10)], horizontal=True))
W7 = (8, 8, 300, 50)
W7S = (8, 8, 300, 80)
for chrome in ['basic', 'classic', 'hc']:
    rows.append(stack([crop('win7-final-elevated', f'{chrome}-elevated-{s}', W7) for s in
                       ['rest', 'hover', 'pressed', 'focus']], horizontal=True))
    rows.append(stack([crop('win7-final-elevated', f'{chrome}-elevated-inactive', W7)] +
                      [crop('win7-final-elevated', f'{chrome}-elevated-{s}', (0, 0, 292, 42)) for s in ['max', 'max-inactive']] +
                      [crop('win7-normal', f'{chrome}-normal-rest', W7)], horizontal=True))
    rows.append(stack([crop('win7-final-elevated', f'{chrome}-elevated-{s}', W7S) for s in
                       ['strip', 'strip-shield-hover', 'strip-pressed', 'strip-inactive']], horizontal=True))
sheet = stack(rows, gap=10)
sheet.save(OUT / 'overview.png')
print('overview', sheet.size)

# 8x zooms at 96 DPI.
z = []
for run, name, box in [('win7-final-elevated', 'basic-elevated-rest', (30, 18, 110, 45)),
                       ('win7-final-elevated', 'classic-elevated-rest', (30, 14, 110, 41)),
                       ('win7-final-elevated', 'hc-elevated-rest', (30, 14, 110, 41)),
                       ('win7-final-elevated', 'basic-elevated-strip', (30, 50, 110, 82)),
                       ('win10-final-elevated', 'light-elevated-rest', (20, 16, 80, 44)),
                       ('win10-final-elevated', 'dark-elevated-rest', (20, 16, 80, 44))]:
    z.append(crop(run, name, box, 8))
zs = stack([stack(z[i:i + 2], horizontal=True, gap=12) for i in range(0, len(z), 2)], gap=12)
zs.save(OUT / 'zoom.png')
print('zoom', zs.size)
