#!/usr/bin/env python3
"""W62 overview: the shipped owner-drawn menu on each chrome next to the W60
mockup it was chosen from, plus the keyboard, disabled-Copy and AltGr captures.
Reads build/w62/raw/*.png and their SHOT window rectangles; writes
build/w62/overview.png and build/w62/menu-*.png crops."""
import pathlib
from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
RAW = ROOT / 'build/w62/raw'
OUT = ROOT / 'build/w62'
FONTS = pathlib.Path.home() / '.fonts/Windows_Fonts'


def font(name, size):
    try:
        return ImageFont.truetype(str(FONTS / name), size)
    except OSError:
        return ImageFont.load_default()


TITLE, LABEL, SMALL = font('seguisb.ttf', 22), font('seguisb.ttf', 14), font('segoeui.ttf', 12)


def rects(domain):
    shots = {}
    path = RAW / f'{domain}-acceptance.txt'
    if path.exists():
        for line in path.read_text().splitlines():
            if line.startswith('SHOT '):
                _, name, *box = line.split()
                shots[name] = tuple(int(v) for v in box)
    return shots


def crop(domain, name, width=430, height=590):
    shots = rects(domain)
    path = RAW / f'{domain}-{name}.png'
    if name not in shots or not path.exists():
        return None
    left, top, _, _ = shots[name]
    image = Image.open(path).convert('RGB')
    return image.crop((left - 10, top - 10, left - 10 + width, top - 10 + height))


def full(domain, name, width=430):
    """The whole screen, scaled: Notepad opens away from the terminal."""
    path = RAW / f'{domain}-{name}.png'
    if not path.exists():
        return None
    image = Image.open(path).convert('RGB')
    return image.resize((width, image.height * width // image.width), Image.LANCZOS)


def tile(image, caption, sub=''):
    w, h = (image.width, image.height) if image else (430, 590)
    out = Image.new('RGB', (w, h + 44), (255, 255, 255))
    d = ImageDraw.Draw(out)
    d.text((6, 4), caption, font=LABEL, fill=(20, 20, 20))
    d.text((6, 24), sub, font=SMALL, fill=(90, 90, 90))
    if image:
        out.paste(image, (0, 44))
    else:
        d.text((20, 80), 'not captured', font=LABEL, fill=(160, 0, 0))
    return out


def mock(name):
    path = ROOT / f'build/w60/menu/{name}.png'
    if not path.exists():
        return None
    image = Image.open(path).convert('RGB')
    return image.crop((0, 44, min(430, image.width), min(44 + 590, image.height)))


ROWS = [
    ('Windows 7 Basic', 'win7', 'basic', 'c1-basic', 'W60 C1 mockup'),
    ('Windows 7 Classic', 'win7', 'classic', 'c1-classic', 'W60 C1 mockup'),
    ('Windows 10 dark', 'win10', 'dark', 'c2-dark', 'W60 C2 mockup (header source)'),
    ('Windows 10 light', 'win10', 'light', 'c2-light', 'W60 C2 mockup (header source)'),
]


def main():
    tiles = []
    for title, domain, tag, mockup, mock_note in ROWS:
        row = [
            tile(mock(mockup), f'{title}: mockup', mock_note),
            tile(crop(domain, f'{tag}-menu'), f'{title}: shipped', 'Shift+F10, keyboard cues on'),
            tile(crop(domain, f'{tag}-copy'), f'{title}: Down', 'Copy (disabled) selected; header skipped'),
            tile(crop(domain, f'{tag}-hover'), f'{title}: New Tab', 'four more Downs, across separators'),
        ]
        tiles.append(row)
        for name, image in (('menu', row[1]), ('copy', row[2]), ('hover', row[3])):
            image.save(OUT / f'menu-{tag}-{name}.png')
    extra = [
        tile(crop('win7', 'hc-menu'), 'Windows 7 High Contrast', 'plain system menu, no owner draw'),
        tile(full('win7', 'basic-open-config'), 'Win7: Ctrl+Alt+,', 'opens the configuration (Notepad)'),
        tile(crop('win10', 'german-altgr-q', 430, 120), 'Win10 German: AltGr+Q', 'injected, Ctrl+left Alt, PS/2: @@@'),
        tile(crop('win10', 'czech-altgr-comma', 430, 120), 'Win10 Czech: AltGr+,', 'types "<" twice; nothing opens'),
        tile(full('win10', 'german-altgr-comma'), 'Win10 German: AltGr+,', 'types nothing: the chord opens the config'),
        tile(full('win10', 'win10-open-config'), 'Win10: Ctrl+Alt+,', 'opens the configuration (Notepad)'),
    ]
    tiles += [extra[i:i + 4] for i in range(0, len(extra), 4)]
    tw = max(t.width for row in tiles for t in row)
    th = max(t.height for row in tiles for t in row)
    columns = 4
    sheet = Image.new('RGB', (10 + columns * (tw + 10), 60 + len(tiles) * (th + 10)), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    d.text((10, 10), 'W62: owner-drawn app menu (C1 body; Win7 band, Win10 name row), seven groups, Ctrl+Alt+, open_config',
           font=TITLE, fill=(20, 20, 20))
    for r, row in enumerate(tiles):
        x = 10
        for t in row:
            sheet.paste(t.crop((0, 0, min(tw, t.width), min(th, t.height))), (x, 50 + r * (th + 10)))
            x += t.width + 10
    sheet.save(OUT / 'overview.png')
    print('wrote', OUT / 'overview.png')


if __name__ == '__main__':
    main()
