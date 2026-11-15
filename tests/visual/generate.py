#!/usr/bin/env python3
"""Regenerate the original Voyager7 visual fixtures using only the stdlib.
Run from any directory; scripts and README are maintained separately.
"""
from pathlib import Path
import colorsys

ROOT = Path(__file__).resolve().parent
E = "\x1b"
R = E + "[0m"
RULER = "1234567890" * 7


def write(name, text, crlf=True):
    text = text.replace("\r\n", "\n")
    ROOT.joinpath(name).write_bytes(text.replace("\n", "\r\n" if crlf else "\n").encode("utf-8"))


def grid(start, end, count=16):
    return "\n".join("U+%04X  " % n + "".join(chr(c) for c in range(n, min(n+count, end+1)))
                     for n in range(start, end+1, count))


ORIGINAL = 'Box drawing: every solid border should connect.\n┌──────────────────────────────┐\n│ Light                        │\n├──────────────┬───────────────┤\n│              │               │\n└──────────────┴───────────────┘\n┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓\n┃ Heavy                        ┃\n┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛\n╔══════════════════════════════╗\n║ Double                       ║\n╚══════════════════════════════╝\n\nEmoji (each group should align with the closing | below):\n|😀😁😂🤣😊😉😍🫣🤯🥳|\n|👍👎🙌🤝✌️🤟🤲🙏👋🤌|\n|🐶🐱🐭🐹🐰🦊🐻🐼🐨🦁|\n|🌸🌻🌲🌴🌵🌊🌞🌧️🌈❄️|\n|🍎🍌🍕🍔🍣🍩🍪☕🍷🍺|\n|🚗🚲✈️🚀⌚💡📱💻🔑🧭|\n|12345678901234567890|\n❤️💔⭐⚡🔥❗✅🔒🎯🎵\n\nPresentation selectors:\nBare lightning (configured font): ⚡\nExplicit text:  ⚡︎ ❤︎ ✈︎\nExplicit emoji: ⚡️ ❤️ ✈️\nMixed: ❤︎❤️❤︎❤️\n\n\x1b[1mBold emoji: 😀👍🐱❤️✈️\x1b[0m\n\x1b[42m\x1b[30m Powerline arrows \x1b[49m\x1b[32m\ue0b0\x1b[0m\n\x1b[32m\ue0b2\x1b[42m\x1b[30m Same font glyphs \x1b[0m\n\x1b[31m┌──── red border ────┐\x1b[0m\n\x1b[31m│                    │\x1b[0m\n\x1b[31m└────────────────────┘\x1b[0m\n'

SECTIONS = [
    ('Original samples (all prior cases retained)', ORIGINAL.rstrip('\n')),
    ('Arabic, Persian, Urdu and Hebrew', '''Logical Unicode text: compare joining, mark placement and BiDi policy.
Isolated letters: ا ب ت ث ج ح خ د ر س ش ص ض ط ظ ع غ ف ق ك ل م ن ه و ي
Joined words: العربية مرحبا بالعالم ببب تتت سسس ممم
Lam-alef: لا لأ لإ لآ   presentation forms: ﻻ ﻷ ﻹ ﻵ
Harakat: اَلْعَرَبِيَّةُ مُحَمَّدٌ بِسْمِ اللَّهِ
Arabic digits: ٠١٢٣٤٥٦٧٨٩   Persian digits: ۰۱۲۳۴۵۶۷۸۹
Persian: پ چ ژ گ ک ی فارسی   Urdu: ٹ ڈ ڑ ں ھ ہ ے اردو
Hebrew: שלום עולם שָׁלוֹם עוֹלָם  אבגדהוזחטיכלמנסעפצקרשת
LTR [العربية 123, 45.67!] / file.txt (שלום 2026) END
العربية: Voyager7 (v1.2), 123 + ٤٥٦ = ? البريد user@example.com
Explicit RLI isolate: [⁧العربية 123 (أ)⁩] / LTR end
Correct: joining/marks stay with their bases; BiDi ordering varies by terminal.'''),
    ('World scripts and CJK cell alignment', '''Columns: each CJK/Hangul row has ten wide glyphs (20 cells).
|12345678901234567890|
|中文日本語漢字天地人|
|가나다라마바사아자차|
Hangul composition: 한글 / 한글
Devanagari: हिन्दी क्ष त्र ज्ञ कि की कु कू के कै को कौ
Thai: ภาษาไทย กิ กี กึ กื กุ กู ก่ ก้ ก๊ ก๋ น้ำ
Tamil: தமிழ் கி கீ கு கூ கெ கே கை கொ கோ கௌ
Greek: ΑΒΓΔΕΖΗΘ αβγδεζηθ άέήίόύώ ΐ ΰ
Cyrillic: АБВГДЕЁЖЗИЙКЛМНОП абвгдеёжзийклмноп Україна
Correct: marks attach without phantom cells; wide right bars meet the ruler.'''),
    ('Latin-1 and Latin Extended A-G / Additional',
     'U+0080-009F are C1 controls, deliberately not emitted.\n'
     'NBSP U+00A0 and soft hyphen U+00AD may be invisible.\n' + grid(0xA0, 0xFF) + '\n' + grid(0x100, 0x24F) + '\nLatin Extended Additional\n' + grid(0x1E00, 0x1EFF) +
     '\nLatin Extended C\n' + grid(0x2C60, 0x2C7F) +
     '\nLatin Extended D\n' + grid(0xA720, 0xA7FF) +
     '\nLatin Extended E\n' + grid(0xAB30, 0xAB6F) +
     '\nLatin Extended F\n' + grid(0x10780, 0x107BF) +
     '\nLatin Extended G (unassigned slots may be blank/tofu)\n' + grid(0x1DF00, 0x1DFFF)),
    ('Combining, zero-width and emoji clusters', '''Precomposed / decomposed: é / é   Å / Å   ñ / ñ   ö / ö
Stacked: ạ́ ế o̸ x⃗ n̈́   leading mark on dotted circle: ◌́
ZWNJ / ZWJ: می‌روم / می‍روم   Latin: A‌B A‍B
ZWJ: 👩‍💻 👨‍👩‍👧‍👦 🏳️‍🌈 👩‍🚀 👨‍❤️‍👨
Flags: 🇱🇧 🇺🇸 🇯🇵 🇺🇳   skin tones: 👍🏻 👍🏼 👍🏽 👍🏾 👍🏿 👩🏽‍💻
Keycaps: 0️⃣ 1️⃣ 2️⃣ 9️⃣ #️⃣ *️⃣
VS15 text: ☎︎ ☀︎ ♥︎ ⚙︎   VS16 emoji: ☎️ ☀️ ♥️ ⚙️
|éééééééééé| <- ten cells, same bar column below
|1234567890|
Correct: no detached accents; supported ZWJ sequences form single clusters.
Emoji width/presentation varies with fonts and terminal Unicode version.'''),
    ('Complete box drawing U+2500-257F', grid(0x2500, 0x257F) + '''
╭──────╮ ┏━━━━━━┓ ╔══════╗ ┌──╥──┐
│round │ ┃heavy ┃ ║double║ │  ║  │
╰──────╯ ┗━━━━━━┛ ╚══════╝ ╞══╬══╡
┌┄┄┄┄┄┄┐ ┏┅┅┅┅┅┅┓        │  ║  │
┆ dash ┆ ┇ dash ┇        └──╨──┘
└┄┄┄┄┄┄┘ ┗┅┅┅┅┅┅┛
Correct: solid joins touch, double lines stay parallel, dashes stay distinct.'''),
    ('Blocks, shades, quadrants and geometric shapes', grid(0x2580, 0x259F) + '\n' + grid(0x25A0, 0x25FF) + '''
████████████████ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓ ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒ ░░░░░░░░░░░░░░░░
▛▀▀▀▀▜ ▗▄▄▄▄▖ ▙▄▄▄▄▟ ▐▌▐▌▐▌
Correct: full blocks tile without seams; shades have uniform density.'''),
    ('Sextants and legacy computing (font support varies)',
     'All sextants U+1FB00-1FB3B; remaining legacy block follows.\n' +
     grid(0x1FB00, 0x1FBFF) + '\nUnassigned slots may show tofu; glyph availability depends on Unicode/font version.'),
    ('Complete braille patterns U+2800-28FF', grid(0x2800, 0x28FF) +
     '\nCorrect: dots stay on a consistent 2 by 4 lattice; U+2800 is blank.'),
    ('Powerline and Nerd Font (requires a patched Nerd Font)',
     'Full requested PUA span; unused slots depend on font/version.\n' + grid(0xE0A0, 0xE0D4) + '\n' +
     E+'[30;44m  main '+E+'[34;42m'+E+'[30m ~/Voyager7 '+E+'[32;43m'+E+'[30m ✔ 0 '+E+'[33;49m'+R+'\n'+
     'Arrows:      rounded:      flame:    \n'
     'Pixelated:      trapezoid:  \n'
     'Nerd icons: \uf120 terminal  \uf07c folder  \ue0a0 branch  \uf09b git  \ue7a8 Rust\n'
     'Correct with matching font: segment boundaries meet backgrounds without gaps.'),
    ('SGR styles (extended styles optional)', '\n'.join(
        E+'['+code+'m'+label+' | ABC abc 012 العربية é ───'+R
        for code,label in [('1','bold'),('2','dim'),('3','italic'),('4','underline'),
        ('4:1','single 4:1'),('4:2','double 4:2'),('4:3','curly 4:3'),
        ('4:4','dotted 4:4'),('4:5','dashed 4:5'),('4;58;2;255;80;0','orange underline 58'),
        ('5','blink (may be steady)'),('7','inverse'),('8','invisible (blank sample)'),
        ('9','strikethrough'),('53','overline')]) + '\n'+
        'Invisible between bars: |'+E+'[8mSECRET'+E+'[28m| <- six blank cells\n'
        'Correct: each following row returns to default style; extended styles may be ignored.'),
    ('Programming ligatures and OSC 8 hyperlink',
     '-> => != === <= >= :: ...  == !== <=> <- --> <-> := && || ++ -- **\n'
     'Correct: ligatures (if enabled in font) retain the original total cell advance.\n' +
     E+']8;;https://example.com/'+E+'\\Open example.com (OSC 8, optional)'+E+']8;;'+E+'\\\n'
     'After link: ordinary text, no leaked hyperlink.'),
    ('Wide character at the right edge (set width to 80)',
     'At 80 columns: 79 ASCII cells then a wide CJK glyph; it must move intact.\n'+
     '1234567890'*7+'123456789'+'界|END\n'+
     'At 80 columns: 78 ASCII cells then a wide glyph fitting exactly.\n'+
     '1234567890'*7+'12345678'+'界|END\n'+
     'Correct: no half glyph, overwritten neighbour or missing END; also resize.')
]


def unicode_demo():
    lines = []
    for title, body in SECTIONS:
        lines += ['', '=== ' + title + ' ===', RULER] + body.split('\n')
    write('unicode.ans', R + '\n'.join(lines) + '\n' + R)


def fallbacks():
    # These demos are excluded from "all" even on shells using these snapshots.
    write('cursor.ans', R + 'CURSOR fallback: shapes 1/2 block, 3/4 underline, 5/6 bar.\n'
          'Use demo.ps1 or demo.sh cursor to inspect each shape at a pause.\n' + R)
    write('screen.ans', R + 'SCREEN fallback: alternate-screen and scroll-region checks need pauses.\n'
          'Use demo.ps1 or demo.sh screen; main-screen sentinel must return.\n' + R)
    write('sync.ans', R + 'SYNC fallback: synchronized output needs timed frames.\n'
          'Use demo.ps1 or demo.sh sync; only COMPLETE frames should appear.\n' + R)
    write('palette.ans', R + 'PALETTE fallback: current theme samples (no queries or changes).\n' +
          E+'[31m palette index 1 '+R+E+'[39;49m default foreground/background '+R+'\n'
          'Use demo.sh palette for optional OSC queries.\n' + R)


def colors():
    text = R+'16 COLOURS: fg columns 0-15, bg rows 0-15; labels use their tested fg.\n'
    text += '      '+''.join('%4d' % x for x in range(16))+'\n'
    for bg in range(16):
        text += R+'%02d bg ' % bg
        for fg in range(16):
            f = 30+fg if fg<8 else 90+fg-8
            b = 40+bg if bg<8 else 100+bg-8
            text += E+'[%d;%dm%4d' % (f,b,fg)+R
        text += '\n'
    text += '\nBold base colours vs explicit bright (bold may change weight, colour, or both):\n'
    for i in range(8):
        text += E+'[1;%dm bold %d ' % (30+i,i)+R+E+'[%dm bright %d ' % (90+i,i+8)+R+'\n'
    text += '\nDefaults and inverse: compare pairs; 27 clears inverse, 39/49 reset only colours.\n'
    for code,label in [('39;49','default'),('7;39;49','inverse defaults'),('7;31;44','inverse red/blue'),
                       ('31;44','red/blue'),('31;44;39','default fg/blue'),('31;44;49','red/default bg'),
                       ('7;31;44;39;49','inverse after 39/49'),('7;31;44;27','red/blue after 27')]:
        text += R+E+'['+code+'m '+label+' '+R+' <- reset\n'
    write('colors-16.ans',text+R)
    text = R+'256 COLOURS: labels are palette indices; 80 columns recommended.\n'
    def swatch(n):
        # Deliberate contrast for standard xterm palette; system colours are user-defined.
        light = (n >= 232 and n >= 244) or (16 <= n < 232 and ((n-16)//6)%6 >= 3)
        return E+'[48;5;%d;38;5;%dm%4d' % (n,0 if light else 15,n)+R
    text += 'System colours (theme-defined):\n'+''.join(swatch(n) for n in range(16))+'\n'
    text += '6 x 6 x 6 cube: each red level, green rows, blue columns.\n'
    for red in range(6):
        text += 'Red level %d\n' % red
        for green in range(6):
            text += ''.join(swatch(16+36*red+6*green+blue) for blue in range(6))+'\n'
    text += 'Grayscale 232-255:\n'
    for start in (232,244):
        text += ''.join(swatch(n) for n in range(start,start+12))+'\n'
    write('colors-256.ans',text+R)
    text = R+'TRUECOLOR: 72 samples per row; smooth changes, no abrupt palette steps.\n'
    for label,fn in [('gray',lambda t:(t,t,t)),('red',lambda t:(t,0,0)),
                     ('green',lambda t:(0,t,0)),('blue',lambda t:(0,0,t)),
                     ('HSV rainbow',lambda t:colorsys.hsv_to_rgb(t,1,1))]:
        text += label+'\n'
        for row in range(3):
            for i in range(72):
                rgb=tuple(round(v*255) for v in fn(i/71))
                text += E+'[48;2;%d;%d;%dm ' % rgb
            text += R+'\n'
    write('truecolor.ans',text+R)


def extras():
    write('dec-graphics.ans', R+'DEC special graphics: ASCII q/x/l/k/m/j become connected lines.\n'+
          E+'(0lqqqqqqqqqqqqk\r\nx            x\r\ntqqqqwqqqqqqqu\r\nx    x       x\r\nmqqqqvqqqqqqqj'+E+'(B\n'+
          'ASCII restored: l q k x m j (must be literal letters).\n'+R)
    write('dec-line-size.ans', R+'OPTIONAL DEC line size: unsupported terminals show ordinary lines.\n'+
          E+'#6DOUBLE WIDTH 012345\n'+E+'#5Normal width 012345\n'+
          E+'#3DOUBLE HEIGHT 0123\n'+E+'#4DOUBLE HEIGHT 0123\n'+
          E+'#5Normal again; top/bottom halves above should form one tall row.\n'+R)
    text='RESIZE / REFLOW: narrow to 40, widen to 100, inspect in scrollback.\n'
    text+='Each paragraph is ONE physical line; numbered END markers must survive.\n'
    for n in range(1,9):
        text += 'P%02d START ' % n + ('ASCII 界語 é 👩🏽‍💻 🇱🇧 1️⃣ العربية (123) | '*8) + ' END-P%02d\n' % n
    write('wrap-reflow.txt',text)
    text=R+'THROUGHPUT: 512 numbered rows, every row ends in its matching ID.\n'
    for n in range(1,513):
        text += E+'[38;5;%dm' % (16+n%216)+'%04d ' % n+('0123456789abcdef'*4)+' END-%04d' % n+R+'\n'
    text += 'DONE: expected 0001 through 0512, subject to scrollback limit.\n'+R
    write('throughput.ans',text)


def check_catalog():
    # demos.txt drives the runners; README.md is the human table. Keep them in step.
    import os, re
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, 'demos.txt'), encoding='ascii') as f:
        catalog = [line.split('|')[0] for line in f.read().splitlines() if line.strip()]
    with open(os.path.join(here, 'README.md'), encoding='utf-8') as f:
        readme = re.findall(r'^\| `([^`]+)` \|', f.read(), re.M)
    if catalog != readme:
        raise SystemExit('demos.txt and README.md table disagree:\n  demos.txt: %s\n  README.md: %s'
                         % (catalog, readme))


if __name__ == '__main__':
    check_catalog()
    unicode_demo()
    fallbacks()
    colors()
    extras()
