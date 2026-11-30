#!/usr/bin/env python3
"""W71 mockups: owner feedback on the W70 shield (docs/history/w71-2026-11-09.txt).
  scripts/w71-mockups.py        -> build/w71/mockups.png
Windows 7: the icon-to-☰ gap options (4, 6, 8 px) against today (1 px), drawn by
moving columns of the real W70 elevated captures (build/w70/raw). Windows 10/11:
(c) the shield and "Administrator" label, collapsing to (a) the shield alone,
composited over real W71 normal-window captures (build/w71/raw/win10-normal) with
the geometry of v7_core::caption::status and status_rows and the shield raster of
v7_core::shield. W70's mockup placed the shield on the tab centre (y=18), the same
error as the code; this one uses the caption buttons' centre and the optical drop.
3x crops: the right end before (W70 build) and after (W71 build), live captures.
"""
import importlib.util
import pathlib
import re
from PIL import Image, ImageDraw, ImageFont

spec = importlib.util.spec_from_file_location('w70', 'scripts/w70-mockups.py')
w70 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(w70)
shield, outline, colour, zoom, stack, blend = w70.shield, w70.outline, w70.colour, w70.zoom, w70.stack, w70.blend
insert, remove = w70.insert, w70.remove

OUT = pathlib.Path('build/w71')
OUT.mkdir(parents=True, exist_ok=True)
FONT = pathlib.Path.home() / '.fonts/Windows_Fonts/segoeui.ttf'
LABEL = '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'


def label(im, text, h=18, bold=False):
    out = Image.new('RGB', (im.width, im.height + h), (255, 255, 255))
    out.paste(im, (0, h))
    font = ImageFont.truetype(LABEL.replace('Sans.ttf', 'Sans-Bold.ttf') if bold else LABEL, 12)
    ImageDraw.Draw(out).text((4, 2), text, fill=(0, 0, 0), font=font)
    return out


# ---- Windows 7 ---------------------------------------------------------------
# W70 captures, crop origin = window - 12. From the W70 TITLEMENU lines and the
# pixels: `box` is where the icon's artwork ends (exclusive).
# Basic: title bar left 36, icon art 22..37, plate 39..69, shield 79..92, title 97.
# Classic: title bar left 34, icon art 18..33, plate 37..67, shield 77..90, title 95.
W7 = {'basic': dict(box=38, plate=39, end=69, client=42, today=1, native=4),
      'classic': dict(box=34, plate=37, end=67, client=35, today=3, native=2)}
RAW70 = pathlib.Path('build/w70/raw')


def hidden(chrome, icon_gap, kind='elevated', state='rest'):
    """Strip hidden: icon, icon_gap, plate, 6 px, shield, 5 px, title."""
    g = W7[chrome]
    im = Image.open(RAW70 / f'win7-{kind}/win7-{chrome}-{kind}-{state}.png').convert('RGB')
    fill = g['end'] + 3  # a caption column inside today's 10 px gap
    if kind == 'elevated':
        im = remove(im, g['end'], 4, 14, g['client'] - 1, fill_from=fill)  # 10 -> 6
    if icon_gap is not None:
        im = insert(im, g['box'], icon_gap - (g['plate'] - g['box']), 14, g['client'] - 1, fill_from=fill)
    return im.crop((0, 0, 300, g['client'] + 26))


def shown(chrome, gap):
    """Strip visible: icon, gap, shield, 5 px, title. W70 put the shield 10 px
    after the Basic icon box (title bar + 2), so after the art: Basic 10, Classic 12."""
    g = W7[chrome]
    im = Image.open(RAW70 / f'win7-elevated/win7-{chrome}-elevated-strip.png').convert('RGB')
    today = (g['plate'] - 3 + 2 + 10) - g['box']
    if gap is not None and gap != today:
        im = remove(im, g['box'], today - gap, 14, g['client'] - 1, fill_from=g['box'] + 4)
    return im.crop((0, 0, 300, g['client'] + 34))


def win7_sheet():
    rows = []
    for chrome in ['basic', 'classic']:
        g = W7[chrome]
        rows.append(label(stack([
            label(zoom(hidden(chrome, None, state='rest'), 3).crop((0, 0, 480, 3 * (g['client'] + 26))), f"today: {g['today']} px (plate 6 px to shield)"),
            label(zoom(hidden(chrome, 4), 3).crop((0, 0, 480, 3 * (W7[chrome]['client'] + 26))), f"4 px (native icon-to-title here: {g['native']} px)"),
            label(zoom(hidden(chrome, 6), 3).crop((0, 0, 480, 3 * (W7[chrome]['client'] + 26))), '6 px CHOSEN: same as ☰ to shield', bold=True),
            label(zoom(hidden(chrome, 8), 3).crop((0, 0, 480, 3 * (W7[chrome]['client'] + 26))), '8 px'),
        ], horizontal=True, gap=10), f'{chrome.title()}, strip hidden, elevated: icon art → ☰ gap (3x)'))
    rows.append(label(stack([
        label(zoom(hidden('basic', None, 'normal'), 2).crop((0, 0, 560, 2 * 68)), 'normal window, today: 1 px'),
        label(zoom(hidden('basic', 6, 'normal'), 2).crop((0, 0, 560, 2 * 68)), 'normal window, W71: 6 px (title follows, 7 px after the ☰)', bold=True),
    ], horizontal=True, gap=10), 'Basic, strip hidden, not elevated (2x)'))
    for chrome in ['basic', 'classic']:
        rows.append(label(stack([
            label(zoom(shown(chrome, None), 2).crop((0, 0, 560, 2 * (W7[chrome]['client'] + 34))), f"W70: shield {(W7[chrome]['plate'] + 9) - W7[chrome]['box']} px after the icon art"),
            label(zoom(shown(chrome, 6), 2).crop((0, 0, 560, 2 * (W7[chrome]['client'] + 34))), 'W71: 6 px, where the ☰ plate begins when the strip hides', bold=True),
        ], horizontal=True, gap=10), f'{chrome.title()}, strip shown, elevated: icon → shield (2x)'))
    return label(stack(rows, gap=10), 'WINDOWS 7 CAPTION: one 6 px beat between the icon, the ☰ plate and the shield', h=22, bold=True)


# ---- Windows 10/11 -----------------------------------------------------------
RAW71 = pathlib.Path('build/w71/raw')
FLAT = (11, 12)


def status(width, button, label_w, plus):
    """v7_core::caption::status at 96 DPI."""
    left, right = width - button * 3 - 36, width - button * 3
    alone = left + (right - left - FLAT[0]) // 2
    paired = alone + FLAT[0] - label_w - 6 - FLAT[0]
    if plus is not None and plus + 36 <= paired and paired >= button and label_w > 0:
        return paired, paired + FLAT[0] + 6
    return alone, None


def shot(theme, state):
    acc = (RAW71 / 'win10-normal/win10-acceptance.txt').read_text()
    m = re.search(rf'SHOT {theme}-normal-{state} (-?\d+) (-?\d+) \S+ \S+ \S+ \S+ client (-?\d+) (-?\d+)', acc)
    ox, oy = int(m[3]) - int(m[1]), int(m[4]) - int(m[2])
    w = re.search(rf'STATUS {theme}-normal 1tab .* width=(\d+)', acc)
    im = Image.open(RAW71 / f'win10-normal/win10-{theme}-normal-{state}.png').convert('RGB')
    return im, ox, oy, int(w[1])


PLUS = {'1tab': 265, '2tabs': 462, '3tabs': None, '8tabs': None}


def win10(theme, state, mode='w71'):
    im, cx, cy, width = shot(theme, state)
    bg = im.getpixel((cx + 300 if state == '1tab' else cx + 640, cy + 20))
    fg = max((im.getpixel((cx + 20, cy + y)) for y in range(8, 28)),
             key=lambda p: sum(abs(p[i] - bg[i]) for i in range(3)))
    font = ImageFont.truetype(str(FONT), 12)
    lw = round(ImageDraw.Draw(im).textlength('Administrator', font=font))
    if mode == 'w70':
        x, lx, top = width - 123 - 36 + 12, None, 18 + 1 - 6
    else:
        x, lx = status(width, 41, lw, PLUS[state])
        top = 11
    outline(im, cx + x, cy + top, FLAT, fg)
    if lx is not None:
        sec = tuple((3 * fg[i] + bg[i] + 2) // 4 for i in range(3))
        ImageDraw.Draw(im).text((cx + lx, cy + 20), 'Administrator', fill=sec, font=font, anchor='ls')
    return im.crop((0, 0, min(im.width, cx + width + 20), cy + 38))


def win10_sheet():
    rows = []
    for theme in ['dark', 'light']:
        rows.append(label(stack([
            label(win10(theme, '1tab'), '1 tab: (c) shield + "Administrator"'),
            label(win10(theme, '2tabs'), '2 tabs: (c), the "+" plate is still 99 px clear'),
            label(win10(theme, '3tabs'), '3 tabs: the row fills to its margin, (a) shield alone'),
            label(win10(theme, '8tabs'), 'many tabs (scrolling): (a)'),
        ], gap=4), f'{theme}: the ☰, tabs and "+" are the normal window\'s, pixel for pixel'))
    # 3x crops of the right end: W70 (shield on the tab centre) and W71.
    crops = []
    for theme in ['dark', 'light']:
        for mode in ['w70', 'w71']:
            im = win10(theme, '1tab' if mode == 'w71' else '3tabs', mode)
            _, cx, cy, width = shot(theme, '1tab')
            box = (cx + width - 123 - 110, cy, cx + width - 40, cy + 32)
            z = zoom(im.crop(box), 3)
            d = ImageDraw.Draw(z)
            for y, c in [(16, (255, 0, 160))]:
                d.line([(0, y * 3), (z.width, y * 3)], fill=c, width=1)
            crops.append(label(z, f'{theme} {"W70 mockup and code: box rows 13-24" if mode == "w70" else "W71: rows 11-22, label baseline 20"}'))
    rows.append(label(stack(crops, horizontal=True, gap=8), '3x, magenta = the caption buttons\' glyph centre (y=16)'))
    return label(stack(rows, gap=10), 'WINDOWS 10/11 TAB ROW: (c) while the tabs leave room, then (a); composited over W71 normal captures', h=22, bold=True)


if __name__ == '__main__':
    parts = [win10_sheet(), win7_sheet()]
    sheet = stack(parts, gap=24)
    sheet.save(OUT / 'mockups.png')
    print('wrote', OUT / 'mockups.png', sheet.size)
