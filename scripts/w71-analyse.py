#!/usr/bin/env python3
"""W71 measurements from live captures -> build/w71/analysis.txt.
  scripts/w71-analyse.py
1. Windows 10 vertical alignment, before (build/w70/raw, W70 build) and after
   (build/w71/raw, W71 build), dark and light: caption-button glyph ink rows,
   tab-title rows, the label's cap and x-height rows, the shield's ink rows and
   coverage-weighted centre. Rows are client y; centres are continuous (a row y
   covers y..y+1, so rows 11..20 have centre 16.0).
2. Windows 10 status states from the W71 probe (STATUS and WATCH lines).
3. Windows 7 caption spacing from the W70 probe run on the W71 build: empty
   columns between the icon's artwork, the ☰ plate, the shield and the title.
4. Pixel comparisons: W71 normal vs W70 normal (Windows 10 and 7); Windows 10
   elevated vs normal outside the status.
"""
import pathlib
import re
from PIL import Image, ImageChops

R71 = pathlib.Path('build/w71/raw')
R70 = pathlib.Path('build/w70/raw')
out = []


def p(*a):
    out.append(' '.join(str(x) for x in a))


def shots(path):
    acc = path.read_text() if path.exists() else ''
    s = {}
    for m in re.finditer(r'SHOT (\S+) (-?\d+) (-?\d+) \S+ \S+ \S+ \S+ client (-?\d+) (-?\d+)', acc):
        s[m[1]] = (int(m[4]) - int(m[2]), int(m[5]) - int(m[3]))
    return acc, s


def diff(a, b):
    return sum(abs(x - y) for x, y in zip(a, b))


def ink(im, cx, cy, x0, x1, y0, y1, bg, thr=40):
    """Ink box, per-column tops and bottoms and the weighted centre in client rows."""
    pts = []
    for x in range(x0, x1):
        for y in range(y0, y1):
            w = diff(im.getpixel((cx + x, cy + y)), bg)
            if w > thr:
                pts.append((x, y, w))
    if not pts:
        return None
    ys = [y for _, y, _ in pts]
    xs = [x for x, _, _ in pts]
    tw = sum(w for *_, w in pts)
    cen = sum((y + 0.5) * w for _, y, w in pts) / tw
    cols = {}
    for x, y, _ in pts:
        t, b = cols.get(x, (99, -1))
        cols[x] = (min(t, y), max(b, y))
    return dict(x=(min(xs), max(xs)), y=(min(ys), max(ys)), box=(min(ys) + max(ys) + 1) / 2, ink=cen, cols=cols)


def mode(v):
    return max(set(v), key=v.count)


def text_rows(info):
    """Cap top (min column top), x-height top (most common column top),
    baseline row (most common column bottom)."""
    tops = [t for t, _ in info['cols'].values()]
    bots = [b for _, b in info['cols'].values()]
    cap, xt, base = min(tops), mode(tops), mode(bots)
    return dict(cap=(cap, base), x=(xt, base), cap_c=(cap + base + 1) / 2, x_c=(xt + base + 1) / 2)


def win10_vertical():
    p('1. Windows 10 vertical alignment (client rows; centres continuous)')
    for theme in ['dark', 'light']:
        for build, root, acc_name, state in [
            ('W70', R70 / 'win10-elevated', 'win10-acceptance.txt', f'{theme}-elevated-rest'),
            ('W71', R71 / 'win10-elevated', 'win10-acceptance.txt', f'{theme}-elevated-1tab'),
        ]:
            acc, s = shots(root / acc_name)
            if state not in s:
                p(f'  {theme} {build}: no capture')
                continue
            cx, cy = s[state]
            im = Image.open(root / f'win10-{state}.png').convert('RGB')
            if build == 'W71' and im.getpixel((cx + 300, cy + 20)) == (255, 255, 255):
                # The W71 probe's first elevated shot was blank in 3 of 4 runs
                # (docs §4); the W70 probe's 1-tab shot of the same binary.
                p(f'  {theme} {build}: {state} blank, using the W70 probe\'s rest capture')
                im = Image.open(R71 / f'w70/win10-elevated/win10-{theme}-elevated-rest.png').convert('RGB')
            width = int(re.search(r'width=(\d+)', acc)[1]) if build == 'W71' else 784
            bg = im.getpixel((cx + width - 140, cy + 3))
            glyphs = {n: ink(im, cx, cy, width - 123 + 41 * i, width - 123 + 41 * (i + 1), 1, 32, bg)
                      for i, n in enumerate(['minimize', 'maximize', 'close'])}
            if glyphs['maximize'] is None:
                p(f'  {theme} {build}: {state} not painted yet (cold start), skipped')
                continue
            centre = glyphs['maximize']['box']
            p(f'  {theme} {build}: caption glyph rows ' + ', '.join(
                f"{n} {g['y'][0]}-{g['y'][1]} (centre {g['box']})" for n, g in glyphs.items()))
            tab_bg = im.getpixel((cx + 60, cy + 30))
            tab = ink(im, cx, cy, 48, 160, 6, 30, tab_bg, 150)
            t = text_rows(tab)
            p(f"    tab title: cap {t['cap'][0]}-{t['cap'][1]} (centre {t['cap_c']}), x-height {t['x'][0]}-{t['x'][1]} (centre {t['x_c']})")
            if build == 'W71':
                m = re.search(rf'STATUS {theme}-elevated 1tab shield=(-?\d+) label=(-?\d+)', acc)
                sx, lx = int(m[1]), int(m[2])
                sh = ink(im, cx, cy, sx, sx + 11, 1, 32, bg)
                lab = ink(im, cx, cy, lx, width - 123 - 6, 1, 32, bg, 60)
                lt = text_rows(lab)
                perceived = (lt['cap_c'] + lt['x_c']) / 2
                p(f"    label: x {lab['x'][0]}-{lab['x'][1]}, cap {lt['cap'][0]}-{lt['cap'][1]} (centre {lt['cap_c']}), x-height {lt['x'][0]}-{lt['x'][1]} (centre {lt['x_c']}), mid {perceived}; offset from buttons {perceived - centre:+.2f}")
            else:
                sh = ink(im, cx, cy, 625, 661, 1, 32, bg)
            p(f"    shield ink rows {sh['y'][0]}-{sh['y'][1]} x {sh['x'][0]}-{sh['x'][1]}: box centre {sh['box']} ({sh['box'] - centre:+.2f}), ink centre {sh['ink']:.2f} ({sh['ink'] - centre:+.2f}) against the buttons' {centre}")


def win10_states():
    p('')
    p('2. Windows 10 status states (W71 probe)')
    for kind in ['elevated', 'normal']:
        acc = (R71 / f'win10-{kind}/win10-acceptance.txt')
        if not acc.exists():
            continue
        text = acc.read_text()
        for line in text.splitlines():
            if line.startswith(('STATUS', 'WATCH', 'RESULT', 'FAIL')):
                p('  ' + re.sub(r'burst (\d+ distinct of \d+ captures).*', r'burst \1', line))


def win7_spacing():
    p('')
    p('3. Windows 7 caption spacing (W70 probe on the W71 build; empty columns between artwork)')
    for kind in ['elevated', 'normal']:
        root = R71 / f'w70/win7-{kind}'
        acc, s = shots(root / 'win7-acceptance.txt')
        for chrome in ['basic', 'classic', 'hc']:
            m = re.search(rf'TITLEMENU {chrome}-{kind} (-?\d+) (-?\d+) (-?\d+) (-?\d+) text=(-?\d+) shield=(.*)', acc)
            if not m:
                continue
            name = f'{chrome}-{kind}-rest'
            if name not in s:
                continue
            im = Image.open(root / f'win7-{name}.png').convert('RGB')
            ox = int(re.search(rf'SHOT {name} (-?\d+)', acc)[1])
            pl, pt, pr, pb, tl = (int(m[i]) - (ox if i in (1, 3, 5) else 0) for i in range(1, 6))
            y = (pt + pb) // 2 - int(re.search(rf'SHOT {name} \S+ (-?\d+)', acc)[1])
            ref = im.getpixel((pl - 1, y))
            # icon artwork: last column left of the plate that differs from the gap
            icon = max(x for x in range(pl - 30, pl) if diff(im.getpixel((x, y)), ref) > 20)
            line = f'  {chrome} {kind}: icon art ends {icon}, plate {pl}..{pr}: icon->plate {pl - icon - 1} px'
            if m[6].strip():
                sl, st, sr, sb = (int(v) for v in m[6].split())
                sl -= ox
                sr -= ox
                line += f', plate->shield {sl - pr} px, shield->title {tl - sr} px'
            else:
                line += f', plate->title {tl - pr} px'
            sm = re.search(rf'STRIPCAPTION {chrome}-{kind} menu=0 text=(-?\d+) shield=(-?\d+) ', acc)
            if sm:
                line += f'; strip shown: shield at {int(sm[2]) - ox} (= plate left {pl})'
            p(line)


def compare(a, b, box=None):
    if not (a.exists() and b.exists()):
        return None
    x, y = Image.open(a).convert('RGB'), Image.open(b).convert('RGB')
    if x.size != y.size:
        return f'size {x.size} vs {y.size}'
    d = ImageChops.difference(x, y)
    if box:
        d = d.crop(box)
    bb = d.getbbox()
    n = sum(1 for px in d.getdata() if px != (0, 0, 0)) if bb else 0
    return f'{n} px differ' + (f' in {bb}' if bb else '')


def pixels():
    p('')
    p('4. Pixel comparisons')
    for dom, kinds in [('win10', ['normal']), ('win7', ['normal'])]:
        for kind in kinds:
            new, old = R71 / f'w70/{dom}-{kind}', R70 / f'{dom}-{kind}'
            same, other = 0, []
            for f in sorted(old.glob(f'{dom}-*.png')):
                r = compare(f, new / f.name)
                if r is None:
                    continue
                if r.startswith('0 px'):
                    same += 1
                else:
                    other.append(f'{f.name}: {r}')
            p(f'  {dom} {kind}: W71 vs W70 build, {same} identical of {same + len(other)}')
            for o in other:
                p('    ' + o)
    # Windows 10 elevated vs normal (W71 probe), outside the status region.
    acc, s = shots(R71 / 'win10-elevated/win10-acceptance.txt')
    same, other = 0, []
    for f in sorted((R71 / 'win10-elevated').glob('win10-*-elevated-*.png')):
        if 'burst' in f.name:
            continue
        g = R71 / 'win10-normal' / f.name.replace('-elevated-', '-normal-')
        if not g.exists():
            continue
        a, b = Image.open(f).convert('RGB'), Image.open(g).convert('RGB')
        if a.size != b.size:
            other.append(f'{f.name}: size')
            continue
        d = ImageChops.difference(a, b)
        bb = d.getbbox()
        if bb is None:
            same += 1
            continue
        other.append(f'{f.name}: differs in {bb}')
    p(f'  win10 W71 elevated vs normal: {same} identical, {len(other)} differ only where listed (the status)')
    for o in other:
        p('    ' + o)
    # The same for the W70 probe's states (rest, hover, menu, maximized) on the W71 build.
    same, other = 0, []
    for f in sorted((R71 / 'w70/win10-elevated').glob('win10-*-elevated-*.png')):
        g = R71 / 'w70/win10-normal' / f.name.replace('-elevated-', '-normal-')
        if not g.exists():
            continue
        d = ImageChops.difference(Image.open(f).convert('RGB'), Image.open(g).convert('RGB')).getbbox()
        if d is None:
            same += 1
        else:
            other.append(f'{f.name}: differs in {d}')
    p(f'  win10 W70 probe on the W71 build, elevated vs normal: {same} identical, {len(other)} differ where listed')
    for o in other:
        p('    ' + o)


win10_vertical()
win10_states()
win7_spacing()
pixels()
pathlib.Path('build/w71/analysis.txt').write_text('\n'.join(out) + '\n')
print('\n'.join(out))
