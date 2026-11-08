#!/usr/bin/env python3
"""Crop the W57 VM captures and build build/w57/overview.png."""
import pathlib
import re
from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
RAW, OUT = ROOT / 'build/w57/raw', ROOT / 'build/w57'
FONT = ImageFont.truetype(str(pathlib.Path.home() / '.fonts/Windows_Fonts/seguisb.ttf'), 15)
rects = {}
for domain in ('win7', 'win10'):
    for line in (RAW / f'{domain}-acceptance.txt').read_text(errors='replace').splitlines():
        m = re.match(r'SHOT (\S+) (-?\d+) (-?\d+) (-?\d+) (-?\d+)', line)
        if m:
            rects[(domain, m.group(1))] = tuple(map(int, m.groups()[1:]))
# (output name, domain, shot, crop height or None for full window, title)
SHOTS = [
    ('win7-basic-caption-menu', 'win7', 'basic-1tab', 120, 'Win7 Basic, one tab: menu button in the native title bar'),
    ('win7-basic-caption-hover', 'win7', 'basic-hover', 120, 'Win7 Basic: hover'),
    ('win7-basic-caption-inactive', 'win7', 'basic-inactive', 120, 'Win7 Basic: inactive window'),
    ('win7-basic-strip-menu', 'win7', 'basic-2tabs', 120, 'Win7 Basic, two tabs: menu button back in the strip'),
    ('win7-classic-caption-menu', 'win7', 'classic-1tab', 120, 'Win7 Classic, one tab: menu button in the title bar'),
    ('win7-classic-caption-inactive', 'win7', 'classic-inactive', 120, 'Win7 Classic: inactive window'),
    ('win7-classic-strip-menu', 'win7', 'classic-2tabs', 120, 'Win7 Classic, two tabs: menu button in the strip'),
    ('win7-basic-alt-focus', 'win7', 'basic-alt-focus', 120, 'Win7 Basic: Alt tapped, menu button focused'),
    ('win7-classic-alt-focus', 'win7', 'classic-alt-focus', 120, 'Win7 Classic: Alt tapped, menu button focused'),
    ('win7-basic-strip-alt-focus', 'win7', 'basic-2tabs-alt-focus', 120, 'Win7 Basic strip: Alt tapped'),
    ('win7-classic-strip-alt-focus', 'win7', 'classic-2tabs-alt-focus', 120, 'Win7 Classic strip: Alt tapped'),
    ('win10-alt-focus', 'win10', 'win10-alt-focus', 120, 'Win10: Alt tapped, menu button focused'),
    ('win7-basic-menu-access-keys', 'win7', 'basic-alt-menu', 470, 'Win7 Basic: Alt, Enter: access keys + labels'),
    ('win7-classic-menu-access-keys', 'win7', 'classic-alt-menu', 420, 'Win7 Classic: Alt, Enter'),
    ('win10-menu-access-keys', 'win10', 'win10-alt-menu', 470, 'Win10 dark: Alt, Enter'),
    ('win10-light-menu-access-keys', 'win10', 'win10-light-alt-menu', 470, 'Win10 light terminal: Alt, Enter'),
    ('win7-basic-palette-labels', 'win7', 'basic-palette-labels', 300, 'Win7 Basic palette: "c"'),
    ('win10-palette-labels', 'win10', 'win10-palette-labels', 300, 'Win10 palette: "c"'),
    ('win7-basic-maximized', 'win7', 'basic-maximized', 60, 'Win7 Basic maximized (caption double-click)'),
    ('win7-basic-system-menu', 'win7', 'basic-system-menu', 300, 'Win7 Basic: Alt+Space system menu kept'),
]
tiles = []
for name, domain, shot, height, title in SHOTS:
    left, top, right, bottom = rects.get((domain, shot), (780, 40, 1580, 640))
    im = Image.open(RAW / f'{domain}-{shot}.png').convert('RGB')
    left, top = max(left, 0), max(top, 0)
    wide = 'palette' in shot
    crop = im.crop((left, top, min(left + (800 if wide else 520), im.width), min(top + height, im.height)))
    if wide:
        crop = crop.resize((520, crop.height * 520 // crop.width), Image.LANCZOS)
    crop.save(OUT / f'{name}.png')
    tiles.append((title, crop))
cols, gap, head = 4, 12, 24
width = 520
rows = []
for i in range(0, len(tiles), cols):
    rows.append(tiles[i:i + cols])
heights = [max(t[1].height for t in r) + head for r in rows]
sheet = Image.new('RGB', (cols * (width + gap) + gap, sum(heights) + gap * (len(rows) + 1) + 40), 'white')
d = ImageDraw.Draw(sheet)
d.text((gap, 10), 'W57: Win7 title-bar menu button, Alt/F10 focus, access keys, shortcut labels (real QEMU captures)', font=FONT, fill=(0, 0, 0))
y = 40 + gap
for r, h in zip(rows, heights):
    for c, (title, crop) in enumerate(r):
        x = gap + c * (width + gap)
        d.text((x, y), title, font=FONT, fill=(40, 40, 40))
        sheet.paste(crop, (x, y + head))
    y += h + gap
sheet.save(OUT / 'overview.png')
mock = Image.open(OUT / 'mockups/item2-options.png')
mock.save(OUT / 'item2-options.png')
print('wrote', OUT / 'overview.png', sheet.size)
