#!/usr/bin/env python3
"""W68: administrator shield mockups over real captures (W52/W64/W66).
  scripts/w68-mockups.py        -> build/w68/mockups.png (+ build/w68/mockup-*.png)
The shield raster mirrors v7_core::shield (same shape, 4x4 supersampling), so
the mockups show the pixels the Rust code draws at 96 DPI.
"""
import math, pathlib
from PIL import Image, ImageDraw

OUT = pathlib.Path('build/w68')
OUT.mkdir(parents=True, exist_ok=True)

# ---- the shield (mirror of crates/v7-core/src/shield.rs) -------------------
def inside(x, y, l, t, r, b, rise):
    hw = (r - l) / 2
    dx = abs(x - (l + r) / 2)
    if hw <= 0 or dx > hw:
        return False
    if y < t + rise * (dx / hw) ** 2 or y > b:
        return False
    k = t + (b - t) * 0.5
    if y <= k:
        return True
    return dx <= hw * math.cos((y - k) / (b - k) * math.pi / 2)

def shield(w, h, s):
    """Per-pixel (outline, [tl, tr, bl, br]) coverage for a w x h box, stroke s."""
    rise = max(1.0, h / 8)
    split_x = w // 2
    split_y = h // 2
    out = {}
    for py in range(h):
        for px in range(w):
            o = 0
            q = [0, 0, 0, 0]
            for sy in range(4):
                for sx in range(4):
                    x = px + (sx + 0.5) / 4
                    y = py + (sy + 0.5) / 4
                    if not inside(x, y, 0, 0, w, h, rise):
                        continue
                    if inside(x, y, s, s, w - s, h - s * 1.6, rise):
                        q[(x >= split_x) + 2 * (y >= split_y)] += 1
                    else:
                        o += 1
            if o or any(q):
                out[(px, py)] = (o / 16, [v / 16 for v in q])
    return out

def size(base, dpi=96, stroke=1):
    """Odd width at a 1 px stroke so the tip is one pixel column."""
    w = round(base[0] * dpi / 96)
    h = round(base[1] * dpi / 96)
    if (w - stroke) % 2:
        w += 1
    return w, h

def blend(im, x, y, color, a):
    if a <= 0 or not (0 <= x < im.width and 0 <= y < im.height):
        return
    a = min(a, 1.0)
    u = im.getpixel((x, y))
    im.putpixel((x, y), tuple(round(u[i] + (color[i] - u[i]) * a) for i in range(3)))

def mono(im, x0, y0, wh, color, stroke=1):
    for (px, py), (o, q) in shield(*wh, stroke).items():
        blend(im, x0 + px, y0 + py, color, o)

# Windows 7 UAC-style colours, drawn by us: blue and gold quarters, a dark
# outline and a gloss over the upper half.
BLUE = ((96, 156, 232), (24, 76, 170))
GOLD = ((255, 230, 120), (226, 162, 20))
EDGE = (40, 52, 84)
def colour(im, x0, y0, wh, hc=None, inactive=False):
    w, h = wh
    for (px, py), (o, q) in shield(w, h, 1).items():
        t = py / max(1, h - 1)
        mix = lambda c: tuple(round(c[0][i] + (c[1][i] - c[0][i]) * t) for i in range(3))
        if hc:
            fills = [hc, None, None, hc]
            edge = hc
        else:
            fills = [mix(BLUE), mix(GOLD), mix(GOLD), mix(BLUE)]
            edge = EDGE
            if py < h * 0.45:
                g = 0.38 * (1 - py / (h * 0.45))
                fills = [tuple(round(c[i] + (255 - c[i]) * g) for i in range(3)) for c in fills]
        if inactive and not hc:
            grey = lambda c: tuple(round(c[i] * 0.55 + 200 * 0.45) for i in range(3))
            fills = [grey(c) for c in fills]
            edge = grey(edge)
        for i, cov in enumerate(q):
            if fills[i] is not None:
                blend(im, x0 + px, y0 + py, fills[i], cov)
        blend(im, x0 + px, y0 + py, edge, o)

# ---- sheet helpers ---------------------------------------------------------
def zoom(im, z=3):
    return im.resize((im.width * z, im.height * z), Image.NEAREST)

def label(im, text, h=18, bg=(255, 255, 255)):
    out = Image.new('RGB', (im.width, im.height + h), bg)
    out.paste(im, (0, h))
    ImageDraw.Draw(out).text((4, 3), text, fill=(0, 0, 0))
    return out

def stack(images, gap=8, horizontal=False, bg=(255, 255, 255)):
    images = [i for i in images if i is not None]
    w = sum(i.width for i in images) + gap * (len(images) - 1) if horizontal else max(i.width for i in images)
    h = max(i.height for i in images) if horizontal else sum(i.height for i in images) + gap * (len(images) - 1)
    out = Image.new('RGB', (w, h), bg)
    p = 0
    for i in images:
        out.paste(i, (p, 0) if horizontal else (0, p))
        p += (i.width if horizontal else i.height) + gap
    return out

def insert(im, x, width, y0, y1, fill_from=None):
    """Open a gap of `width` columns at x between rows y0..y1 (layout shift)."""
    out = im.copy()
    band = im.crop((x, y0, im.width - width, y1))
    out.paste(band, (x + width, y0))
    src = fill_from if fill_from is not None else x - 1
    col = im.crop((src, y0, src + 1, y1))
    for i in range(width):
        out.paste(col, (x + i, y0))
    return out

# ---- Windows 10 ------------------------------------------------------------
W66 = pathlib.Path('build/w66/raw/after')
def win10(theme, variant, state='rest'):
    name = 'plus-2tabs' if state != 'menu' else 'menu-hover'
    im = Image.open(W66 / f'win10-{theme}-{name}.png').convert('RGB')
    cx, cy = 20, 12            # client origin in the crop
    cell = 28
    fg = im.getpixel((cx + 20, cy + 16 + 1)) if False else None
    # theme colours from the capture: strip background and the ☰ bars
    bg = im.getpixel((cx + 3, cy + 10))
    bars = None
    for y in range(cy + 8, cy + 28):
        p = im.getpixel((cx + 20, y))
        if abs(sum(p) - sum(bg)) > 150:
            bars = p
            break
    wh = size((11, 12))
    if variant == 'B-right':
        # ☰ then shield then tabs
        im = insert(im, cx + 41, cell, cy, cy + 32, fill_from=cx + 3)
        x = cx + 41 + (cell - wh[0]) // 2
    else:
        im = insert(im, cx, cell, cy, cy + 32, fill_from=cx + 3)
        x = cx + (cell - wh[0]) // 2 + 1
    y = cy + 18 - wh[1] // 2
    if variant == 'C-button' and state == 'hover':
        d = ImageDraw.Draw(im)
        hover = im.getpixel((cx + cell + 41 + 60, cy + 18))  # inactive tab area ~ background
        d.rounded_rectangle((cx + 3, cy + 6, cx + cell - 4, cy + 29), 7,
                            fill=tuple(min(255, c + 18) if theme == 'dark' else max(0, c - 14) for c in bg))
        d.rectangle((cx + 4, cy + 34, cx + 150, cy + 52), fill=(43, 43, 43) if theme == 'dark' else (249, 249, 249),
                    outline=(80, 80, 80) if theme == 'dark' else (200, 200, 200))
        d.text((cx + 10, cy + 38), 'Running as administrator', fill=(255, 255, 255) if theme == 'dark' else (0, 0, 0))
    mono(im, x, y, wh, bars or (220, 220, 220))
    return im.crop((0, 0, 460, 70))

# ---- Windows 7 caption (strip hidden) --------------------------------------
def caption7(chrome, variant, state='rest', hc=False):
    im = Image.open(W66 / f'win7-{chrome}-{state}.png').convert('RGB')
    # TITLEMENU basic 807 50 837 67 text=844 ; classic 805 46 835 61 text=842 (screen); crop at 768,28
    if chrome == 'basic':
        bl, bt, br, bb, tl = 807 - 768, 50 - 28, 837 - 768, 67 - 28, 844 - 768
    else:
        bl, bt, br, bb, tl = 805 - 768, 46 - 28, 835 - 768, 61 - 28, 842 - 768
    wh = size((13, 15))
    cy = (bt + bb) // 2
    y = cy - wh[1] // 2 + ((bb - bt) % 2 == 0 and 0)
    if variant == 'A-after':
        gap = 6 + wh[0] + 5 - 7   # shield 6 px after the plate, title 5 px after it
        im = insert(im, tl - 2, gap, bt - 4, bb + 4, fill_from=tl - 3)
        x = br + 6
    elif variant == 'B-before':
        gap = wh[0] + 5
        im = insert(im, bl - 1, gap, bt - 4, bb + 4, fill_from=bl - 2)
        x = bl - 1 + 1
    else:  # C-badge on the plate
        x = br - wh[0] + 4
        wh = size((9, 10))
        y = bb - wh[1] + 3
    colour(im, x, y, wh, hc=(255, 255, 255) if hc else None, inactive='inactive' in state)
    return im.crop((0, 0, 420, 60))

# ---- Windows 7 strip -------------------------------------------------------
W52 = pathlib.Path('build/tabs-w52')
def strip7(chrome, variant):
    im = Image.open(W52 / f'after-{chrome}.png').convert('RGB')
    # strip top: find the app button (first saturated blue/face) row; W52 crops at 768,28 -> client ~ (20, 41)
    cx = 20 if chrome == 'basic' else 16
    cy = 41 if chrome == 'basic' else 37
    wh = size((13, 15))
    shield_cell = 21
    if variant == 'A-after':
        im = insert(im, cx + 54, shield_cell, cy + 1, cy + 31, fill_from=cx + 52)
        x = cx + 49 + 7
    elif variant == 'B-before':
        im = insert(im, cx, shield_cell, cy + 1, cy + 31, fill_from=cx + 52)
        x = cx + 4
    else:
        x = cx + 49 - wh[0] + 2
        wh = size((9, 10))
    y = cy + 18 - wh[1] // 2 if variant != 'C-badge' else cy + 31 - wh[1] - 1
    colour(im, x, y, wh)
    return im.crop((0, 0, 420, 80))

rows = []
rows.append(label(stack([label(zoom(win10('dark', 'A-left'), 2), 'W10 A (recommended): outline shield left of the ☰, non-interactive (drags the window)'),
                         label(zoom(win10('light', 'A-left'), 2), 'W10 A, light')], horizontal=True),
                  'WINDOWS 10/11 TAB ROW', h=22))
rows.append(stack([label(zoom(win10('dark', 'B-right'), 2), 'W10 B: shield between the ☰ and the tabs (the Windows 7 order)'),
                   label(zoom(win10('dark', 'C-button', 'hover'), 2), 'W10 C: a button with hover plate and tooltip')], horizontal=True))
rows.append(label(stack([label(zoom(caption7('basic', 'A-after'), 2), 'W7 caption A (recommended): shield after the ☰ plate, before the title'),
                         label(zoom(caption7('basic', 'B-before'), 2), 'W7 caption B: shield between the icon and the ☰')], horizontal=True),
                  'WINDOWS 7, STRIP HIDDEN (☰ IN THE NATIVE CAPTION)', h=22))
rows.append(stack([label(zoom(caption7('basic', 'C-badge'), 2), 'W7 caption C: a badge on the ☰ plate'),
                   label(zoom(caption7('basic', 'A-after', 'inactive'), 2), 'A inactive (shield greys like the caption glyphs)')], horizontal=True))
rows.append(stack([label(zoom(caption7('classic', 'A-after'), 2), 'A, Classic (Windows draws the shield in colour here too)'),
                   label(zoom(caption7('classic', 'A-after', hc=True), 2), 'A, High Contrast: caption-text colour, quartered')], horizontal=True))
rows.append(label(stack([label(zoom(strip7('basic', 'A-after'), 2), 'W7 strip A (recommended): shield after the ☰ button, before the tabs'),
                         label(zoom(strip7('basic', 'B-before'), 2), 'W7 strip B: shield left of the ☰ button')], horizontal=True),
                  'WINDOWS 7, STRIP VISIBLE (BASIC SHOWN; AERO AND CLASSIC SAME PLACE)', h=22))
rows.append(stack([label(zoom(strip7('basic', 'C-badge'), 2), 'W7 strip C: a badge on the ☰ button'),
                   label(zoom(strip7('classic', 'A-after'), 2), 'W7 strip A, Classic')], horizontal=True))
# glyph sheet at 96 DPI and 8x
g = Image.new('RGB', (150, 40), (240, 240, 240))
mono(g, 6, 12, size((11, 12)), (30, 30, 30))
g2 = Image.new('RGB', (40, 40), (40, 44, 52)); mono(g2, 14, 14, size((11, 12)), (220, 220, 220))
colour(g, 40, 12, size((13, 15)))
colour(g, 70, 12, size((13, 15)), inactive=True)
colour(g, 100, 12, size((13, 15)), hc=(0, 0, 0))
g.paste(g2, (110, 0))
big = stack([label(zoom(g, 6), 'Glyphs at 96 DPI, 6x: Win10 outline 11x12 (light, dark), Win7 13x15 (active, inactive, High Contrast)'),
             label(zoom(Image.new('RGB', (1, 1), (255, 255, 255)), 1), '')])
rows.append(big)
sheet = stack(rows, gap=14)
sheet.save(OUT / 'mockups.png')
print('wrote', OUT / 'mockups.png', sheet.size)
