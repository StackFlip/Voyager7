//! Page reference compositor shared by the example and candidate tests.
use unicode_segmentation::UnicodeSegmentation;
use v7_text::bidi::{BaseSetting, Cell as LogicalCell, Mode, RowLayout, classify, paragraph_base};
use v7_text::compose::{Cell, Compositor, Content, Grid};
use v7_text::{Attrs, Engine};

pub fn render(
    engine: &mut Engine,
    attrs: &Attrs<'_>,
    text: &str,
    grid: Grid,
) -> (Compositor, usize) {
    let columns = usize::from(grid.columns);
    let mut rows = Vec::new();
    for line in text.lines() {
        let base = paragraph_base([classify(line)].into_iter(), false, BaseSetting::Auto);
        let cells: Vec<_> = line.graphemes(true).collect();
        if cells.is_empty() {
            rows.push((Vec::new(), base, false, false));
        }
        for (index, chunk) in cells.chunks(columns).enumerate() {
            rows.push((
                chunk.to_vec(),
                base,
                index > 0,
                (index + 1) * columns < cells.len(),
            ));
        }
    }
    assert!(!rows.is_empty());
    assert!(rows.len() <= 254);
    let height = u16::try_from((rows.len() + 2) * usize::from(grid.cell_height)).unwrap();
    let mut image = Compositor::new(grid.columns * grid.cell_width, height);
    let blank = vec![
        Cell {
            content: Content::Empty,
            fg: [230, 230, 230, 255],
            bg: [20, 24, 30, 255]
        };
        columns * (rows.len() + 2)
    ];
    image.render(engine, &blank, grid);
    let mut layout = RowLayout::new(grid.columns, 16384, 4096);
    let mut missing = 0;
    for (index, (row, base, before, after)) in rows.iter().enumerate() {
        let mut cells: Vec<_> = row
            .iter()
            .map(|text| LogicalCell { text, width: 1 })
            .collect();
        cells.resize(columns, LogicalCell { text: "", width: 1 });
        layout.resolve(
            &cells,
            Mode::Implicit(*base),
            v7_text::bidi::Context {
                before: if *before {
                    rows.get(index - 1).and_then(|r| r.0.last()).copied()
                } else {
                    None
                },
                after: if *after {
                    rows.get(index + 1).and_then(|r| r.0.first()).copied()
                } else {
                    None
                },
            },
        );
        layout.shape(engine, attrs, grid.size_px, grid.cell_width);
        for anchored in layout.glyphs() {
            missing += usize::from(anchored.glyph.glyph_id() == 0);
            image.overlay_glyph(
                engine,
                &anchored.glyph,
                (
                    i32::from(anchored.visual_column * grid.cell_width),
                    i32::try_from(index + 1).unwrap() * i32::from(grid.cell_height),
                ),
                grid,
                [230, 230, 230, 255],
            );
        }
    }
    (image, missing)
}
