#!/usr/bin/env python3
"""Check a saved W65 popup sweep: mean WM_DRAWITEM must fit one 60 Hz frame.
Usage: python3 scripts/w65-check-menu.py build/w65/after/*-acceptance.txt
The baseline reports fail this same check (60.7/309 ms mean).
"""
import pathlib
import re
import sys

failed = False
for name in sys.argv[1:]:
    text = pathlib.Path(name).read_text()
    match = re.search(r'DRAW count=(\d+).*?total_us=(\d+)', text)
    count, elapsed = map(int, match.groups()) if match else (0, 0)
    passed = count > 0 and elapsed < count * 16_667
    print(f'{name}: {"PASS" if passed else "FAIL"}, {count} draws, '
          f'{elapsed / max(count, 1):.1f} us mean (budget 16667 us)')
    failed |= not passed
raise SystemExit(int(failed))
