#!/usr/bin/env python3
"""W60 overview: rounded palette before/after on each chrome with 4x corner
zooms, and a reduced copy of the menu options sheet.
Usage: scripts/w60-overview.py  (writes build/w60/overview.png and build/w60/palette-*.png)
"""
import pathlib
from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
W60 = ROOT / 'build/w60'
FONTS = pathlib.Path.home() / '.fonts/Windows_Fonts'
TITLE = ImageFont.truetype(str(FONTS / 'seguisb.ttf'), 18)
BODY = ImageFont.truetype(str(FONTS / 'segoeui.ttf'), 14)


def close(a, b, tol):
    return all(abs(x - y) <= tol for x, y in zip(a, b))


def card_box(im):
    """The palette or card bounding box: the non-terminal span through y=300
    (a soft shadow stays within 12 levels of the terminal background)."""
    back = im.getpixel((830, 300))
    def fg(p):
        return not close(p, back, 12)
    left = next(x for x in range(100, 830) if fg(im.getpixel((x, 300))))
    right = next(x for x in range(830, 100, -1) if fg(im.getpixel((x, 300)))) + 1
    # Left of the search field (8 px in), where the card's arc is under 1 px high.
    column = left + 5
    top = next(y for y in range(300, 60, -1) if not fg(im.getpixel((column, y)))) + 1
    bottom = next(y for y in range(300, 640) if not fg(im.getpixel((column, y))))
    return left, top, right, bottom


def zooms(im, box):
    left, top, right, bottom = box
    tl = im.crop((left - 6, top - 6, left + 18, top + 18)).resize((96, 96), Image.NEAREST)
    br = im.crop((right - 18, bottom - 18, right + 6, bottom + 6)).resize((96, 96), Image.NEAREST)
    return tl, br


def tile(path, label, sheet_index=None):
    im = Image.open(path).convert('RGB')
    if sheet_index is not None:  # last frame of a W59 6x6 sheet: the window at (60,60)
        i = sheet_index
        crop = im.crop(((i % 6) * 800, (i // 6) * 600, (i % 6) * 800 + 800, (i // 6) * 600 + 600))
        im = Image.new('RGB', (1600, 900), (0, 0, 0))
        im.paste(crop, (60, 60))
    box = card_box(im)
    view = im.crop((box[0] - 24, box[1] - 24, box[2] + 24, min(box[3] + 24, 900)))
    view = view.resize((view.width * 2 // 3, view.height * 2 // 3), Image.LANCZOS)
    tl, br = zooms(im, box)
    out = Image.new('RGB', (view.width + 216, max(view.height, 210) + 30), (255, 255, 255))
    d = ImageDraw.Draw(out)
    d.text((4, 2), label, font=BODY, fill=(30, 30, 30))
    out.paste(view, (0, 26))
    out.paste(tl, (view.width + 12, 26))
    out.paste(br, (view.width + 12, 26 + 108))
    d.text((view.width + 112, 60), 'top-left\n4x', font=BODY, fill=(90, 90, 90))
    d.text((view.width + 112, 168), 'bottom-\nright 4x', font=BODY, fill=(90, 90, 90))
    return out


def main():
    rows = [
        ('Windows 7 Basic (QEMU, no composition)',
         tile(ROOT / 'build/w59/after/win7-open.png', 'before (W59): square', 35),
         tile(W60 / 'vm/basic/win7-screendump-basic.png', 'after: 8 px card + soft shadow (real framebuffer dump)')),
        ('Windows 7 Classic (stays square, system colours)',
         None,  # identical before and after
         tile(W60 / 'vm/classic/win7-palette-classic.png', 'after: unchanged square frame, CS_DROPSHADOW kept')),
        ('Windows 10 dark (shadows off on this VM)',
         tile(ROOT / 'build/w59/after/win10-open.png', 'before (W59): square', 35),
         tile(W60 / 'vm/modern/win10-palette-dark.png', 'after: 8 px card')),
        ('Windows 10 light',
         None,
         tile(W60 / 'vm/modern/win10-palette-light.png', 'after: 8 px card')),
    ]
    for name, before, after in rows:
        stem = name.split(' (')[0].lower().replace(' ', '-')
        after.save(W60 / f'palette-{stem}.png')
    width = max((b.width if b else 0) + a.width for _, b, a in rows) + 40
    menu = Image.open(W60 / 'menu-options.png').convert('RGB')
    menu = menu.resize((width - 20, menu.height * (width - 20) // menu.width), Image.LANCZOS)
    height = 60 + sum(max(a.height, b.height if b else 0) + 40 for _, b, a in rows) + menu.height + 60
    sheet = Image.new('RGB', (width, height), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    d.text((10, 10), 'W60: Command Palette 8 px corners (implemented) and app menu variants (design)', font=ImageFont.truetype(str(FONTS / 'seguisb.ttf'), 24), fill=(20, 20, 20))
    y = 60
    for name, before, after in rows:
        d.text((10, y), name, font=TITLE, fill=(20, 20, 20))
        y += 28
        x = 10
        if before:
            sheet.paste(before, (x, y))
            x += before.width + 20
        sheet.paste(after, (x, y))
        y += max(after.height, before.height if before else 0) + 12
    d.text((10, y + 10), 'Menu options (build/w60/menu-options.png, reduced)', font=TITLE, fill=(20, 20, 20))
    sheet.paste(menu, (10, y + 40))
    sheet.save(W60 / 'overview.png')
    print('wrote', W60 / 'overview.png', sheet.size)


if __name__ == '__main__':
    main()
