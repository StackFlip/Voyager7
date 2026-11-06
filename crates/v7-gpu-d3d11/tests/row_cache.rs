#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_gpu_d3d11::{Instance, row_cache::RowCache};
#[test]
fn reuse_relocates_rows_and_clock_evicts() {
    let mut cache = RowCache::new(2, 16, 4, 2);
    let input = [Instance {
        rect: [0.0, 0.5, 1.0, 0.25],
        uv: [0.0; 4],
        color: [1.0; 4],
    }];
    let mut output = Vec::with_capacity(4);
    let mut map = [0; 2];
    assert!(!cache.restore(b"a", 0.0, &mut output, &mut map));
    cache.insert(b"a", 0.5, &input, &[1, 0]);
    cache.insert(b"b", 0.5, &input, &[0, 1]);
    assert!(cache.restore(b"a", 0.25, &mut output, &mut map));
    assert_eq!(map, [1, 0]);
    assert_eq!(
        output[0].rect.map(f32::to_bits),
        [0.0_f32, 0.25, 1.0, 0.0].map(f32::to_bits)
    );
    cache.insert(b"c", 0.5, &input, &[0, 1]);
    assert!(!cache.restore(b"a", 0.0, &mut output, &mut map));
    assert!(cache.restore(b"c", 0.5, &mut output, &mut map));
    assert_eq!((cache.hits, cache.misses), (2, 2));
}

#[test]
fn payload_wrap_invalidates_overlapping_entries() {
    let mut cache = RowCache::new(64, 512, 128, 1);
    let quad = Instance {
        rect: [0.0; 4],
        uv: [0.0; 4],
        color: [1.0; 4],
    };
    let mut output = Vec::with_capacity(128);
    let mut map = [0];
    for key in 1..=40_u8 {
        cache.insert(&[key; 512], 0.0, &[quad; 128], &[0]);
        assert!(cache.restore(&[key; 512], 0.0, &mut output, &mut map));
        assert_eq!(output.len(), 128);
        if key > 2 {
            assert!(!cache.restore(&[key - 2; 512], 0.0, &mut output, &mut map));
        }
    }
}
