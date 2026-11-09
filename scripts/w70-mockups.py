#!/usr/bin/env python3
"""W70: administrator shield placement mockups over real W68 captures.
  scripts/w70-mockups.py        -> build/w70/mockups.png
The shield raster mirrors v7_core::shield (same shape, 4x4 supersampling), so
the mockups show the pixels the Rust code draws at 96 DPI. Base images are the
35fca85 (W68) captures in build/w68/raw: normal windows for Windows 10, and the
elevated Windows 7 windows (caption and strip) with the W68 shield moved.
"""
import math
import pathlib
from PIL import Image, ImageDraw, ImageFont

OUT = pathlib.Path('build/w70')
OUT.mkdir(parents=True, exist_ok=True)
RAW = pathlib.Path('build/w68/raw')
FONT = pathlib.Path.home() / '.fonts/Windows_Fonts/segoeui.ttf'
LABEL = '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'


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


def shield(w, h, s=1):
    rise = max(1.0, h / 8)
    out = {}
    for py in range(h):
        for px in range(w):
            o, q = 0, [0, 0, 0, 0]
            for sy in range(4):
                for sx in range(4):
                    x, y = px + (sx + 0.5) / 4, py + (sy + 0.5) / 4
                    if not inside(x, y, 0, 0, w, h, rise):
                        continue
                    if inside(x, y, s, s, w - s, h - s * 1.6, rise):
                        q[(x >= w // 2) + 2 * (y >= h // 2)] += 1
                    else:
                        o += 1
            if o or any(q):
                out[(px, py)] = (o / 16, [v / 16 for v in q])
    return out


def blend(im, x, y, color, a):
    if a <= 0 or not (0 <= x < im.width and 0 <= y < im.height):
        return
    a = min(a, 1.0)
    u = im.getpixel((x, y))
    im.putpixel((x, y), tuple(round(u[i] + (color[i] - u[i]) * a) for i in range(3)))


def outline(im, x0, y0, wh, color):
    for (px, py), (o, q) in shield(*wh).items():
        blend(im, x0 + px, y0 + py, color, o)


def solid(im, x0, y0, wh, color):
    for (px, py), (o, q) in shield(*wh).items():
        blend(im, x0 + px, y0 + py, color, o + sum(q))


BLUE = ((96, 156, 232), (24, 76, 170))
GOLD = ((255, 230, 120), (226, 162, 20))
EDGE = (40, 52, 84)


def colour(im, x0, y0, wh):
    w, h = wh
    for (px, py), (o, q) in shield(w, h).items():
        t = py / max(1, h - 1)
        mix = lambda c: tuple(c[0][i] + (c[1][i] - c[0][i]) * t for i in range(3))
        g = max(0.0, 0.38 * (1 - py / (h * 0.45)))
        fills = [mix(BLUE), mix(GOLD), mix(GOLD), mix(BLUE)]
        fills = [tuple((c[i] + (255 - c[i]) * g) for i in range(3)) for c in fills]
        alpha = min(1.0, o + sum(q))
        if alpha <= 0:
            continue
        rgb = [sum(fills[k][i] * q[k] for k in range(4)) + EDGE[i] * o for i in range(3)]
        blend(im, x0 + px, y0 + py, tuple(round(v / alpha) for v in rgb), alpha)


# ---- sheet helpers ---------------------------------------------------------
def zoom(im, z=2):
    return im.resize((im.width * z, im.height * z), Image.NEAREST)


def label(im, text, h=18, bg=(255, 255, 255), bold=False):
    out = Image.new('RGB', (im.width, im.height + h), bg)
    out.paste(im, (0, h))
    font = ImageFont.truetype(LABEL, 12)
    ImageDraw.Draw(out).text((4, 2), text, fill=(0, 0, 0), font=font)
    return out


def stack(images, gap=8, horizontal=False, bg=(255, 255, 255)):
    images = [i for i in images if i is not None]
    if horizontal:
        w, h = sum(i.width for i in images) + gap * (len(images) - 1), max(i.height for i in images)
    else:
        w, h = max(i.width for i in images), sum(i.height for i in images) + gap * (len(images) - 1)
    out = Image.new('RGB', (w, h), bg)
    p = 0
    for i in images:
        out.paste(i, (p, 0) if horizontal else (0, p))
        p += (i.width if horizontal else i.height) + gap
    return out


def insert(im, x, width, y0, y1, fill_from):
    """Open `width` columns at x between rows y0..y1, filled from column fill_from."""
    out = im.copy()
    out.paste(im.crop((x, y0, im.width - width, y1)), (x + width, y0))
    col = im.crop((fill_from, y0, fill_from + 1, y1))
    for i in range(width):
        out.paste(col, (x + i, y0))
    return out


def remove(im, x, width, y0, y1, fill_from):
    """Close `width` columns at x (the right part moves left)."""
    out = im.copy()
    out.paste(im.crop((x + width, y0, im.width, y1)), (x, y0))
    col = im.crop((fill_from, y0, fill_from + 1, y1))
    for i in range(width):
        out.paste(col, (im.width - width + i, y0))
    return out


# ---- Windows 10 ------------------------------------------------------------
# Crops are 768,28 based; the client origin is (20, 12); client width 784 at
# 96 DPI: ☰ cell 0..41, caption buttons from 661 (3 x 41), the drag margin the
# tab row always leaves (3 x 12 = 36 px) is 625..661.
CX, CY = 20, 12
SHIELD_FLAT = (11, 12)


def win10(theme, variant, state='2tabs'):
    im = Image.open(RAW / f'win10-final-normal/win10-{theme}-normal-{state}.png').convert('RGB')
    bg = im.getpixel((CX + 3, CY + 3))
    # A ☰ bar pixel (the tab text colour): the most distinct pixel of its column.
    fg = max((im.getpixel((CX + 20, CY + y)) for y in range(8, 28)),
             key=lambda p: sum(abs(p[i] - bg[i]) for i in range(3)))
    wh = SHIELD_FLAT
    y0 = CY + 18 + 1 - (wh[1] + 1) // 2
    if variant == 'w68':
        im = insert(im, CX, 28, CY, CY + 32, fill_from=CX + 3)
        outline(im, CX + (28 - wh[0] + 1) // 2, y0, wh, fg)
    elif variant == 'a':
        slot = 625
        outline(im, CX + slot + (36 - wh[0]) // 2, y0, wh, fg)
    elif variant == 'b':
        # A filled 7 x 8 badge on the ☰'s bottom right, knocked out of the bars
        # by a 1 px ring in the row background.
        bw = (7, 8)
        bx, by = CX + 24, CY + 19
        ring = shield(bw[0] + 2, bw[1] + 2)
        for (px, py), (o, q) in ring.items():
            blend(im, bx - 1 + px, by - 1 + py, bg, o + sum(q))
        solid(im, bx, by, bw, fg)
    elif variant == 'c':
        font = ImageFont.truetype(str(FONT), 12)
        text = 'Administrator'
        tw = round(ImageDraw.Draw(im).textlength(text, font=font))
        right = CX + 661 - 12
        tx = right - tw
        ImageDraw.Draw(im).text((tx, CY + 9), text, fill=fg, font=font)
        outline(im, tx - 6 - wh[0], y0, wh, fg)
    elif variant == 'd':
        # After the "+": find the "+" glyph (rightmost lit column left of 600).
        cols = [x for x in range(CX + 41, CX + 600)
                if abs(sum(im.getpixel((x, CY + 18))) - sum(bg)) > 120]
        plus = max(cols) if cols else CX + 100
        outline(im, plus + 16, y0, wh, fg)
    return im.crop((0, 0, 824, 50))


def win10_sheet():
    rows = []
    names = {
        'w68': 'today (W68): left of the ☰, the ☰ and tabs move 28 px',
        'a': '(a) RECOMMENDED: right end, in the drag margin before the caption buttons',
        'b': '(b) badge on the ☰ (UAC overlay style)',
        'c': '(c) shield + "Administrator" label at the right end',
        'd': '(d) after the "+" (moves with the tabs)',
    }
    for v in ['w68', 'a', 'b', 'c', 'd']:
        pair = []
        for theme in ['dark', 'light']:
            pair.append(stack([win10(theme, v, 'rest'), win10(theme, v, '2tabs')], gap=2))
        rows.append(label(stack(pair, horizontal=True, gap=10), names[v]))
    # 2x zooms of the left and right ends for (a) and (b)
    zooms = []
    for v, box in [('a', (560, 0, 824, 50)), ('b', (0, 0, 160, 50))]:
        for theme in ['dark', 'light']:
            zooms.append(zoom(win10(theme, v).crop(box), 3))
    rows.append(label(stack(zooms, horizontal=True, gap=10), '3x: (a) right end, dark and light; (b) the ☰ badge, dark and light'))
    return label(stack(rows, gap=10), 'WINDOWS 10/11 TAB ROW (1 tab and 2 tabs per theme; the ☰ and first tab never move in a, b, c)', h=22)


# ---- Windows 7 -------------------------------------------------------------
# Crops are 768,28 based. Title bar left (rcTitleBar): Basic 36, Classic 34.
# W68 strip-hidden: plate 39..69 (Basic) / 37..67 (Classic), shield 6 px after,
# title 5 px after the shield.
W7 = {
    'basic': dict(bar=36, plate=69, shield=75, top=23, title=93, client=42, ink=42, fill=300),
    'classic': dict(bar=34, plate=67, shield=73, top=18, title=91, client=35, ink=36, fill=None),
}
SHIELD_W7 = (13, 15)


def caption_hidden(chrome, gap, state='rest'):
    g = W7[chrome]
    im = Image.open(RAW / f'win7-final-elevated/win7-{chrome}-elevated-{state}.png').convert('RGB')
    if gap > 6:
        im = insert(im, g['plate'] + 2, gap - 6, 14, g['client'] - 1, fill_from=g['plate'] + 3)
    return im.crop((0, 0, 330, g['client'] + 30))


def clear_title(im, chrome, x0, x1, y0, y1):
    """Repaint the caption background over x0..x1 (Basic: flat columns;
    Classic: the horizontal gradient, fitted per row)."""
    g = W7[chrome]
    for y in range(y0, y1):
        if g['fill'] is not None:
            c = im.getpixel((g['fill'], y))
            for x in range(x0, x1):
                im.putpixel((x, y), c)
        else:
            a, b = im.getpixel((300, y)), im.getpixel((500, y))
            for x in range(x0, x1):
                t = (x - 300) / 200
                im.putpixel((x, y), tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3)))


def caption_visible(chrome, gap):
    """Strip visible: the caption reads icon, shield, title; the strip has no shield."""
    g = W7[chrome]
    el = Image.open(RAW / f'win7-final-elevated/win7-{chrome}-elevated-strip.png').convert('RGB')
    nm = Image.open(RAW / f'win7-normal/win7-{chrome}-normal-strip.png').convert('RGB')
    im = nm.copy()
    cap_rows = (0, 0, im.width, g['client'])
    im.paste(el.crop(cap_rows), (0, 0))
    title = el.crop((g['ink'], 14, g['ink'] + 170, g['client'] - 1))
    clear_title(im, chrome, g['bar'] + 2, g['bar'] + 260, 14, g['client'] - 1)
    if gap is None:  # where the native title began
        sx = g['ink']
    else:
        sx = g['bar'] + 2 + gap  # gap after the icon box (it ends 2 px into the bar)
    colour(im, sx, g['top'] - (0 if chrome == 'basic' else 0), SHIELD_W7)
    im.paste(title, (sx + SHIELD_W7[0] + 5, 14))
    return im.crop((0, 0, 330, g['client'] + 30))


def win7_sheet():
    rows = []
    for chrome in ['basic', 'classic']:
        rows.append(label(stack([
            label(zoom(caption_hidden(chrome, 6)), 'today: 6 px'),
            label(zoom(caption_hidden(chrome, 10)), 'S1: 10 px (chosen)'),
            label(zoom(caption_hidden(chrome, 14)), 'S2: 14 px'),
        ], horizontal=True, gap=10), f'{chrome.title()}, strip hidden: ☰ plate to shield'))
    for chrome in ['basic', 'classic']:
        rows.append(label(stack([
            label(zoom(caption_visible(chrome, None)), 'V1: shield where the native title began'),
            label(zoom(caption_visible(chrome, 10)), 'V2 (chosen): 10 px after the icon, as after the plate'),
            label(zoom(caption_visible(chrome, 14)), 'V3: shield 14 px after the icon'),
        ], horizontal=True, gap=10), f'{chrome.title()}, strip visible: icon, shield, title in the caption; no shield in the strip'))
    return label(stack(rows, gap=10), 'WINDOWS 7 CAPTION (2x)', h=22)


if __name__ == '__main__':
    sheet = stack([win10_sheet(), win7_sheet()], gap=24)
    sheet.save(OUT / 'mockups.png')
    print('wrote', OUT / 'mockups.png', sheet.size)
