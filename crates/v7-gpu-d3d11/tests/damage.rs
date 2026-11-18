#![allow(clippy::indexing_slicing, clippy::float_cmp)]
use v7_gpu_d3d11::{Instance, damage::Damage};
fn quad(top: f32, bottom: f32) -> Instance {
    Instance {
        rect: [-1.0, top, 1.0, bottom],
        uv: [0.0; 4],
        color: [1.0; 4],
    }
}
#[test]
fn damage_tracks_last_paint_and_erases_removed_and_overlapping_geometry() {
    let backdrop = quad(1.0, -1.0);
    let upper = quad(0.8, 0.5);
    let lower = quad(-0.5, -0.8);
    let mut damage = Damage::default();
    damage.prepare(&[backdrop, upper], 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 256]]);
    damage.commit();
    damage.prepare(&[backdrop, upper], 256, 256, true);
    assert!(damage.rectangles().is_empty());
    damage.prepare(&[backdrop, lower], 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 96], [0, 160, 256, 256]]);
    let batches: Vec<_> = damage.batches().map(|(_, draws)| draws.to_vec()).collect();
    // The erased upper region needs only the backdrop; the lower region needs both.
    assert_eq!(batches, [vec![[0, 1]], vec![[0, 2]]]);
    // An unpainted upload must never become the retained comparison reference.
    damage.prepare(&[backdrop, upper], 256, 256, true);
    assert!(damage.rectangles().is_empty());
    damage.prepare(&[backdrop], 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 96]]);
    damage.commit();
    damage.prepare(&[backdrop], 256, 256, true);
    assert!(damage.rectangles().is_empty());
    damage.invalidate();
    assert!(!damage.initialized());
    damage.prepare(&[backdrop], 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 256]]);
}
#[test]
fn repeated_presents_keep_the_last_painted_scene_when_geometry_reverts() {
    let first = [quad(1.0, -1.0), quad(0.8, 0.5)];
    let second = [quad(1.0, -1.0), quad(-0.5, -0.8)];
    for repeats in 0..5 {
        let mut damage = Damage::default();
        damage.prepare(&first, 256, 256, true);
        damage.commit();
        damage.prepare(&second, 256, 256, true);
        damage.commit();
        for _ in 0..repeats {
            damage.commit();
        }
        damage.prepare(&first, 256, 256, true);
        assert_eq!(damage.rectangles(), [[0, 0, 256, 96], [0, 160, 256, 256]]);
    }
}
#[test]
fn damage_includes_color_uv_order_boundaries_and_surface_changes() {
    let mut damage = Damage::default();
    let original = [quad(1.0, -1.0), quad(0.5, 0.0), quad(0.25, -0.25)];
    damage.prepare(&original, 256, 256, true);
    damage.commit();
    let mut changed = original;
    changed[1].uv[0] = 0.25;
    damage.prepare(&changed, 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 32, 256, 160]]);
    changed = original;
    changed.swap(1, 2);
    damage.prepare(&changed, 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 64, 256, 160]]);
    changed = original;
    changed[0].color[0] = 0.5;
    damage.prepare(&changed, 256, 256, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 256]]);
    damage.prepare(&original, 257, 211, true);
    assert_eq!(damage.rectangles(), [[0, 0, 257, 211]]);
    damage.commit();
    damage.prepare(&original, 257, 211, false);
    damage.commit();
    damage.prepare(&original, 257, 211, true);
    assert_eq!(damage.rectangles(), [[0, 0, 257, 211]]);
}
#[test]
fn dense_scenes_fall_back_to_full_redraw_without_becoming_cached() {
    let mut damage = Damage::default();
    let dense = vec![quad(1.0, -1.0); 1000];
    damage.prepare(&dense, 256, 8192, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 8192]]);
    assert_eq!(
        damage
            .batches()
            .map(|(_, draws)| draws.to_vec())
            .collect::<Vec<_>>(),
        [vec![[0, 1000]]]
    );
    damage.commit();
    damage.prepare(&dense, 256, 8192, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 8192]]);
    damage.prepare(&dense[..1], 256, 8192, true);
    assert_eq!(damage.rectangles(), [[0, 0, 256, 8192]]);
    damage.commit();
    damage.prepare(&dense[..1], 256, 8192, true);
    assert!(damage.rectangles().is_empty());
}
#[test]
fn extreme_geometry_uses_full_redraw_instead_of_assuming_tight_float_bounds() {
    let mut damage = Damage::default();
    for top in [1.0e20, f32::INFINITY, f32::NAN] {
        let scene = [quad(1.0, -1.0), quad(top, 0.1)];
        damage.prepare(&scene, 256, 256, true);
        assert_eq!(damage.rectangles(), [[0, 0, 256, 256]]);
        damage.commit();
        damage.prepare(&scene, 256, 256, true);
        assert_eq!(damage.rectangles(), [[0, 0, 256, 256]]);
    }
}
