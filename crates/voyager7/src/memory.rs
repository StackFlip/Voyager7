//! Diagnostic allocations occur only in response to the opt-in desktop snapshot.
use crate::{platform, screen::Screen};
use alloc::{format, string::String};
use core::sync::atomic::{AtomicI64, AtomicU64, Ordering};
static FONT_BYTES: AtomicU64 = AtomicU64::new(0);
static TEXT_GROWTH: AtomicI64 = AtomicI64::new(0);
pub fn font_bytes(bytes: u64) {
    FONT_BYTES.store(bytes, Ordering::Relaxed);
    TEXT_GROWTH.store(0, Ordering::Relaxed);
}
pub fn font_growth(before: u64) {
    let after = platform::allocation_bytes();
    if before != after {
        let added = after.saturating_sub(before);
        let released = before.saturating_sub(after);
        let _ = FONT_BYTES.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |bytes| {
            Some(bytes.saturating_add(added).saturating_sub(released))
        });
    }
}
pub fn text_growth(before: u64) {
    let after = i64::try_from(platform::allocation_bytes()).unwrap_or(0);
    TEXT_GROWTH.fetch_add(
        after - i64::try_from(before).unwrap_or(0),
        Ordering::Relaxed,
    );
}
pub fn snapshot(
    path: &[u16],
    engine: &v7_text::Engine,
    screen: &Screen,
    payloads: [usize; 5],
) -> Result<(), ()> {
    let census = platform::diagnostics::census();
    let (font_sources, swash_images) = engine.memory_bytes();
    let screen_bytes = screen.cells.capacity() * core::mem::size_of::<crate::screen::Cell>()
        + screen
            .cells
            .iter()
            .map(|cell| cell.text.capacity())
            .sum::<usize>();
    let report = format!(
        "rust-requested={} heap-busy={} heap-free={} committed-private={} committed-mapped={} committed-image={} heap-block-overhead={}\ntext-configure-retained={} text-build-growth={} vt-requested={} font-source-mapped={} swash-images={} screen={} row-cache={} visible-instances={} frame-instances={} cpu-mask={} cpu-color={}\n",
        census[0],
        census[1],
        census[2],
        census[3],
        census[4],
        census[5],
        census[6],
        FONT_BYTES.load(Ordering::Relaxed),
        TEXT_GROWTH.load(Ordering::Relaxed),
        v7_vt::allocation_bytes(),
        font_sources,
        swash_images,
        screen_bytes,
        payloads[0],
        payloads[1],
        payloads[2],
        payloads[3],
        payloads[4]
    );
    let path = String::from_utf16(path.strip_suffix(&[0]).unwrap_or(path)).map_err(|_| ())?;
    platform::write_file(&format!("{path}.memory.txt"), report.as_bytes()).map_err(|_| ())
}
