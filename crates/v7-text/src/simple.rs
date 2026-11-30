//! Fixed Latin cmap cache built only at explicit reconfiguration. Glyphs touched
//! by default OpenType features are excluded conservatively, including kern.
use crate::{Attrs, Engine, Glyph, GlyphRun};
use alloc::vec::Vec;
use cosmic_text::AttrsOwned;
use read_fonts::tables::gpos::{PairPos, PositionSubtables, SinglePos};
use read_fonts::tables::gsub::{SingleSubst, SubstitutionSubtables};
use read_fonts::tables::layout::{
    ChainedSequenceContext, Condition, CoverageTable, Feature, FeatureList, FeatureVariations,
    ScriptList, SequenceContext,
};
use read_fonts::types::{F2Dot14, Fixed, GlyphId, Tag};
use read_fonts::{FontRef, TableProvider};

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
                    let Ok(face) = FontRef::from_index(data, index) else {
                        return false;
                    };
                    let coords = weight_coords(&face, attrs.weight.0);
                    let Some(id) = face.cmap().ok().and_then(|c| c.map_codepoint(character)) else {
                        return false;
                    };
                    let Some(id) = simple_variation_glyph(&face, &coords, id) else {
                        return false;
                    };
                    id.to_u32() == u32::from(glyph.glyph_id()) && simple_glyph(&face, &coords, id)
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

fn weight_coords(face: &FontRef<'_>, weight: u16) -> Vec<F2Dot14> {
    let Ok(fvar) = face.fvar() else {
        return Vec::new();
    };
    let Ok(axes) = fvar.axes() else {
        return Vec::new();
    };
    let mut coords = alloc::vec![F2Dot14::ZERO; axes.len()];
    let avar = face.avar().ok();
    fvar.user_to_normalized(
        avar.as_ref(),
        [(Tag::new(b"wght"), Fixed::from_i32(i32::from(weight)))],
        &mut coords,
    );
    coords
}

fn simple_glyph(face: &FontRef<'_>, coords: &[F2Dot14], id: GlyphId) -> bool {
    // Legacy kerning is outside the OpenType coverage checks below.
    if face.table_data(Tag::new(b"kern")).is_some() {
        return false;
    }
    simple_gsub(face, coords, id) && simple_gpos(face, coords, id)
}

fn simple_gsub(face: &FontRef<'_>, coords: &[F2Dot14], id: GlyphId) -> bool {
    let Ok(gsub) = face.gsub() else {
        return true;
    };
    let (Ok(scripts), Ok(features), Ok(lookups)) =
        (gsub.script_list(), gsub.feature_list(), gsub.lookup_list())
    else {
        return false;
    };
    if !simple_layout(&scripts, &features) {
        return false;
    }
    let variations = gsub.feature_variations().and_then(Result::ok);
    for feature_index in 0..features.feature_count() {
        let Some((tag, feature)) =
            simple_feature(&features, variations.as_ref(), feature_index, coords)
        else {
            continue;
        };
        if tag == Tag::new(b"rvrn") {
            continue;
        }
        for index in feature.lookup_list_indices() {
            let Ok(lookup) = lookups.lookups().get(usize::from(index.get())) else {
                return false;
            };
            let Ok(subtables) = lookup.subtables() else {
                return false;
            };
            if !simple_gsub_subtables(face, coords, id, &subtables) {
                return false;
            }
        }
    }
    true
}

fn simple_gsub_subtables(
    face: &FontRef<'_>,
    coords: &[F2Dot14],
    id: GlyphId,
    subtables: &SubstitutionSubtables<'_>,
) -> bool {
    match subtables {
        SubstitutionSubtables::Single(subs) => subs.iter().all(|s| {
            s.ok()
                .and_then(|s| single_subst_coverage(&s))
                .is_some_and(|c| c.get(id).is_none())
        }),
        SubstitutionSubtables::Multiple(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        SubstitutionSubtables::Alternate(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        SubstitutionSubtables::Ligature(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        SubstitutionSubtables::Contextual(subs) => subs.iter().all(|s| {
            s.ok()
                .and_then(context_coverage)
                .is_some_and(|c| c.get(id).is_none())
        }),
        SubstitutionSubtables::ChainContextual(subs) => subs.iter().all(|s| {
            let Ok(sub) = s else {
                return false;
            };
            let Some(cov) = chain_context_coverage(&sub) else {
                return false;
            };
            cov.get(id).is_none() || simple_context(face, coords, &sub)
        }),
        SubstitutionSubtables::Reverse(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
    }
}

fn simple_gpos(face: &FontRef<'_>, coords: &[F2Dot14], id: GlyphId) -> bool {
    let Ok(gpos) = face.gpos() else {
        return true;
    };
    let (Ok(scripts), Ok(features), Ok(lookups)) =
        (gpos.script_list(), gpos.feature_list(), gpos.lookup_list())
    else {
        return false;
    };
    if !simple_layout(&scripts, &features) {
        return false;
    }
    let variations = gpos.feature_variations().and_then(Result::ok);
    for feature_index in 0..features.feature_count() {
        let Some((_, feature)) =
            simple_feature(&features, variations.as_ref(), feature_index, coords)
        else {
            continue;
        };
        for index in feature.lookup_list_indices() {
            let Ok(lookup) = lookups.lookups().get(usize::from(index.get())) else {
                return false;
            };
            let Ok(subtables) = lookup.subtables() else {
                return false;
            };
            if !simple_gpos_subtables(id, &subtables) {
                return false;
            }
        }
    }
    true
}

fn simple_gpos_subtables(id: GlyphId, subtables: &PositionSubtables<'_>) -> bool {
    match subtables {
        PositionSubtables::Single(subs) => subs.iter().all(|s| {
            s.ok()
                .and_then(|s| match s {
                    SinglePos::Format1(f) => f.coverage().ok(),
                    SinglePos::Format2(f) => f.coverage().ok(),
                })
                .is_some_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::Pair(subs) => subs.iter().all(|s| {
            s.ok()
                .and_then(|s| match s {
                    PairPos::Format1(f) => f.coverage().ok(),
                    PairPos::Format2(f) => f.coverage().ok(),
                })
                .is_some_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::Cursive(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::MarkToBase(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.mark_coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::MarkToLig(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.mark_coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::MarkToMark(subs) => subs.iter().all(|s| {
            s.and_then(|s| s.mark1_coverage())
                .is_ok_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::Contextual(subs) => subs.iter().all(|s| {
            s.ok()
                .and_then(context_coverage)
                .is_some_and(|c| c.get(id).is_none())
        }),
        PositionSubtables::ChainContextual(subs) => subs.iter().all(|s| {
            s.ok()
                .and_then(|sub| chain_context_coverage(&sub))
                .is_some_and(|c| c.get(id).is_none())
        }),
    }
}

fn context_coverage(sub: SequenceContext<'_>) -> Option<CoverageTable<'_>> {
    match sub {
        SequenceContext::Format1(s) => s.coverage().ok(),
        SequenceContext::Format2(s) => s.coverage().ok(),
        SequenceContext::Format3(s) => s.coverages().get(0).ok(),
    }
}

fn chain_context_coverage<'a>(sub: &ChainedSequenceContext<'a>) -> Option<CoverageTable<'a>> {
    match sub {
        ChainedSequenceContext::Format1(s) => s.coverage().ok(),
        ChainedSequenceContext::Format2(s) => s.coverage().ok(),
        ChainedSequenceContext::Format3(s) => s.input_coverages().get(0).ok(),
    }
}

fn default_feature(tag: Tag) -> bool {
    matches!(
        &tag.into_bytes(),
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

fn simple_layout(scripts: &ScriptList<'_>, features: &FeatureList<'_>) -> bool {
    for record in scripts.script_records() {
        let Ok(script) = record.script(scripts.offset_data()) else {
            return false;
        };
        let default = script.default_lang_sys().transpose().ok().flatten();
        let lang_records = script
            .lang_sys_records()
            .iter()
            .filter_map(|r| r.lang_sys(script.offset_data()).ok());
        for lang in default.into_iter().chain(lang_records) {
            let index = lang.required_feature_index();
            if index != 0xFFFF {
                let Ok(feature) = features.get(index) else {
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
    features: &FeatureList<'a>,
    variations: Option<&FeatureVariations<'a>>,
    index: u16,
    coords: &[F2Dot14],
) -> Option<(Tag, Feature<'a>)> {
    let tagged = features.get(index).ok()?;
    if !default_feature(tagged.tag) {
        return None;
    }
    let substitute = variations.and_then(|v| find_substitute(v, index, coords));
    Some((tagged.tag, substitute.unwrap_or(tagged.element)))
}

fn find_substitute<'a>(
    variations: &FeatureVariations<'a>,
    feature_index: u16,
    coords: &[F2Dot14],
) -> Option<Feature<'a>> {
    for rec in variations.feature_variation_records() {
        let matched = if rec.condition_set_offset().is_null() {
            true
        } else if let Some(Ok(set)) = rec.condition_set(variations.offset_data()) {
            set.conditions().iter().filter_map(Result::ok).all(|cond| {
                if let Condition::Format1AxisRange(range) = cond {
                    let coord = coords
                        .get(usize::from(range.axis_index()))
                        .copied()
                        .unwrap_or_default();
                    coord >= range.filter_range_min_value()
                        && coord <= range.filter_range_max_value()
                } else {
                    false
                }
            })
        } else {
            false
        };
        if matched {
            let table = rec
                .feature_table_substitution(variations.offset_data())?
                .ok()?;
            let subs = table.substitutions();
            let pos = subs
                .binary_search_by_key(
                    &feature_index,
                    read_fonts::tables::layout::FeatureTableSubstitutionRecord::feature_index,
                )
                .ok()?;
            return subs.get(pos)?.alternate_feature(table.offset_data()).ok();
        }
    }
    None
}

// Required variation substitutions run before other GSUB features. Resolve only
// context-free single replacements, then check the resolved glyph's coverage.
fn simple_variation_glyph(
    face: &FontRef<'_>,
    coords: &[F2Dot14],
    mut id: GlyphId,
) -> Option<GlyphId> {
    let Ok(gsub) = face.gsub() else {
        return Some(id);
    };
    let (features, lookups) = (gsub.feature_list().ok()?, gsub.lookup_list().ok()?);
    let variations = gsub.feature_variations().and_then(Result::ok);
    for index in 0..features.feature_count() {
        let Some((tag, feature)) = simple_feature(&features, variations.as_ref(), index, coords)
        else {
            continue;
        };
        if tag != Tag::new(b"rvrn") {
            continue;
        }
        for lookup_index in feature.lookup_list_indices() {
            let lookup = lookups
                .lookups()
                .get(usize::from(lookup_index.get()))
                .ok()?;
            let SubstitutionSubtables::Single(subs) = lookup.subtables().ok()? else {
                return None;
            };
            for sub in subs.iter() {
                let single = sub.ok()?;
                if let Some(cov_idx) = single_subst_coverage(&single)?.get(id) {
                    id = apply_single_subst(&single, id, cov_idx)?;
                    break;
                }
            }
        }
    }
    Some(id)
}

fn single_subst_coverage<'a>(single: &SingleSubst<'a>) -> Option<CoverageTable<'a>> {
    match single {
        SingleSubst::Format1(f) => f.coverage().ok(),
        SingleSubst::Format2(f) => f.coverage().ok(),
    }
}

fn apply_single_subst(single: &SingleSubst<'_>, id: GlyphId, cov_idx: u16) -> Option<GlyphId> {
    match single {
        SingleSubst::Format1(f1) => {
            let raw = u16::try_from(id.to_u32()).ok()?;
            Some(GlyphId::from(raw.wrapping_add_signed(f1.delta_glyph_id())))
        }
        SingleSubst::Format2(f2) => Some(GlyphId::from(
            f2.substitute_glyph_ids().get(usize::from(cov_idx))?.get(),
        )),
    }
}

// A contextual substitution requiring a glyph outside the entire direct Latin
// alphabet cannot run. In particular i/j before combining marks remain eligible
// when a run contains no marks. Other context formats conservatively fall back.
fn simple_context(
    face: &FontRef<'_>,
    coords: &[F2Dot14],
    subtable: &ChainedSequenceContext<'_>,
) -> bool {
    let ChainedSequenceContext::Format3(format3) = subtable else {
        return false;
    };
    let Ok(cmap) = face.cmap() else {
        return false;
    };
    for coverages in [
        format3.backtrack_coverages(),
        format3.input_coverages(),
        format3.lookahead_coverages(),
    ] {
        for coverage in coverages.iter() {
            let Ok(coverage) = coverage else {
                return false;
            };
            let possible = (32_u8..=255)
                .filter(|c| !(127..=160).contains(c) && *c != 173)
                .filter_map(|c| cmap.map_codepoint(char::from(c)))
                .filter_map(|id| simple_variation_glyph(face, coords, id))
                .any(|id| coverage.get(id).is_some());
            if !possible {
                return true;
            }
        }
    }
    false
}
