#!/usr/bin/env python3
"""Generate ~350 KiB of deterministic scroll, style, UTF-8 and edit traffic."""
from pathlib import Path

def generate():
    data = bytearray(b'\x1b]2;stress\x07')
    for i in range(4500):
        data.extend((f'\x1b[38;5;{i % 256}m{i:05d}: 日本 e\u0301 🚀 '
                     + '0123456789' * 3 + '\x1b[0m\r\n').encode())
        if i % 17 == 0:
            data.extend(b'\x1b[3;10r\x1b[10;1Hregion\r\n\x1b[r')
        if i % 29 == 0:
            data.extend(b'\x1b[2;3H\x1b[2@XY\x1b[P\x1b[12;1H')
    return bytes(data)

if __name__ == '__main__':
    Path(__file__).with_name('27-stress.vt').write_bytes(generate())
