use crate::{platform, screen::Screen};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    sync::Arc,
    vec::Vec,
};
use core::fmt::Write;
use v7_text::{
    Engine, FontError, Limits,
    discovery::{FACE_CAP, Index, candidates, emoji_symbol, inspect, supports},
};
pub fn list(path: &str) -> Result<(), ()> {
    let cold = discover();
    let warm = discover();
    let report = format!(
        "discovery-us={} cached={} warm-us={} cache-bytes={}\n{}",
        cold.time_us,
        cold.cached,
        warm.time_us,
        cold.cache_bytes,
        String::from_utf8_lossy(&cold.index.serialize())
    );
    platform::write_file(path, report.as_bytes()).map_err(|_| ())
}
pub fn configure(screen: &Screen, path: &str) -> Result<(Engine, Fallback), ()> {
    let before = platform::allocation_bytes();
    let selected = if path.is_empty() {
        default_path()?
    } else {
        path.into()
    };
    let primary = platform::fonts::map(&selected).map_err(|_| ())?;
    let family = inspect(primary.as_ref().as_ref(), &selected, false)
        .first()
        .ok_or(())?
        .family
        .clone();
    platform::debug(&format!("primary-family={family} font-path={selected}\n"));
    let mut fallback = Fallback {
        family,
        sources: alloc::vec![(selected, primary)],
        checked: BTreeSet::new(),
        discovery: None,
        color_sidecar: false,
        capacity_blocked: false,
    };
    let engine = fallback.for_viewport(screen, &mut BTreeMap::new())?;
    emoji_probe(screen);
    crate::memory::font_bytes(platform::allocation_bytes().saturating_sub(before));
    Ok((engine, fallback))
}

type Source = Arc<platform::fonts::Mapping>;
type FontMappings = BTreeMap<String, Option<Source>>;

/// Per-surface fallback resolution. Keep loaded faces and remember tested
/// graphemes, including misses, as new rows come into the viewport.
pub struct Fallback {
    family: String,
    sources: Vec<(String, Source)>,
    checked: BTreeSet<String>,
    discovery: Option<Discovery>,
    color_sidecar: bool,
    capacity_blocked: bool,
}

impl Fallback {
    pub fn refresh(&mut self, screen: &Screen, engine: &mut Engine) -> Result<bool, ()> {
        if screen.cells.iter().all(|cell| cell.text.is_ascii()) {
            return Ok(false);
        }
        let before = platform::allocation_bytes();
        let mut changed = false;
        let mut mapped = BTreeMap::new();
        self.capacity_blocked = false;
        screen.visit_font_clusters(true, |cluster| {
            if !cluster.is_ascii() && !self.capacity_blocked {
                changed |= self.resolve(engine, cluster, &mut mapped)?;
            }
            Ok(())
        })?;
        if self.capacity_blocked {
            // A previous viewport used the font budget. Reclaim those slots and
            // bytes before selecting fallbacks for the text the user can see.
            self.sources.truncate(1);
            self.checked.clear();
            let mut next = self.for_viewport(screen, &mut mapped)?;
            next.copy_policies_from(engine);
            *engine = next;
            changed = true;
        }
        drop(mapped);
        if changed {
            emoji_probe(screen);
        }
        crate::memory::font_growth(before);
        Ok(changed)
    }

    fn for_viewport(&mut self, screen: &Screen, mapped: &mut FontMappings) -> Result<Engine, ()> {
        let primary = &self.sources.first().ok_or(())?.1;
        let mut engine = Engine::from_shared(primary.clone(), Limits::default()).map_err(|_| ())?;
        engine.set_monospace_family(&self.family);
        for emoji in [true, false] {
            screen.visit_font_clusters(false, |cluster| {
                if emoji_symbol(cluster) == emoji {
                    self.resolve(&mut engine, cluster, mapped)?;
                }
                Ok(())
            })?;
        }
        Ok(engine)
    }

    fn catalog(&mut self) -> &Index {
        let catalog = self.discovery.get_or_insert_with(|| {
            let catalog = discover();
            self.color_sidecar = has_color_sidecar(&catalog.index);
            catalog
        });
        &catalog.index
    }

    fn resolve(
        &mut self,
        engine: &mut Engine,
        cluster: &str,
        mapped: &mut FontMappings,
    ) -> Result<bool, ()> {
        if cluster.len() > 256 || self.checked.contains(cluster) {
            return Ok(false);
        }
        // Match the engine's bound on cluster mappings.
        if self.checked.len() >= 4096 {
            self.capacity_blocked = true;
            return Ok(false);
        }
        self.checked.insert(cluster.into());
        let emoji = emoji_symbol(cluster);
        if emoji {
            self.catalog();
        }
        let primary = &self.sources.first().ok_or(())?.1;
        if !covered(primary.as_ref().as_ref(), 0, cluster, self.color_sidecar)
            && self.bind_fallback(engine, cluster, mapped)?
        {
            return Ok(true);
        }
        if emoji {
            engine
                .set_cluster_family(cluster, &self.family)
                .map_err(|_| ())?;
        }
        Ok(emoji)
    }

    fn bind_fallback(
        &mut self,
        engine: &mut Engine,
        cluster: &str,
        mapped: &mut FontMappings,
    ) -> Result<bool, ()> {
        self.catalog();
        let index = &self.discovery.as_ref().ok_or(())?.index;
        for i in candidates(index, cluster, &self.family, &[]) {
            let face = index.faces.get(i).ok_or(())?;
            let loaded = self.sources.iter().find(|(path, _)| *path == face.path);
            let data = if let Some((_, data)) = loaded {
                data
            } else if let Some(data) = mapped
                .entry(face.path.clone())
                .or_insert_with(|| platform::fonts::map(&face.path).ok())
            {
                data
            } else {
                continue;
            };
            if !covered(
                data.as_ref().as_ref(),
                face.index,
                cluster,
                self.color_sidecar,
            ) {
                continue;
            }
            if loaded.is_none() {
                if let Err(error) = engine.add_font(data.clone()) {
                    self.capacity_blocked |= self.sources.len() > 1
                        && matches!(error, FontError::FontLimit | FontError::ByteLimit);
                    continue;
                }
                self.sources.push((face.path.clone(), data.clone()));
            }
            engine
                .set_cluster_family(cluster, &face.family)
                .map_err(|_| ())?;
            return Ok(true);
        }
        Ok(false)
    }
}

struct Discovery {
    index: Index,
    cached: bool,
    time_us: i64,
    cache_bytes: usize,
}
fn discover() -> Discovery {
    let start = platform::fonts::ticks();
    let catalog = platform::fonts::catalog();
    // Without LOCALAPPDATA there is no cache, rather than one on a drive's root.
    let local = platform::fonts::environment("LOCALAPPDATA");
    let cache_directory = (!local.is_empty()).then(|| format!("{local}\\Voyager7"));
    let cache = cache_directory
        .as_ref()
        .map(|directory| format!("{directory}\\fonts-v3.cache"));
    if let Some(cache) = &cache
        && let Ok(bytes) = platform::read_file(cache)
        && let Some(index) = Index::parse(&bytes, catalog.signature)
    {
        return Discovery {
            index,
            cached: true,
            time_us: platform::fonts::elapsed_us(start),
            cache_bytes: bytes.len(),
        };
    }
    let mut index = Index {
        signature: catalog.signature,
        faces: Vec::new(),
    };
    for (path, sidecar) in catalog.files {
        if let Ok(data) = platform::fonts::map(&path) {
            for face in inspect(data.as_ref().as_ref(), &path, sidecar) {
                if index.faces.len() < FACE_CAP {
                    index.faces.push(face);
                }
            }
        }
    }
    let bytes = index.serialize();
    if let (Some(directory), Some(cache)) = (&cache_directory, &cache) {
        platform::fonts::create_directory(directory);
        let _ = platform::write_file(cache, &bytes);
    }
    Discovery {
        index,
        cached: false,
        time_us: platform::fonts::elapsed_us(start),
        cache_bytes: bytes.len(),
    }
}
fn default_path() -> Result<String, ()> {
    let discovery = discover();
    for i in candidates(&discovery.index, "H", "Cascadia Mono", &[]) {
        let face = discovery.index.faces.get(i).ok_or(())?;
        if face.style == 400 && platform::fonts::map(&face.path).is_ok() {
            return Ok(face.path.clone());
        }
    }
    Err(())
}

/// The fonts an empty `font-family` uses, in order: Cascadia Mono where
/// Voyager7 finds it (installed, or the bundled copy), then Consolas, which
/// always follows the configured family.
#[cfg(windows)]
pub fn default_families() -> Vec<String> {
    let index = discover().index;
    let mut families = Vec::new();
    if index
        .faces
        .iter()
        .any(|f| f.family.eq_ignore_ascii_case("Cascadia Mono"))
    {
        families.push(String::from("Cascadia Mono"));
    }
    families.push(String::from("Consolas"));
    families
}

pub fn cli_index() -> Index {
    discover().index
}

// Diagnostic only: independent cold Swash cache, no warming of the renderer cache.
fn emoji_probe(screen: &Screen) {
    let arguments = platform::arguments();
    let Some(path) = arguments
        .iter()
        .position(|a| a == "--diag-file")
        .and_then(|i| arguments.get(i + 1))
    else {
        return;
    };
    let Some(cluster) = screen
        .cells
        .iter()
        .map(|c| c.text.as_str())
        .find(|c| v7_text::discovery::emoji_presentation(c))
    else {
        return;
    };
    let index = discover().index;
    sequence_probe(path, &index);
    let Some(face) = index
        .faces
        .iter()
        .find(|f| f.sidecar && f.family == "Noto Color Emoji")
    else {
        return;
    };
    let Ok(data) = platform::fonts::map(&face.path) else {
        return;
    };
    let Ok(mut engine) = Engine::from_shared(data, Limits::default()) else {
        return;
    };
    let mut run = v7_text::GlyphRun::new(64);
    engine.shape(
        cluster,
        &v7_text::Attrs::new().family(v7_text::Family::Name("Noto Color Emoji")),
        16.0,
        &mut run,
    );
    let Some(glyph) = run.glyphs().first() else {
        return;
    };
    let mut bitmap = v7_text::Bitmap::new(256 * 256 * 4);
    let start = platform::fonts::ticks();
    engine.rasterize(glyph, 16.0, &mut bitmap);
    let cold = platform::fonts::elapsed_us(start);
    let start = platform::fonts::ticks();
    engine.rasterize(glyph, 16.0, &mut bitmap);
    let warm = platform::fonts::elapsed_us(start);
    let report = format!(
        "cluster={cluster} size-px=16 cold-raster-us={cold} cached-raster-us={warm} bitmap={}x{} format={:?}\n",
        bitmap.width(),
        bitmap.height(),
        bitmap.format()
    );
    let _ = platform::write_file(&format!("{path}.emoji.txt"), report.as_bytes());
}

/// The `--font` path given on the command line, or empty.
pub fn cli_font() -> String {
    let arguments = platform::arguments();
    arguments
        .iter()
        .position(|a| a == "--font")
        .and_then(|i| arguments.get(i + 1))
        .cloned()
        .unwrap_or_default()
}

fn covered(data: &[u8], index: u32, cluster: &str, strict: bool) -> bool {
    if strict && v7_text::discovery::emoji_presentation(cluster) {
        v7_text::discovery::supports_emoji(data, index, cluster)
    } else if strict && v7_text::discovery::emoji_symbol(cluster) {
        v7_text::discovery::supports_text(data, index, cluster)
    } else {
        supports(data, index, cluster)
    }
}

fn sequence_probe(path: &str, index: &Index) {
    let mut report = String::new();
    for (label, cluster) in [
        ("Lebanon", "🇱🇧"),
        (
            "England",
            "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
        ),
    ] {
        for i in candidates(index, cluster, "Cascadia Mono", &[]) {
            let Some(face) = index.faces.get(i) else {
                continue;
            };
            let Ok(data) = platform::fonts::map(&face.path) else {
                continue;
            };
            let start = platform::fonts::ticks();
            let covers =
                v7_text::discovery::supports_emoji(data.as_ref().as_ref(), face.index, cluster);
            let cost = platform::fonts::elapsed_us(start);
            let _ = writeln!(
                report,
                "{label} face={} one-glyph={covers} shape-us={cost}",
                face.family
            );
            if covers {
                let _ = writeln!(report, "{label} selected={}", face.family);
                break;
            }
        }
    }
    let _ = platform::write_file(&format!("{path}.sequence.txt"), report.as_bytes());
}

fn has_color_sidecar(index: &Index) -> bool {
    index
        .faces
        .iter()
        .any(|f| f.sidecar && f.family == "Noto Color Emoji")
}

/// Same coverage rule for CLI inspection and live fallback, including absent sidecars.
pub fn covers(index: &Index, data: &[u8], face: u32, cluster: &str) -> bool {
    covered(data, face, cluster, has_color_sidecar(index))
}

pub fn configured(
    screen: &Screen,
    path: &str,
    config: &v7_core::font_config::FontConfig,
) -> Result<(Engine, Fallback), ()> {
    let (mut engine, fallback) = configured_family(screen, path, config)?;
    engine.set_bitmap_font(if config.nostalgia {
        nostalgia_font(config.nostalgia_font)
    } else {
        None
    });
    style(&mut engine, config);
    Ok((engine, fallback))
}
/// `font-variation*` and `font-style* = false` on `engine`.
pub fn style(engine: &mut Engine, config: &v7_core::font_config::FontConfig) {
    for (index, axes) in config.variations.iter().enumerate() {
        engine.set_variations(index, axes);
        engine.set_style_off(index, config.style_disabled(index));
    }
}

/// What `v7-nostalgia` can draw with, for the Inspector.
const NOSTALGIA_SOURCES: [v7_text::nostalgia::Source; 5] = {
    use v7_text::nostalgia::{Source, Unavailable};
    [
        Source::Anakron,
        Source::Terminal,
        Source::AnakronForTerminal,
        Source::TerminalForAnakron(Unavailable::Missing),
        Source::TerminalForAnakron(Unavailable::Corrupt),
    ]
};
/// The index in `NOSTALGIA_SOURCES` of what draws now; `u8::MAX` for none.
static NOSTALGIA_SOURCE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(u8::MAX);

/// The bitmap strike for `v7-nostalgia-font`, read only now that nostalgia is
/// on. ANAKRON comes from `fonts\anakron-8x12.v7bf.z` beside the exe (the
/// optional nostalgia font component); the Terminal raster font must be
/// realised exactly (face, 8x12, raster, OEM charset). When the requested one
/// is unavailable the other draws (`nostalgia::choose`) and the reason goes to
/// the debug log once; with neither, nostalgia stays off.
fn nostalgia_font(
    choice: v7_core::font_config::NostalgiaFont,
) -> Option<Arc<v7_text::nostalgia::BitmapFont>> {
    use v7_text::nostalgia::{self, BitmapFont, Strike};
    let request = match choice {
        v7_core::font_config::NostalgiaFont::Anakron => Strike::Anakron,
        v7_core::font_config::NostalgiaFont::Terminal => Strike::Terminal,
    };
    let anakron = || {
        let path = format!(
            "{}\\{}",
            platform::fonts::sidecar_folder(),
            nostalgia::ANAKRON_FILE
        );
        nostalgia::anakron(platform::read_file(&path).ok().as_deref())
    };
    let terminal = || {
        let raster = platform::fonts::terminal_raster()?;
        BitmapFont::from_masks(
            raster.width,
            raster.height,
            raster.ascent,
            raster.glyphs.iter().map(|(c, mask)| (*c, mask.as_slice())),
        )
        .ok_or_else(|| String::from("glyph table rejected"))
    };
    let picked = nostalgia::choose(request, anakron, terminal);
    let index = picked
        .source
        .and_then(|source| NOSTALGIA_SOURCES.iter().position(|s| *s == source))
        .and_then(|index| u8::try_from(index).ok())
        .unwrap_or(u8::MAX);
    NOSTALGIA_SOURCE.store(index, core::sync::atomic::Ordering::Relaxed);
    if let Some(note) = picked.note {
        note_nostalgia_fallback(&note);
    }
    picked.font.map(Arc::new)
}

/// Log a nostalgia fallback once per distinct reason (a reload that hits the
/// same missing file stays quiet).
fn note_nostalgia_fallback(note: &str) {
    static LAST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    let hash = note.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    if LAST.swap(hash, core::sync::atomic::Ordering::Relaxed) != hash {
        platform::debug(&format!("{note}\n"));
    }
}

/// The nostalgia source for the Inspector, or `None` outside nostalgia mode.
pub fn nostalgia_source(engine: &Engine) -> Option<&'static str> {
    engine.bitmap_font()?;
    let index = NOSTALGIA_SOURCE.load(core::sync::atomic::Ordering::Relaxed);
    NOSTALGIA_SOURCES
        .get(usize::from(index))
        .map(|source| source.label())
}
fn configured_family(
    screen: &Screen,
    path: &str,
    config: &v7_core::font_config::FontConfig,
) -> Result<(Engine, Fallback), ()> {
    if config.family.is_empty() || !path.is_empty() {
        return configure(screen, path);
    }
    let discovery = discover();
    // `font-style = NAME` picks the family's face of that style name.
    let named = match &config.styles[0] {
        v7_core::font_config::FontStyle::Named(name) => Some(name.as_str()),
        _ => None,
    };
    let face = config.families.iter().find_map(|family| {
        let faces = || {
            discovery
                .index
                .faces
                .iter()
                .filter(|f| f.family.eq_ignore_ascii_case(family))
        };
        named
            .and_then(|name| {
                faces().find(|f| {
                    platform::fonts::map(&f.path).is_ok_and(|data| {
                        v7_text::discovery::style_name(data.as_ref().as_ref(), f.index)
                            .is_some_and(|s| s.eq_ignore_ascii_case(name))
                    })
                })
            })
            .or_else(|| {
                faces().min_by_key(|f| {
                    u32::from((f.style & 0x7fff).abs_diff(400))
                        + if f.style & 0x8000 != 0 { 1000 } else { 0 }
                })
            })
    });
    configure(screen, face.map_or("", |f| f.path.as_str()))
}
pub fn attrs(config: &v7_core::font_config::FontConfig) -> v7_text::Attrs<'static> {
    let mut features = v7_text::FontFeatures::new();
    for (tag, value) in &config.features {
        if let Ok(tag) = <&[u8; 4]>::try_from(tag.as_bytes()) {
            features.set(v7_text::FeatureTag::new(tag), *value);
        }
    }
    v7_text::Attrs::new()
        .family(v7_text::Family::Monospace)
        .font_features(features)
}

/// Cold Inspector probe using the active engine plus the CLI fallback policy,
/// as Inspector sheet lines.
pub fn inspector_face(text: &str, engine: &mut Engine, attrs: &v7_text::Attrs<'_>) -> String {
    let mut sheet = v7_core::inspector_view::Sheet::default();
    sheet.heading("Font");
    if let Some(source) = nostalgia_source(engine) {
        sheet.field("Nostalgia", source);
        let bitmap = engine
            .bitmap_font()
            .map(|font| font.cell_source(text, true, false));
        if let Some(v7_text::nostalgia::CellSource::Bitmap(_)) = bitmap {
            sheet.field("Rendered by", "Nostalgia bitmap font");
            return sheet.into_string();
        }
    }
    let mut mask = [0_u8; 64];
    if text.chars().count() == 1
        && text
            .chars()
            .next()
            .is_some_and(|cp| v7_text::sprite::rasterize(cp, 8, 8, &mut mask))
    {
        sheet.field(
            "Rendered by",
            "Voyager7 internal sprite (+show-face policy)",
        );
        return sheet.into_string();
    }
    let mut run = v7_text::GlyphRun::new(256);
    engine.shape(text, attrs, 16.0, &mut run);
    let mut faces = String::new();
    for glyph in run.glyphs() {
        let name = engine.face_name(glyph);
        if !faces.split(", ").any(|face| face == name) {
            if !faces.is_empty() {
                faces.push_str(", ");
            }
            faces.push_str(&name);
        }
    }
    sheet.field("Rendered by", &faces);
    sheet.heading("Coverage probe");
    let index = cli_index();
    for i in candidates(&index, text, "Cascadia Mono", &[])
        .into_iter()
        .take(64)
    {
        if let Some(face) = index.faces.get(i) {
            let covered = platform::fonts::map(&face.path)
                .is_ok_and(|data| covers(&index, data.as_ref().as_ref(), face.index, text));
            sheet.field(&face.family, if covered { "Covered" } else { "Missing" });
            if covered {
                break;
            }
        }
    }
    sheet.note("Discovery candidates checked with the +show-face policy; this is a probe, not a recorded fallback trace.");
    sheet.into_string()
}
