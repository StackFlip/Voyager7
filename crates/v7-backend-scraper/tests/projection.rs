use v7_backend_scraper::{Rect, Snapshot};
#[test]
fn projection_normalizes_native_window_and_cursor_without_reconfiguration() {
    let mut source = Snapshot::new(10, 100).unwrap();
    source.viewport = Rect {
        left: 2,
        top: 50,
        right: 7,
        bottom: 53,
    };
    source.cursor.column = 5;
    source.cursor.row = 52;
    source.cells.get_mut(502).unwrap().character = 65;
    let mut target = Snapshot::new(6, 4).unwrap();
    source.project(&mut target).unwrap();
    assert_eq!(target.cells.first().unwrap().character, 65);
    assert_eq!(target.cursor.column, 3);
    assert_eq!(target.cursor.row, 2);
    assert!(target.cursor.visible);
    source.cursor.row = 70;
    source.project(&mut target).unwrap();
    assert!(!target.cursor.visible);
    target.validate().unwrap();
    assert!(source.project(&mut Snapshot::new(5, 4).unwrap()).is_err());
}

#[test]
fn inbox_console_scrollback_size_fits_the_cell_budget() {
    let mut native = Snapshot::new(80, 9001).unwrap();
    native.viewport.bottom = 23;
    native.cursor.row = 23;
    let mut viewport = Snapshot::new(80, 24).unwrap();
    native.project(&mut viewport).unwrap();
    assert_eq!(viewport.cursor.row, 23);
    assert!(Snapshot::new(512, 9001).is_err());
    assert!(Snapshot::new(80, 32768).is_err());
}
