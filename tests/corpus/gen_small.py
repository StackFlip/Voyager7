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
# History uses distinct labels/styles so pruning and partial-region leakage show up.
history = b''.join(E + f'[38;5;{i + 20}mhistory-{i:03d}\r\n'.encode()
                   for i in range(30)) + E + b'[0m'
fixtures.update({
    '28-scrollback-styles': history,
    '29-scrollback-region': history + E+b'[3;8r'+E+b'[8;1H' +
        b''.join(f'REGION-{i:02d}\r\n'.encode() for i in range(25)),
    '30-scrollback-limit': b''.join(f'limit-{i:04d}\r\n'.encode() for i in range(6000)),
    '31-scrollback-disabled': history,
    '32-alt-primary-retained': history + E+b'[1;3;31mPRIMARY'+E+b'[?1049h'+
        E+b'[0;44mALTERNATE'+E+b'[4;7Halt still active',
    '33-decsc-saved': E+b'[3;10r'+E+b'[?6h'+E+b'[2;7H'+E+b'[1;31;44m'+E+b'7'+
        E+b'[?6l'+E+b'[0m'+E+b'[9;2Hmutated',
    '34-decsc-restored': E+b'[3;10r'+E+b'[?6h'+E+b'[2;7H'+E+b'[1;31;44m'+E+b'7'+
        E+b'[?6l'+E+b'[0m'+E+b'[9;2Hmutated'+E+b'8RESTORED',
    '35-1048-restored': E+b'[3;10r'+E+b'[?6h'+E+b'[2;7H'+E+b'[3;32m'+E+b'[?1048h'+
        E+b'[?6l'+E+b'[0m'+E+b'[10;1Hchanged'+E+b'[?1048lRESTORED',
    '36-1049-restored': history+E+b'[3;10r'+E+b'[?6h'+E+b'[2;7H'+E+b'[1;35m'+
        E+b'[?1049h'+E+b'[?6l'+E+b'[0;46mALT'+E+b'[?1049lRESTORED',
    '37-clear-scrollback': history+E+b'[3J',
    '38-resize-reflow': b''.join(E+b'[32m'+f'wrapped-{i:02d}:'.encode()+
        b'abcdefghijklmnopqrstuvwxyz0123456789'*2+E+b'[0m\r\n' for i in range(20)),
    '39-alt-inactive-retained': b'PRIMARY'+E+b'[?47h'+E+b'[1;34mALT RETAINED'+E+b'[?47l',
    '40-1048-saved': E+b'[3;10r'+E+b'[?6h'+E+b'[2;7H'+E+b'[3;32m'+E+b'[?1048h'+
        E+b'[?6l'+E+b'[0m'+E+b'[10;1Hchanged',
})
fixture_options = {
    '30-scrollback-limit': 'scrollback-max-lines 3\n',
    '31-scrollback-disabled': 'scrollback-max-bytes 0\n',
    '38-resize-reflow': 'resize-cols 23\nresize-rows 8\n',
}
if __name__ == '__main__':
    for name, data in fixtures.items():
        Path(__file__).with_name(name + '.vt').write_bytes(data)
    for name, data in fixture_options.items():
        Path(__file__).with_name(name + '.vt.options').write_text(data, encoding='ascii')
