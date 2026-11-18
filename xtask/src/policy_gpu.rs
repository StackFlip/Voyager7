//! CPU comparison for ADR 0007 prose, prompt and soft-wrap fixtures.
use crate::{TaskResult, run, vm_command};
use std::{fs, path::Path};
use v7_text::{
    Attrs, Engine, Family, Limits,
    bidi::{Base, BaseSetting, Cell, Context, Mode, RowLayout, classify, paragraph_base},
    compose::{Compositor, Grid},
};

pub fn gate(domain: &str, directory: &Path) -> TaskResult {
    let text = include_str!("../../crates/v7-text/tests/golden-fixtures/udhr-arabic.txt");
    let input = format!(
        "\x1b[?25l{}\r\nsal@host:~$ مرحبا\r\n{}خلال\r\n\x1b]133;A\x07$ مرحبا",
        text.replace('\n', "\r\n"),
        " ".repeat(79)
    );
    let path = directory.join("policy.vt");
    fs::write(&path, &input)?;
    run(vm_command(domain)
        .arg("push")
        .arg(&path)
        .arg(r"C:\v7\b9\render\policy.vt"))?;
    run(vm_command(domain).args(["exec", r"C:\v7\b9\render\voyager7.exe --config C:\v7\b9\render\render.config --replay C:\v7\b9\render\policy.vt --render C:\v7\b9\render\policy.bmp --cols 80 --rows 24 --warp", "--timeout", "60"]))?;
    for extension in ["bmp", "bmp.txt"] {
        run(vm_command(domain)
            .arg("pull")
            .arg(format!(r"C:\v7\b9\render\policy.{extension}"))
            .arg(directory.join(format!("policy.{extension}"))))?;
    }
    reference(directory, &input)?;
    println!(
        "{domain}: ADR 0007 UDHR, mixed/prompt-marked rows and wrap joining GPU/CPU gate passed"
    );
    Ok(())
}

fn reference(directory: &Path, input: &str) -> TaskResult {
    let report = fs::read_to_string(directory.join("policy.bmp.txt"))?;
    let (cw, ch) = super::render::report_value(&report, "cell=")?
        .split_once('x')
        .ok_or("cell")?;
    let (cw, ch): (u16, u16) = (cw.parse()?, ch.parse()?);
    let grid = Grid {
        columns: 80,
        cell_width: cw,
        cell_height: ch,
        origin_x: 4,
        origin_y: 4,
        baseline: super::render::report_value(&report, "baseline=")?.parse()?,
        size_px: super::render::report_value(&report, "shape-size=")?.parse()?,
    };
    let font = fs::read("build/sidecar/fonts/CascadiaMono.ttf")?;
    let mut engine = Engine::new(&[&font], Limits::default()).map_err(|_| "font")?;
    let mut terminal = v7_vt::Terminal::new(80, 24)?;
    terminal.write(input.as_bytes());
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let mut rows = vec![vec![String::new(); 80]; 24];
    let mut flags = [0; 24];
    while let Some(row) = state.next_dirty_row()? {
        *flags.get_mut(usize::from(row)).ok_or("row")? = state.row_flags()?;
        for column in 0..80 {
            let mut buffer = [0; 256];
            let (len, wide, _) = state.cell(column, &mut buffer)?;
            if wide != 0 {
                return Err("fixture expected single-width cells".into());
            }
            *rows
                .get_mut(usize::from(row))
                .and_then(|r| r.get_mut(usize::from(column)))
                .ok_or("cell")? = std::str::from_utf8(buffer.get(..len).ok_or("text")?)?.into();
        }
    }
    let mut cpu = Compositor::new(cw * 80 + 8, ch * 24 + 8);
    let background = vec![
        v7_text::compose::Cell {
            content: v7_text::compose::Content::Empty,
            fg: [255; 4],
            bg: [0, 0, 0, 255]
        };
        80 * 24
    ];
    cpu.render(&mut engine, &background, grid);
    draw(&mut cpu, &mut engine, &rows, &flags, grid)?;
    fs::write(directory.join("policy.cpu.rgba"), cpu.rgba())?;
    let gpu = fs::read(directory.join("policy.bmp"))?;
    for (index, pixel) in cpu.rgba().chunks_exact(4).enumerate() {
        for (channel, expected) in pixel.iter().take(3).enumerate() {
            let actual = *gpu.get(54 + index * 4 + 2 - channel).ok_or("GPU pixel")?;
            // Padding starts transparent in the CPU surface; the GPU clears black.
            let alpha = u32::from(pixel.get(3).copied().ok_or("alpha")?);
            let expected = u8::try_from((u32::from(*expected) * alpha + 127) / 255)?;
            if actual.abs_diff(expected) > 2 {
                return Err(format!(
                    "policy pixel {},{} channel {channel}: CPU={expected} GPU={actual}",
                    index % usize::from(cpu.width()),
                    index / usize::from(cpu.width())
                )
                .into());
            }
        }
    }
    Ok(())
}

fn draw(
    cpu: &mut Compositor,
    engine: &mut Engine,
    rows: &[Vec<String>],
    flags: &[u8],
    grid: Grid,
) -> TaskResult {
    let mut layout = RowLayout::new(80, 16384, 4096);
    let attrs = Attrs::new().family(Family::Name("Cascadia Mono"));
    for (index, row) in rows.iter().enumerate() {
        let mut start = index;
        while start > 0 && linked(flags, start - 1, start) {
            start -= 1;
        }
        let mut end = index + 1;
        while end < rows.len() && linked(flags, end - 1, end) {
            end += 1;
        }
        let base = if flags.get(index).copied().unwrap_or(0) & 4 != 0 {
            Base::Ltr
        } else {
            paragraph_base(
                rows.get(start..end)
                    .ok_or("paragraph")?
                    .iter()
                    .map(|r| classify(&r.concat())),
                false,
                BaseSetting::Auto,
            )
        };
        let cells: Vec<_> = row.iter().map(|t| Cell { text: t, width: 1 }).collect();
        let context = Context {
            before: if index > 0 && linked(flags, index - 1, index) {
                rows.get(index - 1)
                    .and_then(|r| r.last())
                    .map(String::as_str)
            } else {
                None
            },
            after: if linked(flags, index, index + 1) {
                rows.get(index + 1)
                    .and_then(|r| r.first())
                    .map(String::as_str)
            } else {
                None
            },
        };
        layout.resolve(&cells, Mode::Implicit(base), context);
        layout.shape(engine, &attrs, grid.size_px, grid.cell_width);
        for glyph in layout.glyphs() {
            if glyph.glyph.glyph_id() == 0 {
                return Err("missing fixture glyph".into());
            }
            cpu.overlay_glyph(
                engine,
                &glyph.glyph,
                (
                    4 + i32::from(glyph.visual_column * grid.cell_width),
                    4 + i32::try_from(index)? * i32::from(grid.cell_height),
                ),
                grid,
                [255; 4],
            );
        }
    }
    Ok(())
}
fn linked(flags: &[u8], left: usize, right: usize) -> bool {
    flags.get(left).is_some_and(|f| f & 1 != 0) && flags.get(right).is_some_and(|f| f & 2 != 0)
}
