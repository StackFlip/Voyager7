#!/usr/bin/env python3
"""W64 overview: before/after crops of the title-bar ☰ (Win7 Basic/Classic, Win10
dark/light), the strip-flash burst frames, and the owner's screenshots.
scripts/w64-overview.py  ->  build/w64/overview.png and build/w64/*.png crops
"""
from PIL import Image, ImageDraw, ImageFont
RAW = 'build/w64/raw'
F = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 15)
B = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 18)

def shot(when, dom, name):
    return Image.open(f'{RAW}/{when}/{dom}-{name}.png').convert('RGB')

def win7_crop(when, name):
    # Window at (780,40); caption, ☰, title and the first client rows.
    return shot(when, 'win7', name).crop((780, 40, 1000, 76)).resize((660, 108), Image.NEAREST)

def win10_crop(when, name):
    return shot(when, 'win10', name).crop((788, 40, 1088, 74)).resize((600, 68), Image.NEAREST)

def flash_frames(when, chrome, seq):
    a = Image.open(f'{RAW}/{when}/win7-{chrome}-flash-{seq}.png').convert('RGB')
    W, H = 420, 96
    frames = [a.crop((0, i * H, W, (i + 1) * H)) for i in range(a.height // H)]
    base = frames[0]
    def strip(fr):
        # Strip pixels: client rows under the caption, right of the menu (which
        # ends before x=310): any change from the frame before the press.
        n = 0
        for y in range(30, 62):
            for x in range(320, 416):
                a, b = fr.getpixel((x, y)), base.getpixel((x, y))
                if sum(abs(i - j) for i, j in zip(a, b)) > 60:
                    n += 1
        return n
    return frames, [strip(f) for f in frames]

grid = []  # (title, [(label, image)]) rows
for chrome in ('basic', 'classic'):
    for when in ('before', 'after'):
        grid.append((f'Windows 7 {chrome.title()} - {when}',
                     [(s, win7_crop(when, f'{chrome}-{s}')) for s in ('rest', 'hover', 'pressed', 'focus', 'inactive')]))
for kind in ('dark', 'light'):
    for when in ('before', 'after'):
        grid.append((f'Windows 10 {kind} - {when}',
                     [(s, win10_crop(when, f'{kind}-{s}')) for s in ('rest', 'hover', 'pressed', 'focus')]))

pad = 18
col = 680
rows_h = [30 + max(im.height for _, im in cells) + 24 for _, cells in grid]
flash = []
for chrome in ('basic', 'classic'):
    for when in ('before', 'after'):
        frames, counts = flash_frames(when, chrome, 'after-tabs')
        flash.append((chrome, when, frames, counts))
flash_h = 30 + len(flash) * (96 + 40)
owner_h = 260
height = pad * 3 + 40 + sum(rows_h) + flash_h + owner_h
sheet = Image.new('RGB', (pad * 2 + col * 5, height), (247, 247, 247))
d = ImageDraw.Draw(sheet)
d.text((pad, pad), 'W64 - title-bar ☰ (real QEMU captures, 96 DPI, enlarged with nearest-neighbour)', fill=(0, 0, 0), font=B)
y = pad + 40
for (title, cells), h in zip(grid, rows_h):
    d.text((pad, y), title, fill=(30, 30, 30), font=B)
    for i, (label, im) in enumerate(cells):
        x = pad + i * col
        d.text((x, y + 24), label, fill=(110, 0, 0), font=F)
        sheet.paste(im, (x, y + 44))
    y += h
d.text((pad, y), 'Strip flash: rapid capture (~4.5 ms/frame) of a press on the title-bar ☰ and Esc, after a second tab was opened and closed. Distinct frames only; red = strip visible.', fill=(0, 0, 0), font=F)
y += 30
for chrome, when, frames, counts in flash:
    shown = sum(1 for c in counts if c > 200)
    d.text((pad, y), f'{chrome} {when}: {len(frames)} distinct frames, {shown} with the strip', fill=(30, 30, 30), font=F)
    x = pad
    for fr, c in zip(frames, counts):
        small = fr.resize((210, 48))
        if x + 214 > sheet.width - pad:
            break
        sheet.paste(small, (x, y + 22))
        if c > 200:
            d.rectangle((x - 2, y + 20, x + 211, y + 71), outline=(220, 0, 0), width=2)
        x += 216
    y += 96 + 40 - 40 + 40
d.text((pad, y), 'Owner screenshots (56ccb72): Win7 Basic caption ☰, Win10 ☰ showing the keyboard focus ring.', fill=(0, 0, 0), font=F)
o7 = Image.open('build/w64/owner/win7-owner.png').convert('RGB').crop((50, 70, 230, 100)).resize((540, 90), Image.NEAREST)
o10 = Image.open('build/w64/owner/win10-owner.png').convert('RGB').crop((60, 52, 340, 92)).resize((840, 120), Image.NEAREST)
sheet.paste(o7, (pad, y + 26)); sheet.paste(o10, (pad + 600, y + 26))
sheet.save('build/w64/overview.png')
# Individual crops
for title, cells in grid:
    key = title.lower().replace('windows ', 'win').replace(' - ', '-').replace(' ', '-')
    strip = Image.new('RGB', (sum(im.width + 8 for _, im in cells), max(im.height for _, im in cells)), (255, 255, 255))
    x = 0
    for _, im in cells:
        strip.paste(im, (x, 0)); x += im.width + 8
    strip.save(f'build/w64/{key}.png')
print(sheet.size)
for chrome, when, frames, counts in flash:
    print(chrome, when, counts)
