#!/usr/bin/env python3
"""W64 Win10 ☰ options, drawn over real QEMU captures of the caption row.
scripts/w64-mockups.py  ->  build/w64/win10-button-options.png
Geometry is the shipped 96 DPI caption: a 41 x 32 ☰ cell left of the tabs, tabs from
y=4 to 32 (centre 18), close-button radius 7. Colours are sampled from the captures.
"""
import math
from PIL import Image, ImageDraw, ImageFont
RAW = 'build/w64/raw/before'
OX, OY = 788, 40          # client origin in the captures
CELL = (41, 32)
W, H = 300, 34            # crop: ☰ cell, tab and "+"
STATES = ['rest', 'hover', 'pressed', 'focus']

def crop(name):
    return Image.open(f'{RAW}/win10-{name}.png').convert('RGB').crop((OX, OY, OX + W, OY + H))

def theme(kind):
    rest = Image.open(f'{RAW}/win10-{kind}-rest.png').convert('RGB')
    tabhover = Image.open(f'{RAW}/win10-{kind}-2tabs-tab-hover.png').convert('RGB')
    strip = rest.getpixel((OX + 280, OY + 10))
    active = rest.getpixel((OX + 100, OY + 10))
    hover = tabhover.getpixel((OX + 330, OY + 28))
    # ☰ bar colour: the brightest/darkest pixel of the middle bar.
    bar = rest.getpixel((OX + 20, OY + 16))
    return dict(strip=strip, active=active, hover=hover, fg=bar)

def pill(px, rect, radius, color):
    x0, y0, w, h = rect
    radius = min(radius, h / 2, w / 2)
    for y in range(int(h)):
        d = min(y + 0.5, h - y - 0.5)
        dy = max(radius - d, 0)
        inset = round(radius - math.sqrt(max(radius * radius - dy * dy, 0)))
        for x in range(int(x0 + inset), int(x0 + w - inset)):
            px[x, int(y0) + y] = color

def rounded_top(px, rect, radius, color):
    x0, y0, w, h = rect
    for y in range(int(h)):
        dy = max(radius - y - 0.5, 0)
        inset = radius - math.sqrt(max(radius * radius - dy * dy, 0)) if dy > 0 else 0
        inset = round(inset)
        for x in range(int(x0 + inset), int(x0 + w - inset)):
            px[x, int(y0) + y] = color

def bars(px, centre, color):
    for d in (-4, 0, 4):
        for x in range(16, 26):
            px[x, centre + d] = color

def ring(px, x0, y0, w, h, color):
    for x in range(x0, x0 + w):
        px[x, y0] = color; px[x, y0 + h - 1] = color
    for y in range(y0, y0 + h):
        px[x0, y] = color; px[x0 + w - 1, y] = color

def option(kind, name, state):
    t = theme(kind)
    img = crop(f'{kind}-rest')
    px = img.load()
    for y in range(CELL[1]):
        for x in range(CELL[0]):
            px[x, y] = t['strip']
    lit = state != 'rest'
    fill = t['active'] if state == 'pressed' else t['hover']
    if name == 'A':      # rounded plate centred on the tabs (recommended)
        plate = (5, 6, 31, 24)
        if lit:
            if state == 'focus':
                pill(px, plate, 7, t['fg'])
                pill(px, (6, 7, 29, 22), 6, fill)
            else:
                pill(px, plate, 7, fill)
        bars(px, 18, t['fg'])
    elif name == 'B':    # a small tab: rounded top, standing on the row
        plate = (4, 4, 33, 28)
        if lit:
            if state == 'focus':
                rounded_top(px, plate, 9, t['fg'])
                rounded_top(px, (5, 5, 31, 27), 8, fill)
            else:
                rounded_top(px, plate, 9, fill)
        bars(px, 18, t['fg'])
    elif name == 'C':    # flat caption cell, like minimize/maximize
        if lit:
            for y in range(CELL[1]):
                for x in range(CELL[0]):
                    px[x, y] = fill
            if state == 'focus':
                ring(px, 3, 3, 35, 26, t['fg'])
        bars(px, 18, t['fg'])
    return img

def current(kind, state):
    shot = {'rest': 'rest', 'hover': 'hover', 'pressed': 'pressed', 'focus': 'focus'}[state]
    img = crop(f'{kind}-{shot}')
    if state == 'pressed':
        # The open menu covers the row below; the cell itself is intact.
        pass
    return img

ROWS = [('current', 'Current (56ccb72): full-cell fill, square 1 px focus ring, no hover'),
        ('A', 'A (recommended): rounded plate 31x24, radius 7, centred on the tabs'),
        ('B', 'B: a small tab (rounded top, tab height), pressed = active tab'),
        ('C', 'C: flat caption cell like minimize/maximize, centred glyph')]
SCALE = 2
font = ImageFont.load_default()
pad, label_h, col_w = 16, 18, W * SCALE + 12
sheet_w = pad * 2 + col_w * len(STATES)
blocks = []
for kind in ('dark', 'light'):
    for key, label in ROWS:
        blocks.append((kind, key, label))
row_h = H * SCALE + label_h + 10
sheet = Image.new('RGB', (sheet_w, pad * 2 + 30 + 2 * 24 + len(blocks) * row_h), (246, 246, 246))
d = ImageDraw.Draw(sheet)
d.text((pad, pad), 'W64 - Windows 10 ☰ options over real QEMU captures (96 DPI, shown 2x). Columns: rest, hover, pressed (menu open), keyboard focus (Alt).', fill=(20, 20, 20), font=font)
y = pad + 30
last = None
for kind, key, label in blocks:
    if kind != last:
        d.text((pad, y), f'{kind} terminal', fill=(0, 0, 0), font=font); y += 24; last = kind
    d.text((pad, y), label, fill=(60, 60, 60), font=font)
    for i, state in enumerate(STATES):
        img = current(kind, state) if key == 'current' else option(kind, key, state)
        img = img.resize((W * SCALE, H * SCALE), Image.NEAREST)
        x = pad + i * col_w
        sheet.paste(img, (x, y + label_h))
        if y == pad + 54:
            pass
    y += row_h
for i, state in enumerate(STATES):
    d.text((pad + i * col_w, pad + 14), state, fill=(120, 0, 0), font=font)
sheet.save('build/w64/win10-button-options.png')
print(sheet.size)
