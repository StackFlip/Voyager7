use v7_text::{Attrs, Engine, Family, Limits};
#[test]
fn metrics_scale_with_size_and_match_reference_advance() {
    let mut engine = Engine::new(&[include_bytes!("fonts/Latin.ttf")], Limits::default()).unwrap();
    let attrs = Attrs::new().family(Family::Name("Noto Sans"));
    let a = engine.font_metrics(&attrs, 16.0).unwrap();
    let b = engine.font_metrics(&attrs, 32.0).unwrap();
    assert!((a.advance - 11.856).abs() < 0.01); // Noto Sans H: 741 units/em.
    assert!(a.ascent > 0.0);
    assert!(a.descent > 0.0);
    assert!((b.ascent - a.ascent * 2.0).abs() < 0.001);
    assert!((b.descent - a.descent * 2.0).abs() < 0.001);
    assert!((b.line_gap - a.line_gap * 2.0).abs() < 0.001);
}
