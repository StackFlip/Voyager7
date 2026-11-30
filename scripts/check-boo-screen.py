#!/usr/bin/env python3
"""Check centered art and shell restoration in Voyager7 VT replay dumps."""
import pathlib
import re
import zlib

def unpack():
    """The frames from boo.z, which stores each row's lines in frame order
    (\\x03: same as the frame before); see scripts/gen-ghostty-cli.py."""
    streams = [s.split('\n') for s in zlib.decompress(pathlib.Path(
        'crates/voyager7/src/cli/data/boo.z').read_bytes()).decode().split('\0')]
    for lines in streams:
        for index, line in enumerate(lines):
            if line == '\x03':
                lines[index] = lines[index - 1]
    return ['\n'.join(frame) for frame in zip(*streams)]

frames = [f.replace('\x01', '').replace('\x02', '').splitlines() for f in unpack() if f]

def screen(path):
    text = path.read_text()
    rows = []
    for line in text.split('scrollback rows=')[0].splitlines():
        if line.startswith('row '):
            cells = re.findall(r'\[([^]]*)\]:\d+', line)
            rows.append(''.join(re.sub(r'\\u\{([0-9A-F]+)\}',
                lambda m: chr(int(m[1], 16)), c) or ' ' for c in cells))
    return rows

for provider in ('bundled', 'system'):
    for cols, height in ((120, 49), (110, 45)):
        prefix = pathlib.Path(f'build/boo-screen-{provider}-{cols}')
        before = screen(pathlib.Path(f'{prefix}-before.txt'))
        after = screen(pathlib.Path(f'{prefix}-after.txt'))
        assert 'PRIMARY-SCREEN-MARKER' in ''.join(before), (provider, cols, 'missing primary marker')
        assert before == after, (provider, cols, 'primary screen changed')
        playing = screen(pathlib.Path(f'{prefix}-playing.txt'))
        x, y = (cols - 100) // 2, (height - 41) // 2
        art = [row[x:x+100] for row in playing[y:y+41]]
        assert art in frames, (provider, cols, 'centered frame differs from artwork')
        for row, line in enumerate(playing):
            assert not (line[:x] + line[x+100:]).strip(), (provider, cols, 'horizontal remnants')
            if not y <= row < y+41:
                assert not line.strip(), (provider, cols, 'vertical remnants')
        print(f'{provider} {cols}x{height}: exact frame at ({x},{y}); blank margins; primary cells equal')
