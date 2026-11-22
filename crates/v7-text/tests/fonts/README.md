# Test fonts

Subset fixtures under SIL OFL 1.1; full license and copyright notices are in
LICENSE-Noto.txt (Debian fonts-noto-core copyright record). Fonts are data only;
no production font is embedded by v7-text.

Source: https://github.com/notofonts/noto-fonts (formerly googlefonts/noto-fonts),
Debian `/usr/share/fonts/truetype/noto` from fonts-noto-core. Latin is Noto Sans
Regular 2.004; Arabic is Noto Sans Arabic Regular 2.005. Both use 1000 units/em.
Source SHA256:

- NotoSans-Regular.ttf: `89c3c497f618fdaa0b2d1e98fef93582f28c71debd2c4a8cdf41f190ced2909d`
- NotoSansArabic-Regular.ttf: `504d7407d86875acf7d04dfaa0fd7524d0b8797723bc4aa18022f29db25b0b6e`

Generated with FontTools 4.46.0, preserving contextual substitution closure:

```sh
pyftsubset /usr/share/fonts/truetype/noto/NotoSans-Regular.ttf --text='Hello ABCxyz ' --layout-features='*' --output-file=crates/v7-text/tests/fonts/Latin.ttf
pyftsubset /usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf --text='السلام عليكم لا ب ' --layout-features='*' --output-file=crates/v7-text/tests/fonts/Arabic.ttf
```

| File | Bytes | SHA256 |
|---|---:|---|
| `Latin.ttf` | 9,024 | `ba6f0632d0e319de970737c1a381dc4bc53122cc6c3a83105686dbb8e1290c4f` |
| `Arabic.ttf` | 15,076 | `c8f632f7f984d82b9a0ffa681efd1f7281921e1e2e74af28d8e616890ed7b993` |

## Independent expectations

FontTools `TTFont` reads Latin hmtx directly: H=741, e=564, l=258, o=605.
Scale by 16/1000 for the tested pixel advances; kerning does not change Hello.

HarfBuzz 14.5.1 checked on the subset, not the source font (subsetting renumbers
IDs). `nix shell nixpkgs#harfbuzz` lacks the executable; use the dev output:

```sh
nix shell 'nixpkgs#harfbuzz.dev' -c hb-shape crates/v7-text/tests/fonts/Arabic.ttf 'لا' --no-glyph-names --utf8-clusters
# [55=0+582]
nix shell 'nixpkgs#harfbuzz.dev' -c hb-shape crates/v7-text/tests/fonts/Arabic.ttf 'بب' --no-glyph-names --utf8-clusters
# [18=2+1093|19=0+269]
nix shell 'nixpkgs#harfbuzz.dev' -c hb-shape crates/v7-text/tests/fonts/Arabic.ttf 'ب' --no-glyph-names --utf8-clusters
# [17=0+993]
```

The two contextual forms differ from isolated beh (17). Lam-alef has one glyph
at byte cluster 0, covering the complete four-byte UTF-8 input. Mixed bidi visual
clusters for `AB بب C` are worked out from UAX #9: 0,1,2,5,3,7,8.
No PNG goldens were generated or accepted.

## Cascadia Mono terminal-cell candidate

Official release v2407.24:
https://github.com/microsoft/cascadia-code/releases/tag/v2407.24
Archive `CascadiaCode-2407.24.zip` SHA256:
`e67a68ee3386db63f48b9054bd196ea752bc6a4ebb4df35adce6733da50c8474`.
Subset source `ttf/static/CascadiaMono-Regular.ttf` (575,912 bytes), SHA256:
`06520d032ec274fa5040b22c6f4a1d829081b24ba40b2da56dae89bf10c7b481`.
SIL OFL 1.1 and copyright: `LICENSE-Cascadia.txt`, fetched from the release tag
(the binary release archive contains no license), SHA256:
`51882cd3cdba4e16f220f44ddb08a635c38c44ea6e0975db2574f4be6f958238`.

Extract `ttf/static/CascadiaMono-Regular.ttf` from the cached release ZIP into
`build/cascadia-probe/` first. Generated using FontTools 4.63.0, retaining
contextual substitution closure:

```sh
nix shell nixpkgs#python3Packages.fonttools -c pyftsubset build/cascadia-probe/CascadiaMono-Regular.ttf --text='ABC XYZ ببب Whereas disregard and contempt for human rights have resulted لمّا كان الاعتراف بالكرامة المتأصلة في جميع File: مرحبا.txt │ 1 │ هذا ملف تجريبي │ Before: strict LTR cells ـ $23@~،ءآإثخدزسشضطغقوىًُِ' --layout-features='*' --output-file=crates/v7-text/tests/fonts/CascadiaMono.ttf
```

`CascadiaMono.ttf`: 34,196 bytes, SHA256
`515b844e0d138f42e5891764d9ba8a029496049271fc93c909cc21dab3e5c64f`.
On 2026-11-06 the text gained U+0640 (kashida), which the renderer uses to
stretch joins across spare ligature cells; every approved golden kept its pixels.
This fixture is test-only and uses the original family name as allowed by its OFL
(no reserved font names in the license). It never becomes an exe resource.

Shipping uses the variable `ttf/CascadiaMono.ttf` (714,804 bytes) rather than the
static Regular + Bold pair (575,912 + 581,704 = 1,157,616 bytes). The ignored
`cascadia_variable` integration probe verifies that cosmic-text/swash produces
different regular and bold rasters from that one variable font; run it after
`cargo xtask sidecar`. The weight axis covers 200 through 700.


## W17 Latin fast-path fixtures

The original golden subsets omit most ASCII and all Latin-1; they remain unchanged.
`CascadiaMono-Latin.ttf` and `NotoSans-Latin.ttf` add U+0020 through U+00FF from
the same static source fonts recorded above, with all layout features retained.
These use the existing SIL OFL licenses and original family names for testing.
Generated using FontTools 4.63.0 via `subset.Options()` with
`layout_features=['*']`, `Subsetter.populate(unicodes=range(32,256))`, then
`subset.load_font`, `subsetter.subset(font)`, and `subset.save_font`.

| File | Bytes | SHA256 |
|---|---:|---|
| CascadiaMono-Latin.ttf | 32,644 | 9bf590fd65a3ddc9415187a0815d1273f9ccf7b8d58e39cbeb535aa33ce83f37 |
| NotoSans-Latin.ttf | 49,904 | b5d03ec1ebb187ba365d76e4746507a5ff52c404fb5d6e78f8a4375f964785c8 |

On 2026-11-06 the subset gained the UDHR Articles 1–3 characters and the prompt
characters for ADR 0007 candidates. Approved golden pixels remain exact.

## Nostalgia CJK fixture

`CJK.otf` is Noto Sans CJK SC Regular 2.004 (SIL OFL 1.1, © 2014-2021 Adobe;
record in `LICENSE-NotoCJK.txt`), face 2 of Debian fonts-noto-cjk
`/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc`, SHA256
`b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a`, subset with
FontTools 4.46.0 for the `v7-nostalgia` mixed-script goldens:

```sh
pyftsubset /usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc --font-number=2 --text='世界日本語✓' --layout-features='*' --output-file=crates/v7-text/tests/fonts/CJK.otf
```

| File | Bytes | SHA256 |
|---|---:|---|
| `CJK.otf` | 3,200 | `cb427cacf0122e55444b82262deca14b8d777e40c841190166e2eb111e6d31a7` |

## Nerd Font symbols fixture

`SymbolsNerdFont-Subset.ttf` is a subset of `SymbolsNerdFont-Regular.ttf` from
Nerd Fonts v3.4.0 Symbols Only, the font Ghostty embeds as its symbol fallback
(Ghostty's pinned dependency
`https://deps.files.ghostty.org/NerdFontsSymbolsOnly-3.4.0.tar.gz`, zig hash
`N-V-__8AAMVLTABmYkLqhZPLXnMl-KyN38R8UVYqGrxqO26s`). MIT, Copyright (c) 2014
Ryan L McIntyre; text in `LICENSE-NerdFonts.txt`. Source font SHA256
`71db104aa66567d0efe0b98758f9dfc1895573a453fe85fb53d1c38544a55106`
(2,440,316 bytes). Generated with FontTools 4.63.0:

```sh
nix shell nixpkgs#python3Packages.fonttools -c pyftsubset SymbolsNerdFont-Regular.ttf --unicodes=U+0020,U+E0A0,U+E5FF,U+E725,U+F07B,U+F0AC,U+F115,U+F0001,U+F013,U+E7A8 --output-file=crates/v7-text/tests/fonts/SymbolsNerdFont-Subset.ttf --name-IDs='*' --notdef-outline --no-hinting
```

| File | Bytes | SHA256 |
|---|---:|---|
| `SymbolsNerdFont-Subset.ttf` | 4,064 | `6534ca2b9078a1a85d59ec1b8f95d56a93574e99a87fc52cb1c0e64250899339` |
