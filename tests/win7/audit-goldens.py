"""Check whether x86 snapshot differences are only native capacity hints + CRCs.

Usage: python3 tests/win7/audit-goldens.py EXPECTED_DIR CANDIDATE_DIR
The record CRC32C covers tag + length + payload, excluding its checksum field.
"""
import json
import pathlib
import re
import struct
import sys


def decode(text):
    return bytes(int(token, 16) for line in text.splitlines()
                 for token in line.split('#')[0].split())


def crc32c(data):
    crc = 0xffffffff
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ (0x82f63b78 if crc & 1 else 0)
    return crc ^ 0xffffffff


expected_dir, actual_dir = map(pathlib.Path, sys.argv[1:])
rows = []
for path in sorted(actual_dir.glob('*-v1.hex')):
    text = (expected_dir / path.name).read_text()
    expected, actual = decode(text), decode(path.read_text())
    allowed, pages = set(), []
    for match in re.finditer(r'# offset 0x([0-9a-f]+): page record, payload (\d+) bytes', text):
        start, length = int(match[1], 16), int(match[2])
        assert length >= 20
        allowed.update(range(start + 6, start + 10))
        allowed.update(range(start + 20, start + 22))
        # Record header is u16 tag, u32 length, u32 checksum, then payload.
        checksum_input = actual[start:start + 6] + actual[start + 10:start + 10 + length]
        valid_crc = struct.unpack_from('<I', actual, start + 6)[0] == crc32c(checksum_input)
        pages.append({'offset': hex(start), 'valid_crc': valid_crc,
                      'expected_hyperlink_capacity': struct.unpack_from('<H', expected, start + 20)[0],
                      'actual_hyperlink_capacity': struct.unpack_from('<H', actual, start + 20)[0]})
    diffs = [i for i, (a, b) in enumerate(zip(expected, actual)) if a != b]
    only_hint_and_crc = (len(expected) == len(actual) and bool(pages)
                         and set(diffs) <= allowed and all(p['valid_crc'] for p in pages))
    rows.append({'fixture': path.name, 'bytes': len(actual), 'changed_bytes': len(diffs),
                 'only_page_capacity_and_valid_crc_differ': only_hint_and_crc, 'pages': pages})
    print(path.name, 'only_page_hint_and_valid_crc=', only_hint_and_crc, 'changed_bytes=', len(diffs))
(actual_dir / 'audit.json').write_text(json.dumps(rows, indent=2) + '\n')
if not rows or not all(row['only_page_capacity_and_valid_crc_differ'] for row in rows):
    raise SystemExit(1)
