use crate::{platform, screen::Screen};
use alloc::{format, string::String, vec::Vec};
use v7_text::{
    Engine, Limits,
    discovery::{candidates, supports},
};
pub fn list(path: &str) -> Result<(), ()> {
    let cold = platform::fonts::discover().map_err(|_| ())?;
    let warm = platform::fonts::discover().map_err(|_| ())?;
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
    let primary = platform::fonts::map(path).map_err(|_| ())?;
    let mut engine = Engine::from_shared(primary.clone(), Limits::default()).map_err(|_| ())?;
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
            discovery = Some(platform::fonts::discover().map_err(|_| ())?);
        }
        let index = &discovery.as_ref().ok_or(())?.index;
        for i in candidates(index, cluster, "Consolas", &[]) {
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
