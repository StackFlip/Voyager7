#!/usr/bin/env python3
"""W60 task 1: cleaner variants of W57's option C (owner-drawn native app menu).

Design only. Rows: Windows 7 Aero, Basic, Classic; Windows 10 dark, light.
Columns: current (shipped), C (W57), C1, C2, C3.
- Win7 current and C tiles are W57's own (build/w57/mockups/{current,c}-*.png).
- Win10 backdrops and current menus are this pass's QEMU captures
  (build/w60/vm/modern/win10-{closed,menu}-{dark,light}.png, --class=W60).
All drawing and icons are our own. Usage: scripts/w60-menu-mockups.py
Writes build/w60/menu/*.png and build/w60/menu-options.png.
"""
import importlib.util
import math
import pathlib

from PIL import Image, ImageDraw, ImageFont, ImageOps

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / 'build/w60/menu'
OUT.mkdir(parents=True, exist_ok=True)
spec = importlib.util.spec_from_file_location('w57', ROOT / 'scripts/w57-mockups.py')
w57 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(w57)

font = w57.font
SEGOE, SEGOE_SB, SEGOE_S = font('segoeui.ttf', 12), font('seguisb.ttf', 12), font('segoeui.ttf', 11)
TAHOMA, TAHOMA_B = font('tahoma.ttf', 11), font('tahomabd.ttf', 11)
VERSION = '0.0.0'

# (icon, title with access key, shortcut, enabled); None = separator.
ITEMS = [(i[0], i[1], i[2], i[4]) if i else None for i in w57.ITEMS]
DESCRIPTIONS = {i[0]: i[3] for i in w57.ITEMS if i}
# Fewer groups: edit the screen, windows and tabs, tools and settings, app.
GROUPED = [
    ('copy', '&Copy', 'Ctrl+Shift+C', False), ('paste', '&Paste', 'Ctrl+Shift+V', True),
    ('clear', 'C&lear', '', True), ('reset', '&Reset', '', True),
    None,
    ('window', '&New Window', 'Ctrl+Shift+N', True), ('closewin', 'Close &Window', 'Alt+F4', True),
    ('tab', 'New &Tab', 'Ctrl+Shift+T', True), ('closetab', 'Close Ta&b', 'Ctrl+Shift+W', True),
    None,
    ('palette', 'Co&mmand Palette', 'Ctrl+Shift+P', True),
    ('inspector', 'Terminal &Inspector', 'Ctrl+Shift+I', True),
    ('settings', '&Settings…', 'Ctrl+,', True), ('open', '&Open Configuration', '', True),
    ('reload', 'Reloa&d Configuration', 'Ctrl+Shift+,', True),
    None,
    ('about', '&About Voyager7', '', True), ('quit', '&Quit', 'Ctrl+Shift+Q', True),
]
HOVER = 'tab'  # the highlighted item in every mockup


def mix(fore, back, percent):
    return tuple(round(b + (f - b) * percent / 100) for f, b in zip(fore, back))


# ------------------------------------------------------------------ styles
def style(chrome):
    """Colours and metrics per chrome. Win10 dark is the shipped owner-drawn
    menu (look::blend(fore, back, n) of the terminal colours); Win10 light keeps
    the native light menu's surface and border."""
    if chrome in ('aero', 'basic'):
        return dict(font=SEGOE, bold=SEGOE_SB, small=SEGOE_S, surface=(255, 255, 255),
                    border=(151, 151, 151), text=(0, 0, 0), keys=(109, 109, 109),
                    disabled=(160, 160, 160), rule=(226, 230, 236), hover='gloss',
                    icon=(70, 84, 104), band=((120, 172, 224), (52, 108, 182)),
                    band_text=(255, 255, 255), head_text=(30, 57, 91), head_muted=(110, 124, 146),
                    shadow=True)
    if chrome == 'classic':
        return dict(font=TAHOMA, bold=TAHOMA_B, small=TAHOMA, surface=(212, 208, 200),
                    border='3d', text=(0, 0, 0), keys=(0, 0, 0), disabled=(128, 128, 128),
                    rule='etched', hover='classic', icon=(0, 0, 0),
                    band=((10, 36, 106), (166, 202, 240)), band_text=(255, 255, 255),
                    head_text=(0, 0, 0), head_muted=(64, 64, 64), shadow=True)
    if chrome == 'light':
        # Light terminals keep today's native light menu surface (242) and
        # border (204); only the hover pill, icons and spacing are new.
        return dict(font=SEGOE, bold=SEGOE_SB, small=SEGOE_S, surface=(242, 242, 242),
                    border=(204, 204, 204), text=(0, 0, 0), keys=(96, 96, 96),
                    disabled=(160, 160, 160), rule=(215, 215, 215), hover=(218, 218, 218),
                    icon=(64, 64, 64), band=(mix((0, 0, 0), (242, 242, 242), 8),) * 2,
                    band_text=(0, 0, 0), head_text=(0, 0, 0), head_muted=(110, 110, 110), shadow=False)
    back, fore = (40, 44, 52), (255, 255, 255)
    return dict(font=SEGOE, bold=SEGOE_SB, small=SEGOE_S, surface=mix(fore, back, 13),
                border=(160, 160, 160) if chrome == 'dark' else (204, 204, 204),
                text=fore, keys=mix(fore, back, 56), disabled=mix(fore, back, 36),
                rule=mix(fore, back, 24), hover=mix(fore, back, 23), icon=mix(fore, back, 78),
                band=(mix(fore, back, 20), mix(fore, back, 20)), band_text=fore,
                head_text=fore, head_muted=mix(fore, back, 56), shadow=False)


# --------------------------------------------------------------- line icons
def line_icon(kind, size, color):
    """Our own monochrome line glyphs, drawn at 4x and reduced."""
    s = size * 4
    im = Image.new('RGBA', (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    u = s / 16.0
    w = max(2, round(1.2 * u))
    c = color + (255,)
    clear = (0, 0, 0, 0)

    def box(x0, y0, x1, y1, r=1.5, fill=None):
        d.rounded_rectangle([x0 * u, y0 * u, x1 * u, y1 * u], radius=r * u, outline=c, width=w, fill=fill)

    def ln(*pts):
        d.line([(x * u, y * u) for x, y in pts], fill=c, width=w, joint='curve')

    def plus(cx, cy, r=2.5):
        ln((cx - r, cy), (cx + r, cy)); ln((cx, cy - r), (cx, cy + r))

    def cross(cx, cy, r=2.0):
        ln((cx - r, cy - r), (cx + r, cy + r)); ln((cx + r, cy - r), (cx - r, cy + r))

    def arrow_arc(clockwise):
        d.arc([2.5 * u, 2.5 * u, 13.5 * u, 13.5 * u], 40 if clockwise else -220, 320 if clockwise else 40,
              fill=c, width=w)
        a = math.radians(40 if clockwise else 140)
        tip = (8 + 5.5 * math.cos(a), 8 - 5.5 * math.sin(a))
        sgn = 1 if clockwise else -1
        d.polygon([(tip[0] * u + sgn * 2.6 * u, tip[1] * u - 2.4 * u), (tip[0] * u + sgn * 2.8 * u, tip[1] * u + 1.8 * u),
                   (tip[0] * u - sgn * 1.4 * u, tip[1] * u + 0.4 * u)], fill=c)

    if kind == 'copy':
        box(5, 1.5, 14, 11)
        box(2, 5, 11, 14.5, fill=clear)
    elif kind == 'paste':
        box(2.5, 3, 13.5, 15)
        d.rounded_rectangle([5.5 * u, 1.2 * u, 10.5 * u, 4.6 * u], radius=u, fill=c)
    elif kind in ('window', 'closewin'):
        box(1.5, 2.5, 14.5, 13.5)
        ln((1.5, 5.5), (14.5, 5.5))
        (plus if kind == 'window' else cross)(8, 9.5)
    elif kind in ('tab', 'closetab'):
        box(1.5, 5.5, 14.5, 14)
        d.rounded_rectangle([1.5 * u, 2.5 * u, 8 * u, 6 * u], radius=u, outline=c, width=w)
        (plus if kind == 'tab' else cross)(8, 9.8)
    elif kind == 'clear':
        d.polygon([(2.5 * u, 10 * u), (8.5 * u, 4 * u), (13.5 * u, 9 * u), (8.5 * u, 14 * u), (6.5 * u, 14 * u)],
                  outline=c, width=w)
        ln((5.5, 7), (11, 12.5))
        ln((8.5, 14.3), (14.5, 14.3))
    elif kind == 'reset':
        # Reload's arrow, turning the other way.
        return ImageOps.mirror(line_icon('reload', size, color))
    elif kind == 'reload':
        arrow_arc(True)
    elif kind == 'palette':
        box(1, 4, 15, 12, r=4)
        d.ellipse([3.6 * u, 5.6 * u, 7.6 * u, 9.6 * u], outline=c, width=w)
        ln((7.2, 9.2), (8.8, 10.8))
        ln((10, 8), (12.5, 8))
    elif kind == 'inspector':
        d.ellipse([2 * u, 2 * u, 10.5 * u, 10.5 * u], outline=c, width=w)
        ln((9.5, 9.5), (14, 14))
    elif kind == 'settings':
        pts = []
        for i in range(32):
            a = i * math.pi / 16
            r = 6.6 if (i // 2) % 2 == 0 else 5.0
            pts.append((8 * u + r * u * math.cos(a), 8 * u + r * u * math.sin(a)))
        d.polygon(pts, outline=c, width=w)
        d.ellipse([5.8 * u, 5.8 * u, 10.2 * u, 10.2 * u], outline=c, width=w)
    elif kind == 'open':
        d.polygon([(3 * u, 1.5 * u), (9.5 * u, 1.5 * u), (13 * u, 5 * u), (13 * u, 14.5 * u), (3 * u, 14.5 * u)],
                  outline=c, width=w)
        ln((9.5, 1.5), (9.5, 5), (13, 5))
        ln((5.5, 8.5), (10.5, 8.5)); ln((5.5, 11.5), (10.5, 11.5))
    elif kind == 'about':
        d.ellipse([1.5 * u, 1.5 * u, 14.5 * u, 14.5 * u], outline=c, width=w)
        d.ellipse([7.1 * u, 4 * u, 8.9 * u, 5.8 * u], fill=c)
        ln((8, 7.5), (8, 11.8))
    elif kind == 'quit':
        d.arc([2 * u, 2.5 * u, 14 * u, 14.5 * u], -50, 230, fill=c, width=w)
        ln((8, 1.2), (8, 7.5))
    return im.resize((size, size), Image.LANCZOS)


def app_icon(size):
    im = Image.open(ROOT / 'crates/voyager7/voyager7.ico')
    im.size = (size, size)
    return im.convert('RGBA')


# ---------------------------------------------------------------- variants
VARIANTS = {
    # name: header, icons, items, row, separator, two-line
    'c': dict(header='band', icons='colour24', items=ITEMS, row=31, sep=7, two=True),
    'c1': dict(header='slim', icons='colour16', items=ITEMS, row=24, sep=9, two=False),
    'c2': dict(header='quiet', icons='line', items=GROUPED, row=26, sep=11, two=False),
    'c3': dict(header=None, icons='line', items=GROUPED, row=28, sep=13, two=False),
}


def separator(d, st, x0, x1, y):
    if st['rule'] == 'etched':
        d.line([(x0, y), (x1, y)], fill=(128, 128, 128)); d.line([(x0, y + 1), (x1, y + 1)], fill=(255, 255, 255))
    else:
        d.line([(x0, y), (x1, y)], fill=st['rule'])


def highlight(d, st, box, chrome):
    if st['hover'] == 'gloss':
        return w57.selection(d, box, chrome)
    if st['hover'] == 'classic':
        d.rectangle(box, fill=(10, 36, 106))
        return (255, 255, 255)
    d.rounded_rectangle(box, radius=4, fill=st['hover'])
    return st['text']


def header(im, d, st, kind, w, chrome):
    """Returns the header height."""
    if kind is None:
        return 0
    if kind == 'band':  # W57's C: the gloss band with name and version
        h = 31
        top, bottom = st['band']
        w57.vgrad(d, (1, 1, w - 1, h), top, bottom)
        d.text((12, 8), 'Voyager7', font=st['bold'], fill=st['band_text'])
        d.text((w - 12 - d.textlength('v' + VERSION, font=st['small']), 9), 'v' + VERSION,
               font=st['small'], fill=st['band_text'])
        return h + 2
    if kind == 'slim':  # a thinner band continuing the ☰, icon + name, version muted
        h = 24
        top, bottom = st['band']
        if chrome == 'classic':
            # Classic: the active-caption gradient, as a title bar draws it.
            for x in range(1, w - 1):
                t = x / w
                d.line([(x, 1), (x, h)], fill=tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)))
        else:
            w57.vgrad(d, (1, 1, w - 1, h), top, bottom)
        im.alpha_composite(app_icon(16), (8, 1 + (h - 16) // 2))
        d.text((30, 1 + (h - 16) // 2), 'Voyager7', font=st['bold'], fill=st['band_text'])
        version = VERSION
        vx = w - 10 - d.textlength(version, font=st['small'])
        muted = st['band_text'] if chrome not in ('dark', 'light') else st['head_muted']
        d.text((vx, 2 + (h - 16) // 2), version, font=st['small'], fill=muted)
        return h + 3
    # quiet: no band; a small name row on the menu surface and a hairline
    h = 26
    im.alpha_composite(app_icon(16), (10, (h - 16) // 2 + 1))
    d.text((32, (h - 16) // 2), 'Voyager7', font=st['bold'], fill=st['head_text'])
    vx = w - 12 - d.textlength(VERSION, font=st['small'])
    d.text((vx, (h - 16) // 2 + 1), VERSION, font=st['small'], fill=st['head_muted'])
    separator(d, st, 8, w - 9, h + 1)
    return h + 4


# Windows 10 keeps the shipped menu's rhythm (26 px rows, 9 px separators) as
# the base, so each variant reads as a refinement of it.
WIN10_SPACING = {'c1': (26, 9), 'c2': (28, 11), 'c3': (30, 13)}


def panel(chrome, variant):
    st, v = style(chrome), dict(VARIANTS[variant])
    if chrome in ('dark', 'light') and variant in WIN10_SPACING:
        v['row'], v['sep'] = WIN10_SPACING[variant]
    f = st['font']
    gutter = 38 if v['icons'] == 'colour24' else 34
    titles = [d for d in v['items'] if d]
    probe = ImageDraw.Draw(Image.new('RGB', (1, 1)))
    text_w = max(probe.textlength(t[1].replace('&', ''), font=st['bold'] if v['two'] else f) for t in titles)
    if v['two']:
        text_w = max(text_w, max(probe.textlength(DESCRIPTIONS[t[0]], font=st['small']) for t in titles))
    keys_w = max(probe.textlength(t[2], font=f) for t in titles)
    w = int(gutter + 12 + text_w + 28 + keys_w + 16)
    w = max(w, 300 if v['two'] else 232)
    head_h = {'band': 33, 'slim': 27, 'quiet': 30, None: 0}[v['header']]
    pad = 4 if v['header'] is None else 2
    h = head_h + pad + sum(v['sep'] if i is None else v['row'] for i in v['items']) + pad + 1
    im = Image.new('RGBA', (w, h), st['surface'] + (255,))
    d = ImageDraw.Draw(im)
    if st['border'] == '3d':
        d.rectangle([0, 0, w - 1, h - 1], outline=(64, 64, 64))
        d.line([(1, 1), (w - 3, 1)], fill=(255, 255, 255)); d.line([(1, 1), (1, h - 3)], fill=(255, 255, 255))
        d.line([(1, h - 2), (w - 2, h - 2)], fill=(128, 128, 128)); d.line([(w - 2, 1), (w - 2, h - 2)], fill=(128, 128, 128))
    else:
        d.rectangle([0, 0, w - 1, h - 1], outline=st['border'])
    y = header(im, d, st, v['header'], w, chrome) + pad
    for item in v['items']:
        if item is None:
            separator(d, st, gutter + 4 if chrome in ('aero', 'basic') else 10, w - 10, y + v['sep'] // 2)
            y += v['sep']
            continue
        kind, title, keys, enabled = item
        ink = st['text'] if enabled else st['disabled']
        sub = st['keys'] if enabled else st['disabled']
        glyph = st['icon'] if enabled else st['disabled']
        if kind == HOVER:
            inset = 3 if chrome in ('aero', 'basic', 'classic') else 4
            ink = highlight(d, st, (inset, y + 1, w - inset - 1, y + v['row'] - 2), chrome)
            if chrome == 'classic':
                sub = glyph = ink
        size = 24 if v['icons'] == 'colour24' else 16
        ix, iy = (gutter - size) // 2 + 1, y + (v['row'] - size) // 2
        if v['icons'].startswith('colour'):
            im.alpha_composite(w57.icon(kind, size, None if enabled else (170, 170, 170)), (ix, iy))
        else:
            im.alpha_composite(line_icon(kind, size, glyph), (ix, iy))
        tx = gutter + 8
        if v['two']:
            w57.label(d, (tx, y + 1), title, st['bold'], ink)
            d.text((tx, y + 15), DESCRIPTIONS[kind], font=st['small'], fill=sub)
            ky = y + 2
        else:
            ty = y + (v['row'] - 15) // 2 - 1
            w57.label(d, (tx, ty), title, f, ink)
            ky = ty
        if keys:
            d.text((w - 14 - d.textlength(keys, font=f), ky), keys, font=f, fill=sub)
        y += v['row']
    return im


# ----------------------------------------------------------- composition
def win10_backdrop(theme):
    """The window with the ☰ pressed: the menu capture, with the menu's area
    restored from the closed capture (same window, same place)."""
    shot = Image.open(ROOT / f'build/w60/vm/modern/win10-menu-{theme}.png').convert('RGBA')
    closed = Image.open(ROOT / f'build/w60/vm/modern/win10-closed-{theme}.png').convert('RGBA')
    menu = (68, 92, 342, 534)
    shot.paste(closed.crop(menu), menu[:2])
    return shot.crop((60, 60, 620, 700))


def compose(chrome, variant):
    if chrome in ('aero', 'basic', 'classic'):
        canvas, anchor, rect = w57.backdrop(chrome)
        w57.pressed_button(canvas, rect, chrome)
        menu = panel(chrome, variant)
        w57.place(canvas, menu, (anchor[0], anchor[1] - 1))
        return canvas.crop((0, 0, 560, 640))
    canvas = win10_backdrop(chrome)
    canvas.alpha_composite(panel(chrome, variant), (8, 32))
    return canvas


def current(chrome):
    if chrome in ('aero', 'basic', 'classic'):
        return None
    return Image.open(ROOT / f'build/w60/vm/modern/win10-menu-{chrome}.png').convert('RGBA').crop((60, 60, 620, 700))


NAMES = {
    'current': ('Current (shipped)', None),
    'c': ("C (W57)", 'Header band, 24 px icons, two-line items'),
    'c1': ('C1: one line', 'Slim band, 16 px colour icons, one line per item'),
    'c2': ('C2: quiet header', 'Name row, line icons, 3 separators, more room'),
    'c3': ('C3: no header', 'Line icons only, 3 separators, most room'),
}
ROWS = {'aero': 'Windows 7 Aero', 'basic': 'Windows 7 Basic', 'classic': 'Windows 7 Classic',
        'dark': 'Windows 10 dark', 'light': 'Windows 10 light'}
CURRENT_NOTE = {'aero': 'Native menu (Basic capture on the Aero backdrop)', 'basic': 'Native TrackPopupMenuEx menu',
                'classic': 'Native menu, system colours', 'dark': 'Owner-drawn in the terminal colours',
                'light': 'Native Windows 10 menu'}


def main():
    tiles = {}
    for chrome in ROWS:
        for variant in NAMES:
            title, sub = NAMES[variant]
            sub = sub or CURRENT_NOTE[chrome]
            if chrome in ('aero', 'basic', 'classic') and variant in ('current', 'c'):
                # W57's own tiles, unchanged (already captioned).
                tile = Image.open(ROOT / f'build/w57/mockups/{variant}-{chrome}.png').convert('RGBA')
                cap = Image.new('RGBA', (tile.width, 44), (255, 255, 255, 255))
                tile.paste(cap, (0, 0))
                d = ImageDraw.Draw(tile)
                d.text((10, 6), f'{title} — {ROWS[chrome]}', font=font('seguisb.ttf', 15), fill=(20, 20, 20))
                d.text((10, 25), sub, font=SEGOE, fill=(90, 90, 90))
            else:
                img = current(chrome) if variant == 'current' else compose(chrome, variant)
                tile = w57.caption(img, f'{title} — {ROWS[chrome]}', sub)
            tile.convert('RGB').save(OUT / f'{variant}-{chrome}.png')
            tiles[(chrome, variant)] = tile
    tw, th = 560, 684
    head = 70
    sheet = Image.new('RGB', (tw * 5 + 60, head + th * 5 + 60), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    d.text((10, 8), 'W60: cleaner variants of option C (owner-drawn native app menu)', font=font('seguisb.ttf', 22), fill=(20, 20, 20))
    d.text((10, 40), 'All variants: native menu loop and items, access keys, MSAAMENUINFO names; header = owner-drawn separator '
           '(skipped by arrows); High Contrast = plain native menu.', font=font('segoeui.ttf', 15), fill=(80, 80, 80))
    for r, chrome in enumerate(ROWS):
        for c, variant in enumerate(NAMES):
            t = tiles[(chrome, variant)].convert('RGB').crop((0, 0, tw, th))
            sheet.paste(t, (10 + c * (tw + 10), head + 10 + r * (th + 10)))
    sheet.save(ROOT / 'build/w60/menu-options.png')
    print('wrote', OUT, ROOT / 'build/w60/menu-options.png')


if __name__ == '__main__':
    main()
