#!/usr/bin/env python3
"""W57 item 2: mockups of a more integrated Windows 7 application menu.

Host-side drawing over real captures (QEMU Basic/Classic, VirtualBox Aero from
W52). All drawing and icons are our own; nothing is copied from WordPad.
Usage: scripts/w57-mockups.py   (writes build/w57/mockups/*.png)
"""
import pathlib
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / 'build/w57/mockups'
FONTS = pathlib.Path.home() / '.fonts/Windows_Fonts'
OUT.mkdir(parents=True, exist_ok=True)


def font(name, size):
    return ImageFont.truetype(str(FONTS / name), size)


SEGOE = font('segoeui.ttf', 12)
SEGOE_B = font('seguisb.ttf', 12)
SEGOE_S = font('segoeui.ttf', 11)
TAHOMA = font('tahoma.ttf', 11)
TAHOMA_B = font('tahomabd.ttf', 11)

ITEMS = [
    ('copy', '&Copy', 'Ctrl+Shift+C', 'Copy the selected text.', False),
    ('paste', '&Paste', 'Ctrl+Shift+V', 'Paste the clipboard text.', True),
    None,
    ('window', '&New Window', 'Ctrl+Shift+N', 'Open a new Voyager7 window.', True),
    ('closewin', 'Close &Window', 'Alt+F4', 'Close this window and its tabs.', True),
    ('tab', 'New &Tab', 'Ctrl+Shift+T', 'Open a new tab in this window.', True),
    ('closetab', 'Close Ta&b', 'Ctrl+Shift+W', 'Close the current tab.', True),
    None,
    ('clear', 'C&lear', '', 'Erase the screen and scrollback.', True),
    ('reset', '&Reset', '', "Reset the terminal's modes and screen.", True),
    None,
    ('palette', 'Co&mmand Palette', 'Ctrl+Shift+P', 'Search for a command and run it.', True),
    ('inspector', 'Terminal &Inspector', 'Ctrl+Shift+I', 'Show the Terminal Inspector.', True),
    None,
    ('settings', '&Settings…', 'Ctrl+,', 'View and change settings.', True),
    ('open', '&Open Configuration', '', 'Edit the configuration file.', True),
    ('reload', 'Reloa&d Configuration', 'Ctrl+Shift+,', 'Reload it in every window.', True),
    None,
    ('about', '&About Voyager7', '', 'Version, credits and links.', True),
    ('quit', '&Quit', 'Ctrl+Shift+Q', 'Close every window and quit.', True),
]


# ---------------------------------------------------------------- icons
def icon(kind, size, mono=None):
    """Our own simple glyph icons, drawn at 4x and reduced."""
    s = size * 4
    im = Image.new('RGBA', (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    u = s / 16.0

    def c(rgb):
        return mono or rgb

    def sheet(x, y, w, h, fill=(255, 255, 255), edge=(110, 120, 135)):
        d.rounded_rectangle([x * u, y * u, (x + w) * u, (y + h) * u], radius=u * 0.8,
                            fill=c(fill) if not mono else None, outline=c(edge), width=max(1, int(u)))

    blue, green, red, amber = (40, 110, 200), (60, 150, 50), (200, 60, 50), (220, 160, 40)
    if kind == 'copy':
        sheet(2, 1.5, 8, 10); sheet(6, 4.5, 8, 10)
        for i in range(3):
            d.line([(8 * u, (8 + 2 * i) * u), (12 * u, (8 + 2 * i) * u)], fill=c(blue), width=int(u))
    elif kind == 'paste':
        d.rounded_rectangle([2 * u, 2.5 * u, 12 * u, 15 * u], radius=u, fill=None if mono else c(amber),
                            outline=c((150, 100, 20)), width=int(u))
        d.rounded_rectangle([4.5 * u, 1 * u, 9.5 * u, 4 * u], radius=u, fill=c((120, 120, 120)))
        sheet(7, 6, 7.5, 9)
    elif kind in ('window', 'closewin'):
        d.rounded_rectangle([1 * u, 2 * u, 15 * u, 14 * u], radius=u, fill=None if mono else c((240, 244, 250)),
                            outline=c((60, 90, 140)), width=int(u))
        d.rectangle([1 * u, 2 * u, 15 * u, 5 * u], fill=c(blue))
        d.text((3.2 * u, 6 * u), '>_', fill=c((40, 40, 40)), font=font('consola.ttf', int(6 * u))
               if (FONTS / 'consola.ttf').exists() else SEGOE_B)
        if kind == 'closewin':
            d.ellipse([9 * u, 8.5 * u, 15.5 * u, 15 * u], fill=c(red))
            d.line([(10.8 * u, 10.3 * u), (13.7 * u, 13.2 * u)], fill=(255, 255, 255), width=int(1.2 * u))
            d.line([(13.7 * u, 10.3 * u), (10.8 * u, 13.2 * u)], fill=(255, 255, 255), width=int(1.2 * u))
    elif kind in ('tab', 'closetab'):
        d.rounded_rectangle([1 * u, 5 * u, 15 * u, 14 * u], radius=u, fill=None if mono else c((236, 240, 246)),
                            outline=c((60, 90, 140)), width=int(u))
        d.rounded_rectangle([2 * u, 2 * u, 8 * u, 6 * u], radius=u, fill=c((60, 90, 140)))
        if kind == 'tab':
            d.ellipse([9 * u, 8.5 * u, 15.5 * u, 15 * u], fill=c(green))
            d.line([(12.25 * u, 9.8 * u), (12.25 * u, 13.7 * u)], fill=(255, 255, 255), width=int(1.3 * u))
            d.line([(10.3 * u, 11.75 * u), (14.2 * u, 11.75 * u)], fill=(255, 255, 255), width=int(1.3 * u))
        else:
            d.ellipse([9 * u, 8.5 * u, 15.5 * u, 15 * u], fill=c(red))
            d.line([(10.8 * u, 10.3 * u), (13.7 * u, 13.2 * u)], fill=(255, 255, 255), width=int(1.2 * u))
            d.line([(13.7 * u, 10.3 * u), (10.8 * u, 13.2 * u)], fill=(255, 255, 255), width=int(1.2 * u))
    elif kind == 'clear':
        d.polygon([(3 * u, 10 * u), (9 * u, 4 * u), (14 * u, 9 * u), (8 * u, 15 * u)],
                  fill=None if mono else c((236, 120, 150)), outline=c((150, 60, 80)))
        d.line([(1 * u, 15 * u), (15 * u, 15 * u)], fill=c((110, 110, 110)), width=int(u))
    elif kind in ('reset', 'reload'):
        col = c(green if kind == 'reload' else blue)
        d.arc([2 * u, 2 * u, 14 * u, 14 * u], 30, 330, fill=col, width=int(2 * u))
        d.polygon([(11.5 * u, 1 * u), (15 * u, 5 * u), (10.5 * u, 6 * u)], fill=col)
    elif kind in ('palette', 'inspector'):
        if kind == 'palette':
            d.rounded_rectangle([1 * u, 2 * u, 15 * u, 7 * u], radius=u, fill=None if mono else c((255, 255, 255)),
                                outline=c((90, 120, 170)), width=int(u))
            for i in range(3):
                d.line([(3 * u, (9.5 + 2 * i) * u), (13 * u, (9.5 + 2 * i) * u)], fill=c((110, 110, 110)), width=int(u))
        d.ellipse([(4 if kind == 'palette' else 2) * u, (1 if kind == 'palette' else 2) * u,
                   (10 if kind == 'palette' else 11) * u, (7 if kind == 'palette' else 11) * u],
                  outline=c(blue), width=int(1.4 * u))
        if kind == 'inspector':
            d.line([(10 * u, 10 * u), (15 * u, 15 * u)], fill=c((90, 70, 40)), width=int(2.2 * u))
    elif kind == 'settings':
        import math
        cx = cy = 8 * u
        pts = []
        for i in range(16):
            a = i * math.pi / 8
            r = (7 if i % 2 == 0 else 5.2) * u
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
        d.polygon(pts, fill=c((130, 140, 155)))
        d.ellipse([5.5 * u, 5.5 * u, 10.5 * u, 10.5 * u], fill=(0, 0, 0, 0) if mono else (245, 245, 245))
    elif kind == 'open':
        d.polygon([(3 * u, 1 * u), (10 * u, 1 * u), (13 * u, 4 * u), (13 * u, 15 * u), (3 * u, 15 * u)],
                  fill=None if mono else (255, 255, 255), outline=c((110, 120, 135)))
        for i in range(4):
            d.line([(5 * u, (6 + 2 * i) * u), (11 * u, (6 + 2 * i) * u)], fill=c(blue), width=int(u))
    elif kind == 'about':
        d.ellipse([1 * u, 1 * u, 15 * u, 15 * u], fill=c(blue))
        d.rectangle([7.2 * u, 7 * u, 8.8 * u, 12.5 * u], fill=(255, 255, 255))
        d.ellipse([7 * u, 3.5 * u, 9 * u, 5.5 * u], fill=(255, 255, 255))
    elif kind == 'quit':
        d.arc([2 * u, 2.5 * u, 14 * u, 14.5 * u], 300, 240, fill=c(red), width=int(2 * u))
        d.line([(8 * u, 1 * u), (8 * u, 8 * u)], fill=c(red), width=int(2 * u))
    return im.resize((size, size), Image.LANCZOS)


# --------------------------------------------------------------- helpers
def label(d, xy, text, fnt, fill, underline=True):
    """Draw a menu title with its access key underlined (keyboard cues on)."""
    x, y = xy
    plain = text.replace('&', '')
    d.text((x, y), plain, font=fnt, fill=fill)
    if underline and '&' in text:
        i = text.index('&')
        before = text[:i]
        key = text[i + 1]
        x0 = x + d.textlength(before, font=fnt)
        x1 = x0 + d.textlength(key, font=fnt)
        asc, desc = fnt.getmetrics()
        d.line([(x0, y + asc + 1), (x1 - 1, y + asc + 1)], fill=fill)


def vgrad(d, box, top, bottom):
    x0, y0, x1, y1 = box
    for y in range(y0, y1):
        t = (y - y0) / max(1, y1 - y0 - 1)
        d.line([(x0, y), (x1 - 1, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(top, bottom)))


def shadow(im, radius=4, offset=(3, 3), alpha=90):
    w, h = im.size
    sh = Image.new('RGBA', (w + 16, h + 16), (0, 0, 0, 0))
    mask = Image.new('L', (w, h), alpha)
    sh.paste((0, 0, 0, alpha), (8 + offset[0], 8 + offset[1]), mask)
    return sh.filter(ImageFilter.GaussianBlur(radius))


def place(canvas, panel, xy, with_shadow=True):
    if with_shadow:
        sh = shadow(panel)
        canvas.alpha_composite(sh, (xy[0] - 8, xy[1] - 8))
    canvas.alpha_composite(panel, xy)


def selection(d, box, chrome):
    x0, y0, x1, y1 = box
    if chrome == 'classic':
        d.rectangle(box, fill=(10, 36, 106))
        return (255, 255, 255)
    # Explorer-style Win7 selection gloss.
    d.rounded_rectangle(box, radius=3, fill=(232, 241, 252), outline=(165, 196, 233))
    vgrad(d, (x0 + 1, y0 + 1, x1, (y0 + y1) // 2), (247, 251, 255), (233, 242, 253))
    vgrad(d, (x0 + 1, (y0 + y1) // 2, x1, y1), (220, 234, 252), (211, 228, 250))
    return (0, 0, 0)


# -------------------------------------------------------------- options
def option_a(chrome):
    """A: the native menu, attached under the ☰, with 16 px icons in its gutter."""
    classic = chrome == 'classic'
    f = TAHOMA if classic else SEGOE
    row, sep = (17, 9) if classic else (22, 9)
    w = 248 if classic else 272
    h = 4 + sum(sep if i is None else row for i in ITEMS) + 4
    im = Image.new('RGBA', (w, h), (212, 208, 200, 255) if classic else (240, 240, 240, 255))
    d = ImageDraw.Draw(im)
    if classic:
        d.rectangle([0, 0, w - 1, h - 1], outline=(64, 64, 64))
        d.line([(0, 0), (w - 2, 0)], fill=(255, 255, 255)); d.line([(0, 0), (0, h - 2)], fill=(255, 255, 255))
    else:
        d.rectangle([0, 0, w - 1, h - 1], outline=(151, 151, 151))
        d.rectangle([2, 2, 27, h - 3], fill=(241, 241, 241))
        d.line([(28, 2), (28, h - 3)], fill=(226, 227, 227)); d.line([(29, 2), (29, h - 3)], fill=(255, 255, 255))
    y = 3
    for n, item in enumerate(ITEMS):
        if item is None:
            if classic:
                d.line([(2, y + 4), (w - 3, y + 4)], fill=(128, 128, 128)); d.line([(2, y + 5), (w - 3, y + 5)], fill=(255, 255, 255))
            else:
                d.line([(32, y + 4), (w - 3, y + 4)], fill=(224, 224, 224)); d.line([(32, y + 5), (w - 3, y + 5)], fill=(255, 255, 255))
            y += sep
            continue
        kind, title, keys, _, enabled = item
        ink = (0, 0, 0) if enabled else (128, 128, 128) if classic else (109, 109, 109)
        if n == 3:
            ink = selection(d, (3, y, w - 4, y + row - 1), chrome)
        im.alpha_composite(icon(kind, 16, None if enabled else (160, 160, 160)), (6 if classic else 7, y + (row - 16) // 2))
        label(d, (28 if classic else 37, y + (2 if classic else 4)), title, f, ink)
        if keys:
            d.text((w - 12 - d.textlength(keys, font=f), y + (2 if classic else 4)), keys, font=f, fill=ink)
        y += row
    return im


def option_b(chrome):
    """B: a WordPad-style application panel attached to the ☰ (owned popup)."""
    classic = chrome == 'classic'
    f, fb = (TAHOMA, TAHOMA_B) if classic else (SEGOE, SEGOE_B)
    left = [i for i in ITEMS if i is not None and i[0] not in ('settings', 'quit', 'copy', 'paste')]
    w, row = 470, 38
    h = 30 + 4 + len(left) * row // 1 // 1
    h = 30 + 6 + 12 * row // 1
    h = min(h, 30 + 6 + len(left) * 33 + 34)
    im = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    face = (212, 208, 200) if classic else (233, 240, 249)
    d.rectangle([0, 0, w - 1, h - 1], fill=face, outline=(64, 64, 64) if classic else (134, 152, 177))
    # Top band that the pressed ☰ stands in, as WordPad's button does.
    if classic:
        d.rectangle([1, 1, w - 2, 28], fill=(212, 208, 200))
    else:
        vgrad(d, (1, 1, w - 1, 28), (220, 232, 247), (205, 220, 240))
    # Command column and right pane.
    col = 196
    body = (1, 29, w - 2, h - 35)
    d.rectangle(body, fill=(255, 255, 255) if classic else (252, 253, 255), outline=(128, 128, 128) if classic else (176, 196, 222))
    d.rectangle([col + 1, 30, w - 3, h - 36], fill=(212, 208, 200) if classic else (242, 246, 252))
    d.line([(col, 30), (col, h - 36)], fill=(128, 128, 128) if classic else (205, 216, 232))
    y = 33
    for n, item in enumerate(left):
        kind, title, keys, desc, _ = item
        ink = (0, 0, 0)
        if n == 1:
            ink = selection(d, (4, y, col - 4, y + 31), chrome)
        im.alpha_composite(icon(kind, 24), (9, y + 4))
        label(d, (40, y + 8), title, f, ink)
        y += 33
        if kind in ('closetab', 'reset', 'inspector', 'reload'):
            d.line([(36, y - 1), (col - 8, y - 1)], fill=(220, 226, 236) if not classic else (160, 160, 160))
    # Right pane: what the highlighted command does, then this window's tabs.
    d.text((col + 12, 38), 'Close Window', font=fb, fill=(30, 57, 91) if not classic else (0, 0, 0))
    d.line([(col + 12, 56), (w - 14, 56)], fill=(205, 216, 232) if not classic else (128, 128, 128))
    d.text((col + 12, 62), 'Close this window and every tab in it.', font=f, fill=(60, 60, 60))
    d.text((col + 12, 80), 'Shortcut: Alt+F4', font=f, fill=(96, 96, 96))
    d.text((col + 12, 112), 'Tabs in this window', font=fb, fill=(30, 57, 91) if not classic else (0, 0, 0))
    d.line([(col + 12, 130), (w - 14, 130)], fill=(205, 216, 232) if not classic else (128, 128, 128))
    for i, t in enumerate(['cmd.exe', 'cmd.exe', 'pwsh — ~/src', 'vim notes.md']):
        label(d, (col + 12, 138 + i * 22), f'&{i + 1}  {t}', f, (0, 0, 0))
    # Bottom buttons, Office 2007 style.
    for i, (kind, text) in enumerate([('settings', '&Settings…'), ('quit', '&Quit Voyager7')]):
        bx = w - 238 + i * 120
        box = (bx, h - 30, bx + 112, h - 7)
        if classic:
            d.rectangle(box, fill=(212, 208, 200), outline=(64, 64, 64))
            d.line([(box[0], box[1]), (box[2] - 1, box[1])], fill=(255, 255, 255)); d.line([(box[0], box[1]), (box[0], box[3] - 1)], fill=(255, 255, 255))
        else:
            d.rounded_rectangle(box, radius=3, fill=(244, 247, 252), outline=(141, 162, 191))
        im.alpha_composite(icon(kind, 16), (bx + 5, h - 26))
        label(d, (bx + 25, h - 26), text, f, (0, 0, 0))
    return im


def option_c(chrome):
    """C: the native menu loop, owner-drawn as a two-line Win7 app menu."""
    classic = chrome == 'classic'
    f, fb, fs = (TAHOMA, TAHOMA_B, TAHOMA) if classic else (SEGOE, SEGOE_B, SEGOE_S)
    w = 318
    items = [i for i in ITEMS]
    heights = [7 if i is None else 31 for i in items]
    h = 34 + sum(heights) + 4
    im = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    if classic:
        d.rectangle([0, 0, w - 1, h - 1], fill=(212, 208, 200), outline=(64, 64, 64))
        d.rectangle([2, 2, w - 3, 30], fill=(10, 36, 106))
        d.text((10, 8), 'Voyager7', font=fb, fill=(255, 255, 255))
        d.text((w - 72, 9), '0.0.0', font=f, fill=(212, 208, 200))
    else:
        d.rectangle([0, 0, w - 1, h - 1], fill=(250, 251, 253), outline=(134, 152, 177))
        # Blue band continuing the ☰ button's gloss: the menu reads as its panel.
        vgrad(d, (1, 1, w - 1, 15), (108, 166, 220), (56, 116, 188))
        vgrad(d, (1, 15, w - 1, 31), (22, 60, 130), (68, 158, 212))
        d.text((12, 8), 'Voyager7', font=fb, fill=(255, 255, 255))
        d.text((w - 58, 9), 'v0.0.0', font=fs, fill=(220, 232, 247))
        d.rectangle([2, 32, 41, h - 3], fill=(238, 242, 248))
        d.line([(42, 32), (42, h - 3)], fill=(220, 226, 236))
    y = 34
    for n, item in enumerate(items):
        if item is None:
            d.line([(48, y + 3), (w - 8, y + 3)], fill=(224, 228, 234) if not classic else (128, 128, 128))
            y += 7
            continue
        kind, title, keys, desc, enabled = item
        ink = (0, 0, 0) if enabled else (140, 140, 140)
        sub = (96, 96, 96) if enabled else (160, 160, 160)
        if n == 5:
            ink = selection(d, (4, y + 1, w - 5, y + 30), chrome)
            sub = (230, 230, 255) if classic else (60, 80, 110)
        im.alpha_composite(icon(kind, 24, None if enabled else (170, 170, 170)), (9, y + 4))
        label(d, (50, y + 1), title, fb if not classic else f, ink)
        d.text((50, y + 15), desc, font=fs, fill=sub)
        if keys:
            d.text((w - 12 - d.textlength(keys, font=fs), y + 2), keys, font=fs, fill=sub)
        y += 31
    return im


# ------------------------------------------------------------ backdrops
def backdrop(chrome):
    """Window crop, ☰ anchor (left, bottom) and the ☰ rectangle within it."""
    if chrome == 'aero':
        im = Image.open(ROOT / 'build/tabs-w52/theme-windows7-5tabs.png').convert('RGBA')
        # Taller window: the captured terminal body is repeated downward.
        canvas = Image.new('RGBA', (824, 700), (31, 87, 160, 255))
        canvas.alpha_composite(im.crop((0, 0, 824, 440)), (0, 0))
        body = im.crop((0, 300, 824, 440))
        for y in range(440, 656, 140):
            canvas.alpha_composite(body, (0, y))
        canvas.alpha_composite(im.crop((0, 440, 824, 484)), (0, 656))
        return canvas, (21, 73), (22, 46, 69, 73)
    shot = 'win7-basic-2tabs.png' if chrome == 'basic' else 'win7-classic-2tabs.png'
    im = Image.open(ROOT / 'build/w57/raw' / shot).convert('RGBA').crop((770, 30, 1594, 790))
    return (im, (19, 72), (20, 44, 67, 71)) if chrome == 'basic' else (im, (17, 64), (18, 38, 47, 63))


def pressed_button(canvas, rect, chrome):
    x0, y0, x1, y1 = rect
    d = ImageDraw.Draw(canvas)
    if chrome == 'classic':
        d.rectangle(rect, fill=(10, 36, 106), outline=(64, 64, 64))
        d.line([(x0, y0), (x1, y0)], fill=(64, 64, 64)); d.line([(x0, y0), (x0, y1)], fill=(64, 64, 64))
        ink = (255, 255, 255)
    else:
        d.rounded_rectangle(rect, radius=3, fill=(22, 60, 130), outline=(20, 48, 100))
        vgrad(d, (x0 + 2, y0 + 2, x1 - 1, (y0 + y1) // 2), (60, 110, 175), (30, 70, 140))
        vgrad(d, (x0 + 2, (y0 + y1) // 2, x1 - 1, y1 - 1), (14, 44, 104), (40, 120, 170))
        ink = (255, 255, 255)
    cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
    for k in (-4, 0, 4):
        d.rectangle([cx - 5, cy + k - 1, cx + 4, cy + k], fill=ink)


def current(chrome):
    if chrome == 'aero':
        canvas, anchor, rect = backdrop('aero')
        menu = Image.open(ROOT / 'build/w57/raw/win7-basic-labels-menu.png').convert('RGBA').crop((788, 101, 1062, 474))
        place(canvas, menu, anchor)
        return canvas
    shot = 'win7-basic-labels-menu.png' if chrome == 'basic' else 'win7-classic-labels-menu.png'
    return Image.open(ROOT / 'build/w57/raw' / shot).convert('RGBA').crop((770, 30, 1594, 790))


def compose(chrome, option):
    canvas, anchor, rect = backdrop(chrome)
    pressed_button(canvas, rect, chrome)
    panel = {'a': option_a, 'b': option_b, 'c': option_c}[option](chrome)
    if option == 'b':
        # The panel's top band starts at the ☰'s top: the pressed button sits in it.
        x, y = rect[0] - 2, rect[1] - 2
        place(canvas, panel, (x, y))
        pressed_button(canvas, rect, chrome)
    elif option == 'c':
        place(canvas, panel, (anchor[0], anchor[1] - 1))
    else:
        place(canvas, panel, anchor)
    return canvas


def caption(img, text, sub):
    w, h = img.size
    out = Image.new('RGBA', (w, h + 44), (255, 255, 255, 255))
    out.alpha_composite(img, (0, 44))
    d = ImageDraw.Draw(out)
    d.text((10, 6), text, font=font('seguisb.ttf', 15), fill=(20, 20, 20))
    d.text((10, 25), sub, font=SEGOE, fill=(90, 90, 90))
    return out


def main():
    names = {
        'current': ('Current', 'Native TrackPopupMenuEx menu, W57 labels and access keys'),
        'a': ('Option A: native menu + icons', 'Same native menu; 16 px icons in the gutter; attached under the menu button'),
        'b': ('Option B: application panel', 'Owned popup attached to the button: commands, details, tabs, Settings/Quit'),
        'c': ('Option C: owner-drawn native menu', 'Native menu loop; header band, 24 px icons, two-line items'),
    }
    tiles = {}
    for chrome in ('aero', 'basic', 'classic'):
        for option in ('current', 'a', 'b', 'c'):
            img = current(chrome) if option == 'current' else compose(chrome, option)
            img = img.crop((0, 0, 560, 640)) if chrome != 'aero' else img.crop((0, 0, 560, 640))
            title, sub = names[option]
            tile = caption(img, f'{title} — Windows 7 {chrome.capitalize()}', sub)
            tile.convert('RGB').save(OUT / f'{option}-{chrome}.png')
            tiles[(chrome, option)] = tile
    tw, th = tiles[('aero', 'a')].size
    sheet = Image.new('RGB', (tw * 4 + 50, th * 3 + 40), (255, 255, 255))
    for r, chrome in enumerate(('aero', 'basic', 'classic')):
        for c, option in enumerate(('current', 'a', 'b', 'c')):
            sheet.paste(tiles[(chrome, option)].convert('RGB'), (10 + c * (tw + 10), 10 + r * (th + 10)))
    sheet.save(OUT / 'item2-options.png')
    print('wrote', OUT)


if __name__ == '__main__':
    main()
