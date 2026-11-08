#!/usr/bin/env python3
"""W58 Command Palette corner-rounding mockups (images only; no app code).

Takes real palette captures and redraws only the popup frame:
  current   the capture as it is (square, 1 px border, CS_DROPSHADOW if the theme draws it)
  B r=N     anti-aliased rounded corners with the same 1 px border colour, and the same
            kind of shadow as the capture (none on Basic), but following the rounded shape.
            This is what a layered (UpdateLayeredWindow) frame window behind the palette
            would draw.
  A r=8     the SetWindowRgn look: a binary (aliased) rounded region with the border
            stepped along it.
Usage: scripts/w58-palette-mockups.py OUT_DIR  (inputs listed in BASES below)
"""
import sys
import pathlib
from PIL import Image, ImageDraw, ImageFilter, ImageChops

OUT = pathlib.Path(sys.argv[1])
OUT.mkdir(parents=True, exist_ok=True)
A = '/home/sal/.t3/userdata/attachments/70c12bef-b35e-4580-95a7-e05f086a14d0-'
V = 'build/w58/vm/'
# name, label, open capture, closed capture (or None), palette rect (inclusive) or report tag
BASES = [
    ('win7-aero', 'Windows 7 Aero (owner capture)', A + 'b3f2968c-48e1-465a-baf0-d20a4287f0f7.png', None, (132, 104, 691, 502)),
    ('win7-basic', 'Windows 7 Basic', V + 'win7/pal-default-open.png', V + 'win7/pal-default-closed.png', 'default'),
    ('win10-dark', 'Windows 10, dark terminal', V + 'win10/pal-default-open.png', V + 'win10/pal-default-closed.png', 'default'),
    ('win10-light', 'Windows 10, light terminal', V + 'win10/pal-light-open.png', V + 'win10/pal-light-closed.png', 'light'),
]
RADII = [6, 8, 12]
M = 24  # margin around the palette in each tile
SS = 4  # supersampling for the anti-aliased masks


def report_rect(path, tag):
    """PALETTE lines in the phase report give GetWindowRect (exclusive right/bottom)."""
    report = pathlib.Path(path).parent / 'report-windows.txt'
    for line in report.read_text().splitlines():
        if line.startswith('PALETTE ' + tag):
            l, t, r, b = map(int, line.split()[2:6])
            return (l, t, r - 1, b - 1)
    raise SystemExit(f'no PALETTE {tag} in {report}')


def rounded_mask(w, h, r, inset=0.0, aa=True):
    """Coverage of a rounded rectangle [inset, w-inset] x [inset, h-inset]."""
    s = SS if aa else 1
    big = Image.new('L', (w * s, h * s), 0)
    d = ImageDraw.Draw(big)
    box = [inset * s, inset * s, (w - inset) * s - 1, (h - inset) * s - 1]
    d.rounded_rectangle(box, radius=max(0, r - inset) * s, fill=255)
    return big.resize((w, h), Image.LANCZOS) if aa else big


def binary_mask(w, h, r):
    """CreateRoundRectRgn-like region: pixel centres inside the rounded rectangle."""
    m = Image.new('L', (w, h), 0)
    px = m.load()
    for y in range(h):
        for x in range(w):
            cx = min(max(x + 0.5, r), w - r)
            cy = min(max(y + 0.5, r), h - r)
            if (x + 0.5 - cx) ** 2 + (y + 0.5 - cy) ** 2 <= r * r:
                px[x, y] = 255
    return m


def shadow_profile(open_img, rect, bg):
    """Does the capture show a drop shadow to the right of the palette?"""
    x1, y = rect[2] + 2, (rect[1] + rect[3]) // 2
    return open_img.getpixel((x1, y)) != bg


def tile(name, open_path, closed_path, rect):
    open_img = Image.open(open_path).convert('RGB')
    if isinstance(rect, str):
        rect = report_rect(open_path, rect)
    x0, y0, x1, y1 = rect
    w, h = x1 - x0 + 1, y1 - y0 + 1
    box = (x0 - M, y0 - M, x1 + 1 + M, y1 + 1 + M)
    palette = open_img.crop((x0, y0, x1 + 1, y1 + 1))
    border = palette.getpixel((w // 2, 0))
    bg = open_img.getpixel((x0 - 6, y0 + h // 2))
    if closed_path:
        under = Image.open(closed_path).convert('RGB').crop(box)
    else:
        # The owner's capture has no palette-free twin: use the terminal background.
        under = open_img.crop(box)
        ImageDraw.Draw(under).rectangle([M - 1, M - 1, M + w + 8, M + h + 8], fill=bg)
    shadow = shadow_profile(open_img, rect, bg)
    tiles = {'current': open_img.crop(box)}

    def compose(mask, ring, shadow_mask):
        canvas = under.copy()
        if shadow and shadow_mask is not None:
            dark = Image.new('RGB', canvas.size, (0, 0, 0))
            canvas = Image.composite(dark, canvas, shadow_mask)
        layer = Image.new('RGB', canvas.size, border)
        full = Image.new('L', canvas.size, 0)
        full.paste(mask, (M, M))
        body = Image.new('RGB', canvas.size)
        body.paste(palette, (M, M))
        canvas = Image.composite(body, canvas, full)
        ring_full = Image.new('L', canvas.size, 0)
        ring_full.paste(ring, (M, M))
        return Image.composite(layer, canvas, ring_full)

    def soft_shadow(mask):
        # CS_DROPSHADOW-like: offset right/down, soft, ~45% at the edge; rounded with the frame.
        s = Image.new('L', (w + 2 * M, h + 2 * M), 0)
        s.paste(mask, (M + 4, M + 4))
        s = s.filter(ImageFilter.GaussianBlur(2.2))
        return s.point(lambda v: int(v * 0.45))

    for r in RADII:
        outer = rounded_mask(w, h, r)
        inner = rounded_mask(w, h, r, inset=1.0)
        ring = ImageChops.subtract(outer, inner)
        tiles[f'B r={r}'] = compose(outer, ring, soft_shadow(outer))
    # Option A: aliased region, border stepped along it (FrameRgn-style), r = 8.
    region = binary_mask(w, h, 8)
    eroded = region.filter(ImageFilter.MinFilter(3))
    ring = ImageChops.subtract(region, eroded)
    # A region also clips the system shadow window only if Windows follows it; the
    # probe (probe-region.png) decides which shadow the mockup shows.
    tiles['A r=8 (region)'] = compose(region, ring, soft_shadow(region) if REGION_SHADOW_FOLLOWS else rect_shadow(w, h))
    return tiles


def rect_shadow(w, h):
    s = Image.new('L', (w + 2 * M, h + 2 * M), 0)
    ImageDraw.Draw(s).rectangle([M + 4, M + 4, M + w + 3, M + h + 3], fill=255)
    return s.filter(ImageFilter.GaussianBlur(2.2)).point(lambda v: int(v * 0.45))


REGION_SHADOW_FOLLOWS = True


def main():
    from PIL import ImageFont
    try:
        font = ImageFont.truetype('/home/sal/.fonts/Windows_Fonts/segoeui.ttf', 22)
        small = ImageFont.truetype('/home/sal/.fonts/Windows_Fonts/segoeui.ttf', 16)
    except OSError:
        font = small = ImageFont.load_default()
    rows = []
    for name, label, open_path, closed_path, rect in BASES:
        if not pathlib.Path(open_path).exists():
            print('skip', name, open_path)
            continue
        tiles = tile(name, open_path, closed_path, rect)
        keys = list(tiles)
        tw = max(t.width for t in tiles.values())
        th = max(t.height for t in tiles.values())
        sheet = Image.new('RGB', (len(keys) * (tw + 16) + 16, th + 70), (246, 246, 246))
        d = ImageDraw.Draw(sheet)
        d.text((16, 8), label, fill=(30, 30, 30), font=font)
        for i, k in enumerate(keys):
            sheet.paste(tiles[k], (16 + i * (tw + 16), 50))
            d.text((16 + i * (tw + 16), th + 50), k, fill=(80, 80, 80), font=small)
        sheet.save(OUT / f'palette-{name}.png')
        # Corner zooms (top-left and bottom-right) at 4x, every variant side by side.
        zw = 28
        zoom = Image.new('RGB', (len(keys) * (zw * 2 * 4 + 24) + 16, zw * 4 + 60), (246, 246, 246))
        dz = ImageDraw.Draw(zoom)
        dz.text((16, 6), label + ': corners at 4x', fill=(30, 30, 30), font=small)
        for i, k in enumerate(keys):
            t = tiles[k]
            tl = t.crop((M - 6, M - 6, M - 6 + zw, M - 6 + zw)).resize((zw * 4, zw * 4), Image.NEAREST)
            br = t.crop((t.width - M - zw + 10, t.height - M - zw + 10, t.width - M + 10, t.height - M + 10)).resize((zw * 4, zw * 4), Image.NEAREST)
            x = 16 + i * (zw * 8 + 24)
            zoom.paste(tl, (x, 30))
            zoom.paste(br, (x + zw * 4, 30))
            dz.text((x, zw * 4 + 34), k, fill=(80, 80, 80), font=small)
        zoom.save(OUT / f'palette-{name}-corners.png')
        rows.append((sheet, zoom))
        print('wrote', name)
    if rows:
        width = max(max(s.width, z.width) for s, z in rows)
        scale = 0.5
        parts = []
        for s, z in rows:
            parts.append(s.resize((int(s.width * scale), int(s.height * scale)), Image.LANCZOS))
        height = sum(p.height + 10 for p in parts)
        over = Image.new('RGB', (max(p.width for p in parts), height), (255, 255, 255))
        y = 0
        for p in parts:
            over.paste(p, (0, y))
            y += p.height + 10
        over.save(OUT / 'palette-overview.png')


if __name__ == '__main__':
    main()
