#!/usr/bin/env python3
"""Write kitty graphics fixtures (ADR 0016).

  tests/kitty/graphics.vt          offscreen render fixture (--replay ... --render)
  tests/visual/kitty-graphics.ans  the same scene for `demo.bat kitty-graphics`
  build/kitty/*.rgba|.rgb|.png     payloads for `kgtool show` (file, temporary
                                   file and shared memory media)

Pure standard library; deterministic output.
"""
import base64, pathlib, struct, zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
ESC = '\x1b'


def apc(control, payload=b''):
    data = base64.b64encode(payload).decode()
    out, first = [], True
    # Chunks of 4096 base64 bytes, as clients send them.
    for i in range(0, max(len(data), 1), 4096):
        chunk = data[i:i + 4096]
        more = i + 4096 < len(data)
        keys = (control + ',' if first else '') + f'm={int(more)}'
        out.append(f'{ESC}_G{keys};{chunk}{ESC}\\')
        first = False
    return ''.join(out)


def gradient(w, h, alpha=True):
    px = bytearray()
    for y in range(h):
        for x in range(w):
            r, g, b = x * 255 // max(w - 1, 1), y * 255 // max(h - 1, 1), 160
            a = 255 if not alpha else (255 if x < w // 2 else 96)
            px += bytes((r, g, b, a) if alpha else (r, g, b))
    return bytes(px)


def checker(w, h, size=4):
    px = bytearray()
    for y in range(h):
        for x in range(w):
            on = (x // size + y // size) % 2
            px += bytes((250, 200, 40, 255) if on else (30, 30, 30, 255))
    return bytes(px)


def rgb_of(rgba):
    return bytes(b for i, b in enumerate(rgba) if i % 4 != 3)


def png(w, h, rgba):
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    raw = b''.join(b'\x00' + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))


DIACRITICS = [0x305, 0x30D, 0x30E, 0x310, 0x312, 0x33D, 0x33E, 0x33F]


def placeholder_rows(image_id, cols, rows):
    out = []
    for r in range(rows):
        cells = ''.join('\U0010EEEE' + chr(DIACRITICS[r]) + chr(DIACRITICS[c]) for c in range(cols))
        out.append(f'{ESC}[38;5;{image_id}m{cells}{ESC}[39m')
    return out


def at(row, col):
    return f'{ESC}[{row};{col}H'


def scene():
    s = [f'{ESC}[2J{ESC}[H{ESC}[1mVoyager7 kitty graphics{ESC}[0m (ADR 0016)']
    # 1. Default z=0: above the text.
    s.append(at(3, 1) + 'z=0 above text:')
    s.append(at(3, 18) + 'HIDDEN-UNDER-IMAGE')
    s.append(at(3, 18) + apc('a=T,f=32,s=64,v=32,i=1,c=8,r=2,q=2', gradient(64, 32)))
    # 2. z=-1: below the text, above backgrounds.
    s.append(at(6, 1) + 'z=-1 below text:')
    s.append(at(6, 18) + apc('a=T,f=24,s=64,v=32,i=2,c=8,r=2,z=-1,q=2', gradient(64, 32, alpha=False)))
    s.append(at(6, 18) + f'{ESC}[97mTEXT-ON-TOP{ESC}[0m')
    # 3. Below the backgrounds: coloured cells cover it, default cells don't.
    s.append(at(9, 1) + 'below backgrounds:')
    s.append(at(9, 20) + f'{ESC}[41m    {ESC}[0m    {ESC}[44m    {ESC}[0m')
    s.append(at(9, 20) + apc('a=T,f=24,s=8,v=8,i=3,c=12,r=2,z=-1073741825,q=2', rgb_of(checker(8, 8, 2))))
    # 4. Crop (right half of the checker) and pixel offset inside the cell.
    s.append(at(12, 1) + 'crop + offset:')
    s.append(apc('a=t,f=32,s=32,v=32,i=4,q=2', checker(32, 32)))
    s.append(at(12, 18) + f'{ESC}_Ga=p,i=4,p=1,x=16,y=0,w=16,h=32,X=3,Y=2,q=2{ESC}\\')
    # 5. Scaled: the same image stretched to 10x2 cells.
    s.append(at(12, 30) + f'{ESC}_Ga=p,i=4,p=2,c=10,r=2,q=2{ESC}\\')
    # 6. zlib-compressed RGB and a PNG.
    s.append(at(15, 1) + 'zlib RGB, PNG:')
    rgb = rgb_of(gradient(48, 24))
    s.append(at(15, 18) + apc('a=T,f=24,o=z,s=48,v=24,i=5,c=6,r=2,q=2', zlib.compress(rgb)))
    s.append(at(15, 28) + apc('a=T,f=100,i=6,c=6,r=2,q=2', png(48, 24, gradient(48, 24))))
    # 7. Deleted at once: must not show.
    s.append(at(15, 40) + apc('a=T,f=32,s=8,v=8,i=7,c=4,r=2,q=2', checker(8, 8)))
    s.append(f'{ESC}_Ga=d,d=I,i=7,q=2{ESC}\\')
    # 8. Unicode placeholders: a virtual placement shown by U+10EEEE cells.
    s.append(at(18, 1) + 'placeholders:')
    s.append(apc('a=T,U=1,f=32,s=64,v=32,i=40,c=8,r=2,q=2', gradient(64, 32)))
    for i, row in enumerate(placeholder_rows(40, 8, 2)):
        s.append(at(18 + i, 18) + row)
    s.append(at(21, 1) + 'end of scene')
    return ''.join(s)


def solid(w, h, rgba):
    return bytes(rgba) * (w * h)


def animation():
    s = [f'{ESC}[2J{ESC}[HVoyager7 kitty animation: red, green, blue every 400 ms']
    s.append(apc('a=t,f=32,s=32,v=32,i=50,q=2', solid(32, 32, (220, 40, 40, 255))))
    s.append(apc('a=f,i=50,f=32,s=32,v=32,z=400,q=2', solid(32, 32, (40, 200, 60, 255))))
    s.append(apc('a=f,i=50,f=32,s=32,v=32,z=400,q=2', solid(32, 32, (50, 90, 230, 255))))
    s.append(f'{ESC}_Ga=a,i=50,r=1,z=400,q=2{ESC}\\')
    s.append(at(3, 3) + f'{ESC}_Ga=p,i=50,c=8,r=4,C=1,q=2{ESC}\\')
    s.append(f'{ESC}_Ga=a,i=50,s=3,v=1,q=2{ESC}\\')
    s.append(at(8, 1) + 'The loop plays until the window closes.')
    return ''.join(s)


def main():
    text = scene()
    (ROOT / 'tests/kitty/graphics.vt').write_bytes(text.encode())
    (ROOT / 'tests/visual/kitty-graphics.ans').write_bytes(text.replace('\n', '\r\n').encode() + b'\r\n')
    (ROOT / 'tests/visual/kitty-animation.ans').write_bytes(animation().encode() + b'\r\n')
    out = ROOT / 'build/kitty'
    out.mkdir(parents=True, exist_ok=True)
    (out / 'gradient.rgba').write_bytes(gradient(64, 32))
    (out / 'gradient.rgb').write_bytes(rgb_of(gradient(64, 32)))
    (out / 'gradient.png').write_bytes(png(64, 32, gradient(64, 32)))
    (out / 'checker.rgba').write_bytes(checker(32, 32))
    (out / 'checker.z').write_bytes(zlib.compress(checker(32, 32)))


if __name__ == '__main__':
    main()
