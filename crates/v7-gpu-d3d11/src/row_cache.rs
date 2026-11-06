//! Bounded clock cache of shaped and rasterized rows. Keys are compared in full;
//! callers include content, attributes and configuration generation in the key.
use crate::Instance;
use alloc::{vec, vec::Vec};

#[derive(Debug)]
struct Entry {
    hash: u64,
    key: Vec<u8>,
    instances: Vec<Instance>,
    map: Vec<u16>,
    origin: f32,
    recent: bool,
}
#[derive(Debug)]
pub struct RowCache {
    entries: Vec<Entry>,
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
                    key: Vec::with_capacity(key_limit as usize),
                    instances: Vec::with_capacity(instance_limit as usize),
                    map: vec![0; usize::from(columns)],
                    origin: 0.0,
                    recent: false,
                })
                .collect(),
            hand: 0,
            hits: 0,
            misses: 0,
            key_limit: key_limit as usize,
            instance_limit: instance_limit as usize,
        }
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
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| !e.key.is_empty() && e.hash == hash && e.key == key)
        else {
            self.misses += 1;
            return false;
        };
        self.hits += 1;
        entry.recent = true;
        assert!(output.capacity() >= entry.instances.len());
        assert_eq!(map.len(), entry.map.len());
        output.clear();
        for source in &entry.instances {
            let mut target = *source;
            target.rect[1] += origin - entry.origin;
            target.rect[3] += origin - entry.origin;
            output.push(target);
        }
        map.copy_from_slice(&entry.map);
        true
    }
    /// Store a miss using clock eviction. Atlas coordinates must remain valid until
    /// the cache is destroyed at font/size/atlas reconfiguration.
    /// # Panics
    /// Panics if the key, instance or column cap is exceeded.
    pub fn insert(&mut self, key: &[u8], origin: f32, instances: &[Instance], map: &[u16]) {
        assert!(!key.is_empty());
        assert!(key.len() <= self.key_limit);
        assert!(instances.len() <= self.instance_limit);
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
            entry.key.clear();
            entry.key.extend_from_slice(key);
            entry.instances.clear();
            entry.instances.extend_from_slice(instances);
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
