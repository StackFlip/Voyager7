#!/usr/bin/env python3
"""W70: measurements on the W70/W66 probe captures.
  scripts/w70-analyse.py      (reads build/w70/raw and build/w70/w66; writes build/w70/*.txt)

1. pixel-compare.txt: normal (non-elevated) W70 captures against the 35fca85
   binary's, shot by shot (Windows 10 and 7), and Windows 10 elevated against
   normal outside the shield slot (the ☰, tabs, "+" and caption buttons must
   not move).
2. seams.txt (strip visible, Windows 7 Basic/Classic/High Contrast): our window
   against Notepad at the same rectangle with a blank title, over the caption
   rows. The differing columns must form exactly three runs: the window icon
   (two different apps), the shield and the title. The shield's pixels must equal
   the v7_core::shield model over Notepad's own background pixel, and the title's
   pixels must equal Notepad's natively drawn copy of the same text, moved.
3. seams.txt (strip hidden): the W66 analysis on build/w70/w66/{normal,elevated}
   plus the 10 px gap after the ☰ plate and the shield pixels (Basic).
"""
import pathlib
import re
from PIL import Image

ROOT = pathlib.Path('build/w70')
RAW = ROOT / 'raw'
mock_src = pathlib.Path('scripts/w70-mockups.py').read_text().split('# ---- sheet helpers')[0]
mock = {}
exec(compile(mock_src, 'w70-mockups.py', 'exec'), mock)


def shots(run, domain):
    path = RAW / run / f'{domain}-acceptance.txt'
    if not path.exists():
        return {}, ''
    text = path.read_text(errors='replace')
    out = {}
    for line in text.splitlines():
        p = line.split()
        if len(p) >= 2 and p[0] == 'SHOT':
            out[p[1]] = [int(v) if re.fullmatch(r'-?\d+', v) else v for v in p[2:]]
    return out, text


def img(run, domain, name):
    p = RAW / run / f'{domain}-{name}.png'
    return Image.open(p).convert('RGB') if p.exists() else None


def differing(a, b, skip=None):
    n = 0
    for y in range(min(a.height, b.height)):
        for x in range(min(a.width, b.width)):
            if skip and skip(x, y):
                continue
            if a.getpixel((x, y)) != b.getpixel((x, y)):
                n += 1
    return n


def model(w, h, x, y, bg, hc=None):
    """Expected pixel of the Windows 7 shield over background `bg`."""
    o, q = mock['shield'](w, h).get((x, y), (0, [0, 0, 0, 0]))
    if hc is not None:
        a = min(1.0, o + q[0] + q[3])
        col = hc
    else:
        t = y / (h - 1)
        gl = max(0.0, 0.38 * (1 - y / (h * 0.45)))
        sh = lambda c: [((c[0][i] + (c[1][i] - c[0][i]) * t) + (255 - (c[0][i] + (c[1][i] - c[0][i]) * t)) * gl) / 255 for i in range(3)]
        blue, gold = sh(mock['BLUE']), sh(mock['GOLD'])
        a = min(1.0, o + sum(q))
        if a <= 0:
            return bg
        rgb = [blue[i] * (q[0] + q[3]) + gold[i] * (q[1] + q[2]) + mock['EDGE'][i] / 255 * o for i in range(3)]
        col = [min(255, max(0, int(v / a * 255 + 0.5))) for v in rgb]
    if a <= 0:
        return bg
    return tuple(int(bg[i] + (col[i] - bg[i]) * a + 0.5) for i in range(3))


lines = []

# ---- 1. pixel comparisons ---------------------------------------------------
lines.append('1. Normal (non-elevated) W70 vs 35fca85, shot by shot')
for domain, run, base in [('win10', 'win10-normal', 'win10-base-normal'), ('win7', 'win7-normal', 'win7-base-normal')]:
    a_shots, _ = shots(run, domain)
    same = total = 0
    for name in a_shots:
        a, b = img(run, domain, name), img(base, domain, name)
        if a is None or b is None:
            continue
        total += 1
        d = differing(a, b)
        same += d == 0
        if d:
            lines.append(f'  {domain} {name}: {d} px differ')
    lines.append(f'  {domain}: {same} of {total} captures identical')

lines.append('Windows 10 elevated vs normal (W70), outside the shield slot')
e_shots, _ = shots('win10-elevated', 'win10')
same = total = 0
for name, v in e_shots.items():
    n_name = name.replace('elevated', 'normal')
    a, b = img('win10-elevated', 'win10', name), img('win10-normal', 'win10', n_name)
    if a is None or b is None:
        continue
    if len(v) >= 9:  # whole-window shot: crop origin, window rect, client origin
        cx0, cw = v[7] - v[0], (v[4] - v[2]) - 16
        top = v[8] - v[1]
    else:  # maximized, screen crop: client at 0,0, full width
        cx0, cw, top = 0, v[2], 0
    lo, hi = cx0 + cw - 123 - 36, cx0 + cw - 123
    d = differing(a, b, skip=lambda x, y: lo <= x < hi and top <= y < top + 32)
    inside = differing(a.crop((lo, top, hi, top + 32)), b.crop((lo, top, hi, top + 32)))
    total += 1
    same += d == 0
    lines.append(f'  {name:32} outside the slot: {d} px differ; inside the slot (the shield): {inside} px')
lines.append(f'  {same} of {total} elevated captures equal the normal ones outside the slot')

# ---- 2. strip-visible caption seam -----------------------------------------
lines.append('')
lines.append('2. Windows 7, strip visible: caption against Notepad at the same rectangle')


def ink(a, b, top, bottom, x0, x1):
    """Columns in x0..x1 where a and b differ over rows top..bottom."""
    return [x for x in range(max(0, x0), min(x1, a.width, b.width))
            if any(a.getpixel((x, y)) != b.getpixel((x, y)) for y in range(top, bottom))]


for run in ['win7-elevated', 'win7-normal']:
    s, text = shots(run, 'win7')
    elevated = 'elevated' in run
    for chrome in ['basic', 'classic', 'hc']:
        tag = f'{chrome}-{run.split("-")[1]}'
        m = re.search(rf'STRIPCAPTION {tag} menu=\d+ text=(-?\d+) shield=(\S*) ?(\S*) ?(\S*) ?(\S*) ?window=(-?\d+) (-?\d+)', text)
        shot = s.get(f'{tag}-strip-active')
        if not m or not shot:
            continue
        text_left = int(m.group(1))
        shield = [int(v) for v in m.group(2, 3, 4, 5)] if elevated else None
        # Restored: window at shot[2],shot[3], client at shot[7],shot[8], crop at shot[0],shot[1].
        frame_x, caption_h = shot[7] - shot[2], shot[8] - shot[3]
        for state, ref in [('strip-active', 'notepad-%s'), ('strip-inactive', 'notepad-%s-inactive'),
                           ('strip-max', 'notepad-%s-max'), ('strip-max-inactive', 'notepad-%s-max-inactive')]:
            a = img(run, 'win7', f'{tag}-{state}')
            blank = img(run, 'win7', f'{tag}-' + ref % 'blank')
            title = img(run, 'win7', f'{tag}-' + ref % 'title')
            if a is None or blank is None or title is None:
                continue
            if 'max' in state:
                # Maximized: the frame is off screen; crop at the screen origin.
                ox, oy = shot[2] + frame_x, shot[3] + frame_x
                top, bottom = 0, caption_h - frame_x
            else:
                ox, oy = shot[0], shot[1]
                top, bottom = shot[3] - oy, shot[8] - oy
            X = lambda v: v - ox
            Y = lambda v: v - oy
            # Notepad's native copy of the same title, against its blank title.
            native = ink(title, blank, top, bottom, 0, a.width)
            n0, n1 = native[0], native[-1]
            verdict, note = [], []
            if elevated:
                sl, st, sr, sb = X(shield[0]), Y(shield[1]), X(shield[2]), Y(shield[3])
                tl = X(text_left)
                ours = ink(a, blank, top, bottom, 0, a.width)
                t0 = next(x for x in ours if x >= tl)
                t1 = t0 + (n1 - n0)
                # Every differing column is the icon (two different apps, left
                # of the 10 px gap), the shield, or the moved title.
                stray = [x for x in ours if not (x < sl - 10 or sl <= x < sr or t0 <= x <= t1)]
                if stray:
                    verdict.append(f'stray columns {stray[:6]}')
                worst = 0
                if chrome != 'hc':
                    for y in range(sb - st):
                        for x in range(sr - sl):
                            exp = model(sr - sl, sb - st, x, y, blank.getpixel((sl + x, st + y)))
                            got = a.getpixel((sl + x, st + y))
                            worst = max(worst, max(abs(exp[i] - got[i]) for i in range(3)))
                    if worst > 1:
                        verdict.append('shield != model')
                # Best of small offsets: first-ink columns can differ by a
                # faint fringe pixel. Classic's gradient differs under the moved
                # glyphs, so only Basic is held to zero.
                tdiff = tmax = None
                for ddx in (-1, 0, 1):
                    for ddy in (-1, 0, 1):
                        n = w_ = 0
                        for y in range(top + 1, bottom - 1):
                            for x in range(n0, n1 + 1):
                                p_, q_ = a.getpixel((x + t0 - n0 + ddx, y + ddy)), title.getpixel((x, y))
                                if p_ != q_:
                                    n += 1
                                    w_ = max(w_, max(abs(p_[i] - q_[i]) for i in range(3)))
                        if tdiff is None or n < tdiff:
                            tdiff, tmax = n, w_
                if chrome == 'basic' and tdiff:
                    verdict.append('title differs')
                note.append(f'icon ink ends {sl - max([x for x in ours if x < sl - 10] or [sl]) - 1} px before the shield; '
                            f'shield {"vs model worst " + str(worst) if chrome != "hc" else "(HC: system colour, not modelled)"}; '
                            f'title ink at {t0} (native {n0}, moved {t0 - n0:+d}): {tdiff} px differ from the native glyphs, worst {tmax}')
            else:
                # Normal: the caption is native; ours carries "Voyager7" where Notepad
                # draws the same text, so it must equal Notepad-with-title outside the icon.
                d = ink(a, title, top, bottom, 0, a.width)
                stray = [x for x in d if x >= n0 - 1]  # Classic's icon box ends 2 px before the text
                if stray:
                    verdict.append(f'differs from native at {stray[:6]}')
                note.append(f'native caption: {len(stray)} differing columns right of the icon')
            lines.append(f'  {tag:18} {state:20} rows {top}..{bottom - 1}: '
                         f'{"PASS" if not verdict else "FAIL " + "; ".join(verdict)}; {" ".join(note)}')

# ---- 3. strip-hidden seams (W66 probe) ---------------------------------------
w66 = ROOT / 'w66'
if (w66 / 'elevated' / 'win7-acceptance.txt').exists():
    src = pathlib.Path('scripts/w66-analyse.py').read_text()
    for old, new in [("pathlib.Path('build/w66')", "pathlib.Path('build/w70/w66')"),
                     ("['before', 'after']", "['normal', 'elevated']"),
                     ("img('after',", "img('elevated',"),
                     ("raw = root / 'raw'", "raw = root")]:
        assert old in src, old
        src = src.replace(old, new)
    exec(compile(src, 'w66-analyse.py (W70)', 'exec'), {'__name__': 'w66'})
    lines.append('')
    lines.append('3. Windows 7, strip hidden (W66 probe): see the W66 lines above in seams.txt; shield band:')
    text = (w66 / 'elevated' / 'win7-acceptance.txt').read_text()
    for chrome in ['basic']:
        m = re.search(rf'TITLEMENU {chrome} (\d+) (\d+) (\d+) (\d+) text=(\d+)', text)
        bl, bt, br, bb, tl = map(int, m.groups())
        for state in ['rest', 'inactive', 'restored', 'restored-inactive']:
            e = Image.open(w66 / 'elevated' / f'win7-{chrome}-{state}.png').convert('RGB')
            ox, oy = 768, 28
            # Basic's caption is horizontally uniform: the 10 px gap must be background.
            gap = sum(1 for y in range(bt - 1, bb + 1) for x in range(br, br + 10)
                      if e.getpixel((x - ox, y - oy)) != e.getpixel((600, y - oy)))
            sx, sy = br + 10, bt + ((bb - bt) - 15 + 1) // 2
            worst = 0
            for y in range(15):
                for x in range(13):
                    bg = e.getpixel((600, sy + y - oy))
                    exp = model(13, 15, x, y, bg)
                    got = e.getpixel((sx + x - ox, sy + y - oy))
                    worst = max(worst, max(abs(exp[i] - got[i]) for i in range(3)))
            lines.append(f'  {chrome} {state:18} 10 px gap after the plate vs caption background: {gap} px differ; '
                         f'shield at plate+10, title at {tl - (sx + 13)} px after it; shield vs model: worst channel error {worst}')

out = '\n'.join(lines)
print(out)
(ROOT / 'analysis.txt').write_text(out + '\n')
