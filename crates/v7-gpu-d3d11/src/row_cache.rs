//! Bounded clock cache of shaped and rasterized rows. Keys are compared in full;
//! callers include content, attributes and configuration generation in the key.
use crate::Instance;
use alloc::{vec, vec::Vec};

#[derive(Debug)]
struct Entry {
    hash: u64,
    key: core::ops::Range<usize>,
    instances: core::ops::Range<usize>,
    map: Vec<u16>,
    origin: f32,
    recent: bool,
}
#[derive(Debug)]
pub struct RowCache {
    entries: Vec<Entry>,
    keys: Vec<u8>,
    quads: Vec<Instance>,
    key_head: usize,
    quad_head: usize,
    hand: usize,
    pub hits: u64,
    pub misses: u64,
    key_limit: usize,
    instance_limit: usize,
}
impl RowCache {
    /// Allocate every entry's storage up front.
    /// # Panics
    /// Panics for zero capacity or limits.
    #[must_use]
    pub fn new(capacity: u16, key_limit: u32, instance_limit: u32, columns: u16) -> Self {
        assert!(capacity > 0);
        assert!(key_limit > 0);
        assert!(instance_limit > 0);
        Self {
            entries: (0..capacity)
                .map(|_| Entry {
                    hash: 0,
                    key: 0..0,
                    instances: 0..0,
                    map: vec![0; usize::from(columns)],
                    origin: 0.0,
                    recent: false,
                })
                .collect(),
            // Two generations of ordinary decorated rows; any single legal row fits.
            // Rings evict overlapping entries, never truncate a key or a rendered row.
            keys: vec![
                0;
                (usize::from(capacity) * usize::from(columns) * 32).max(key_limit as usize)
            ],
            quads: vec![
                Instance {
                    rect: [0.0; 4],
                    uv: [0.0; 4],
                    color: [0.0; 4]
                };
                (usize::from(capacity) * usize::from(columns) * 4)
                    .max(instance_limit as usize)
            ],
            key_head: 0,
            quad_head: 0,
            hand: 0,
            hits: 0,
            misses: 0,
            key_limit: key_limit as usize,
            instance_limit: instance_limit as usize,
        }
    }
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.entries.len()
    }
    /// Reserved payload and entry storage; excludes allocator bookkeeping.
    #[must_use]
    pub fn storage_bytes(&self) -> usize {
        self.entries.capacity() * size_of::<Entry>()
            + self.keys.capacity()
            + self.quads.capacity() * size_of::<Instance>()
            + self
                .entries
                .iter()
                .map(|entry| entry.map.capacity() * size_of::<u16>())
                .sum::<usize>()
    }
    /// Restore instances and both-direction-ready column mapping without allocating.
    /// The output must have been allocated to the configured instance limit.
    /// # Panics
    /// Panics if caller output capacity or map dimensions are insufficient.
    pub fn restore(
        &mut self,
        key: &[u8],
        origin: f32,
        output: &mut Vec<Instance>,
        map: &mut [u16],
    ) -> bool {
        let hash = key_hash(key);
        let Some(entry) = self.entries.iter_mut().find(|e| {
            !e.key.is_empty() && e.hash == hash && self.keys.get(e.key.clone()) == Some(key)
        }) else {
            self.misses += 1;
            return false;
        };
        self.hits += 1;
        entry.recent = true;
        assert!(output.capacity() >= entry.instances.len());
        assert_eq!(map.len(), entry.map.len());
        output.clear();
        for source in self
            .quads
            .get(entry.instances.clone())
            .unwrap_or_else(|| unreachable!())
        {
            let mut target = *source;
            target.rect[1] += origin - entry.origin;
            target.rect[3] += origin - entry.origin;
            output.push(target);
        }
        map.copy_from_slice(&entry.map);
        true
    }
    /// Preserve pixel coordinates when only the viewport, rather than grid, changes.
    pub fn rescale(&mut self, x: f32, y: f32) {
        for entry in &mut self.entries {
            rescale_instances(
                self.quads
                    .get_mut(entry.instances.clone())
                    .unwrap_or_else(|| unreachable!()),
                x,
                y,
            );
            entry.origin *= y;
        }
    }
    /// Store a miss using clock eviction. Atlas coordinates must remain valid until
    /// the cache is destroyed at font/size/atlas reconfiguration.
    /// # Panics
    /// Panics if the key, instance or column cap is exceeded.
    pub fn insert(&mut self, key: &[u8], origin: f32, instances: &[Instance], map: &[u16]) {
        assert!(!key.is_empty());
        assert!(key.len() <= self.key_limit);
        assert!(instances.len() <= self.instance_limit);
        if self.key_head + key.len() > self.keys.len() {
            self.key_head = 0;
        }
        if self.quad_head + instances.len() > self.quads.len() {
            self.quad_head = 0;
        }
        let key_range = self.key_head..self.key_head + key.len();
        let quad_range = self.quad_head..self.quad_head + instances.len();
        for entry in &mut self.entries {
            if (entry.key.start < key_range.end && key_range.start < entry.key.end)
                || (entry.instances.start < quad_range.end
                    && quad_range.start < entry.instances.end)
            {
                entry.key = 0..0;
                entry.instances = 0..0;
                entry.recent = false;
            }
        }
        self.keys
            .get_mut(key_range.clone())
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(key);
        self.quads
            .get_mut(quad_range.clone())
            .unwrap_or_else(|| unreachable!())
            .copy_from_slice(instances);
        self.key_head = key_range.end;
        self.quad_head = quad_range.end;
        let count = self.entries.len();
        for _ in 0..=count {
            let entry = self
                .entries
                .get_mut(self.hand)
                .unwrap_or_else(|| unreachable!());
            self.hand = (self.hand + 1) % count;
            if entry.recent {
                entry.recent = false;
                continue;
            }
            entry.hash = key_hash(key);
            entry.key = key_range;
            entry.instances = quad_range;
            assert_eq!(map.len(), entry.map.len());
            entry.map.copy_from_slice(map);
            entry.origin = origin;
            entry.recent = true;
            return;
        }
        unreachable!();
    }
}

fn key_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Storage follows the visible grid, with two generations and at most 64 historical entries.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub entries: u16,
    pub key_bytes: u32,
    pub row_instances: u32,
    pub columns: u16,
}
impl Layout {
    /// Includes worst-case cell text and decoration/glyph expansion in each row.
    /// # Panics
    /// Panics outside the supported 1..=256 columns or with zero rows.
    #[must_use]
    pub fn for_grid(columns: u16, rows: u16) -> Self {
        assert!((1..=256).contains(&columns));
        assert!(rows > 0);
        Self {
            entries: rows.saturating_mul(2).min(64),
            key_bytes: u32::from(columns) * 288 + 518,
            row_instances: u32::from(columns) * 32,
            columns,
        }
    }
}

/// Convert cached NDC rectangles to a new viewport without reshaping or atlas uploads.
pub fn rescale_instances(instances: &mut [Instance], x: f32, y: f32) {
    for instance in instances {
        instance.rect[0] = (instance.rect[0] + 1.0) * x - 1.0;
        instance.rect[2] = (instance.rect[2] + 1.0) * x - 1.0;
        instance.rect[1] = 1.0 - (1.0 - instance.rect[1]) * y;
        instance.rect[3] = 1.0 - (1.0 - instance.rect[3]) * y;
    }
}

#[cfg(test)]
mod layout_tests {
    use super::{Layout, rescale_instances};
    #[test]
    fn viewport_resize_preserves_pixel_edges() {
        let mut instance = [crate::Instance {
            rect: [-0.5, 0.5, 0.0, 0.0],
            uv: [0.0; 4],
            color: [1.0; 4],
        }];
        rescale_instances(&mut instance, 0.5, 0.5);
        assert_eq!(
            instance.first().map(|i| i.rect),
            Some([-0.75, 0.75, -0.5, 0.5])
        );
    }

    #[test]
    fn cache_footprint_is_bounded_by_actual_grid() {
        let small = super::RowCache::new(48, 23558, 2560, 80);
        assert!(small.storage_bytes() < 900_000);
        let large = super::RowCache::new(64, 69121, 7680, 240);
        assert!(large.storage_bytes() < 3_600_000);
    }
    #[test]
    fn storage_tracks_grid_and_stays_capped() {
        let small = Layout::for_grid(80, 24);
        assert_eq!(small.entries, 48);
        assert_eq!(small.row_instances, 2560);
        assert_eq!(small.key_bytes, 23558);
        let large = Layout::for_grid(240, 67);
        assert_eq!(large.entries, 64);
        assert_eq!(large.row_instances, 7680);
    }
}
