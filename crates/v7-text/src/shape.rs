//! Single-line `BiDi` + `harfrust` shaping with font fallback, replacing
//! `cosmic-text`'s multi-line layout and word-wrapping stack.
use crate::attrs::{Attrs, Family, fontdb};
use crate::fonts::FontStore;
use crate::{Glyph, GlyphRun};
use alloc::{string::String, vec::Vec};
use core::ops::Range;
use read_fonts::FontRef;
use unicode_bidi::ParagraphBidiInfo;
use unicode_segmentation::UnicodeSegmentation;

const PLAN_CACHE_MAX: usize = 6;
const TAB_WIDTH: f32 = 8.0;

pub(crate) struct ShapeState {
    plan_cache: Vec<(fontdb::ID, harfrust::ShapePlan)>,
    buffer: Option<harfrust::UnicodeBuffer>,
    features: Vec<harfrust::Feature>,
    run_glyphs: Vec<RawGlyph>,
    fb_glyphs: Vec<RawGlyph>,
    missing: Vec<usize>,
    fb_missing: Vec<usize>,
    subruns: Vec<(Range<usize>, Option<usize>)>,
    tab_scratch: String,
    candidates: Vec<fontdb::ID>,
    pub(crate) sort_order: Vec<usize>,
    pub(crate) sort_tmp: Vec<usize>,
}

impl core::fmt::Debug for ShapeState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.pad("ShapeState { .. }")
    }
}

#[derive(Clone, Copy)]
struct RawGlyph {
    glyph_id: u16,
    font_id: fontdb::ID,
    start: usize,
    end: usize,
    x_advance: f32,
    x_offset: f32,
    y_offset: f32,
    font_weight: fontdb::Weight,
    fake_italic: bool,
}

impl ShapeState {
    pub(crate) const fn new() -> Self {
        Self {
            plan_cache: Vec::new(),
            buffer: None,
            features: Vec::new(),
            run_glyphs: Vec::new(),
            fb_glyphs: Vec::new(),
            missing: Vec::new(),
            fb_missing: Vec::new(),
            subruns: Vec::new(),
            tab_scratch: String::new(),
            candidates: Vec::new(),
            sort_order: Vec::new(),
            sort_tmp: Vec::new(),
        }
    }

    pub(crate) fn clear_plans(&mut self) {
        self.plan_cache.clear();
    }

    pub(crate) fn shape_line(
        &mut self,
        fonts: &mut FontStore,
        cluster_families: &[(String, String)],
        text: &str,
        attrs: &Attrs<'_>,
        size_px: f32,
        out: &mut GlyphRun,
    ) {
        if text.is_empty() {
            return;
        }
        let mut x = 0.0_f32;
        if text.is_ascii() {
            self.shape_bidi_run(
                fonts,
                cluster_families,
                text,
                0..text.len(),
                false,
                attrs,
                size_px,
                &mut x,
                out,
            );
            return;
        }
        let bidi = ParagraphBidiInfo::new_with_data_source(
            &crate::bidi::BidiData { box_as_ltr: false },
            text,
            None,
        );
        let para_rtl = bidi.paragraph_level.is_rtl();
        let (levels, runs) = bidi.visual_runs(0..text.len());
        for run in runs {
            let rtl = levels
                .get(run.start)
                .is_some_and(unicode_bidi::Level::is_rtl);
            self.shape_bidi_run(
                fonts,
                cluster_families,
                text,
                run,
                rtl,
                attrs,
                size_px,
                &mut x,
                out,
            );
        }
        if para_rtl {
            // Match cosmic-text's right-to-left emission order for RTL paragraphs
            // so stacked zero-width marks keep identical compositing order.
            out.glyphs.reverse();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_bidi_run(
        &mut self,
        fonts: &mut FontStore,
        cluster_families: &[(String, String)],
        text: &str,
        range: Range<usize>,
        rtl: bool,
        attrs: &Attrs<'_>,
        size_px: f32,
        x: &mut f32,
        out: &mut GlyphRun,
    ) {
        self.collect_subruns(cluster_families, text, &range);
        let count = self.subruns.len();
        for idx in 0..count {
            let pos = if rtl { count - 1 - idx } else { idx };
            let Some((sub_range, fam_idx)) = self.subruns.get(pos).cloned() else {
                continue;
            };
            let override_attrs;
            let run_attrs = if let Some(fi) = fam_idx
                && let Some((_, family)) = cluster_families.get(fi)
            {
                override_attrs = attrs.clone().family(Family::Name(family.as_str()));
                &override_attrs
            } else {
                attrs
            };
            self.shape_subrun(fonts, text, sub_range, rtl, run_attrs, size_px, x, out);
        }
    }

    fn collect_subruns(
        &mut self,
        cluster_families: &[(String, String)],
        text: &str,
        range: &Range<usize>,
    ) {
        self.subruns.clear();
        if cluster_families.is_empty() {
            self.subruns.push((range.clone(), None));
            return;
        }
        let Some(slice) = text.get(range.clone()) else {
            return;
        };
        for (rel, cluster) in slice.grapheme_indices(true) {
            let start = range.start + rel;
            let end = start + cluster.len();
            let fam = cluster_families.iter().position(|(c, _)| c == cluster);
            if let Some((prev_range, prev_fam)) = self.subruns.last_mut()
                && *prev_fam == fam
                && prev_range.end == start
            {
                prev_range.end = end;
            } else {
                self.subruns.push((start..end, fam));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_subrun(
        &mut self,
        fonts: &mut FontStore,
        text: &str,
        range: Range<usize>,
        rtl: bool,
        attrs: &Attrs<'_>,
        size_px: f32,
        x: &mut f32,
        out: &mut GlyphRun,
    ) {
        let Some(run) = text.get(range.clone()) else {
            return;
        };
        let script = self.detect_script(run);
        self.candidates.clear();
        self.candidates
            .extend_from_slice(fonts.candidates(attrs, script));
        let Some(&primary) = self.candidates.first() else {
            return;
        };
        self.prepare_features(attrs);
        self.run_glyphs.clear();
        self.missing.clear();
        self.shape_with_face(
            fonts,
            primary,
            run,
            range.start,
            range.end,
            rtl,
            attrs,
            false,
        );
        let mut cand_idx = 1;
        while !self.missing.is_empty() {
            let Some(&fb_id) = self.candidates.get(cand_idx) else {
                break;
            };
            cand_idx += 1;
            self.fb_glyphs.clear();
            self.fb_missing.clear();
            self.shape_with_face(fonts, fb_id, run, range.start, range.end, rtl, attrs, true);
            splice_fallback(
                &mut self.run_glyphs,
                &mut self.missing,
                &mut self.fb_glyphs,
                &self.fb_missing,
            );
        }
        for raw in &mut self.run_glyphs {
            if text.get(raw.start..raw.end) == Some("\t") {
                let tab_adv = TAB_WIDTH * raw.x_advance;
                if tab_adv > 0.0 {
                    let cur = *x / size_px;
                    let stop = (libm::floorf(cur / tab_adv) + 1.0) * tab_adv;
                    raw.x_advance = stop - cur;
                }
            }
            let w = raw.x_advance * size_px;
            assert!(out.glyphs.len() < out.limit as usize);
            assert!(raw.start <= raw.end);
            assert!(raw.end <= text.len());
            out.glyphs.push(Glyph {
                id: raw.glyph_id,
                font_id: raw.font_id,
                start: raw.start,
                end: raw.end,
                x: *x,
                w,
                x_offset: raw.x_offset,
                y_offset: raw.y_offset,
                font_size: size_px,
                font_weight: raw.font_weight,
                rtl,
                fake_italic: raw.fake_italic,
            });
            *x += w;
        }
    }

    fn prepare_features(&mut self, attrs: &Attrs<'_>) {
        self.features.clear();
        for f in &attrs.font_features.features {
            self.features.push(harfrust::Feature::new(
                harfrust::Tag::new(f.tag.as_bytes()),
                f.value,
                0..usize::MAX,
            ));
        }
    }

    fn detect_script(&mut self, run: &str) -> harfrust::Script {
        if run.is_ascii() {
            return harfrust::script::LATIN;
        }
        let mut buf = self.buffer.take().unwrap_or_default();
        buf.push_str(run);
        buf.guess_segment_properties();
        let script = buf.script();
        buf.clear();
        self.buffer = Some(buf);
        script
    }

    fn plan_for(
        plan_cache: &mut Vec<(fontdb::ID, harfrust::ShapePlan)>,
        face_id: fontdb::ID,
        shaper: &harfrust::Shaper<'_>,
        instance: &harfrust::ShaperInstance,
        buffer: &harfrust::UnicodeBuffer,
        features: &[harfrust::Feature],
    ) -> usize {
        let lang = buffer.language();
        let key = harfrust::ShapePlanKey::new(Some(buffer.script()), buffer.direction())
            .features(features)
            .instance(Some(instance))
            .language(lang.as_ref());
        if let Some(idx) = plan_cache
            .iter()
            .position(|(id, plan)| *id == face_id && key.matches(plan))
        {
            return idx;
        }
        let plan = harfrust::ShapePlan::new(
            shaper,
            buffer.direction(),
            Some(buffer.script()),
            lang.as_ref(),
            features,
        );
        if plan_cache.len() >= PLAN_CACHE_MAX {
            plan_cache.remove(0);
        }
        plan_cache.push((face_id, plan));
        plan_cache.len().saturating_sub(1)
    }

    fn fill_buffer(&mut self, run: &str, rtl: bool) -> harfrust::UnicodeBuffer {
        let mut buffer = self.buffer.take().unwrap_or_default();
        buffer.set_direction(if rtl {
            harfrust::Direction::RightToLeft
        } else {
            harfrust::Direction::LeftToRight
        });
        if run.contains('\t') {
            self.tab_scratch.clear();
            for ch in run.chars() {
                self.tab_scratch.push(if ch == '\t' { ' ' } else { ch });
            }
            buffer.push_str(&self.tab_scratch);
        } else {
            buffer.push_str(run);
        }
        buffer.guess_segment_properties();
        buffer
    }

    #[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
    fn shape_with_face(
        &mut self,
        fonts: &mut FontStore,
        face_id: fontdb::ID,
        run: &str,
        start_run: usize,
        end_run: usize,
        rtl: bool,
        attrs: &Attrs<'_>,
        is_fallback: bool,
    ) {
        let buffer = self.fill_buffer(run, rtl);
        let Some(face) = fonts.face_mut(face_id) else {
            self.buffer = Some(buffer);
            return;
        };
        let upem = f32::from(face.upem);
        let fake_italic = !face.italic_or_oblique() && attrs.style != fontdb::Style::Normal;
        let Some((bytes, face_index, shaper_data, shaper_instance)) =
            face.ensure_shaper(attrs.weight)
        else {
            self.buffer = Some(buffer);
            return;
        };
        let Ok(font_ref) = FontRef::from_index(bytes, face_index) else {
            self.buffer = Some(buffer);
            return;
        };
        let shaper = shaper_data
            .shaper(&font_ref)
            .instance(Some(shaper_instance))
            .build();
        let plan_pos = Self::plan_for(
            &mut self.plan_cache,
            face_id,
            &shaper,
            shaper_instance,
            &buffer,
            &self.features,
        );
        let glyph_buffer = if let Some((_, plan)) = self.plan_cache.get(plan_pos) {
            shaper.shape_with_plan(plan, buffer, &self.features)
        } else {
            shaper.shape(buffer, &self.features)
        };
        let (out_glyphs, out_missing) = if is_fallback {
            (&mut self.fb_glyphs, &mut self.fb_missing)
        } else {
            (&mut self.run_glyphs, &mut self.missing)
        };
        let glyph_start = out_glyphs.len();
        for (info, pos) in glyph_buffer
            .glyph_infos()
            .iter()
            .zip(glyph_buffer.glyph_positions())
        {
            let start = start_run + info.cluster as usize;
            if info.glyph_id == 0 {
                out_missing.push(start);
            }
            out_glyphs.push(RawGlyph {
                glyph_id: u16::try_from(info.glyph_id).unwrap_or(0),
                font_id: face_id,
                start,
                end: end_run,
                x_advance: pos.x_advance as f32 / upem,
                x_offset: pos.x_offset as f32 / upem,
                y_offset: pos.y_offset as f32 / upem,
                font_weight: attrs.weight,
                fake_italic,
            });
        }
        fix_cluster_ends(out_glyphs, glyph_start, rtl);
        self.buffer = Some(glyph_buffer.clear());
    }
}

fn fix_cluster_ends(glyphs: &mut [RawGlyph], start: usize, rtl: bool) {
    let len = glyphs.len();
    if len <= start + 1 {
        return;
    }
    if rtl {
        for i in (start + 1)..len {
            let Some((prev_start, prev_end)) = glyphs.get(i - 1).map(|g| (g.start, g.end)) else {
                continue;
            };
            if let Some(cur) = glyphs.get_mut(i) {
                cur.end = if cur.start == prev_start {
                    prev_end
                } else {
                    prev_start
                };
            }
        }
    } else {
        for i in ((start + 1)..len).rev() {
            let Some((next_start, next_end)) = glyphs.get(i).map(|g| (g.start, g.end)) else {
                continue;
            };
            if let Some(prev) = glyphs.get_mut(i - 1) {
                prev.end = if prev.start == next_start {
                    next_end
                } else {
                    next_start
                };
            }
        }
    }
}

fn splice_fallback(
    glyphs: &mut Vec<RawGlyph>,
    missing: &mut Vec<usize>,
    fb_glyphs: &mut Vec<RawGlyph>,
    fb_missing: &[usize],
) {
    let mut fb_i = 0;
    while fb_i < fb_glyphs.len() {
        let Some((start, end)) = fb_glyphs.get(fb_i).map(|g| (g.start, g.end)) else {
            break;
        };
        if !missing.contains(&start) || fb_missing.contains(&start) {
            fb_i += 1;
            continue;
        }
        missing.retain(|&m| !(m >= start && m < end));
        let mut insert_at = 0;
        while insert_at < glyphs.len() {
            if glyphs
                .get(insert_at)
                .is_some_and(|g| g.start >= start && g.end <= end)
            {
                break;
            }
            insert_at += 1;
        }
        while insert_at < glyphs.len()
            && glyphs
                .get(insert_at)
                .is_some_and(|g| g.start >= start && g.end <= end)
        {
            glyphs.remove(insert_at);
        }
        while fb_i < fb_glyphs.len()
            && fb_glyphs
                .get(fb_i)
                .is_some_and(|g| g.start >= start && g.end <= end)
        {
            let g = fb_glyphs.remove(fb_i);
            glyphs.insert(insert_at, g);
            insert_at += 1;
        }
    }
}

/// Stable `O(N log N)` sort sharing one non-generic index merge-sort across
/// `Glyph` and `AnchoredGlyph` (avoiding per-type `core::slice::sort` bloat).
pub(crate) fn sort_by<T>(
    slice: &mut [T],
    order: &mut Vec<usize>,
    tmp: &mut Vec<usize>,
    mut cmp: impl FnMut(&T, &T) -> core::cmp::Ordering,
) {
    let n = slice.len();
    if n <= 1 {
        return;
    }
    order.clear();
    order.extend(0..n);
    tmp.resize(n, 0);
    merge_sort_indices(order, tmp, &mut |a, b| match (slice.get(a), slice.get(b)) {
        (Some(x), Some(y)) => cmp(x, y),
        _ => core::cmp::Ordering::Equal,
    });
    for i in 0..n {
        let mut cur = i;
        while let Some(&next) = order.get(cur)
            && next != i
        {
            if let Some(slot) = order.get_mut(cur) {
                *slot = cur;
            }
            slice.swap(cur, next);
            cur = next;
        }
        if let Some(slot) = order.get_mut(cur) {
            *slot = cur;
        }
    }
}

#[inline(never)]
fn merge_sort_indices(
    order: &mut [usize],
    tmp: &mut [usize],
    cmp: &mut dyn FnMut(usize, usize) -> core::cmp::Ordering,
) {
    let n = order.len();
    let mut width = 1;
    while width < n {
        let mut left = 0;
        while left < n {
            let mid = (left + width).min(n);
            let right = (left + width * 2).min(n);
            let (mut i, mut j, mut k) = (left, mid, left);
            while i < mid && j < right {
                let Some(&ai) = order.get(i) else { break };
                let Some(&aj) = order.get(j) else { break };
                if cmp(ai, aj) == core::cmp::Ordering::Greater {
                    if let Some(slot) = tmp.get_mut(k) {
                        *slot = aj;
                    }
                    j += 1;
                } else {
                    if let Some(slot) = tmp.get_mut(k) {
                        *slot = ai;
                    }
                    i += 1;
                }
                k += 1;
            }
            while i < mid {
                if let (Some(&ai), Some(slot)) = (order.get(i), tmp.get_mut(k)) {
                    *slot = ai;
                }
                i += 1;
                k += 1;
            }
            while j < right {
                if let (Some(&aj), Some(slot)) = (order.get(j), tmp.get_mut(k)) {
                    *slot = aj;
                }
                j += 1;
                k += 1;
            }
            if let (Some(dst), Some(src)) = (order.get_mut(left..right), tmp.get(left..right)) {
                dst.copy_from_slice(src);
            }
            left += width * 2;
        }
        width *= 2;
    }
}
