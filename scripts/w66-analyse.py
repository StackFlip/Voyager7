#!/usr/bin/env python3
"""W66: seam measurements and overview sheets from the w66-probe captures.
  scripts/w66-analyse.py            (reads build/w66/raw/{before,after})
Writes build/w66/seams.txt, build/w66/*.png and build/w66/overview.png.
"""
import pathlib, re
from PIL import Image, ImageDraw
root = pathlib.Path('build/w66')
raw = root / 'raw'
def shots(tag, domain):
    out = {}
    path = raw / tag / f'{domain}-acceptance.txt'
    if not path.exists():
        return out, ''
    text = path.read_text(errors='replace')
    for line in text.splitlines():
        p = line.split()
        if len(p) >= 2 and p[0] == 'SHOT':
            out[p[1]] = p[2:]
    return out, text
def img(tag, domain, name):
    p = raw / tag / f'{domain}-{name}.png'
    return Image.open(p).convert('RGB') if p.exists() else None

# Windows 7: window at screen (780,40), crops from (768,28): window x = img x - 12.
OX = OY = 12
lines = []
def title_menu(text, tag):
    m = re.search(rf'TITLEMENU {tag} (-?\d+) (-?\d+) (-?\d+) (-?\d+) text=(-?\d+)', text)
    return [int(v) for v in m.groups()] if m else None
def seam(tag, chrome, state, ref_state, maximized=False):
    """Row-by-row differences against Notepad over the owned span, outside the
    ☰ and the title text (our window and Notepad share the rectangle)."""
    s, text = shots(tag, 'win7')
    a = img(tag, 'win7', f'{chrome}-{state}')
    b = img(tag, 'win7', f'{chrome}-{ref_state}')
    tm = title_menu(text, chrome)
    if a is None or b is None or tm is None:
        return None
    if maximized:
        ox, oy = 0, 0  # screen crops; window at -8/-4
        win_left = -8 if chrome == 'basic' else -4
        win_top = win_left
        bl, bt, br, bb, tl = tm
        # the ☰ and title move with the frame: shift from normal to maximized
        dx = win_left - 780
        dy = win_top - 40
    else:
        ox, oy, dx, dy = OX - 780, OY - 40, 0, 0
    bl, bt, br, bb, tl = tm
    rows = []
    # Frame and caption rows only: window top to the client top (Notepad has a
    # menu bar below it, we have the terminal).
    if maximized:
        height = next((y for y in range(a.height) if a.getpixel((500, y)) == (40, 44, 52)), a.height)
    else:
        m = re.search(rf'SHOT {chrome}-{state} \S+ \S+ \S+ (-?\d+) \S+ \S+ client \S+ (-?\d+)', text)
        height = int(m.group(2)) - int(m.group(1)) + OY if m else a.height
    for y in range(height):
        diffs = 0
        cols = 0
        for x in range(min(a.width, b.width)):
            sx = x - ox if not maximized else x
            sy = y - oy if not maximized else y
            # Skip the icons (different apps). Inside the ☰ rows skip the ☰ and
            # both titles (ours from tl, Notepad's from the icon); every other
            # row (frame top, caption above and below the ☰, the last caption
            # row) is compared across the whole span.
            if sx < bl + dx - 2 and sy < bb + dy + 3:
                continue
            if bt + dy - 1 <= sy < bb + dy + 1 and bl + dx - 2 <= sx < tl + dx + 330:
                continue
            cols += 1
            if a.getpixel((x, y)) != b.getpixel((x, y)):
                diffs += 1
        rows.append((y, diffs, cols))
    return rows

def crop_zoom(im, box, z=3):
    c = im.crop(box)
    return c.resize((c.width * z, c.height * z), Image.NEAREST)

def label(im, text, h=16):
    out = Image.new('RGB', (im.width, im.height + h), (255, 255, 255))
    out.paste(im, (0, h))
    ImageDraw.Draw(out).text((3, 2), text, fill=(0, 0, 0))
    return out

def stack(images, gap=6, bg=(255, 255, 255), horizontal=False):
    images = [i for i in images if i is not None]
    if not images:
        return None
    if horizontal:
        w = sum(i.width for i in images) + gap * (len(images) - 1)
        h = max(i.height for i in images)
    else:
        w = max(i.width for i in images)
        h = sum(i.height for i in images) + gap * (len(images) - 1)
    out = Image.new('RGB', (w, h), bg)
    p = 0
    for i in images:
        out.paste(i, (p, 0) if horizontal else (0, p))
        p += (i.width if horizontal else i.height) + gap
    return out

report = []
sheets = {}
for chrome in ['basic', 'classic']:
    states = [('rest', 'notepad'), ('inactive', 'notepad-inactive'), ('restored', 'notepad'),
              ('restored-inactive', 'notepad-inactive')]
    rows_img = []
    for state, ref in states:
        for tag in ['before', 'after']:
            r = seam(tag, chrome, state, ref)
            if r is None:
                continue
            bad = [(y - OY, d) for y, d, c in r if d]
            report.append(f'{chrome} {state:18} {tag:6} vs Notepad: rows with differences '
                          f'(window y: pixels) {bad if bad else "none"}')
        crops = []
        for tag in ['before', 'after']:
            a = img(tag, 'win7', f'{chrome}-{state}')
            if a is not None:
                crops.append(label(crop_zoom(a, (0, 8, 360, 52)), f'{chrome} {state} {tag}'))
        n = img('after', 'win7', f'{chrome}-{ref}')
        if n is not None:
            crops.append(label(crop_zoom(n, (0, 8, 360, 52)), f'{chrome} {ref} (native reference)'))
        rows_img.append(stack(crops))
    for state, ref in [('max', 'notepad-max'), ('max-inactive', 'notepad-max-inactive')]:
        crops = []
        for tag in ['before', 'after']:
            a = img(tag, 'win7', f'{chrome}-{state}')
            n = img(tag, 'win7', f'{chrome}-{ref}')
            if a is not None and n is not None:
                # the caption right of the titles, frame and caption rows only
                diffs = []
                top = next((y for y in range(a.height) if a.getpixel((500, y)) == (40, 44, 52)), a.height)
                for y in range(top):
                    d = sum(1 for x in range(400, 1000) if a.getpixel((x, y)) != n.getpixel((x, y)))
                    if d:
                        diffs.append((y, d))
                report.append(f'{chrome} {state:18} {tag:6} vs Notepad maximized (x 400..999): '
                              f'{diffs if diffs else "none"}')
                crops.append(label(crop_zoom(a, (0, 0, 360, 40)), f'{chrome} {state} {tag}'))
        n = img('after', 'win7', f'{chrome}-{ref}')
        if n is not None:
            crops.append(label(crop_zoom(n, (0, 0, 360, 40)), f'{chrome} {ref} (native)'))
        rows_img.append(stack(crops))
    sheet = stack(rows_img, gap=14)
    if sheet:
        sheet.save(root / f'win7-{chrome}-seam.png')
        sheets[chrome] = sheet
    # ☰ states before/after
    st = []
    for tag in ['before', 'after']:
        row = []
        for state in ['rest', 'hover', 'pressed', 'focus', 'inactive', 'inactive-hover']:
            a = img(tag, 'win7', f'{chrome}-{state}')
            if a is not None:
                row.append(label(crop_zoom(a, (0, 10, 180, 46), 3), f'{tag} {state}'))
        st.append(stack(row, horizontal=True))
    s = stack(st, gap=10)
    if s:
        s.save(root / f'win7-{chrome}-states.png')
        sheets[chrome + '-states'] = s

# Windows 10: window at (780,40); crops from (768,28).
w10 = []
for theme in ['dark', 'light']:
    for group in [['top-rest', 'top-alt', 'top-alt-menu-esc', 'top-click-menu', 'top-shiftf10'],
                  ['plus-rest', 'plus-hover', 'plus-2tabs', 'menu-hover', 'menu-pressed', 'menu-focus']]:
        for tag in ['before', 'after']:
            row = []
            for name in group:
                a = img(tag, 'win10', f'{theme}-{name}')
                if a is not None:
                    row.append(label(crop_zoom(a, (8, 8, 330, 52), 2), f'{tag} {theme} {name}'))
            w10.append(stack(row, horizontal=True))
    for tag in ['before', 'after']:
        s, text = shots(tag, 'win10')
        for line in text.splitlines():
            if line.startswith('EDGE ') and theme in line:
                report.append(f'win10 {tag}: {line}')
s10 = stack(w10, gap=8)
if s10:
    s10.save(root / 'win10.png')
# press frames for "+"
for theme in ['dark', 'light']:
    a = img('after', 'win10', f'{theme}-plus-press-frames')
    if a is not None:
        a.save(root / f'win10-{theme}-plus-press-frames.png')
(root / 'seams.txt').write_text('\n'.join(report) + '\n')
parts = [sheets.get('basic-states'), sheets.get('classic-states'), sheets.get('basic'), sheets.get('classic'), s10]
ov = stack([p for p in parts if p is not None], gap=24)
if ov:
    if ov.width > 3000:
        ov = ov.resize((3000, int(ov.height * 3000 / ov.width)))
    ov.save(root / 'overview.png')
print('\n'.join(report))

# Burst frames: count frames where the ☰ plate is missing from its place (the
# native caption or title shows there instead) and frames where the hidden
# strip shows in the client band right of the menu.
def bursts(tag):
    out = []
    s, text = shots(tag, 'win7')
    for chrome in ['basic', 'classic']:
        tm = title_menu(text, chrome)
        if tm is None:
            continue
        bl, bt, br, bb, tl = [v - (780 if i % 2 == 0 else 40) for i, v in enumerate(tm)]
        client = 30 if chrome == 'basic' else 23
        for name, height in [('activation-frames', 40), ('flash-fresh', 96), ('flash-after-tabs', 96)]:
            sheet = img(tag, 'win7', f'{chrome}-{name}')
            if sheet is None:
                continue
            n = sheet.height // height
            missing = strip = 0
            first = None
            for i in range(n):
                f = sheet.crop((0, i * height, 420, (i + 1) * height))
                px = [f.getpixel((x, y)) for x in range(bl + 3, br - 3) for y in range(bt + 2, bb - 2)]
                if chrome == 'basic':
                    plate = sum(1 for r, g, b in px if b - r > 75)
                else:
                    plate = sum(1 for r, g, b in px if min(r, g, b) > 170 or max(r, g, b) < 40)
                if plate < len(px) * 0.4:
                    missing += 1
                if height == 96:
                    band = [f.getpixel((x, y)) for x in range(360, 420) for y in range(client + 2, client + 24)]
                    if first is None:
                        first = band
                    elif sum(1 for a, b in zip(first, band) if a != b) > 60:
                        strip += 1
            out.append(f'{tag} {chrome} {name}: {n} distinct frames, ☰ missing in {missing}'
                       + (f', strip pixels in {strip}' if height == 96 else ''))
    return out
blines = bursts('before') + bursts('after')
with open(root / 'seams.txt', 'a') as fh:
    fh.write('\n'.join(blines) + '\n')
print('\n'.join(blines))

# Focused zooms: the Windows 7 caption bottom across the old span end (the
# owner's "cut off" rows), the Windows 10 top edge after Alt, and the "+".
def zoom(tag, domain, name, box, z):
    a = img(tag, domain, name)
    return None if a is None else label(crop_zoom(a, box, z), f'{tag} {name}')
focus = []
for chrome, rows in [('basic', (28 + 22, 28 + 34)), ('classic', (28 + 16, 28 + 26))]:
    # window x 280..340 spans the old end of the painted span (x≈305)
    box = (12 + 270, rows[0] - 28 + 12 + 0, 12 + 350, rows[1] - 28 + 12)
    for state in ['inactive', 'rest']:
        focus.append(stack([zoom('before', 'win7', f'{chrome}-{state}', box, 8),
                            zoom('after', 'win7', f'{chrome}-{state}', box, 8),
                            zoom('after', 'win7', f'{chrome}-notepad' + ('-inactive' if state == 'inactive' else ''), box, 8)],
                           horizontal=True))
for theme in ['dark', 'light']:
    box = (12 - 4, 12 - 3, 12 + 70, 12 + 6)
    focus.append(stack([zoom('before', 'win10', f'{theme}-top-rest', box, 8),
                        zoom('before', 'win10', f'{theme}-top-alt-menu-esc', box, 8),
                        zoom('after', 'win10', f'{theme}-top-alt-menu-esc', box, 8)], horizontal=True))
    box = (12 + 225, 12, 12 + 285, 12 + 34)
    focus.append(stack([zoom('before', 'win10', f'{theme}-plus-hover', box, 5),
                        zoom('after', 'win10', f'{theme}-plus-rest', box, 5),
                        zoom('after', 'win10', f'{theme}-plus-hover', box, 5)], horizontal=True))
    fr = img('after', 'win10', f'{theme}-plus-press-frames')
    if fr is not None:
        frames = [label(crop_zoom(fr.crop((0, i * 40, 420, i * 40 + 40)), (225, 0, 285, 34), 5), f'after {theme} + press frame {i}')
                  for i in range(fr.height // 40)]
        focus.append(stack(frames, horizontal=True))
fs = stack(focus, gap=10)
if fs:
    fs.save(root / 'focus.png')
parts = [sheets.get('basic-states'), sheets.get('classic-states'), fs, sheets.get('basic'), sheets.get('classic'), s10]
ov = stack([p for p in parts if p is not None], gap=24)
if ov:
    if ov.width > 3000:
        ov = ov.resize((3000, int(ov.height * 3000 / ov.width)))
    ov.save(root / 'overview.png')
