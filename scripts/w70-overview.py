#!/usr/bin/env python3
"""W70: overview sheet of the probe captures (build/w70/raw) -> build/w70/overview.png."""
import pathlib
from PIL import Image, ImageDraw, ImageFont

RAW = pathlib.Path('build/w70/raw')
OUT = pathlib.Path('build/w70')
FONT = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 12)


def img(run, name):
    p = RAW / run / name
    return Image.open(p).convert('RGB') if p.exists() else None


def label(im, text, h=17):
    if im is None:
        return None
    out = Image.new('RGB', (im.width, im.height + h), (255, 255, 255))
    out.paste(im, (0, h))
    ImageDraw.Draw(out).text((3, 1), text, fill=(0, 0, 0), font=FONT)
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


def win10(theme):
    rows = []
    for kind in ['elevated', 'normal']:
        cells = []
        for state in ['rest', '3tabs', 'inactive', '3tabs-inactive', 'shield-hover', 'menu-pressed']:
            im = img(f'win10-{kind}', f'win10-{theme}-{kind}-{state}.png')
            if im is not None:
                cells.append(label(im.crop((0, 0, 824, 52)), f'{kind} {state}'))
        rows.append(stack(cells, gap=4))
        maxes = []
        for state in ['max', '3tabs-max', '3tabs-max-inactive']:
            im = img(f'win10-{kind}', f'win10-{theme}-{kind}-{state}.png')
            if im is not None:
                w = im.width
                maxes.append(label(stack([im.crop((0, 0, 420, 40)), im.crop((w - 420, 0, w, 40))], gap=10, horizontal=True),
                                   f'{kind} {state} (left and right ends of the screen)'))
        rows.append(stack(maxes, gap=4))
    return label(stack(rows, gap=4), f'WINDOWS 10, {theme.upper()}: elevated (shield at the right end) and normal', h=20)


def win7(chrome):
    rows = []
    for kind in ['elevated', 'normal']:
        cells = []
        for state in ['rest', 'inactive', 'hover', 'pressed', 'focus', 'strip', 'strip-inactive', 'strip-app-hover']:
            im = img(f'win7-{kind}', f'win7-{chrome}-{kind}-{state}.png')
            if im is not None:
                cells.append(label(im.crop((0, 0, 420, 82)), f'{state}'))
        if not cells:
            continue
        rows.append(label(stack(cells, gap=8, horizontal=True) if len(cells) < 3 else
                          stack([stack(cells[:4], gap=8, horizontal=True), stack(cells[4:], gap=8, horizontal=True)], gap=4),
                          f'{kind}'))
        maxes = []
        for state in ['max', 'max-inactive', 'strip-max', 'strip-max-inactive']:
            im = img(f'win7-{kind}', f'win7-{chrome}-{kind}-{state}.png')
            if im is not None:
                maxes.append(label(im.crop((0, 0, 420, 60)), state))
        if maxes:
            rows.append(stack([stack(maxes[:2], gap=8, horizontal=True), stack(maxes[2:], gap=8, horizontal=True)], gap=4))
    return label(stack(rows, gap=4), f'WINDOWS 7 {chrome.upper()}: caption shield with the strip hidden and shown', h=20)


def zooms():
    cells = []
    for run, name, box, text in [
        ('win10-elevated', 'win10-dark-elevated-rest.png', (620, 8, 824, 46), 'W10 dark'),
        ('win10-elevated', 'win10-light-elevated-rest.png', (620, 8, 824, 46), 'W10 light'),
        ('win7-elevated', 'win7-basic-elevated-rest.png', (14, 14, 200, 44), 'W7 Basic, strip hidden'),
        ('win7-elevated', 'win7-basic-elevated-strip.png', (14, 14, 200, 44), 'W7 Basic, strip shown'),
        ('win7-elevated', 'win7-classic-elevated-rest.png', (14, 12, 200, 38), 'W7 Classic, hidden'),
        ('win7-elevated', 'win7-classic-elevated-strip.png', (14, 12, 200, 38), 'W7 Classic, shown'),
    ]:
        im = img(run, name)
        if im is not None:
            c = im.crop(box)
            cells.append(label(c.resize((c.width * 3, c.height * 3), Image.NEAREST), text))
    return label(stack([stack(cells[:2], gap=10, horizontal=True), stack(cells[2:4], gap=10, horizontal=True),
                        stack(cells[4:], gap=10, horizontal=True)], gap=6), '3x at 96 DPI', h=20)


sheet = stack([zooms(), win10('dark'), win10('light')] + [win7(c) for c in ['basic', 'classic', 'hc']], gap=18)
sheet.save(OUT / 'overview.png')
print('wrote', OUT / 'overview.png', sheet.size)
