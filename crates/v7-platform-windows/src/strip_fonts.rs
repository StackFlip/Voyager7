//! Faces for the tab strip's own Text Engine. It starts with Segoe UI alone;
//! the others are mapped only when a title needs them, at most once each.
//!
//! Emoji-presentation clusters (🚀, ✅, the 🔔 and 🔍 title marks) bind to the
//! colour face the Surface would pick (`v7_text::discovery::candidates`):
//! Segoe UI Emoji where Windows has it, else the Noto Color Emoji sidecar the
//! installer puts in `fonts\`. Without either (Windows 7 standalone-min) they
//! fall back to Segoe UI Symbol's monochrome artwork, as before.
//! Text-presentation symbols such as Claude Code's ✳ stay on Segoe UI Symbol:
//! the engine's Windows fallback list would otherwise try Segoe UI Emoji first
//! once it is loaded and draw them in colour.
//! Other clusters no loaded face draws (日本, 한국어) take the Surface's
//! platform order too (`platform_families`: the CJK faces Windows ships).
use crate::fonts::{Mapping, environment, map, sidecar_folder};
use alloc::{format, string::String, sync::Arc, vec::Vec};
use v7_tab_strip::Model;
use v7_text::Engine;
use v7_text::discovery::{
    Index, candidates, emoji_presentation, emoji_symbol, inspect, supports, supports_emoji,
    supports_text,
};

/// Clusters resolved per strip; the engine allows 4096 cluster bindings.
const CLUSTERS_MAX: usize = 512;

#[derive(Debug)]
pub(crate) struct Fonts {
    primary: Arc<Mapping>,
    /// Segoe UI Symbol, once mapped and added; `symbols_tried` after the one attempt.
    symbols: Option<Arc<Mapping>>,
    symbols_tried: bool,
    fallback: Option<Fallback>,
    checked: Vec<String>,
    /// Text-presentation clusters Segoe UI lacks, until Segoe UI Symbol joins.
    text: Vec<String>,
}

/// The few faces the strip may fall back to, indexed as the Surface's
/// discovery indexes every installed face.
#[derive(Debug)]
struct Fallback {
    index: Index,
    files: Vec<(String, Arc<Mapping>)>,
    loaded: Vec<String>,
    /// With the Noto sidecar present, emoji coverage means one shaped glyph,
    /// as the Surface checks it (`voyager7::fonts::covered`).
    strict: bool,
}

impl Fallback {
    fn discover() -> Self {
        let fonts = format!("{}\\Fonts", environment("WINDIR"));
        let mut index = Index {
            signature: 0,
            faces: Vec::new(),
        };
        let mut files = Vec::new();
        let system = [
            "seguiemj.ttf",
            "msyh.ttc",
            "msyh.ttf",
            "simsun.ttc",
            "msgothic.ttc",
            "malgun.ttf",
        ]
        .map(|name| (format!("{fonts}\\{name}"), false));
        let sidecar = (format!("{}\\NotoColorEmoji.ttf", sidecar_folder()), true);
        for (path, sidecar) in system.into_iter().chain([sidecar]) {
            if let Ok(data) = map(&path) {
                index
                    .faces
                    .extend(inspect(data.as_ref().as_ref(), &path, sidecar));
                files.push((path, data));
            }
        }
        let strict = index
            .faces
            .iter()
            .any(|f| f.sidecar && f.family == "Noto Color Emoji");
        Self {
            index,
            files,
            loaded: Vec::new(),
            strict,
        }
    }
    /// Bind `cluster` to the first candidate face that covers it.
    fn bind(&mut self, engine: &mut Engine, cluster: &str) -> bool {
        for i in candidates(&self.index, cluster, "Segoe UI", &[]) {
            let Some(face) = self.index.faces.get(i) else {
                continue;
            };
            let Some((_, data)) = self.files.iter().find(|(path, _)| *path == face.path) else {
                continue;
            };
            let bytes = data.as_ref().as_ref();
            let covered = if self.strict && emoji_presentation(cluster) {
                supports_emoji(bytes, face.index, cluster)
            } else if self.strict && emoji_symbol(cluster) {
                supports_text(bytes, face.index, cluster)
            } else {
                supports(bytes, face.index, cluster)
            };
            if !covered {
                continue;
            }
            if !self.loaded.contains(&face.path) {
                if engine.add_font(data.clone()).is_err() {
                    continue;
                }
                self.loaded.push(face.path.clone());
            }
            if engine.set_cluster_family(cluster, &face.family).is_ok() {
                return true;
            }
        }
        false
    }
}

impl Fonts {
    /// Segoe UI, shared from its mapping, and the engine built on it.
    pub fn load() -> Result<(Self, Engine), u32> {
        let primary = map(&format!("{}\\Fonts\\segoeui.ttf", environment("WINDIR")))?;
        // Mapped, never copied: the CJK collections alone pass the default
        // 32 MB byte cap.
        let limits = v7_text::Limits {
            font_bytes: 160 * 1024 * 1024,
            ..v7_text::Limits::default()
        };
        let engine = Engine::from_shared(primary.clone(), limits).map_err(|_| 8_u32)?;
        Ok((
            Self {
                primary,
                symbols: None,
                symbols_tried: false,
                fallback: None,
                checked: Vec::new(),
                text: Vec::new(),
            },
            engine,
        ))
    }
    /// Bind the clusters of titles the strip has not shown yet. Plain titles
    /// cost one scan; no face is mapped until a title needs it.
    pub fn prepare(&mut self, engine: &mut Engine, tabs: &[Model]) {
        let mut fresh: Vec<(String, bool)> = Vec::new();
        v7_tab_strip::emoji_clusters(tabs, |cluster, emoji| {
            if self.checked.len() + fresh.len() < CLUSTERS_MAX
                && !self.checked.iter().any(|c| c == cluster)
            {
                fresh.push((cluster.into(), emoji));
            }
        });
        for (cluster, emoji) in fresh {
            if emoji {
                self.fallback
                    .get_or_insert_with(Fallback::discover)
                    .bind(engine, &cluster);
            } else if !supports(self.primary.as_ref().as_ref(), 0, &cluster) {
                self.text.push(cluster.clone());
            }
            self.checked.push(cluster);
        }
        let mut missing: Vec<String> = Vec::new();
        v7_tab_strip::missing_clusters(engine, tabs, |cluster| {
            if self.checked.len() + missing.len() < CLUSTERS_MAX
                && !emoji_symbol(cluster)
                && !self.checked.iter().any(|c| c == cluster)
                && !missing.iter().any(|c| c == cluster)
            {
                missing.push(cluster.into());
            }
        });
        for cluster in missing {
            self.fallback
                .get_or_insert_with(Fallback::discover)
                .bind(engine, &cluster);
            self.checked.push(cluster);
        }
        if !self.symbols_tried
            && (!self.text.is_empty() || v7_tab_strip::needs_symbols(engine, tabs))
        {
            // ✳ and similar symbols are in Segoe UI Symbol on Windows 7 and
            // later, never in Segoe UI.
            self.symbols_tried = true;
            self.symbols = map(&format!("{}\\Fonts\\seguisym.ttf", environment("WINDIR")))
                .ok()
                .filter(|data| engine.add_font(data.clone()).is_ok());
        }
        if self.symbols_tried {
            for cluster in self.text.drain(..) {
                if let Some(data) = &self.symbols
                    && supports_text(data.as_ref().as_ref(), 0, &cluster)
                {
                    let _ = engine.set_cluster_family(&cluster, "Segoe UI Symbol");
                }
            }
        }
    }
}
