use crate::{EXE, TARGET, TaskResult, check_imports, run, vm_command};
use std::{fs, path::Path, process::Command};
use v7_text::{
    Attrs, Family,
    bidi::{Cell, Context, Mode, RowLayout},
    compose::{Compositor, Grid},
};
const FIXTURES: [&str; 5] = [
    "08-sgr-16",
    "09-sgr-256",
    "10-sgr-rgb",
    "19-utf8-wide",
    "alpha",
];
pub fn vm_render() -> TaskResult {
    run(Command::new("cargo").args(["build", "--release", "--target", TARGET, "-p", "voyager7"]))?;
    let exe = std::env::var("VOYAGER7_RENDER_EXE").unwrap_or_else(|_| EXE.into());
    check_imports(std::slice::from_ref(&exe))?;
    crate::sidecar::sidecar()?;
    let config_path = fixture_config()?;
    for domain in ["win7", "win10"] {
        let directory = format!("build/vm-render/{domain}");
        fs::create_dir_all(&directory)?;
        run(vm_command(domain).args([
            "exec",
            r"if not exist C:\v7\b9\render mkdir C:\v7\b9\render",
        ]))?;
        run(vm_command(domain)
            .arg("push")
            .arg(&config_path)
            .arg(r"C:\v7\b9\render\render.config"))?;
        run(vm_command(domain).args(["push", &exe, r"C:\v7\b9\render\voyager7.exe"]))?;
        run(vm_command(domain).args(["push-dir", "tests/corpus", r"C:\v7\b9\render\corpus"]))?;
        run(vm_command(domain).args([
            "pull",
            r"C:\Windows\Fonts\consola.ttf",
            &format!("{directory}/consola.ttf"),
        ]))?;
        run(vm_command(domain).args([
            "push-dir",
            "crates/v7-gpu-d3d11/tests/fixtures",
            r"C:\v7\b9\render\fixtures",
        ]))?;
        push_fonts(domain)?;
        for name in FIXTURES {
            let folder = if name == "alpha" {
                "fixtures"
            } else {
                "corpus"
            };
            run(vm_command(domain).args(["exec",&format!(r"C:\v7\b9\render\voyager7.exe --config C:\v7\b9\render\render.config --replay C:\v7\b9\render\{folder}\{name}.vt --render C:\v7\b9\render\{name}.bmp --warp --font C:\Windows\Fonts\consola.ttf"),"--timeout","60"]))?;
            for extension in ["bmp", "bmp.txt"] {
                run(vm_command(domain).args([
                    "pull",
                    &format!(r"C:\v7\b9\render\{name}.{extension}"),
                    &format!("{directory}/{name}.{extension}"),
                ]))?;
            }
            if name == "alpha" {
                check_alpha(Path::new(&directory), domain)?;
            } else {
                check_image(Path::new(&directory), name)?;
            }
        }
        bidi_fixtures(domain, Path::new(&directory))?;
        bidi_styles(domain, Path::new(&directory))?;
        crate::policy_gpu::gate(domain, Path::new(&directory))?;
        if domain == "win10" {
            render_bursts(domain, Path::new(&directory))?;
        }
        println!(
            "{domain}: five WARP images passed size, background, foreground and blank-cell checks"
        );
    }
    Ok(())
}
fn push_fonts(domain: &str) -> TaskResult {
    if domain == "win7" {
        run(vm_command(domain).args([
            "exec",
            r"if not exist C:\v7\b9\render\fonts mkdir C:\v7\b9\render\fonts",
        ]))?;
        run(vm_command(domain).args([
            "push",
            "crates/v7-text/tests/golden-fixtures/CosmicTestEmoji.ttf",
            r"C:\v7\b9\render\fonts\CosmicTestEmoji.ttf",
        ]))?;
    }
    run(vm_command(domain).args(["push-dir", "build/sidecar/fonts", r"C:\v7\b9\render\fonts"]))?;
    Ok(())
}

fn fixture_config() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    // These pixel assertions and CPU references use the VT library's classic
    // colors. Keep the fixture configuration independent of product defaults.
    let config = "background = #000000\nforeground = #ffffff\ncursor-color = #c0c0c0\npalette = 1=#cc0000\npalette = 2=#00cc00\n";
    let config_path = std::env::temp_dir().join("voyager7-render.config");
    fs::write(&config_path, config)?;
    Ok(config_path)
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
    check_box(cw, ch, pixel)?;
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

fn check_box(
    cw: u32,
    ch: u32,
    pixel: impl Fn(u32, u32) -> Result<[u8; 3], Box<dyn std::error::Error>>,
) -> TaskResult {
    for row in [0, 2] {
        let mut joined = false;
        for y in row * ch..(row + 1) * ch {
            let mut continuous = true;
            for x in cw / 2..12 * cw - cw / 2 {
                continuous &= pixel(x, y)? != [0; 3];
            }
            joined |= continuous;
        }
        if !joined {
            return Err("box horizontal edge does not join corners".into());
        }
    }
    for column in [0, 11] {
        let mut joined = false;
        for x in column * cw..(column + 1) * cw {
            let mut continuous = true;
            for y in ch / 2..3 * ch - ch / 2 {
                continuous &= pixel(x, y)? != [0; 3];
            }
            joined |= continuous;
        }
        if !joined {
            return Err("box vertical edge does not join corners".into());
        }
    }
    Ok(())
}

fn bidi_fixtures(domain: &str, directory: &Path) -> TaskResult {
    for name in ["english", "arabic", "mixed", "bat"] {
        let name = format!("bidi-{name}");
        run(vm_command(domain).args(["exec", &format!(r"C:\v7\b9\render\voyager7.exe --config C:\v7\b9\render\render.config --replay C:\v7\b9\render\fixtures\{name}.vt --render C:\v7\b9\render\{name}.bmp --cols 80 --warp") , "--timeout", "60"]))?;
        for extension in ["bmp", "bmp.txt"] {
            run(vm_command(domain).args([
                "pull",
                &format!(r"C:\v7\b9\render\{name}.{extension}"),
                directory
                    .join(format!("{name}.{extension}"))
                    .to_str()
                    .ok_or("path")?,
            ]))?;
        }
        compare_bidi(directory, &name)?;
    }
    Ok(())
}
pub(crate) fn report_value<'a>(
    report: &'a str,
    key: &str,
) -> Result<&'a str, Box<dyn std::error::Error>> {
    report
        .split_whitespace()
        .find_map(|v| v.strip_prefix(key))
        .ok_or_else(|| format!("missing {key}").into())
}
fn compare_bidi(directory: &Path, name: &str) -> TaskResult {
    let report = fs::read_to_string(directory.join(format!("{name}.bmp.txt")))?;
    let (cw, ch) = report_value(&report, "cell=")?
        .split_once('x')
        .ok_or("cell")?;
    let (cw, ch): (u16, u16) = (cw.parse()?, ch.parse()?);
    let size = report_value(&report, "shape-size=")?.parse()?;
    let baseline = report_value(&report, "baseline=")?.parse()?;
    let font = fs::read("build/sidecar/fonts/CascadiaMono.ttf")?;
    let mut engine =
        v7_text::Engine::new(&[&font], v7_text::Limits::default()).map_err(|_| "font")?;
    let input = fs::read_to_string(format!("crates/v7-gpu-d3d11/tests/fixtures/{name}.vt"))?;
    let clusters = owner_clusters(&input)?;
    let cells: Vec<_> = clusters
        .iter()
        .map(|text| Cell { text, width: 1 })
        .collect();
    let mut layout = RowLayout::new(80, 16384, 4096);
    layout.resolve(
        &cells,
        Mode::Implicit(owner_base(&clusters)),
        Context::default(),
    );
    layout.shape(
        &mut engine,
        &Attrs::new().family(Family::Name("Cascadia Mono")),
        size,
        cw,
    );
    let grid = Grid {
        columns: 80,
        cell_width: cw,
        cell_height: ch,
        origin_x: 4,
        origin_y: 4,
        baseline,
        size_px: size,
    };
    let mut cpu = Compositor::new(cw * 80 + 8, ch * 12 + 8);
    let background = vec![
        v7_text::compose::Cell {
            content: v7_text::compose::Content::Empty,
            fg: [255; 4],
            bg: [0, 0, 0, 255]
        };
        80 * 12
    ];
    cpu.render(&mut engine, &background, grid);
    for glyph in layout.glyphs() {
        if clusters
            .get(usize::from(glyph.logical_column))
            .is_some_and(|s| s == "│")
        {
            continue;
        }
        cpu.overlay_glyph(
            &mut engine,
            &glyph.glyph,
            (4 + i32::from(glyph.visual_column * cw), 4),
            grid,
            [255; 4],
        );
    }
    // Box borders are geometric cell sprites in both compositors.
    let sprite_image = bidi_sprites(&clusters, &layout, background, &mut engine, grid);
    compare_coverage(directory, name, &cpu, &sprite_image, cw, ch)?;
    println!("{name}: CPU visual-cell coverage passed; {}", report.trim());
    Ok(())
}
fn owner_clusters(input: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut clusters: Vec<String> = Vec::new();
    for c in input.trim_start_matches("\u{1b}[?25l").chars() {
        if c == '\u{651}' {
            clusters.last_mut().ok_or("mark")?.push(c);
        } else {
            clusters.push(c.to_string());
        }
    }
    clusters.resize(80, String::new());
    Ok(clusters)
}
fn bidi_sprites(
    clusters: &[String],
    layout: &v7_text::bidi::RowLayout,
    background: Vec<v7_text::compose::Cell<'static>>,
    engine: &mut v7_text::Engine,
    grid: v7_text::compose::Grid,
) -> v7_text::compose::Compositor {
    let mut sprites = background;
    for (logical, text) in clusters.iter().enumerate() {
        if text == "│" {
            let visual = *layout.logical_to_visual().get(logical).unwrap_or(&0);
            sprites
                .get_mut(usize::from(visual))
                .unwrap_or_else(|| unreachable!())
                .content = v7_text::compose::Content::Sprite('│');
        }
    }
    let mut sprite_image =
        v7_text::compose::Compositor::new(grid.cell_width * 80 + 8, grid.cell_height * 12 + 8);
    sprite_image.render(engine, &sprites, grid);
    sprite_image
}
fn compare_coverage(
    directory: &Path,
    name: &str,
    cpu: &v7_text::compose::Compositor,
    sprites: &v7_text::compose::Compositor,
    cw: u16,
    ch: u16,
) -> TaskResult {
    fs::write(directory.join(format!("{name}.cpu.rgba")), cpu.rgba())?;
    fs::write(
        directory.join(format!("{name}.sprites.rgba")),
        sprites.rgba(),
    )?;
    let gpu = fs::read(directory.join(format!("{name}.bmp")))?;
    let width = usize::from(cpu.width());
    for column in 0..80_usize {
        let (mut expected, mut actual) = (0_u32, 0_u32);
        for y in 4..usize::from(ch) + 4 {
            for x in column * usize::from(cw) + 4..(column + 1) * usize::from(cw) + 4 {
                let offset = (y * width + x) * 4;
                let reference = cpu
                    .rgba()
                    .get(offset)
                    .copied()
                    .ok_or("cpu")?
                    .max(sprites.rgba().get(offset).copied().ok_or("sprite")?);
                let rendered = *gpu.get(offset + 54).ok_or("gpu")?;
                if reference.abs_diff(rendered) > 2 {
                    return Err(
                        format!("{name} pixel {x},{y}: CPU={reference}, GPU={rendered}").into(),
                    );
                }
                expected += u32::from(reference > 8);
                actual += u32::from(*gpu.get(offset + 54).ok_or("gpu")? > 8);
            }
        }
        if expected.abs_diff(actual) > 2 {
            return Err(format!("{name} column {column}: CPU={expected}, GPU={actual}").into());
        }
    }
    run(Command::new("python3").args([
        "-c",
        r#"import sys, struct, zlib
b = open(sys.argv[1], "rb").read()
w, h = struct.unpack_from("<ii", b, 18)
assert h < 0
rows = bytearray()
for y in range(-h):
    rows.append(0)
    for x in range(w):
        off = 54 + (y*w+x)*4
        blue, green, red, _ = b[off:off+4]
        rows.extend((red, green, blue, 255))
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind+data))
open(sys.argv[2], "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, -h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
"#,
        directory
            .join(format!("{name}.bmp"))
            .to_str()
            .ok_or("path")?,
        directory
            .join(format!("{name}.png"))
            .to_str()
            .ok_or("path")?,
    ]))
}

fn bidi_styles(domain: &str, directory: &Path) -> TaskResult {
    for (suffix, flag, red, green) in [
        ("implicit", "", 4_u32, 3_u32),
        ("explicit", "--no-bidi", 3, 4),
    ] {
        let name = format!("bidi-style-{suffix}");
        run(vm_command(domain).args(["exec", &format!(r"C:\v7\b9\render\voyager7.exe --config C:\v7\b9\render\render.config --replay C:\v7\b9\render\fixtures\bidi-style.vt --render C:\v7\b9\render\{name}.bmp --warp {flag}"), "--timeout", "60"]))?;
        for extension in ["bmp", "bmp.txt"] {
            run(vm_command(domain).args([
                "pull",
                &format!(r"C:\v7\b9\render\{name}.{extension}"),
                directory
                    .join(format!("{name}.{extension}"))
                    .to_str()
                    .ok_or("path")?,
            ]))?;
        }
        let report = fs::read_to_string(directory.join(format!("{name}.bmp.txt")))?;
        let (cw, _) = report_value(&report, "cell=")?
            .split_once('x')
            .ok_or("cell")?;
        let cw: u32 = cw.parse()?;
        let data = fs::read(directory.join(format!("{name}.bmp")))?;
        let width = number(&data, 18)?;
        let pixel = |x: u32, y: u32| -> Result<[u8; 3], Box<dyn std::error::Error>> {
            let offset = 54 + (((y + 4) * width + x + 4) * 4) as usize;
            Ok(data.get(offset..offset + 3).ok_or("pixel")?.try_into()?)
        };
        // Top-right pixels avoid glyph ink and bottom decorations. The two-pixel
        // bar cursor must follow logical cell 3 to its visual column.
        if pixel(red * cw + cw - 1, 0)? != [0, 0, 204]
            || pixel(green * cw + cw - 1, 0)? != [0, 204, 0]
        {
            return Err("bidi cell backgrounds did not follow logical content".into());
        }
        if pixel(red * cw, 0)? != [192; 3] {
            return Err("bidi cursor visual column".into());
        }
        let baseline: u32 = report_value(&report, "baseline=")?.parse()?;
        if pixel(red * cw + cw - 1, baseline + 1)? != [255; 3]
            || pixel(green * cw + cw - 1, baseline - 5)? != [255; 3]
        {
            return Err("bidi decoration visual columns".into());
        }
        println!("{domain}: {name} background, decoration and cursor columns passed");
    }
    Ok(())
}

fn render_bursts(domain: &str, directory: &Path) -> TaskResult {
    for (name, flag) in [("dir-burst", ""), ("arabic-burst", "--arabic-burst")] {
        run(vm_command(domain).args([
            "exec",
            &format!(
                r"C:\v7\b9\render\voyager7.exe --render-burst C:\v7\b9\render\{name}.txt {flag}"
            ),
            "--timeout",
            "60",
        ]))?;
        run(vm_command(domain).args([
            "pull",
            &format!(r"C:\v7\b9\render\{name}.txt"),
            directory
                .join(format!("{name}.txt"))
                .to_str()
                .ok_or("path")?,
        ]))?;
        let report = fs::read_to_string(directory.join(format!("{name}.txt")))?;
        if name == "arabic-burst" && report.contains("RTL-rows-us-allocs=[0,") {
            return Err("Arabic ConPTY probe did not render any RTL rows".into());
        }
        println!("{name}: {report}");
    }
    Ok(())
}

fn owner_base(clusters: &[String]) -> v7_text::bidi::Base {
    use v7_text::bidi::{BaseSetting, classify, paragraph_base};
    paragraph_base(
        [classify(&clusters.concat())].into_iter(),
        false,
        BaseSetting::Auto,
    )
}
