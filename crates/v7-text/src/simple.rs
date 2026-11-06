//! Fixed Latin cmap cache built only at explicit reconfiguration. Glyphs touched
//! by default OpenType features are excluded conservatively, including kern.
use crate::{Attrs, Engine, Glyph, GlyphRun};
use cosmic_text::AttrsOwned;

#[derive(Debug)]
pub(crate) struct SimpleText {
    attrs: AttrsOwned,
    size_px: f32,
    glyphs: [Option<Glyph>; 256],
}

impl Engine {
    /// Build the bounded direct-mapping table at font/size reconfiguration.
    /// Unsupported scalars and glyphs requiring OpenType processing fall back.
    /// # Panics
    /// Panics for invalid sizes or attributes, as with `shape`.
    pub fn configure_simple_text(&mut self, attrs: &Attrs<'_>, size_px: f32) {
        self.simple = None;
        if !attrs.font_features.features.is_empty() {
            return;
        }
        let mut table = SimpleText {
            attrs: AttrsOwned::new(attrs),
            size_px,
            glyphs: core::array::from_fn(|_| None),
        };
        let mut run = GlyphRun::new(8);
        self.shape("H", attrs, size_px, &mut run);
        let Some(primary) = run.glyphs().first().map(Glyph::font_id) else {
            return;
        };
        for code in 32_u8..=255 {
            if (127..=160).contains(&code) || code == 173 {
                continue;
            }
            let character = char::from(code);
            let mut bytes = [0; 4];
            self.shape(character.encode_utf8(&mut bytes), attrs, size_px, &mut run);
            let [glyph] = run.glyphs() else {
                continue;
            };
            if glyph.font_id() != primary || glyph.offset() != (0.0, 0.0) {
                continue;
            }
            let safe = self
                .fonts
                .db()
                .with_face_data(primary, |data, index| {
                    let Ok(mut face) = ttf_parser::Face::parse(data, index) else {
                        return false;
                    };
                    let _ = face.set_variation(
                        ttf_parser::Tag::from_bytes(b"wght"),
                        f32::from(attrs.weight.0),
                    );
                    let Some(id) = face.glyph_index(character) else {
                        return false;
                    };
                    let Some(id) = simple_variation_glyph(&face, id) else {
                        return false;
                    };
                    id.0 == glyph.glyph_id() && simple_glyph(&face, id)
                })
                .unwrap_or(false);
            if safe && let Some(slot) = table.glyphs.get_mut(usize::from(code)) {
                *slot = Some(glyph.clone());
            }
        }
        self.simple = Some(table);
    }

    /// Drop the direct table, for reference shaping or reconfiguration.
    pub fn disable_simple_text(&mut self) {
        self.simple = None;
    }

    /// Whether this entire run can bypass cosmic-text without allocation.
    #[must_use]
    pub fn simple_text_eligible(&self, text: &str, attrs: &Attrs<'_>, size_px: f32) -> bool {
        let Some(table) = &self.simple else {
            return false;
        };
        if table.size_px.to_bits() != size_px.to_bits() || table.attrs.as_attrs() != *attrs {
            return false;
        }
        text.chars()
            .all(|c| table.glyphs.get(c as usize).is_some_and(Option::is_some))
    }

    pub(crate) fn shape_simple(
        &self,
        text: &str,
        attrs: &Attrs<'_>,
        size_px: f32,
        out: &mut GlyphRun,
    ) -> bool {
        if !self.simple_text_eligible(text, attrs, size_px) {
            return false;
        }
        let Some(table) = &self.simple else {
            return false;
        };
        let mut x = 0.0;
        for (start, character) in text.char_indices() {
            let Some(Some(template)) = table.glyphs.get(character as usize) else {
                return false;
            };
            let mut glyph = template.clone();
            glyph.0.start = start;
            glyph.0.end = start + character.len_utf8();
            glyph.0.x = x;
            x += glyph.advance();
            assert!(out.glyphs.len() < out.limit as usize);
            out.glyphs.push(glyph);
        }
        true
    }
}

fn simple_glyph(face: &ttf_parser::Face<'_>, id: ttf_parser::GlyphId) -> bool {
    // Legacy kerning is outside the OpenType coverage checks below.
    if face.tables().kern.is_some() {
        return false;
    }
    if let Some(table) = face.tables().gsub {
        if !simple_layout(table) {
            return false;
        }
        for feature_index in 0..table.features.len() {
            let Some(feature) = simple_feature(table, feature_index, face.variation_coordinates())
            else {
                continue;
            };
            if feature.tag == ttf_parser::Tag::from_bytes(b"rvrn") {
                continue;
            }
            for index in feature.lookup_indices {
                let Some(lookup) = table.lookups.get(index) else {
                    return false;
                };
                for index in 0..lookup.subtables.len() {
                    let Some(subtable) = lookup
                        .subtables
                        .get::<ttf_parser::gsub::SubstitutionSubtable<'_>>(index)
                    else {
                        return false;
                    };
                    if subtable.coverage().contains(id) && !simple_context(face, subtable) {
                        return false;
                    }
                }
            }
        }
    }
    if let Some(table) = face.tables().gpos {
        if !simple_layout(table) {
            return false;
        }
        for feature_index in 0..table.features.len() {
            let Some(feature) = simple_feature(table, feature_index, face.variation_coordinates())
            else {
                continue;
            };
            for index in feature.lookup_indices {
                let Some(lookup) = table.lookups.get(index) else {
                    return false;
                };
                for index in 0..lookup.subtables.len() {
                    let Some(subtable) = lookup
                        .subtables
                        .get::<ttf_parser::gpos::PositioningSubtable<'_>>(index)
                    else {
                        return false;
                    };
                    if subtable.coverage().contains(id) {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn default_feature(tag: ttf_parser::Tag) -> bool {
    matches!(
        &tag.to_bytes(),
        b"ccmp"
            | b"locl"
            | b"rlig"
            | b"liga"
            | b"clig"
            | b"calt"
            | b"kern"
            | b"mark"
            | b"mkmk"
            | b"curs"
            | b"dist"
            | b"rclt"
            | b"rvrn"
            | b"ltra"
            | b"ltrm"
    )
}

fn simple_layout(table: ttf_parser::opentype_layout::LayoutTable<'_>) -> bool {
    for script in table.scripts {
        for language in script.default_language.into_iter().chain(script.languages) {
            if let Some(index) = language.required_feature {
                let Some(feature) = table.features.get(index) else {
                    return false;
                };
                if !default_feature(feature.tag) {
                    return false;
                }
            }
        }
    }
    true
}

fn simple_feature<'a>(
    table: ttf_parser::opentype_layout::LayoutTable<'a>,
    index: u16,
    coordinates: &[ttf_parser::NormalizedCoordinate],
) -> Option<ttf_parser::opentype_layout::Feature<'a>> {
    let feature = table.features.get(index)?;
    if !default_feature(feature.tag) {
        return None;
    }
    let substitute = table.variations.and_then(|variations| {
        variations.find_substitute(index, variations.find_index(coordinates)?)
    });
    let mut resolved = substitute.unwrap_or(feature);
    resolved.tag = feature.tag;
    Some(resolved)
}

// Required variation substitutions run before other GSUB features. Resolve only
// context-free single replacements, then check the resolved glyph's coverage.
fn simple_variation_glyph(
    face: &ttf_parser::Face<'_>,
    mut id: ttf_parser::GlyphId,
) -> Option<ttf_parser::GlyphId> {
    let Some(table) = face.tables().gsub else {
        return Some(id);
    };
    for index in 0..table.features.len() {
        let Some(feature) = simple_feature(table, index, face.variation_coordinates()) else {
            continue;
        };
        if feature.tag != ttf_parser::Tag::from_bytes(b"rvrn") {
            continue;
        }
        for lookup_index in feature.lookup_indices {
            let lookup = table.lookups.get(lookup_index)?;
            for subtable_index in 0..lookup.subtables.len() {
                let subtable = lookup
                    .subtables
                    .get::<ttf_parser::gsub::SubstitutionSubtable<'_>>(subtable_index)?;
                let ttf_parser::gsub::SubstitutionSubtable::Single(single) = subtable else {
                    return None;
                };
                if let Some(coverage_index) = single.coverage().get(id) {
                    id = match single {
                        ttf_parser::gsub::SingleSubstitution::Format1 { delta, .. } => {
                            ttf_parser::GlyphId(id.0.wrapping_add_signed(delta))
                        }
                        ttf_parser::gsub::SingleSubstitution::Format2 { substitutes, .. } => {
                            substitutes.get(coverage_index)?
                        }
                    };
                    break;
                }
            }
        }
    }
    Some(id)
}

// A contextual substitution requiring a glyph outside the entire direct Latin
// alphabet cannot run. In particular i/j before combining marks remain eligible
// when a run contains no marks. Other context formats conservatively fall back.
fn simple_context(
    face: &ttf_parser::Face<'_>,
    subtable: ttf_parser::gsub::SubstitutionSubtable<'_>,
) -> bool {
    use ttf_parser::opentype_layout::ChainedContextLookup;
    let ttf_parser::gsub::SubstitutionSubtable::ChainContext(ChainedContextLookup::Format3 {
        backtrack_coverages,
        input_coverages,
        lookahead_coverages,
        ..
    }) = subtable
    else {
        return false;
    };
    for coverages in [backtrack_coverages, input_coverages, lookahead_coverages] {
        for coverage in coverages {
            let possible = (32_u8..=255)
                .filter(|c| !(127..=160).contains(c) && *c != 173)
                .filter_map(|c| face.glyph_index(char::from(c)))
                .filter_map(|id| simple_variation_glyph(face, id))
                .any(|id| coverage.contains(id));
            if !possible {
                return true;
            }
        }
    }
    false
}
