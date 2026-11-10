#!/usr/bin/env python3
"""W73 overview: old vs new partial-frame counts and the hover-state crops."""
import re, sys
from PIL import Image, ImageDraw, ImageFont
B = 'build/w73'
F = '/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf'
font, bold, small = ImageFont.truetype(F, 18), ImageFont.truetype(F.replace('Regular', 'Bold'), 22), ImageFont.truetype(F, 15)
def counts(path):
    out = {}
    for line in open(path):
        m = re.match(r'(AB|ABFAST) (old|new) (.*)', line)
        if m:
            kv = dict(x.split('=') for x in m[3].split())
            out[(m[1], m[2])] = kv
    return out
runs = [('win7 run 1 (Basic, no DWM)', f'{B}/win7/win7-acceptance.txt'),
        ('win7 run 2 (Basic, no DWM)', f'{B}/win7-run2/win7-acceptance.txt'),
        ('win10 22H2 (DWM)', f'{B}/win10/win10-acceptance.txt')]
W = 1500
img = Image.new('RGB', (W, 1560), 'white')
d = ImageDraw.Draw(img)
d.text((20, 14), 'W73 notice banner hover flicker: HEAD 4d32b73 (old) vs uncommitted buffered WM_PAINT (new)', font=bold, fill='black')
d.text((20, 46), 'Screen-DC BitBlt of the banner rect in a tight loop while the cursor cycles Dismiss > body > close > outside, 300 cycles (1200 moves) per pass, dwell 25 ms then 8 ms.', font=small, fill='#444')
d.text((20, 66), 'partial = captured frame that matches none of the settled states (rest, Dismiss hot, close hot).', font=small, fill='#444')
y = 100
cols = [20, 330, 440, 560, 700, 860, 990, 1110, 1250]
hdr = ['run', 'build', 'pass', 'captures', 'partial', 'partial %', 'distinct', 'changes', 'per move']
for x, t in zip(cols, hdr):
    d.text((x, y), t, font=font, fill='black')
y += 30
for label, path in runs:
    c = counts(path)
    for build in ('old', 'new'):
        for p in ('AB', 'ABFAST'):
            k = c[(p, build)]
            cap, part = int(k['captures']), int(k['partial'])
            row = [label if build == 'old' and p == 'AB' else '', build, '25 ms' if p == 'AB' else '8 ms', str(cap), str(part),
                   f'{100 * part / cap:.1f}%', k['distinct-partials'], k['changes'], f"{int(k['changes']) / int(k['moves']):.2f}"]
            ink = '#b00020' if part else '#006400'
            for i, (x, t) in enumerate(zip(cols, row)):
                d.text((x, y), t, font=font, fill=ink if i in (4, 5) else 'black')
            y += 26
    d.line((20, y + 2, W - 20, y + 2), fill='#ccc')
    y += 10
d.text((20, y + 4), 'changes per move: 1.00 = every hover change reached the screen as one atomic frame; old shows ~2.8 visible stages per change on win7.', font=small, fill='#444')
y += 40
# Hover-state crops (win7 run 2, both builds, identical config path) at 1x.
d.text((20, y), 'Settled states, win7 run 2 (pixel-identical old vs new in all four states, win7 and win10)', font=bold, fill='black')
y += 34
for i, s in enumerate(['rest', 'dismiss-hover', 'close-hover']):
    x = 20 + i * 490
    d.text((x, y), f'new: {s}', font=font, fill='black')
    im = Image.open(f'{B}/win7-run2/win7-new-{s}.png').convert('RGB')
    img.paste(im, (x, y + 26))
y += 26 + 193 + 14
# Zooms of the changing parts: Dismiss footer and close glyph, old vs new.
d.text((20, y), 'Zoom x4: Dismiss underline and close plate (old | new)', font=font, fill='black')
y += 28
x = 20
for s, box in (('dismiss-hover', (350, 155, 420, 190)), ('close-hover', (385, 0, 420, 35))):
    for build in ('old', 'new'):
        im = Image.open(f'{B}/win7-run2/win7-{build}-{s}.png').convert('RGB').crop(box)
        im = im.resize((im.width * 4, im.height * 4), Image.NEAREST)
        img.paste(im, (x, y + 22)); d.text((x, y), f'{build} {s}', font=small, fill='black')
        x += im.width + 24
y += 22 + 140 + 20
# Old partial frames from win7 (most frequent first), half size.
d.text((20, y), 'Old build: distinct partial frames caught on win7 (most frequent first, half size); new build: none', font=bold, fill='#b00020')
y += 34
sheet = Image.open(f'{B}/win7-run2/win7-old-partials.png').convert('RGB')
n = sheet.height // 193
for i in range(min(n, 12)):
    fr = sheet.crop((0, i * 193, 420, (i + 1) * 193)).resize((210, 96))
    img.paste(fr, (20 + (i % 6) * 245, y + (i // 6) * 110))
    d.rectangle((20 + (i % 6) * 245 - 1, y + (i // 6) * 110 - 1, 20 + (i % 6) * 245 + 210, y + (i // 6) * 110 + 96), outline='#b00020')
y += 230
img = img.crop((0, 0, W, y))
img.save(f'{B}/overview.png')
print(img.size)
