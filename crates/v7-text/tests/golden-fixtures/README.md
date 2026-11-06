# Color emoji fixture

`CosmicTestEmoji.ttf` is the 39,824-byte Noto Color Emoji subset from
`/home/sal/repo/pop-os/cosmic-text/tests/fonts/`, renamed there to avoid installed
font collisions. This is test data, not copied implementation code or a runtime
font. License and copyright notices are in `NotoEmoji-LICENSE` (SIL OFL 1.1 for
fonts). SHA256: `84a3852735e80ed0bb1b0730a324c883f4afa205b852dfbc35034bc8af659646`.

The source fixture README describes FontTools subsetting with shaping closure
and renaming name IDs 1, 3, 4, 6, 16 to CosmicTestEmoji and 2, 17 to Regular.
Upstream artwork: https://github.com/googlefonts/noto-emoji.

Tests prove color rasterization and preservation under foreground color changes.
Lightning presentation requests are tested independently of artwork. Explicitly
pinning this color-only font for all selector cases does not implement or verify
a fallback resolver's text-versus-emoji font selection.

Font name-table version: `Version 2.047;GOOG;noto-emoji:20240827:6c211821b8442ab3683a502f9a79b2034293fced`.
