#!/usr/bin/env python3
"""Regenerate exact raw byte fixtures. No trailing newline is added."""
from pathlib import Path

E = b'\x1b'
fixtures = {
    '01-plain-wrap': b'Plain ASCII\r\n' + b'0123456789' * 9,
    '02-controls': b'abcdef\rXY\nZ\b!\tTAB\r\nA\tB\tC',
    '03-cursor': b'first\r\nsecond\r\nthird' + E+b'[2A'+E+b'[3;9H@'+E+b'[1A^',
    '04-erase-line': b'abcdefghij'+E+b'[1;5H'+E+b'[K\r\nabcdefghij'+E+b'[2;5H'+E+b'[1K\r\nabcdef'+E+b'[2K',
    '05-erase-display': b'one\r\ntwo\r\nthree'+E+b'[2;2H'+E+b'[J'+E+b'[1;1HX'+E+b'[1J',
    '06-scroll-region': b'TOP\r\n1\r\n2\r\n3\r\nBOTTOM'+E+b'[2;4r'+E+b'[4;1Hnew\r\nscroll'+E+b'M',
    '07-scroll': (b'scrolling line\r\n'*20)+E+b'[2S'+E+b'[1T',
    '08-sgr-16': b''.join(E+f'[{c}m{c} '.encode() for c in list(range(30,38))+list(range(90,98)))+E+b'[0m',
    '09-sgr-256': E+b'[38;5;196;48;5;22mindexed'+E+b'[38;5;255m white'+E+b'[0m',
    '10-sgr-rgb': E+b'[38;2;1;128;255;48;2;240;20;3mRGB'+E+b'[58:2::10:20:30;4:3m curly'+E+b'[0m',
    '11-sgr-flags': E+b'[1;3;4;7mbold italic underline reverse'+E+b'[0m\r\n'+E+b'[2;5;8;9;53mfaint blink invisible strike overline',
    '12-alt-active': b'PRIMARY'+E+b'[?1049hALTERNATE'+E+b'[3;4Halt cursor',
    '13-alt-return': b'PRIMARY'+E+b'[?1049hALTERNATE'+E+b'[?1049l restored',
    '14-nowrap': E+b'[?7l'+b'0123456789'*6,
    '15-lines': b'one\r\ntwo\r\nthree\r\nfour'+E+b'[2;1H'+E+b'[Linsert'+E+b'[4;1H'+E+b'[M',
    '16-chars': b'abcdefghij'+E+b'[1;3H'+E+b'[2@XY'+E+b'[1;7H'+E+b'[2P'+E+b'[2X',
    '17-title-0': E+b']0;OSC zero title\x07text',
    '18-title-2': E+b']0;old\x07'+E+b']2;new title '+ '日本'.encode()+E+b'\\text',
    '19-utf8-wide': 'café Ελληνικά 日本語 😀🚀\r\n'.encode()+b'A'*39+'界Z'.encode(),
    '20-combining': ('e\u0301 a\u0308\u0301 क् 👩\u200d💻\r\nA' + '\u0301' * 24).encode(),
    '21-invalid-utf8': b'valid\xff\xfeA\xc0\xafB\xed\xa0\x80C\xf4\x90\x80\x80D\xe2(\xa1E\xf0\x9f',
    '22-malformed': b'before'+E+b'[999999999999999999999999mX'+E+b'[1;2\x18after'+E+b']2;cancel\x18end'+E+b'[31',
    '23-truncated-osc': b'visible'+E+b']2;unfinished title',
    '24-modes': E+b'[?1h'+E+b'[?6h'+E+b'[?25l'+E+b'[?2004h'+E+b'[4h'+E+b'[20hMODES',
    '25-empty': b'',
    '26-erase-background': E+b'[41m'+E+b'[2J'+E+b'[3;4H'+E+b'[44m'+E+b'[K'+E+b'[5;6H'+E+b'[48;2;1;2;3m'+E+b'[5X'+E+b'[0m',
}
if __name__ == '__main__':
    for name, data in fixtures.items():
        Path(__file__).with_name(name + '.vt').write_bytes(data)
