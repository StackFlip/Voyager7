"""Check the Win7 output-mode fixture from snapshot files produced by vt-default.ps1."""
from pathlib import Path
import re
import sys
import unittest

snapshots = Path(sys.argv.pop(1))

def read(name, kind):
    return (snapshots / f'{name}.{kind}.txt').read_text(encoding='utf-8')

def colored(name, text):
    lines = read(name, 'screen').splitlines()
    row = max(i for i, line in enumerate(lines) if text in line)
    col = lines[row].index(text)
    for style in read(name, 'vt').splitlines():
        match = re.match(rf'^style {row} (\d+)\.\.(\d+) fg=(\S+)', style)
        if match and int(match[1]) <= col <= int(match[2]):
            return match[3]
    raise AssertionError(f'No style for {text} in {name}')

class DefaultVt(unittest.TestCase):
    def test_cmd_type(self):
        self.assertEqual(colored('cmd', 'CMD_TYPE'), '#112233')

    def test_cmd_echo(self):
        self.assertEqual(colored('echo', 'CMD_ECHO'), '#112233')

    def test_powershell_write_host(self):
        self.assertEqual(colored('ps2', 'PS_HOST'), '#112233')

    def test_mixed_output(self):
        screen = read('mixed', 'screen')
        self.assertNotIn('PROBE_FAILED', [line.strip() for line in screen.splitlines()])
        self.assertIn('BEFOREVTAFTER  ZZ OK', screen)
        vt = read('mixed', 'vt')
        row = next(i for i, line in enumerate(screen.splitlines()) if line.startswith('BEFORE'))
        self.assertIn(f'style {row} 0..5 fg=p10', vt)
        self.assertIn(f'style {row} 6..7 fg=#112233', vt)
        self.assertIn(f'style {row} 8..12 fg=p9', vt)
        self.assertIn(f'style {row} 15..16 fg=p11', vt)

    def test_off(self):
        self.assertIn('[38;2;17;34;51mCMD_TYPE', read('off', 'screen'))

    def test_wow64_output_uses_the_scraper_after_vt(self):
        lines = read('wow64', 'screen').splitlines()
        self.assertIn('CMD_TYPE', [line.strip() for line in lines])
        self.assertTrue(any('[38;2;17;34;51mCMD_TYPE' in line for line in lines))

    def test_plain_utf8(self):
        screen = read('utf8', 'screen')
        self.assertIn('END-P08', screen)
        self.assertIn('界語', screen)

    def test_classic_only(self):
        for case in ('classic', 'classicoff'):
            self.assertNotIn('PROBE_FAILED', [line.strip() for line in read(case, 'screen').splitlines()])
            self.assertEqual(colored(case, 'CCCCLASSIC'), 'p10')
            self.assertEqual(colored(case, 'CLASSIC'), 'p14')

if __name__ == '__main__':
    unittest.main(verbosity=2)
