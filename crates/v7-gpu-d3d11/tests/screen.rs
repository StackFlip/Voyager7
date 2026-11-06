extern crate alloc;
#[path = "../../voyager7/src/screen.rs"]
mod screen;
#[test]
fn corpus_snapshot_preserves_styles_and_wide_trails() {
    let indexed = screen::Screen::parse(include_str!(
        "../../../tests/corpus/expected/09-sgr-256.txt"
    ))
    .unwrap();
    assert_eq!((indexed.cols, indexed.rows), (40, 12));
    let first = indexed.cells.first().unwrap();
    assert_eq!(first.text, "i");
    assert_eq!(first.foreground, [255, 0, 0]);
    assert_eq!(first.background, [0, 95, 0]);
    let rgb = screen::Screen::parse(include_str!(
        "../../../tests/corpus/expected/10-sgr-rgb.txt"
    ))
    .unwrap();
    assert_eq!(rgb.cells.first().unwrap().foreground, [1, 128, 255]);
    assert_eq!(rgb.cells.first().unwrap().background, [240, 20, 3]);
    let wide = screen::Screen::parse(include_str!(
        "../../../tests/corpus/expected/19-utf8-wide.txt"
    ))
    .unwrap();
    assert!(wide.cells.iter().any(|cell| cell.text == "日"));
    assert!(wide.cells.iter().any(|cell| cell.wide == 2));
}
#[test]
fn malformed_snapshots_are_rejected() {
    assert!(screen::Screen::parse("VT-HARNESS 2\nsize 0 12").is_err());
    assert!(screen::Screen::parse("VT-HARNESS 2\nsize 40 12\nrow 0 wrap=0 [").is_err());
}
