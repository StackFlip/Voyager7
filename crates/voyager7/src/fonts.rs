use crate::{platform, screen::Screen};
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use v7_text::{
    Engine, Limits,
    discovery::{FACE_CAP, Index, candidates, inspect, supports},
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
pub fn configure(screen: &Screen, path: &str) -> Result<Engine, ()> {
    let before = platform::allocation_bytes();
    let result = configure_inner(screen, path);
    emoji_probe(screen);
    crate::memory::font_bytes(platform::allocation_bytes().saturating_sub(before));
    result
}
fn configure_inner(screen: &Screen, path: &str) -> Result<Engine, ()> {
    let selected = if path.is_empty() {
        default_path()?
    } else {
        path.into()
    };
    let path = selected.as_str();
    let primary = platform::fonts::map(path).map_err(|_| ())?;
    let family = inspect(primary.as_ref().as_ref(), path, false)
        .first()
        .ok_or(())?
        .family
        .clone();
    platform::debug(&format!("primary-family={family} font-path={path}\n"));
    let mut engine = Engine::from_shared(primary.clone(), Limits::default()).map_err(|_| ())?;
    engine.set_monospace_family(&family);
    let clusters = screen.font_clusters()?;
    let mut discovery = emoji_catalog(&clusters);
    let strict = discovery
        .as_ref()
        .is_some_and(|d| has_color_sidecar(&d.index));
    let mut loaded = Vec::<String>::new();
    loaded.push(path.into());
    let mut mappings = Vec::new();
    for cluster in &clusters {
        if covered(primary.as_ref().as_ref(), 0, cluster, strict) {
            if v7_text::discovery::emoji_symbol(cluster) {
                engine
                    .set_cluster_family(cluster, &family)
                    .map_err(|_| ())?;
            }
            continue;
        }
        if discovery.is_none() {
            discovery = Some(discover());
        }
        let index = &discovery.as_ref().ok_or(())?.index;
        for i in candidates(index, cluster, &family, &[]) {
            let face = index.faces.get(i).ok_or(())?;
            let data = if let Some((_, data)) = mappings.iter().find(|(p, _)| p == &face.path) {
                alloc::sync::Arc::clone(data)
            } else {
                let Ok(data) = platform::fonts::map(&face.path) else {
                    continue;
                };
                mappings.push((face.path.clone(), data.clone()));
                data
            };
            if !covered(data.as_ref().as_ref(), face.index, cluster, strict) {
                continue;
            }
            if !loaded.contains(&face.path) {
                if engine.add_font(data).is_err() {
                    continue;
                }
                loaded.push(face.path.clone());
            }
            engine
                .set_cluster_family(cluster, &face.family)
                .map_err(|_| ())?;
            break;
        }
    }
    bind_unresolved(&clusters, &mut engine, &family)?;
    Ok(engine)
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
    let cache_directory = format!("{}\\Voyager7", platform::fonts::environment("LOCALAPPDATA"));
    let cache = format!("{cache_directory}\\fonts-v3.cache");
    if let Ok(bytes) = platform::read_file(&cache)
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
    platform::fonts::create_directory(&cache_directory);
    let _ = platform::write_file(&cache, &bytes);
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

/// Resolve newly arriving emoji only when their presentation has not been bound.
/// The rebuilt engine keeps the startup primary face: `--font`, else the
/// configured `font-family`, else the default.
pub fn refresh_emoji(
    screen: &Screen,
    engine: &mut Engine,
    config: &v7_core::font_config::FontConfig,
) -> Result<bool, ()> {
    // ASCII alone cannot request emoji presentation or a variation selector.
    if screen.cells.iter().all(|cell| cell.text.is_ascii()) {
        return Ok(false);
    }
    if screen
        .any_cluster(|c| v7_text::discovery::emoji_symbol(c) && !engine.has_cluster_family(c))?
    {
        *engine = configured(screen, &cli_font(), config)?;
        return Ok(true);
    }
    Ok(false)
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

fn bind_unresolved(clusters: &[String], engine: &mut Engine, family: &str) -> Result<(), ()> {
    for cluster in clusters {
        if v7_text::discovery::emoji_symbol(cluster) && !engine.has_cluster_family(cluster) {
            engine.set_cluster_family(cluster, family).map_err(|_| ())?;
        }
    }
    Ok(())
}

fn emoji_catalog(clusters: &[String]) -> Option<Discovery> {
    clusters
        .iter()
        .any(|c| v7_text::discovery::emoji_presentation(c))
        .then(discover)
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
) -> Result<Engine, ()> {
    if config.family.is_empty() || !path.is_empty() {
        return configure(screen, path);
    }
    let discovery = discover();
    let face = config.families.iter().find_map(|family| {
        discovery
            .index
            .faces
            .iter()
            .filter(|f| f.family.eq_ignore_ascii_case(family))
            .min_by_key(|f| {
                u32::from((f.style & 0x7fff).abs_diff(400))
                    + if f.style & 0x8000 != 0 { 1000 } else { 0 }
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
