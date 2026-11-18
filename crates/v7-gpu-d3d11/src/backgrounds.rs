//! Compact a row's opaque, constant-UV backgrounds before submitting the frame.
use crate::Instance;
use alloc::vec::Vec;

/// Merge touching rectangles without changing their union or draw order.
/// Only the suffix beginning at `start` is considered; glyphs must be appended later.
#[allow(
    clippy::float_cmp,
    reason = "Only exactly matching edges preserve pixel coverage."
)]
#[allow(
    clippy::indexing_slicing,
    reason = "start <= end <= read < len throughout compaction."
)]
pub fn compact(instances: &mut Vec<Instance>, start: usize, backdrop: [f32; 4]) {
    let mut end = start;
    for read in start..instances.len() {
        let current = instances[read];
        // The opaque full-target backdrop is already behind every row. These
        // cells cannot affect any pixel; selection colors were applied earlier.
        if current.color == backdrop && current.color[3] == 1.0 && current.uv == [0.5 / 2048.0; 4] {
            continue;
        }
        if end > start {
            let previous = &mut instances[end - 1];
            if previous.color == current.color
                && current.color[3] == 1.0
                && previous.uv == current.uv
                && current.uv[0] == current.uv[2]
                && current.uv[1] == current.uv[3]
                && previous.rect[1] == current.rect[1]
                && previous.rect[3] == current.rect[3]
                && previous.rect[2] == current.rect[0]
            {
                previous.rect[2] = current.rect[2];
                continue;
            }
        }
        instances[end] = current;
        end += 1;
    }
    instances.truncate(end);
}
