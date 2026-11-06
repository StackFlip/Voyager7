use crate::{EXE, TARGET, TaskResult, check_imports, run, vm_command};
use std::{fs, path::Path, process::Command};
const FIXTURES: [&str; 5] = [
    "08-sgr-16",
    "09-sgr-256",
    "10-sgr-rgb",
    "19-utf8-wide",
    "alpha",
];
pub fn vm_render() -> TaskResult {
    run(Command::new("cargo").args(["build", "--release", "--target", TARGET, "-p", "voyager7"]))?;
    check_imports(&[EXE.into()])?;
    for domain in ["win7", "win10"] {
        let directory = format!("build/vm-render/{domain}");
        fs::create_dir_all(&directory)?;
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\w11 mkdir C:\v7\w11"]))?;
        run(vm_command(domain).args(["push", EXE, r"C:\v7\w11\voyager7.exe"]))?;
        run(vm_command(domain).args(["push-dir", "tests/corpus", r"C:\v7\w11\corpus"]))?;
        run(vm_command(domain).args([
            "pull",
            r"C:\Windows\Fonts\consola.ttf",
            &format!("{directory}/consola.ttf"),
        ]))?;
        run(vm_command(domain).args([
            "push-dir",
            "crates/v7-gpu-d3d11/tests/fixtures",
            r"C:\v7\w11\fixtures",
        ]))?;
        if domain == "win7" {
            run(vm_command(domain).args([
                "exec",
                r"if not exist C:\v7\w11\fonts mkdir C:\v7\w11\fonts",
            ]))?;
            run(vm_command(domain).args([
                "push",
                "crates/v7-text/tests/golden-fixtures/CosmicTestEmoji.ttf",
                r"C:\v7\w11\fonts\CosmicTestEmoji.ttf",
            ]))?;
        }
        for name in FIXTURES {
            let folder = if name == "alpha" {
                "fixtures"
            } else {
                "corpus"
            };
            run(vm_command(domain).args(["exec",&format!(r"C:\v7\w11\voyager7.exe --replay C:\v7\w11\{folder}\{name}.vt --render C:\v7\w11\{name}.bmp --warp"),"--timeout","60"]))?;
            for extension in ["bmp", "bmp.txt"] {
                run(vm_command(domain).args([
                    "pull",
                    &format!(r"C:\v7\w11\{name}.{extension}"),
                    &format!("{directory}/{name}.{extension}"),
                ]))?;
            }
            if name == "alpha" {
                check_alpha(Path::new(&directory), domain)?;
            } else {
                check_image(Path::new(&directory), name)?;
            }
        }
        println!(
            "{domain}: five WARP images passed size, background, foreground and blank-cell checks"
        );
    }
    Ok(())
}
fn number(data: &[u8], offset: usize) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(u32::from_le_bytes(
        data.get(offset..offset + 4)
            .ok_or("BMP field")?
            .try_into()?,
    ))
}
fn check_image(directory: &Path, name: &str) -> TaskResult {
    let data = fs::read(directory.join(format!("{name}.bmp")))?;
    let report = fs::read_to_string(directory.join(format!("{name}.bmp.txt")))?;
    let cell = report
        .split_whitespace()
        .find_map(|s| s.strip_prefix("cell="))
        .ok_or("cell metrics")?;
    let (cell_width, cell_height) = cell.split_once('x').ok_or("cell metrics")?;
    let (cw, ch): (u32, u32) = (cell_width.parse()?, cell_height.parse()?);
    let (expected_width, expected_height) = expected_size(directory)?;
    let width = number(&data, 18)?;
    let height = 0_u32.wrapping_sub(number(&data, 22)?);
    if (width, height) != (expected_width, expected_height) {
        return Err("independent Geometry dimensions".into());
    }
    if width != cw * 40 + 8
        || height != ch * 12 + 8
        || data.len() != 54 + (width * height * 4) as usize
    {
        return Err("BMP grid dimensions".into());
    }
    let pixel = |x: u32, y: u32| -> Result<[u8; 3], Box<dyn std::error::Error>> {
        let offset = 54 + (((y + 4) * width + x + 4) * 4) as usize;
        let bgr = data.get(offset..offset + 3).ok_or("BMP pixel")?;
        let [b, g, r]: [u8; 3] = bgr.try_into()?;
        Ok([r, g, b])
    };
    let background = match name {
        "09-sgr-256" => [0, 95, 0],
        "10-sgr-rgb" => [240, 20, 3],
        _ => [0, 0, 0],
    };
    // Space within the styled run: its center must remain pure background.
    if name == "10-sgr-rgb" && pixel(3 * cw + cw / 2, ch / 2)? != background {
        return Err("RGB background".into());
    }
    if name == "09-sgr-256" && pixel(7 * cw + cw / 2, ch / 2)? != background {
        return Err("indexed background".into());
    }
    let column = if name == "08-sgr-16" { 3 } else { 0 };
    let mut coverage = 0;
    for y in 0..ch {
        for x in column * cw..(column + 1) * cw {
            if pixel(x, y)? != background {
                coverage += 1;
            }
        }
    }
    if coverage == 0 {
        return Err("glyph has zero foreground coverage".into());
    }
    for y in 10 * ch..11 * ch {
        for x in 30 * cw..31 * cw {
            if pixel(x, y)? != [0, 0, 0] {
                return Err("blank cell has coverage".into());
            }
        }
    }
    println!(
        "{name}: {width}x{height}, foreground pixels={coverage}, {}",
        report.trim()
    );
    Ok(())
}

fn expected_size(directory: &Path) -> Result<(u32, u32), Box<dyn std::error::Error>> {
    use v7_core::{
        ColumnCount, DisplayScale, FontMetrics, Geometry, GridSize, LogicalPx, RowCount,
        ViewportOrigin,
    };
    let font = fs::read(directory.join("consola.ttf"))?;
    let mut engine =
        v7_text::Engine::new(&[&font], v7_text::Limits::default()).map_err(|_| "font load")?;
    let m = engine
        .font_metrics(
            &v7_text::Attrs::new().family(v7_text::Family::Monospace),
            16.0,
        )
        .ok_or("font metrics")?;
    let geometry = Geometry::new(
        FontMetrics {
            advance: LogicalPx(f64::from(m.advance)),
            ascent: LogicalPx(f64::from(m.ascent)),
            descent: LogicalPx(f64::from(m.descent)),
            line_gap: LogicalPx(f64::from(m.line_gap)),
            underline_offset: LogicalPx(1.0),
            strikethrough_offset: LogicalPx(-5.0),
            decoration_thickness: LogicalPx(1.0),
        },
        GridSize {
            columns: ColumnCount(40),
            rows: RowCount(12),
        },
        DisplayScale(1.0),
        ViewportOrigin {
            x: LogicalPx(0.0),
            y: LogicalPx(0.0),
        },
    );
    Ok((
        u32::try_from(geometry.grid_rect().width().0)? + 8,
        u32::try_from(geometry.grid_rect().height().0)? + 8,
    ))
}

fn check_alpha(directory: &Path, domain: &str) -> TaskResult {
    let data = fs::read(directory.join("alpha.bmp"))?;
    let report = fs::read_to_string(directory.join("alpha.bmp.txt"))?;
    let (cw, ch) = report
        .split_whitespace()
        .find_map(|s| s.strip_prefix("cell="))
        .ok_or("cell")?
        .split_once('x')
        .ok_or("cell")?;
    let (cw, ch): (u32, u32) = (cw.parse()?, ch.parse()?);
    let width = number(&data, 18)?;
    let pixel = |x: u32, y: u32| -> Result<[u8; 3], Box<dyn std::error::Error>> {
        let offset = 54 + (((y + 4) * width + x + 4) * 4) as usize;
        Ok(data.get(offset..offset + 3).ok_or("pixel")?.try_into()?)
    };
    let mut joining_row = false;
    for y in 0..ch {
        let mut continuous = true;
        for x in 0..12 * cw {
            if pixel(x, y)? == [0; 3] {
                continuous = false;
                break;
            }
        }
        joining_row |= continuous;
    }
    if !joining_row {
        return Err("sprite line does not join all 12 cells".into());
    }
    if pixel(cw + cw / 2, 3 * ch + ch / 2)? == [0; 3] {
        return Err("cursor cell blank".into());
    }
    let mut underline = false;
    for y in 4 * ch..5 * ch {
        let mut continuous = true;
        for x in 0..12 * cw {
            if pixel(x, y)? == [0; 3] {
                continuous = false;
                break;
            }
        }
        underline |= continuous;
    }
    if !underline {
        return Err("underline row blank or discontinuous".into());
    }
    let mut colored = false;
    for y in 7 * ch..8 * ch {
        for x in 0..2 * cw {
            let [b, g, r] = pixel(x, y)?;
            if r != g || g != b {
                colored = true;
            }
        }
    }
    if domain == "win10" && (!colored || report.contains("color-glyphs=0")) {
        return Err("emoji is grayscale".into());
    }
    println!(
        "{domain}: alpha sprite joins, cursor, underline, emoji-color={colored}; {}",
        report.trim()
    );
    Ok(())
}
