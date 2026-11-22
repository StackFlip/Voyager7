use v7_core::toast::{
    Arrival, FADE_MS, Hit, Metrics, TIMEOUT_MS, Timer, arrive, corner, fade, layout, matte, ring,
    timer,
};

/// The status (tooltip) font Segoe UI 9pt at 96 DPI and a 10-pixel close glyph.
fn segoe() -> Metrics {
    Metrics {
        line: 15,
        char_width: 7,
        glyph: (10, 10),
        radius: 0,
    }
}

#[test]
fn ghostty_timing() {
    assert_eq!(TIMEOUT_MS, 3_000);
    const { assert!(FADE_MS < 250) };
}

#[test]
fn layout_is_a_tooltip_box_with_the_text_then_a_square_close_button() {
    let l = layout(&segoe(), 120, 1000);
    // A tooltip-sized box: the text line plus a little padding above and below.
    assert!((24..=30).contains(&l.size.1), "{:?}", l.size);
    // Text first, vertically filling the box, as wide as measured.
    assert!(l.text[0] >= 6 && l.text[0] <= 12, "{:?}", l.text);
    assert_eq!(l.text[2] - l.text[0], 120);
    assert_eq!((l.text[1], l.text[3]), (0, l.size.1));
    // The close button is a square, vertically centred, at the right end.
    let [left, top, right, bottom] = l.close;
    assert_eq!(right - left, bottom - top);
    assert_eq!(top, l.size.1 - bottom);
    assert!(left > l.text[2]);
    assert_eq!(l.size.0 - right, top);
    // Big enough to hold the glyph with room to light up around it.
    assert!(right - left >= 10 + 4);
}

#[test]
fn layout_scales_with_the_system_font() {
    let small = layout(&segoe(), 100, 4000);
    let large = layout(
        &Metrics {
            line: 30,
            char_width: 14,
            glyph: (20, 20),
            radius: 0,
        },
        200,
        4000,
    );
    assert!(
        (large.size.1 - 2 * small.size.1).abs() <= 2,
        "{small:?} {large:?}"
    );
    let button = |l: &v7_core::toast::Layout| l.close[2] - l.close[0];
    assert!((button(&large) - 2 * button(&small)).abs() <= 2);
}

#[test]
fn a_large_theme_glyph_grows_the_button() {
    let mut metrics = segoe();
    metrics.glyph = (22, 22);
    let l = layout(&metrics, 100, 1000);
    assert!(l.close[2] - l.close[0] >= 22);
    assert!(l.size.1 >= l.close[3] - l.close[1]);
}

#[test]
fn layout_shrinks_the_text_to_fit_a_narrow_window() {
    let wide = layout(&segoe(), 900, 300);
    assert_eq!(wide.size.0, 300);
    assert!(wide.text[2] - wide.text[0] < 900);
    assert!(wide.close[2] <= wide.size.0);
    assert!(wide.close[0] > wide.text[2]);
    // Never narrower than the padding and the close button.
    let tiny = layout(&segoe(), 900, 10);
    assert!(tiny.text[2] >= tiny.text[0]);
    assert!(tiny.close[0] >= tiny.text[2]);
    assert!(tiny.size.0 >= tiny.close[2]);
}

#[test]
fn hits_cover_the_box_and_the_close_button() {
    let l = layout(&segoe(), 120, 1000);
    // Square corners belong to the toast.
    assert_eq!(l.hit(0, 0), Hit::Body);
    assert_eq!(l.hit(l.size.0 - 1, l.size.1 - 1), Hit::Body);
    assert_eq!(l.hit(l.size.0 / 3, l.size.1 / 2), Hit::Body);
    let middle = (
        l.close[0].midpoint(l.close[2]),
        l.close[1].midpoint(l.close[3]),
    );
    assert_eq!(l.hit(middle.0, middle.1), Hit::Close);
    assert_eq!(l.hit(l.close[0], l.close[1]), Hit::Close);
    assert_eq!(l.hit(l.close[2], middle.1), Hit::Body);
    assert_eq!(l.hit(-1, 3), Hit::Outside);
    assert_eq!(l.hit(l.size.0, 3), Hit::Outside);
    assert_eq!(l.hit(3, l.size.1), Hit::Outside);
}

#[test]
fn windows_11_corners_are_rounded_and_transparent_to_the_mouse() {
    let mut metrics = segoe();
    metrics.radius = 4;
    let l = layout(&metrics, 120, 1000);
    assert_eq!(l.radius, 4);
    assert_eq!(corner(&l, 0, 0), 0);
    assert_eq!(corner(&l, l.size.0 - 1, 0), 0);
    assert_eq!(corner(&l, 0, l.size.1 - 1), 0);
    assert_eq!(corner(&l, l.size.0 - 1, l.size.1 - 1), 0);
    assert_eq!(corner(&l, 4, 4), 255);
    assert_eq!(corner(&l, l.size.0 / 2, 0), 255);
    assert_eq!(corner(&l, 0, l.size.1 / 2), 255);
    // Antialiased along the arc.
    let edge = corner(&l, 1, 1);
    assert!(edge > 0 && edge < 255, "{edge}");
    assert_eq!(l.hit(0, 0), Hit::Outside);
    assert_eq!(l.hit(4, 4), Hit::Body);
    // Square corners are fully covered.
    let square = layout(&segoe(), 120, 1000);
    assert_eq!(corner(&square, 0, 0), 255);
}

#[test]
fn the_border_follows_the_rounded_corners() {
    let mut metrics = segoe();
    metrics.radius = 4;
    let l = layout(&metrics, 120, 1000);
    // On the arc, inside the shape.
    assert!(ring(&l, 1, 1) > 128, "{}", ring(&l, 1, 1));
    assert!(ring(&l, 0, 3) > 0);
    // Away from the corners the painted square border stays as it is.
    assert_eq!(ring(&l, l.size.0 / 2, 0), 0);
    assert_eq!(ring(&l, 0, l.size.1 / 2), 0);
    // Deep inside the corner square and outside the shape: nothing.
    assert_eq!(ring(&l, 3, 3), 0);
    assert_eq!(ring(&l, 0, 0), 0);
    // Square corners have no ring.
    assert_eq!(ring(&layout(&segoe(), 120, 1000), 0, 0), 0);
}

#[test]
fn matting_recovers_premultiplied_alpha_from_black_and_white_passes() {
    // BGRA little-endian words: 0xAARRGGBB with alpha ignored on input.
    // Opaque: both passes agree.
    assert_eq!(matte(0x0012_3456, 0x0012_3456), 0xff12_3456);
    // Transparent: the backgrounds show through unchanged.
    assert_eq!(matte(0x0000_0000, 0x00ff_ffff), 0x0000_0000);
    // Half-covered mid grey: 64 on black, 191 on white.
    let half = matte(0x0040_4040, 0x00bf_bfbf);
    assert_eq!(half >> 24, 0x80);
    assert_eq!(half & 0xff, 0x40);
    // Premultiplied colour never exceeds alpha.
    let odd = matte(0x00ff_0000, 0x00ff_00ff);
    let alpha = odd >> 24;
    for shift in [0, 8, 16] {
        assert!((odd >> shift) & 0xff <= alpha, "{odd:08x}");
    }
}

#[test]
fn fades_rise_and_fall_over_the_fade_time() {
    assert_eq!(fade(0, true), 0);
    assert_eq!(fade(FADE_MS, true), 255);
    assert_eq!(fade(FADE_MS * 4, true), 255);
    assert_eq!(fade(0, false), 255);
    assert_eq!(fade(FADE_MS, false), 0);
    let mid = fade(FADE_MS / 2, true);
    assert!((120..=135).contains(&mid), "{mid}");
}

#[test]
fn the_first_message_creates_the_toast_and_starts_the_timer() {
    let arrival = arrive(None, "Copied to clipboard");
    assert_eq!(arrival, Arrival::New);
    assert!(arrival.relayout() && arrival.announce());
    assert_eq!(timer(false), Timer::Start);
}

#[test]
fn a_different_message_replaces_the_visible_one_at_once() {
    // One slot, never a queue: the new text takes the visible toast.
    let arrival = arrive(Some("Copied to clipboard"), "Reloaded the configuration");
    assert_eq!(arrival, Arrival::Replace);
    assert!(arrival.relayout() && arrival.announce());
}

#[test]
fn an_identical_message_only_restarts_the_timer() {
    let arrival = arrive(Some("Copied to clipboard"), "Copied to clipboard");
    assert_eq!(arrival, Arrival::Repeat);
    // No re-layout, no replayed animation, no second announcement, no count.
    assert!(!arrival.relayout() && !arrival.announce());
    assert_eq!(timer(false), Timer::Start);
}

#[test]
fn a_message_arriving_under_the_pointer_stays_paused() {
    for visible in [None, Some("Copied to clipboard"), Some("Cleared clipboard")] {
        let _ = arrive(visible, "Copied to clipboard");
        assert_eq!(timer(true), Timer::Pause);
    }
}
