"""Additional public-API corpus cases for the CRT-free Windows build."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent
CASES = {
    '41-long-title': b'\x1b]2;' + ('terminal-' * 30).encode() + b'\x07title',
    '42-long-grapheme': ('a' + '\u0301' * 64 + ' end').encode(),
    '43-page-churn': b''.join(f'line {i:04d} '.encode() + b'x' * 60 + b'\r\n' for i in range(1000)),
    '44-resize-shrink-wide': ('\x1b[38;2;12;34;56m' + '中a\u0301' * 45).encode(),
    '45-resize-grow-style': b'\x1b[1;44m' + b'wrapped text ' * 80 + b'\x1b[0mend',
    '46-history-disabled-churn': b'\x1b[32m' + b'no history\r\n' * 1000,
}
OPTIONS = {
    '43-page-churn': 'scrollback-max-lines 64\n',
    '44-resize-shrink-wide': 'resize-cols 17\nresize-rows 6\n',
    '45-resize-grow-style': 'resize-cols 63\nresize-rows 18\n',
    '46-history-disabled-churn': 'scrollback-max-bytes 0\n',
}
for name, data in CASES.items():
    (ROOT / (name + '.vt')).write_bytes(data)
    if name in OPTIONS:
        (ROOT / (name + '.vt.options')).write_text(OPTIONS[name])
