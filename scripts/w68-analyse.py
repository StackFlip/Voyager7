#!/usr/bin/env python3
"""W68: the W66 seam measurement on the W66 probe captures taken with the shield
present (elevated) and absent (normal):
  scripts/w68-analyse.py   (reads build/w68/w66/{normal,elevated}; writes build/w68/w66/seams.txt)
It runs scripts/w66-analyse.py unchanged except for the directory and the two tags.
The W66 exclusions (the ☰ plate rows from the plate to the titles) already cover the
shield, which sits on the plate's rows between the plate and the title.
"""
import pathlib
src = pathlib.Path('scripts/w66-analyse.py').read_text()
for old, new in [("pathlib.Path('build/w66')", "pathlib.Path('build/w68/w66')"),
                 ("['before', 'after']", "['normal', 'elevated']"),
                 ("img('after',", "img('elevated',"),
                 ("raw = root / 'raw'", "raw = root")]:
    assert old in src, old
    src = src.replace(old, new)
exec(compile(src, 'w66-analyse.py (W68)', 'exec'))

# The shield's own pixels and the gaps around it (inside the W66 exclusion band):
# Basic's caption background is horizontally uniform there, so each shield pixel
# must equal the v7_core::shield colour blended over its row's background, and the
# 6 px gap after the plate must equal the normal window's (no title there either).
import importlib.util, re as _re
_spec = importlib.util.spec_from_file_location('mock', 'scripts/w68-mockups.py')
_src = pathlib.Path('scripts/w68-mockups.py').read_text().split('# ---- sheet helpers')[0]
_mock = {}
exec(compile(_src, 'w68-mockups.py', 'exec'), _mock)
from PIL import Image as _Image
_lines = []
_text = (root / 'elevated' / 'win7-acceptance.txt').read_text()
for _chrome in ['basic']:
    _m = _re.search(rf'TITLEMENU {_chrome} (\d+) (\d+) (\d+) (\d+) text=(\d+)', _text)
    _bl, _bt, _br, _bb, _tl = map(int, _m.groups())
    for _state in ['rest', 'inactive', 'restored', 'restored-inactive']:
        _e = _Image.open(root / 'elevated' / f'win7-{_chrome}-{_state}.png').convert('RGB')
        _n = _Image.open(root / 'normal' / f'win7-{_chrome}-{_state}.png').convert('RGB')
        _ox, _oy = 768, 28
        # gap after the plate
        _gap = sum(1 for y in range(_bt - 1, _bb + 1) for x in range(_br, _br + 6)
                   if _e.getpixel((x - _ox, y - _oy)) != _n.getpixel((x - _ox, y - _oy)))
        # shield box from the probe geometry: 6 px after the plate, 13 x 15, centred
        _w, _h, _s = 13, 15, 1
        _sx, _sy = _br + 6, _bt + ((_bb - _bt) - _h + 1) // 2
        _px = _mock['shield'](_w, _h, _s)
        _worst = 0
        for (x, y), (o, q) in _px.items():
            _bg = _e.getpixel((_br + 2 - _ox, _sy + y - _oy))
            # premultiplied colour, as v7_core::shield::colour
            t = y / (_h - 1)
            gl = max(0.0, 0.38 * (1 - y / (_h * 0.45)))
            sh = lambda c: [((c[0][i] + (c[1][i] - c[0][i]) * t) + (255 - (c[0][i] + (c[1][i] - c[0][i]) * t)) * gl) / 255 for i in range(3)]
            bl_, go = sh(_mock['BLUE']), sh(_mock['GOLD'])
            a = min(1.0, o + sum(q))
            if a <= 0:
                continue
            rgb = [bl_[i] * (q[0] + q[3]) + go[i] * (q[1] + q[2]) + _mock['EDGE'][i] / 255 * o for i in range(3)]
            col = [min(255, max(0, int(v / a * 255 + 0.5))) for v in rgb]
            exp = tuple(int(_bg[i] + (col[i] - _bg[i]) * a + 0.5) for i in range(3))
            got = _e.getpixel((_sx + x - _ox, _sy + y - _oy))
            _worst = max(_worst, max(abs(exp[i] - got[i]) for i in range(3)))
        _lines.append(f'{_chrome} {_state:18} gap after the plate vs normal: {_gap} px differ; '
                      f'shield pixels vs model: worst channel error {_worst}')
print('\n'.join(_lines))
with open(root / 'seams.txt', 'a') as _f:
    _f.write('\n'.join(_lines) + '\n')
