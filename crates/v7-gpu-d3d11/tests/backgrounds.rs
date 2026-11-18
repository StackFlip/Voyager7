#![allow(clippy::indexing_slicing, clippy::float_cmp)]
use v7_gpu_d3d11::{Instance, backgrounds::compact};
fn quad(left: f32, right: f32, color: [f32; 4]) -> Instance {
    Instance {
        rect: [left, 1.0, right, 0.0],
        uv: [0.5 / 2048.0; 4],
        color,
    }
}
#[test]
fn merges_only_touching_opaque_equal_backgrounds_in_suffix() {
    let mut frame = vec![
        quad(-1.0, 1.0, [1.0; 4]),
        quad(-1.0, 0.0, [1.0; 4]),
        quad(0.0, 1.0, [1.0; 4]),
    ];
    compact(&mut frame, 1, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(frame.len(), 2);
    assert_eq!(frame[1].rect, [-1.0, 1.0, 1.0, 0.0]);
    for (color, uv, left) in [
        ([0.5; 4], [0.5 / 2048.0; 4], 0.0),
        ([1.0; 4], [0.0, 0.0, 1.0, 1.0], 0.0),
        ([1.0; 4], [0.5 / 2048.0; 4], 0.1),
    ] {
        let mut next = quad(left, 1.0, color);
        next.uv = uv;
        let mut frame = vec![quad(-1.0, 0.0, [1.0; 4]), next];
        compact(&mut frame, 0, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(frame.len(), 2);
    }
}

#[test]
fn omits_only_default_backgrounds_above_the_existing_backdrop() {
    let black = [0.0, 0.0, 0.0, 1.0];
    let mut frame = vec![
        quad(-1.0, 1.0, black),
        quad(-1.0, 0.0, black),
        quad(0.0, 1.0, [1.0; 4]),
    ];
    compact(&mut frame, 1, black);
    assert_eq!(frame.len(), 2);
    assert_eq!(frame[0].color, black);
    assert_eq!(frame[1].color, [1.0; 4]);
}
