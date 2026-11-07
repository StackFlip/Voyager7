use crate::{platform, screen::Screen};
use alloc::{format, string::String, vec::Vec};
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
    let mut discovery = None;
    let mut loaded = Vec::<String>::new();
    loaded.push(path.into());
    let mut resolved = Vec::<String>::new();
    let mut mappings = Vec::new();
    for cell in &screen.cells {
        let cluster = &cell.text;
        if cluster.is_empty() || resolved.contains(cluster) {
            continue;
        }
        resolved.push(cluster.clone());
        if supports(primary.as_ref().as_ref(), 0, cluster) {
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
            if !supports(data.as_ref().as_ref(), face.index, cluster) {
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
