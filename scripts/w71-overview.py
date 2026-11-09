#!/usr/bin/env python3
"""W71: overview of the live guest captures of the W71 build -> build/w71/overview.png.
  scripts/w71-overview.py
Windows 10 (dark, light): the W71 probe (build/w71/raw/win10-{elevated,normal}),
1, 2, 3 and 8 tabs, inactive, maximized, narrow (560 and 500 px), the frame bursts
while the 3rd tab opens and closes. Windows 7 (Basic, Classic, High Contrast): the
W70 probe run on the W71 build (build/w71/raw/w70/win7-*). 3x zooms of the right end
and of the Windows 7 caption, before (W70 build, build/w70/raw) and after, with the
caption buttons' glyph centre (y=16) in magenta.
"""
import pathlib
import re
from PIL import Image, ImageDraw, ImageFont

R71 = pathlib.Path('build/w71/raw')
R70 = pathlib.Path('build/w70/raw')
OUT = pathlib.Path('build/w71')
FONT = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 12)
BOLD = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 12)


def img(path):
    return Image.open(path).convert('RGB') if path.exists() else None


def label(im, text, h=17, bold=False):
    if im is None:
        return None
    out = Image.new('RGB', (im.width, im.height + h), (255, 255, 255))
    out.paste(im, (0, h))
    ImageDraw.Draw(out).text((3, 1), text, fill=(0, 0, 0), font=BOLD if bold else FONT)
    return out


def stack(images, gap=6, horizontal=False):
    images = [i for i in images if i is not None]
    if not images:
        return None
    if horizontal:
        w, h = sum(i.width for i in images) + gap * (len(images) - 1), max(i.height for i in images)
    else:
        w, h = max(i.width for i in images), sum(i.height for i in images) + gap * (len(images) - 1)
    out = Image.new('RGB', (w, h), (255, 255, 255))
    p = 0
    for i in images:
        out.paste(i, (p, 0) if horizontal else (0, p))
        p += (i.width if horizontal else i.height) + gap
    return out


def z3(im, box, line=None):
    c = im.crop(box)
    c = c.resize((c.width * 3, c.height * 3), Image.NEAREST)
    if line is not None:
        ImageDraw.Draw(c).line([(0, line * 3), (c.width, line * 3)], fill=(255, 0, 160))
    return c


def zooms():
    w10 = []
    for theme in ['dark', 'light']:
        # Client origin (20, 12) in both runs; status region before the buttons.
        before = img(R70 / f'win10-elevated/win10-{theme}-elevated-rest.png')
        after = img(R71 / f'win10-elevated/win10-{theme}-elevated-1tab.png')
        if after is not None and after.getpixel((320, 32)) == (255, 255, 255):
            after = img(R71 / f'w70/win10-elevated/win10-{theme}-elevated-rest.png')  # blank first shot
        full = img(R71 / f'win10-elevated/win10-{theme}-elevated-3tabs.png')
        for name, im in [('W70 build', before), ('W71, 1 tab (c)', after), ('W71, 3 tabs (a)', full)]:
            if im is not None:
                w10.append(label(z3(im, (20 + 520, 12, 20 + 784, 12 + 32), 16), f'{theme} {name}'))
    w7 = []
    for chrome, top in [('basic', 14), ('classic', 12)]:
        for kind, state, run in [('W70', 'rest', R70 / 'win7-elevated'), ('W71', 'rest', R71 / 'w70/win7-elevated'),
                                 ('W70', 'strip', R70 / 'win7-elevated'), ('W71', 'strip', R71 / 'w70/win7-elevated')]:
            im = img(run / f'win7-{chrome}-elevated-{state}.png')
            if im is not None:
                w7.append(label(z3(im, (14, top, 170, top + 28)), f'{chrome} {"strip hidden" if state == "rest" else "strip shown"}, {kind}'))
        im = img(R71 / f'w70/win7-normal/win7-{chrome}-normal-rest.png')
        if im is not None:
            w7.append(label(z3(im, (14, top, 170, top + 28)), f'{chrome} not elevated, W71'))
    return label(stack([stack(w10[:3], gap=8, horizontal=True), stack(w10[3:], gap=8, horizontal=True),
                        stack(w7[:5], gap=8, horizontal=True), stack(w7[5:], gap=8, horizontal=True)], gap=6),
                 '3x at 96 DPI (magenta: the caption buttons\' glyph centre, y=16)', h=20, bold=True)


def win10(theme):
    rows = []
    for kind in ['elevated', 'normal']:
        run = R71 / f'win10-{kind}'
        cells = []
        for state in ['1tab', '2tabs', '3tabs', '8tabs', '1tab-inactive', '3tabs-inactive']:
            im = img(run / f'win10-{theme}-{kind}-{state}.png')
            if state == '1tab' and im is not None and im.getpixel((320, 32)) == (255, 255, 255):
                # Blank first shot (docs §4): the W70 probe's 1-tab shot of the same binary.
                im = img(R71 / f'w70/win10-{kind}/win10-{theme}-{kind}-rest.png')
            if im is not None:
                cells.append(label(im.crop((0, 0, 824, 50)), f'{kind} {state}'))
        for state in ['narrow560', 'narrow500']:
            im = img(run / f'win10-{theme}-{kind}-{state}.png')
            if im is not None:
                cells.append(label(im.crop((0, 0, min(im.width, 600), 50)), f'{kind} {state[6:]} px wide, 1 tab'))
        im = img(run / f'win10-{theme}-{kind}-1tab-max.png')
        if im is not None:
            w = im.width
            cells.append(label(stack([im.crop((0, 0, 400, 36)), im.crop((w - 420, 0, w, 36))], gap=10, horizontal=True),
                               f'{kind} maximized, 1 tab (left and right ends of the screen)'))
        rows.append(stack(cells, gap=3))
        if kind == 'elevated':
            bursts = []
            for name in ['add3', 'close3']:
                b = img(run / f'win10-{theme}-elevated-{name}-burst.png')
                if b is not None:
                    bursts.append(label(b, f'every distinct frame, {"3rd tab opening" if name == "add3" else "3rd tab closing"}'))
            rows.append(stack(bursts, gap=10, horizontal=True))
    return label(stack(rows, gap=4), f'WINDOWS 10, {theme.upper()} (W71 build): elevated, then normal', h=20, bold=True)


def win7(chrome):
    rows = []
    for kind in ['elevated', 'normal']:
        run = R71 / f'w70/win7-{kind}'
        cells = []
        for state in ['rest', 'inactive', 'hover', 'pressed', 'strip', 'strip-inactive', 'max', 'strip-max']:
            im = img(run / f'win7-{chrome}-{kind}-{state}.png')
            if im is not None:
                h = 60 if 'max' in state else 82
                cells.append(label(im.crop((0, 0, 420, h)), state))
        if cells:
            rows.append(label(stack([stack(cells[:4], gap=8, horizontal=True), stack(cells[4:], gap=8, horizontal=True)], gap=4), kind))
    return label(stack(rows, gap=4), f'WINDOWS 7 {chrome.upper()} (W71 build): icon, 6 px, ☰, 6 px, shield', h=20, bold=True)


sheet = stack([zooms(), win10('dark'), win10('light')] + [win7(c) for c in ['basic', 'classic', 'hc']], gap=18)
sheet.save(OUT / 'overview.png')
print('wrote', OUT / 'overview.png', sheet.size)
