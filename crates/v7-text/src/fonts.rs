//! Caller-supplied font store, metadata parsing (via `read-fonts`), and
//! font-match/fallback ordering.
use crate::FontError;
use crate::attrs::{Attrs, Family, fontdb};
use alloc::{string::String, sync::Arc, vec::Vec};
use read_fonts::{
    FileRef, FontRef, TableProvider,
    types::{NameId, Tag},
};

pub(crate) struct FaceEntry {
    pub(crate) id: fontdb::ID,
    pub(crate) data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub(crate) index: u32,
    pub(crate) families: Vec<String>,
    pub(crate) post_script_name: String,
    pub(crate) weight: fontdb::Weight,
    pub(crate) style: fontdb::Style,
    pub(crate) stretch: fontdb::Stretch,
    pub(crate) monospaced: bool,
    pub(crate) upem: u16,
    pub(crate) wght_range: Option<(f32, f32)>,
    pub(crate) swash: (u32, swash::CacheKey),
    shaper_data: Option<harfrust::ShaperData>,
    instances: Vec<(fontdb::Weight, harfrust::ShaperInstance)>,
}

impl core::fmt::Debug for FaceEntry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FaceEntry")
            .field("id", &self.id)
            .field("post_script_name", &self.post_script_name)
            .finish_non_exhaustive()
    }
}

impl FaceEntry {
    pub(crate) fn bytes(&self) -> &[u8] {
        self.data.as_ref().as_ref()
    }

    pub(crate) fn swash_font(&self) -> swash::FontRef<'_> {
        swash::FontRef {
            data: self.bytes(),
            offset: self.swash.0,
            key: self.swash.1,
        }
    }

    pub(crate) fn italic_or_oblique(&self) -> bool {
        self.style != fontdb::Style::Normal
    }

    pub(crate) fn has_family(&self, family: &str) -> bool {
        self.families.iter().any(|name| name == family)
    }

    pub(crate) fn ensure_shaper(
        &mut self,
        weight: fontdb::Weight,
    ) -> Option<(&[u8], u32, &harfrust::ShaperData, &harfrust::ShaperInstance)> {
        let bytes = self.data.as_ref().as_ref();
        let font_ref = FontRef::from_index(bytes, self.index).ok()?;
        let data = self
            .shaper_data
            .get_or_insert_with(|| harfrust::ShaperData::new(&font_ref));
        let pos = if let Some(idx) = self.instances.iter().position(|(w, _)| *w == weight) {
            idx
        } else {
            let instance = if self.wght_range.is_some() {
                harfrust::ShaperInstance::from_variations(
                    &font_ref,
                    [harfrust::Variation {
                        tag: Tag::new(b"wght"),
                        value: f32::from(weight.0),
                    }],
                )
            } else {
                harfrust::ShaperInstance::default()
            };
            self.instances.push((weight, instance));
            self.instances.len().saturating_sub(1)
        };
        let index = self.index;
        self.instances
            .get(pos)
            .map(|(_, inst)| (bytes, index, &*data, inst))
    }
}

#[derive(Debug)]
pub(crate) struct FontStore {
    faces: Vec<FaceEntry>,
    monospace_family: String,
    match_scratch: Vec<MatchKey>,
    cand_scratch: Vec<fontdb::ID>,
}

impl FontStore {
    pub(crate) fn new() -> Self {
        Self {
            faces: Vec::new(),
            monospace_family: String::from("Noto Sans Mono"),
            match_scratch: Vec::new(),
            cand_scratch: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.faces.len()
    }

    pub(crate) fn set_monospace_family(&mut self, family: &str) {
        self.monospace_family.clear();
        self.monospace_family.push_str(family);
    }

    pub(crate) fn face(&self, id: fontdb::ID) -> Option<&FaceEntry> {
        self.faces.get(id.0 as usize)
    }

    pub(crate) fn face_mut(&mut self, id: fontdb::ID) -> Option<&mut FaceEntry> {
        self.faces.get_mut(id.0 as usize)
    }

    #[allow(clippy::needless_pass_by_value)]
    pub(crate) fn load_source(
        &mut self,
        data: Arc<dyn AsRef<[u8]> + Send + Sync>,
        limit: usize,
    ) -> Result<(), FontError> {
        let bytes = data.as_ref().as_ref();
        let count = match FileRef::new(bytes) {
            Ok(FileRef::Collection(c)) => c.len(),
            Ok(FileRef::Font(_)) => 1,
            Err(_) => return Err(FontError::InvalidFont),
        };
        let mut pending = Vec::new();
        for index in 0..count {
            if let Some(entry) = parse_face(&data, index) {
                pending.push(entry);
            }
        }
        if pending.is_empty() {
            return Err(FontError::InvalidFont);
        }
        if self.faces.len() + pending.len() > limit {
            return Err(FontError::FontLimit);
        }
        for mut entry in pending {
            entry.id = fontdb::ID(u32::try_from(self.faces.len()).unwrap_or(u32::MAX));
            self.faces.push(entry);
        }
        Ok(())
    }

    /// Build the ordered candidate face list into `cand_scratch`, matching
    /// cosmic-text's font matching and fallback priority.
    pub(crate) fn candidates(
        &mut self,
        attrs: &Attrs<'_>,
        script: harfrust::Script,
    ) -> &[fontdb::ID] {
        self.match_scratch.clear();
        for face in &self.faces {
            self.match_scratch.push(MatchKey::new(attrs, face));
        }
        // Bounded face count (<= limits.font_count, typically <= 32): insertion
        // sort avoids instantiating core::slice::sort (~5 KB) for MatchKey.
        for i in 1..self.match_scratch.len() {
            let mut j = i;
            while j > 0 {
                let Some(prev) = self.match_scratch.get(j - 1) else {
                    break;
                };
                let Some(cur) = self.match_scratch.get(j) else {
                    break;
                };
                if prev <= cur {
                    break;
                }
                self.match_scratch.swap(j - 1, j);
                j -= 1;
            }
        }
        self.cand_scratch.clear();
        let requested = match attrs.family {
            Family::Name(name) => name,
            Family::Monospace => self.monospace_family.as_str(),
            Family::SansSerif => "Open Sans",
            Family::Serif => "DejaVu Serif",
            Family::Cursive | Family::Fantasy => "",
        };
        if !requested.is_empty() {
            push_matching_family(
                &self.faces,
                &self.match_scratch,
                requested,
                true,
                &mut self.cand_scratch,
            );
        }
        if attrs.family == Family::Monospace {
            for key in &self.match_scratch {
                if self
                    .faces
                    .get(key.id.0 as usize)
                    .is_some_and(|f| f.monospaced && !f.post_script_name.contains("Emoji"))
                {
                    push_unique(&mut self.cand_scratch, key.id);
                }
            }
        }
        for family in script_fallback(script) {
            push_matching_family(
                &self.faces,
                &self.match_scratch,
                family,
                true,
                &mut self.cand_scratch,
            );
        }
        for family in common_fallback() {
            push_matching_family(
                &self.faces,
                &self.match_scratch,
                family,
                true,
                &mut self.cand_scratch,
            );
        }
        for key in &self.match_scratch {
            push_unique(&mut self.cand_scratch, key.id);
        }
        &self.cand_scratch
    }
}

fn push_unique(out: &mut Vec<fontdb::ID>, id: fontdb::ID) {
    if !out.contains(&id) {
        out.push(id);
    }
}

fn push_matching_family(
    faces: &[FaceEntry],
    keys: &[MatchKey],
    family: &str,
    exact_weight: bool,
    out: &mut Vec<fontdb::ID>,
) {
    for key in keys {
        if exact_weight && key.font_weight_diff != 0 && !key.variable_weight_match {
            continue;
        }
        if faces
            .get(key.id.0 as usize)
            .is_some_and(|f| f.has_family(family))
        {
            push_unique(out, key.id);
            break;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct MatchKey {
    not_emoji: bool,
    font_weight_diff: u16,
    font_stretch_diff: u16,
    font_style_diff: u8,
    font_weight: u16,
    font_stretch: u16,
    id: fontdb::ID,
    variable_weight_match: bool,
}

impl MatchKey {
    fn new(attrs: &Attrs<'_>, face: &FaceEntry) -> Self {
        let not_emoji = !face.post_script_name.contains("Emoji");
        let font_weight_diff = attrs.weight.0.abs_diff(face.weight.0);
        let variable_weight_match = font_weight_diff != 0
            && face.wght_range.is_some_and(|(min, max)| {
                let w = f32::from(attrs.weight.0);
                w >= min && w <= max
            });
        let font_stretch_diff = attrs.stretch.to_number().abs_diff(face.stretch.to_number());
        let font_style_diff = match (attrs.style, face.style) {
            (fontdb::Style::Normal, fontdb::Style::Normal)
            | (fontdb::Style::Italic, fontdb::Style::Italic)
            | (fontdb::Style::Oblique, fontdb::Style::Oblique) => 0,
            (fontdb::Style::Italic, fontdb::Style::Oblique)
            | (fontdb::Style::Oblique, fontdb::Style::Italic) => 1,
            _ => 2,
        };
        Self {
            not_emoji,
            font_weight_diff,
            font_stretch_diff,
            font_style_diff,
            font_weight: face.weight.0,
            font_stretch: face.stretch.to_number(),
            id: face.id,
            variable_weight_match,
        }
    }
}

fn parse_face(data: &Arc<dyn AsRef<[u8]> + Send + Sync>, index: u32) -> Option<FaceEntry> {
    let bytes = data.as_ref().as_ref();
    let face = FontRef::from_index(bytes, index).ok()?;
    let upem = face.head().ok()?.units_per_em();
    if upem == 0 {
        return None;
    }
    let swash_ref = swash::FontRef::from_index(bytes, index as usize)?;
    let (families, post_script_name) = parse_names(&face)?;
    let (style, weight, stretch) = parse_os2(&face);
    let monospaced = face.post().ok().is_some_and(|p| p.is_fixed_pitch() != 0);
    let wght_range = face.fvar().ok().and_then(|fvar| {
        fvar.axes().ok()?.iter().find_map(|axis| {
            (axis.axis_tag() == Tag::new(b"wght"))
                .then(|| (axis.min_value().to_f32(), axis.max_value().to_f32()))
        })
    });
    Some(FaceEntry {
        id: fontdb::ID(0),
        data: Arc::clone(data),
        index,
        families,
        post_script_name,
        weight,
        style,
        stretch,
        monospaced,
        upem,
        wght_range,
        swash: (swash_ref.offset, swash_ref.key),
        shaper_data: None,
        instances: Vec::new(),
    })
}

fn parse_names(face: &FontRef<'_>) -> Option<(Vec<String>, String)> {
    let names = face.name().ok()?;
    let mut families = collect_name_id(&names, NameId::TYPOGRAPHIC_FAMILY_NAME);
    if families.is_empty() {
        families = collect_name_id(&names, NameId::FAMILY_NAME);
    }
    if families.is_empty() {
        return None;
    }
    let post_script_name = collect_name_id(&names, NameId::POSTSCRIPT_NAME)
        .into_iter()
        .next()
        .unwrap_or_default();
    Some((families, post_script_name))
}

fn collect_name_id(names: &read_fonts::tables::name::Name<'_>, target: NameId) -> Vec<String> {
    let mut out = Vec::new();
    for rec in names.name_record() {
        if rec.name_id() != target {
            continue;
        }
        let supported = rec.is_unicode() || (rec.platform_id() == 1 && rec.encoding_id() == 0);
        if !supported {
            continue;
        }
        if let Ok(s) = rec.string(names.string_data()) {
            let text: String = s.chars().collect();
            if !text.is_empty() && !out.contains(&text) {
                out.push(text);
            }
        }
    }
    out
}

fn parse_os2(face: &FontRef<'_>) -> (fontdb::Style, fontdb::Weight, fontdb::Stretch) {
    let Ok(os2) = face.os2() else {
        return (
            fontdb::Style::Normal,
            fontdb::Weight::NORMAL,
            fontdb::Stretch::Normal,
        );
    };
    let flags = os2.fs_selection().bits();
    let style = if flags & 1 != 0 {
        fontdb::Style::Italic
    } else if flags & (1 << 9) != 0 {
        fontdb::Style::Oblique
    } else {
        fontdb::Style::Normal
    };
    let weight = match os2.us_weight_class() {
        0 => fontdb::Weight::NORMAL,
        w => fontdb::Weight(w),
    };
    let stretch = fontdb::Stretch::from_os2(os2.us_width_class());
    (style, weight, stretch)
}

#[cfg(target_os = "windows")]
fn common_fallback() -> &'static [&'static str] {
    &[
        "Segoe UI",
        "Segoe UI Emoji",
        "Segoe UI Symbol",
        "Segoe UI Historic",
    ]
}

#[cfg(not(target_os = "windows"))]
fn common_fallback() -> &'static [&'static str] {
    &[]
}

#[cfg(target_os = "windows")]
fn script_fallback(script: harfrust::Script) -> &'static [&'static str] {
    match &script.tag().into_bytes() {
        b"Adlm" | b"Ethi" | b"Tfng" | b"Vaii" => &["Ebrima"],
        b"Beng" | b"Cakm" | b"Deva" | b"Gujr" | b"Guru" | b"Knda" | b"Mlym" | b"Orya" | b"Sinh"
        | b"Taml" | b"Telu" => &["Nirmala UI"],
        b"Cans" | b"Cher" => &["Gadugi"],
        b"Hani" => &["Microsoft YaHei UI"],
        b"Hang" => &["Malgun Gothic"],
        b"Hira" | b"Kana" => &["Yu Gothic"],
        b"Java" => &["Javanese Text"],
        b"Khmr" | b"Laoo" | b"Thai" => &["Leelawadee UI"],
        b"Mong" => &["Mongolian Baiti"],
        b"Mymr" => &["Myanmar Text"],
        b"Thaa" => &["MV Boli"],
        b"Tibt" => &["Microsoft Himalaya"],
        b"Yiii" => &["Microsoft Yi Baiti"],
        _ => &[],
    }
}

#[cfg(not(target_os = "windows"))]
fn script_fallback(_script: harfrust::Script) -> &'static [&'static str] {
    &[]
}
