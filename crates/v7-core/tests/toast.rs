#![allow(
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]
use v7_core::toast::{FADE_MS, Hit, Layout, TIMEOUT_MS, fade, layout, shade};

fn pill() -> Layout {
    // Segoe UI 9pt at 96 DPI: a 38 px toast, 120 px of text, a wide window.
    layout(38, 120, 1000, true)
}

#[test]
fn ghostty_timing() {
    assert_eq!(TIMEOUT_MS, 3_000);
    const { assert!(FADE_MS < 250) };
}

#[test]
fn layout_wraps_text_and_close_button_in_a_pill_with_a_shadow_margin() {
    let l = pill();
    assert!(l.margin > 0);
    assert_eq!(l.size.1, 38 + 2 * l.margin);
    assert_eq!(l.pill, (l.size.0 - 2 * l.margin, 38));
    // Text starts a third of the height in, as in Ghostty's toast.
    assert_eq!(l.text[0], l.margin + 38 / 3);
    assert_eq!(l.text[2] - l.text[0], 120);
    let close_left = l.close.0 - l.close_radius;
    assert!(close_left > l.text[2] as f32);
    assert!(l.close.0 + l.close_radius < (l.margin + l.pill.0) as f32);
    assert!((l.close.1 - (l.margin as f32 + 19.0)).abs() < 0.01);
}

#[test]
fn layout_shrinks_the_text_to_fit_a_narrow_window() {
    let wide = layout(38, 900, 300, true);
    assert_eq!(wide.size.0, 300);
    assert!(wide.text[2] - wide.text[0] < 900);
    assert!(wide.close.0 + wide.close_radius <= (wide.margin + wide.pill.0) as f32);
    // Never narrower than the close button and the padding.
    let tiny = layout(38, 900, 10, true);
    assert!(tiny.text[2] >= tiny.text[0]);
    assert!(tiny.size.0 >= 38);
}

#[test]
fn the_system_style_is_a_plain_rectangle_without_a_shadow() {
    let l = layout(30, 100, 1000, false);
    assert_eq!(l.margin, 0);
    assert_eq!(l.size.1, 30);
    // Square corners: the corner pixel is part of the toast.
    assert_eq!(l.hit(0, 0), Hit::Body);
}

#[test]
fn hits_follow_the_pill_shape() {
    let l = pill();
    assert_eq!(l.hit(0, 0), Hit::Outside);
    assert_eq!(l.hit(l.margin + 1, l.margin + 1), Hit::Outside);
    assert_eq!(l.hit(l.size.0 / 3, l.size.1 / 2), Hit::Body);
    assert_eq!(l.hit(l.close.0 as i32, l.close.1 as i32), Hit::Close);
    assert_eq!(l.hit(-5, 3), Hit::Outside);
    assert_eq!(l.hit(l.size.0 + 5, 3), Hit::Outside);
}

#[test]
fn shading_is_translucent_black_with_white_text() {
    let l = pill();
    let middle = (l.text[0] + 2, l.size.1 / 2);
    let [b, g, r, a] = shade(&l, middle.0, middle.1, 0, false);
    assert_eq!((b, g, r), (0, 0, 0));
    assert!((180..=210).contains(&a), "{a}");
    let [b, g, r, a] = shade(&l, middle.0, middle.1, 255, false);
    assert!(a >= 250);
    assert!(b >= 225 && b == g && g == r, "{b}");
    // Outside the pill only the soft shadow remains, fading out.
    let [_, _, _, near] = shade(&l, l.size.0 / 2, l.margin - 1, 0, false);
    let [_, _, _, far] = shade(&l, l.size.0 / 2, 0, 0, false);
    assert!(near > far, "{near} {far}");
    assert!(near < 100);
    assert_eq!(shade(&l, 0, 0, 0, false), [0; 4]);
}

#[test]
fn hovering_the_close_button_lights_its_circle() {
    let l = pill();
    // A point inside the circle but off the × strokes.
    let x = l.close.0 as i32;
    let y = (l.close.1 - l.close_radius * 0.8) as i32;
    let idle = shade(&l, x, y, 0, false);
    let hot = shade(&l, x, y, 0, true);
    assert!(hot[0] > idle[0], "{hot:?} {idle:?}");
    assert!(hot[3] >= idle[3]);
    // The × itself is drawn in both states.
    let centre = shade(&l, l.close.0 as i32, l.close.1 as i32, 0, false);
    assert!(centre[0] > 150, "{centre:?}");
}

#[test]
fn every_pixel_is_premultiplied() {
    for shadow in [true, false] {
        let l = layout(38, 120, 1000, shadow);
        for hover in [false, true] {
            for y in 0..l.size.1 {
                for x in 0..l.size.0 {
                    let text = u8::try_from((x * 7 + y * 13) % 256).unwrap();
                    let [b, g, r, a] = shade(&l, x, y, text, hover);
                    assert!(b <= a && g <= a && r <= a, "{x},{y}: {b} {g} {r} {a}");
                }
            }
        }
    }
}

#[test]
fn fades_rise_and_fall_over_the_fade_time() {
    assert_eq!(fade(0, true), 0);
    assert_eq!(fade(FADE_MS, true), 255);
    assert_eq!(fade(FADE_MS * 4, true), 255);
    assert_eq!(fade(0, false), 255);
    assert_eq!(fade(FADE_MS, false), 0);
    assert!(fade(FADE_MS / 2, true) > 0 && fade(FADE_MS / 2, true) < 255);
}
