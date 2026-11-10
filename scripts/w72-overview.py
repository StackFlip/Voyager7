#!/usr/bin/env python3
"""W72 overview: Voyager7's Aero custom frame against Notepad on the VirtualBox
win7 guest, from the captures of scripts/w72-probe.ps1 (build/w72/final, the
W71 build in build/w72/raw/b1, the API toggle in build/w72/raw/f4 and f5).

  scripts/w72-overview.py            writes build/w72/overview.png
"""
import pathlib
from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path('build/w72')
F = ROOT / 'final'
GAP = 10
WIDTH = 2 * 680 + 3 * GAP


def font(size, bold=False):
    for name in (['DejaVuSans-Bold.ttf'] if bold else []) + ['DejaVuSans.ttf']:
        for base in ['/usr/share/fonts/truetype/dejavu/', '/usr/share/fonts/TTF/']:
            path = pathlib.Path(base) / name
            if path.exists():
                return ImageFont.truetype(str(path), size)
    return ImageFont.load_default()


TITLE, LABEL, SMALL = font(22, True), font(14, True), font(12)


def shot(path, box=None, zoom=1):
    im = Image.open(path).convert('RGB')
    if box:
        im = im.crop(box)
    if zoom != 1:
        im = im.resize((im.width * zoom, im.height * zoom), Image.NEAREST)
    return im


def restored(run, name, height=80, width=672):
    return shot(F / run / f'{name}.png', (0, 0, width, height))


def maximized(path, width=680, right=False):
    im = Image.open(path).convert('RGB')
    left = im.width - width if right else 0
    return im.crop((left, 0, left + width, 60))


class Sheet:
    def __init__(self):
        self.parts = []

    def heading(self, text, note=''):
        self.parts.append(('heading', text, note))

    def row(self, cells):
        self.parts.append(('row', cells))

    def render(self):
        height = 20
        for part in self.parts:
            if part[0] == 'heading':
                height += 34 + (18 if part[2] else 0)
            else:
                height += max(im.height for _, im in part[1]) + 22 + GAP
        sheet = Image.new('RGB', (WIDTH, height + 10), (246, 246, 246))
        draw = ImageDraw.Draw(sheet)
        y = 14
        for part in self.parts:
            if part[0] == 'heading':
                draw.text((GAP, y), part[1], fill=(20, 20, 20), font=TITLE)
                y += 30
                if part[2]:
                    draw.text((GAP, y), part[2], fill=(80, 80, 80), font=SMALL)
                    y += 18
                y += 4
                continue
            x = GAP
            for label, im in part[1]:
                draw.text((x, y), label, fill=(40, 40, 40), font=LABEL)
                sheet.paste(im, (x, y + 18))
                x += im.width + GAP
            y += max(im.height for _, im in part[1]) + 22 + GAP
        return sheet


def main():
    s = Sheet()
    s.heading('W72: the Windows 7 Aero custom frame, Voyager7 against Notepad',
              'VirtualBox win7, Aero, 96 DPI. Same rectangle and wallpaper; each window '
              'captured alone. Final build b3bd23c5. Numbers: build/w72/analysis.txt.')
    s.heading('One tab (strip hidden): icon, 6 px, ☰, then the title', '')
    for state in ['', '-inactive']:
        s.row([(f'Voyager7 {state[1:] or "active"}', restored('n', f'n-1tab{state}')),
               (f'Notepad {state[1:] or "active"} (title set to Voyager7, Voyager7 icon)',
                restored('n', f'n-notepad-title{state}'))])
    s.row([('☰ hover', restored('n', 'n-1tab-hover', 80, 330)),
           ('☰ pressed (menu open)', restored('n', 'n-1tab-pressed', 200, 330)),
           ('☰ keyboard focus (Alt)', restored('n', 'n-1tab-focus', 80, 330)),
           ('inactive, hover', restored('n', 'n-1tab-inactive-hover', 80, 330))])
    s.row([('icon click: the system menu', restored('n', 'n-1tab-sysmenu-icon', 200, 340)),
           ('3x: icon, ☰ (rest)', shot(F / 'n' / 'n-1tab.png', (16, 16, 130, 46), 3)),
           ('3x: Notepad, same place', shot(F / 'n' / 'n-notepad-title.png', (16, 16, 130, 46), 3))])
    s.heading('Two tabs (strip shown): icon and title in the caption, the ☰ in the strip', '')
    for state in ['', '-inactive']:
        s.row([(f'Voyager7 {state[1:] or "active"}', restored('n', f'n-2tabs{state}')),
               (f'Notepad {state[1:] or "active"}', restored('n', f'n-notepad-title{state}'))])
    s.row([('3x: the title at the native place (Voyager7)', shot(F / 'tx' / 'tx-text.png', (16, 16, 136, 46), 3)),
           ('3x: Notepad', shot(F / 'tx' / 'tx-text-notepad-title.png', (16, 16, 136, 46), 3))])
    s.heading('Elevated: icon, 6 px, ☰, 6 px, shield, 5 px, "Administrator: ..."', '')
    for state in ['', '-inactive']:
        s.row([(f'1 tab {state[1:] or "active"}', restored('e', f'e-1tab{state}')),
               (f'Notepad {state[1:] or "active"} ("Administrator: Voyager7")', restored('e', f'e-notepad-title{state}'))])
    s.row([('2 tabs: icon, 6 px, shield, 5 px, title', restored('e', 'e-2tabs')),
           ('3x: 1 tab, elevated', shot(F / 'e' / 'e-1tab.png', (16, 16, 166, 46), 3))])
    s.heading('The shipped default (empty configuration: always, 8ed9bc1), one tab', '')
    s.row([('normal: icon, title; the ☰ in the strip', restored('dn', 'dn-text')),
           ('Notepad', restored('dn', 'dn-text-notepad-title'))])
    # The elevated default-config captures (final/de) came out as bare glass for
    # Notepad as well (VirtualBox renderer after a VM restart); its checks
    # passed. The caption is the same as the elevated strip-shown one.
    s.row([('elevated (same caption as 2 tabs, final/e; final/de checks only)', restored('e', 'e-2tabs')),
           ('Notepad ("Administrator: Voyager7")', restored('e', 'e-notepad-title'))])
    s.heading('Maximized', 'Left and right ends of the screen-wide caption.')
    for run, name, label in [('n', 'n-1tab-max', 'Voyager7, 1 tab'), ('n', 'n-notepad-title-max', 'Notepad'),
                             ('n', 'n-2tabs-max', 'Voyager7, 2 tabs'), ('e', 'e-1tab-max', 'Voyager7 elevated, 1 tab'),
                             ('n', 'n-1tab-max-inactive', 'Voyager7, 1 tab, inactive'),
                             ('n', 'n-notepad-title-max-inactive', 'Notepad, inactive')]:
        path = F / run / f'{name}.png'
        s.row([(label + ' (left)', maximized(path)), (label + ' (right)', maximized(path, right=True))])
    s.heading('Live theme switch: Aero, then the Windows 7 Basic theme, then Aero again (no restart)', '')
    s.row([('Aero, 1 tab', restored('th', 'th-theme-aero')),
           ('Aero, 2 tabs', restored('th', 'th-theme-aero-2tabs'))])
    s.row([('Basic theme, 1 tab (title7, unchanged)', restored('th', 'th-theme-basic')),
           ('Basic theme, 2 tabs', restored('th', 'th-theme-basic-2tabs'))])
    s.row([('Aero again, 1 tab', restored('th', 'th-theme-aero2')),
           ('Aero again, 2 tabs', restored('th', 'th-theme-aero2-2tabs'))])
    s.heading('Composition turned off and on by an application (DwmEnableComposition), not a theme change',
              'Known limit, also in W71: back on Aero the compositor no longer draws the frame of a window '
              'whose caption title7 painted meanwhile; W72 then keeps the native frame and the strip (left), as W71 (right).')
    s.row([('W72 after the API toggle', shot(ROOT / 'raw/f4/f4-toggle-aero2.png', (0, 0, 672, 80))),
           ('W71 after the same toggle', shot(ROOT / 'raw/f5/f5-toggle-aero2.png', (0, 0, 672, 80)))])
    s.heading('Before (W71 build) and after on Aero', '')
    s.row([('W71, 1 tab: strip forced, ☰ in the strip', shot(ROOT / 'raw/b1/b1-1tab.png', (0, 0, 672, 80))),
           ('W72, 1 tab', restored('n', 'n-1tab'))])
    s.row([('W71, 2 tabs', shot(ROOT / 'raw/b1/b1-2tabs.png', (0, 0, 672, 80))),
           ('W72, 2 tabs', restored('n', 'n-2tabs'))])
    out = ROOT / 'overview.png'
    s.render().save(out)
    print(out)


if __name__ == '__main__':
    main()
