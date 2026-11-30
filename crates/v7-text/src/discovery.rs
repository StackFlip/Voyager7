//! Bounded, portable font index and cluster fallback policy. Coverage is only a filter.
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
/// Maximum indexed faces, including collections (well above a stock installation).
pub const FACE_CAP: usize = 4096;
/// Cache version changes when the metadata or policy changes.
const VERSION: &str = "V7F3";
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    pub family: String,
    pub path: String,
    pub index: u32,
    pub style: u16,
    /// OS/2 Unicode range bits (first 128 bits); zero means unknown.
    pub coverage: [u64; 4],
    pub sidecar: bool,
}
impl Face {
    #[must_use]
    pub fn may_cover(&self, text: &str) -> bool {
        // Shipped emoji fonts have incomplete OS/2 range bits; cmap is authoritative.
        if self.sidecar || self.coverage == [0; 4] {
            return true;
        }
        text.chars().filter(|c| !ignorable(*c)).all(|c| {
            let bit = match c as u32 {
                0..=0x7f => 0,
                0x80..=0xff => 1,
                0x300..=0x36f => 6,
                0x370..=0x3ff => 7,
                0x600..=0x6ff => 13,
                0x4e00..=0x9fff => 59,
                0xac00..=0xd7af => 56,
                0x10000..=0x0010_ffff => 57,
                _ => return true,
            };
            self.coverage
                .get(bit / 64)
                .is_some_and(|word| word & (1 << (bit % 64)) != 0)
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub signature: u64,
    pub faces: Vec<Face>,
}
impl Index {
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut text = format!("{VERSION}\t{}\n", self.signature);
        for face in &self.faces {
            let _ = writeln!(
                text,
                "{}\t{}\t{}\t{}\t{}\t{:x}\t{:x}\t{:x}\t{:x}",
                face.family,
                face.path,
                face.index,
                face.style,
                u8::from(face.sidecar),
                face.coverage[0],
                face.coverage[1],
                face.coverage[2],
                face.coverage[3]
            );
        }
        text.into_bytes()
    }
    #[must_use]
    pub fn parse(bytes: &[u8], signature: u64) -> Option<Self> {
        if bytes.len() > 4 * 1024 * 1024 || !bytes.ends_with(b"\n") {
            return None;
        }
        let mut lines = core::str::from_utf8(bytes).ok()?.lines();
        if lines.next()? != format!("{VERSION}\t{signature}") {
            return None;
        }
        let mut faces = Vec::new();
        for line in lines.take(FACE_CAP + 1) {
            if faces.len() == FACE_CAP {
                return None;
            }
            let mut fields = line.split('\t');
            let family = fields.next()?.into();
            let path = fields.next()?.into();
            let index = fields.next()?.parse().ok()?;
            let style = fields.next()?.parse().ok()?;
            let sidecar = match fields.next()? {
                "0" => false,
                "1" => true,
                _ => return None,
            };
            let mut coverage = [0; 4];
            for word in &mut coverage {
                *word = u64::from_str_radix(fields.next()?, 16).ok()?;
            }
            if fields.next().is_some() {
                return None;
            }
            faces.push(Face {
                family,
                path,
                index,
                style,
                coverage,
                sidecar,
            });
        }
        Some(Self { signature, faces })
    }
}
#[must_use]
pub fn platform_families(cluster: &str) -> &'static [&'static str] {
    if cluster
        .chars()
        .any(|c| matches!(c as u32, 0x2e80..=0xd7ff | 0xf900..=0xfaff))
    {
        &["Microsoft YaHei", "SimSun", "MS Gothic", "Malgun Gothic"]
    } else if cluster
        .chars()
        // Arabic presentation forms A and B; FE00..FE6F holds variation
        // selectors (VS15/VS16) and other non-Arabic blocks.
        .any(|c| matches!(c as u32, 0x600..=0x8ff | 0xfb50..=0xfdff | 0xfe70..=0xfeff))
    {
        &["Segoe UI", "Tahoma"]
    } else if cluster.contains('\u{fe0e}') {
        // VS15 asks for text presentation: monochrome symbols first.
        &["Segoe UI Symbol", "Segoe UI Emoji", "Segoe UI"]
    } else {
        &["Segoe UI Emoji", "Segoe UI Symbol", "Segoe UI"]
    }
}
/// Configured family, Consolas and explicit user fallbacks remain authoritative.
/// For Nerd Font symbols, Symbols Nerd Font (a sidecar, then an installed copy)
/// comes next: it is the font Ghostty embeds, and its icons are drawn up to two
/// cells wide. A Cascadia Mono NF sidecar (an older installer component) follows,
/// so a prompt's icons never land on Wingdings or Segoe MDL2 Assets first.
/// Emoji then uses installed Segoe UI Emoji. With a Noto sidecar but no system
/// color face, Noto Color Emoji precedes monochrome platform fonts (Win7).
/// Otherwise emoji tries the platform list, then Noto Color Emoji, then other
/// installed faces; text tries platform and installed faces, then monochrome
/// Noto last. Without Noto sidecars the order is unchanged, except that VS15/VS16
/// clusters now use the symbol/emoji platform list rather than the Arabic one.
/// # Panics
/// Panics if index or user-family caps are exceeded.
#[must_use]
pub fn candidates(index: &Index, cluster: &str, configured: &str, users: &[&str]) -> Vec<usize> {
    assert!(index.faces.len() <= FACE_CAP);
    assert!(users.len() <= 32);
    let mut out = Vec::new();
    for family in core::iter::once(configured)
        .chain(core::iter::once("Consolas"))
        .chain(users.iter().copied())
    {
        if family.eq_ignore_ascii_case(configured) {
            append_family(index, cluster, family, true, &mut out);
        }
        append_family(index, cluster, family, false, &mut out);
    }
    let emoji = emoji_presentation(cluster);
    if !emoji && nerd_font_symbol(cluster) {
        append_family(index, cluster, SYMBOLS_FAMILY, true, &mut out);
        append_family(index, cluster, SYMBOLS_FAMILY, false, &mut out);
        append_family(index, cluster, NERD_FONT_FAMILY, true, &mut out);
    }
    let noto = index
        .faces
        .iter()
        .any(|f| f.sidecar && f.family == "Noto Color Emoji");
    if emoji && noto {
        if index
            .faces
            .iter()
            .any(|f| !f.sidecar && f.family == "Segoe UI Emoji")
        {
            append_family(index, cluster, "Segoe UI Emoji", false, &mut out);
        } else {
            append_family(index, cluster, "Noto Color Emoji", true, &mut out);
        }
    }
    for family in platform_families(cluster) {
        append_family(index, cluster, family, false, &mut out);
    }
    // Arbitrary installed faces are not the system emoji preference. Trying
    // them before Noto cost ~10 ms per unique flag on Win10 (41 faces shaped).
    if emoji && noto {
        append_family(index, cluster, "Noto Color Emoji", true, &mut out);
    }
    for sidecar in [false, true] {
        for (i, face) in index.faces.iter().enumerate() {
            if sidecar && matches!(face.family.as_str(), "Noto Color Emoji" | "Noto Emoji") {
                continue;
            }
            if face.sidecar == sidecar && face.may_cover(cluster) && !out.contains(&i) {
                out.push(i);
            }
        }
    }
    let families = if emoji {
        ["Noto Color Emoji", "Noto Emoji"]
    } else {
        ["Noto Emoji", "Noto Color Emoji"]
    };
    for family in families {
        append_family(index, cluster, family, true, &mut out);
    }
    out
}
/// The family name of the bundled Nerd Font symbols sidecar,
/// `fonts/SymbolsNerdFont-Regular.ttf` (Nerd Fonts 3.4.0, as Ghostty embeds).
pub const SYMBOLS_FAMILY: &str = "Symbols Nerd Font";
/// The family name of the earlier Nerd Font sidecar, `fonts/CascadiaMonoNF.ttf`.
pub const NERD_FONT_FAMILY: &str = "Cascadia Mono NF";
/// Code points where Nerd Fonts place their icons: the Private Use Areas
/// (Powerline, Font Awesome, Devicons, Seti, Codicons, Material Design in
/// plane 15 and so on) and the IEC power symbols. Its ♥ and ⚡ are emoji and
/// keep the emoji fallback.
#[must_use]
pub fn nerd_font_symbol(cluster: &str) -> bool {
    cluster.chars().any(|c| {
        matches!(
            c as u32,
            0xe000..=0xf8ff | 0xf_0000..=0x10_fffd | 0x23fb..=0x23fe | 0x2b58
        )
    })
}
fn append_family(index: &Index, cluster: &str, family: &str, sidecar: bool, out: &mut Vec<usize>) {
    for (i, face) in index.faces.iter().enumerate() {
        if face.sidecar == sidecar
            && face.family.eq_ignore_ascii_case(family)
            && face.may_cover(cluster)
            && !out.contains(&i)
        {
            out.push(i);
        }
    }
}
/// Unicode emoji presentation of a complete grapheme; VS15 takes precedence.
#[must_use]
pub fn emoji_presentation(cluster: &str) -> bool {
    if cluster.contains('\u{fe0e}') {
        return false;
    }
    cluster.contains('\u{fe0f}')
        || cluster.contains('\u{20e3}')
        || cluster
            .chars()
            .any(|c| crate::emoji_data::default_emoji(c as u32))
}
/// Whether a grapheme contains an emoji character or explicit text selector.
#[must_use]
pub fn emoji_symbol(cluster: &str) -> bool {
    emoji_presentation(cluster)
        || cluster.contains('\u{fe0e}')
        || cluster
            .chars()
            .any(|c| c > '\u{7f}' && crate::emoji_data::emoji(c as u32))
}
#[must_use]
pub fn ignorable(c: char) -> bool {
    matches!(c, '\u{200d}' | '\u{fe0e}' | '\u{fe0f}')
}
/// Inspect a mapped file without retaining or copying its bytes.
#[must_use]
pub fn inspect(data: &[u8], path: &str, sidecar: bool) -> Vec<Face> {
    use read_fonts::{FileRef, FontRef, types::Tag};
    let count = match FileRef::new(data) {
        Ok(FileRef::Collection(collection)) => collection.len().min(64),
        Ok(FileRef::Font(_)) => 1,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for index in 0..count {
        let Ok(face) = FontRef::from_index(data, index) else {
            continue;
        };
        let Some(family) = unicode_name(&face, 16).or_else(|| unicode_name(&face, 1)) else {
            continue;
        };
        let os2 = face
            .table_data(Tag::new(b"OS/2"))
            .map_or(&[][..], |d| d.as_bytes());
        let mut coverage = [0_u64; 4];
        for (i, word) in os2
            .get(42..58)
            .unwrap_or_default()
            .chunks_exact(4)
            .enumerate()
        {
            if let (Some(target), Ok(bytes)) = (coverage.get_mut(i / 2), <[u8; 4]>::try_from(word))
            {
                *target |= u64::from(u32::from_be_bytes(bytes)) << ((i % 2) * 32);
            }
        }
        let weight = os2
            .get(4..6)
            .and_then(|b| <[u8; 2]>::try_from(b).ok())
            .map_or(400, u16::from_be_bytes);
        out.push(Face {
            family,
            path: path.into(),
            index,
            style: weight
                | if os2.get(63).is_some_and(|b| b & 1 != 0) {
                    0x8000
                } else {
                    0
                },
            coverage,
            sidecar,
        });
    }
    // Keep metadata inspection independent of the Text Engine's loaded database.
    out
}

/// Whether the face at `index` contains a colour glyph table (`COLR`, `CBDT`,
/// `sbix`, or `SVG `). Returns `None` if the face cannot be parsed.
#[must_use]
pub fn has_color_table(data: &[u8], index: u32) -> Option<bool> {
    use read_fonts::{FontRef, types::Tag};
    let face = FontRef::from_index(data, index).ok()?;
    Some(
        [b"COLR", b"CBDT", b"sbix", b"SVG "]
            .iter()
            .any(|tag| face.table_data(Tag::new(tag)).is_some()),
    )
}

#[must_use]
pub fn supports(data: &[u8], index: u32, cluster: &str) -> bool {
    use read_fonts::{FontRef, TableProvider};
    FontRef::from_index(data, index)
        .ok()
        .and_then(|face| face.cmap().ok())
        .is_some_and(|cmap| cluster.chars().all(|c| cmap.map_codepoint(c).is_some()))
}

/// Verify one emoji cluster against this face alone, with no font fallback.
/// A sequence covers only when shaping produces one non-missing glyph at cluster 0.
#[must_use]
pub fn supports_emoji(data: &[u8], index: u32, cluster: &str) -> bool {
    let Some(output) = shape_face(data, index, cluster) else {
        return false;
    };
    let glyphs = output.glyph_infos();
    glyphs.len() == 1
        && glyphs
            .first()
            .is_some_and(|g| g.glyph_id != 0 && g.cluster == 0)
}
/// Text presentation requires coverage and monochrome artwork of the shaped glyphs.
#[must_use]
pub fn supports_text(data: &[u8], index: u32, cluster: &str) -> bool {
    if !supports(data, index, cluster) {
        return false;
    }
    let Ok(face) = read_fonts::FontRef::from_index(data, index) else {
        return false;
    };
    let Some(output) = shape_face(data, index, cluster) else {
        return false;
    };
    !output.glyph_infos().is_empty()
        && output.glyph_infos().iter().all(|g| {
            u16::try_from(g.glyph_id).is_ok_and(|id| {
                let gid = read_fonts::types::GlyphId::from(id);
                id != 0 && !has_color_or_bitmap_glyph(&face, gid)
            })
        })
}

fn has_color_or_bitmap_glyph(
    face: &read_fonts::FontRef<'_>,
    gid: read_fonts::types::GlyphId,
) -> bool {
    use read_fonts::TableProvider;
    let is_colr = face.colr().ok().is_some_and(|colr| {
        colr.v0_base_glyph(gid).ok().flatten().is_some()
            || colr.v1_base_glyph(gid).ok().flatten().is_some()
    });
    if is_colr {
        return true;
    }
    let is_sbix = face.sbix().ok().is_some_and(|sbix| {
        sbix.strikes()
            .iter()
            .flatten()
            .max_by_key(read_fonts::tables::sbix::Strike::ppem)
            .is_some_and(|strike| strike.glyph_data(gid).ok().flatten().is_some())
    });
    if is_sbix {
        return true;
    }
    let has_embedded_bitmap = face.eblc().ok().is_some_and(|eblc| {
        eblc.bitmap_sizes()
            .iter()
            .any(|size| size.location(eblc.offset_data(), gid).is_ok())
    });
    let has_color_bitmap = face.cblc().ok().is_some_and(|cblc| {
        cblc.bitmap_sizes()
            .iter()
            .any(|size| size.location(cblc.offset_data(), gid).is_ok())
    });
    let is_svg = face
        .svg()
        .ok()
        .is_some_and(|svg| svg.glyph_data(gid).ok().flatten().is_some());
    has_embedded_bitmap || has_color_bitmap || is_svg
}

fn shape_face(data: &[u8], index: u32, cluster: &str) -> Option<harfrust::GlyphBuffer> {
    if cluster.is_empty() || cluster.len() > 256 {
        return None;
    }
    let font = harfrust::FontRef::from_index(data, index).ok()?;
    let data = harfrust::ShaperData::new(&font);
    let shaper = data.shaper(&font).build();
    let mut buffer = harfrust::UnicodeBuffer::new();
    buffer.push_str(cluster);
    buffer.guess_segment_properties();
    Some(shaper.shape(buffer, &[]))
}

/// A face's style name, such as `Medium` or `Bold Italic`: its typographic
/// subfamily (name 17), else its subfamily (name 2). Ghostty's `font-style`
/// matches against this.
#[must_use]
pub fn style_name(data: &[u8], index: u32) -> Option<String> {
    let face = read_fonts::FontRef::from_index(data, index).ok()?;
    unicode_name(&face, 17).or_else(|| unicode_name(&face, 2))
}

fn unicode_name(face: &read_fonts::FontRef<'_>, id: u16) -> Option<String> {
    use read_fonts::{TableProvider, types::NameId};
    let names = face.name().ok()?;
    let target = NameId::new(id);
    let record = names
        .name_record()
        .iter()
        .find(|n| n.name_id() == target && n.is_unicode())?;
    let string = record.string(names.string_data()).ok()?;
    Some(string.chars().collect())
}
