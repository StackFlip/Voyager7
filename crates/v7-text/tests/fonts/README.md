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
