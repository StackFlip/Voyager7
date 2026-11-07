//! Additional font checks use the task's isolated guest directory.
use crate::{EXE, TaskResult, run, vm_command};
use std::{fs, path::Path};
pub fn vm_render() -> TaskResult {
    crate::render::vm_render()?;
    for domain in ["win7", "win10"] {
        let directory = format!("build/vm-fonts/{domain}");
        fs::create_dir_all(&directory)?;
        let clear = format!("{directory}/clear-cache.cmd");
        fs::write(
            &clear,
            "@echo off\r\nif exist %LOCALAPPDATA%\\Voyager7\\fonts-v3.cache del %LOCALAPPDATA%\\Voyager7\\fonts-v3.cache\r\nexit /b 0\r\n",
        )?;
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\w16 mkdir C:\v7\w16"]))?;
        run(vm_command(domain).args(["push", EXE, r"C:\v7\w16\voyager7.exe"]))?;
        run(vm_command(domain).args(["push", &clear, r"C:\v7\w16\clear-cache.cmd"]))?;
        run(vm_command(domain).args(["push-dir", "tests/corpus", r"C:\v7\w16\corpus"]))?;
        if domain == "win7" {
            run(vm_command(domain).args([
                "exec",
                r"if not exist C:\v7\w16\fonts mkdir C:\v7\w16\fonts",
            ]))?;
            run(vm_command(domain).args([
                "push",
                "crates/v7-text/tests/golden-fixtures/CosmicTestEmoji.ttf",
                r"C:\v7\w16\fonts\CosmicTestEmoji.ttf",
            ]))?;
        }
        run(vm_command(domain).args(["exec", r"C:\v7\w16\clear-cache.cmd"]))?;
        run(vm_command(domain).args([
            "exec",
            r"C:\v7\w16\voyager7.exe --list-fonts C:\v7\w16\fonts.txt",
        ]))?;
        run(vm_command(domain).args([
            "pull",
            r"C:\v7\w16\fonts.txt",
            &format!("{directory}/fonts.txt"),
        ]))?;
        run(vm_command(domain).args(["exec", r"C:\v7\w16\clear-cache.cmd"]))?;
        run(vm_command(domain).args(["exec", r"C:\v7\w16\voyager7.exe --replay C:\v7\w16\corpus\19-utf8-wide.vt --render C:\v7\w16\wide.bmp --warp", "--timeout", "60"]))?;
        for extension in ["bmp", "bmp.txt"] {
            run(vm_command(domain).args([
                "pull",
                &format!(r"C:\v7\w16\wide.{extension}"),
                &format!("{directory}/wide.{extension}"),
            ]))?;
        }
        noto_candidates(domain, Path::new(&directory))?;
        coverage(Path::new(&directory))?;
        if domain == "win7" {
            check_budget(Path::new(&directory))?;
        }
        println!(
            "{domain}: CJK and emoji cells have foreground coverage; {}",
            fs::read_to_string(format!("{directory}/fonts.txt"))?
                .lines()
                .next()
                .unwrap_or_default()
        );
    }
    Ok(())
}
fn coverage(directory: &Path) -> TaskResult {
    let bytes = fs::read(directory.join("wide.bmp"))?;
    let report = fs::read_to_string(directory.join("wide.bmp.txt"))?;
    if !report.contains("missing-clusters=0") {
        return Err("missing glyphs in wide fixture".into());
    }
    let (cw, ch) = report
        .split_whitespace()
        .find_map(|s| s.strip_prefix("cell="))
        .ok_or("metrics")?
        .split_once('x')
        .ok_or("metrics")?;
    let (cw, ch): (usize, usize) = (cw.parse()?, ch.parse()?);
    for column in [14, 16, 18, 21, 23] {
        let mut pixels = 0;
        for y in 0..ch {
            for x in column * cw..(column + 2) * cw {
                let offset = 54 + ((y + 4) * (cw * 40 + 8) + x + 4) * 4;
                if bytes.get(offset..offset + 3).ok_or("pixel")? != [0, 0, 0] {
                    pixels += 1;
                }
            }
        }
        if pixels == 0 {
            return Err(format!("wide cell {column} is blank").into());
        }
    }
    Ok(())
}

fn check_budget(directory: &Path) -> TaskResult {
    let report = fs::read_to_string(directory.join("wide.bmp.txt"))?;
    let time: u64 = report
        .split_whitespace()
        .find_map(|s| s.strip_prefix("first-frame-us="))
        .ok_or("frame time")?
        .parse()?;
    if time > 150_000 {
        return Err(format!("Win7 cold first frame {time} us exceeds 150 ms").into());
    }
    Ok(())
}

fn noto_candidates(domain: &str, directory: &Path) -> TaskResult {
    let input = "\u{1b}[?25lZWJ: 👨‍👩‍👧‍👦\r\nFlags: 🇱🇧 🇯🇵 🇺🇸 🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}\r\nTones: 👍🏻 👍🏽 👍🏿\r\nKeys: 1️⃣ 2️⃣ #️⃣\r\nText / emoji: ♥︎ ♥️ ⚡︎ ⚡️ ☺ ☺️\r\nمرحبا 😀 بالعالم\r\n";
    let path = directory.join("noto-candidate.vt");
    fs::write(&path, input)?;
    run(vm_command(domain).args(["push", path.to_str().ok_or("path")?, r"C:\v7\w16\noto.vt"]))?;
    run(vm_command(domain).args(["exec", r"C:\v7\w16\voyager7.exe --replay C:\v7\w16\noto.vt --render C:\v7\w16\noto.bmp --warp --cols 80 --rows 24 --diag-file C:\v7\w16\noto-diag", "--timeout", "60"]))?;
    for extension in ["bmp", "bmp.txt"] {
        run(vm_command(domain).args([
            "pull",
            &format!(r"C:\v7\w16\noto.{extension}"),
            directory
                .join(format!("noto-candidate.{extension}"))
                .to_str()
                .ok_or("path")?,
        ]))?;
    }
    run(vm_command(domain).args([
        "pull",
        r"C:\v7\w16\noto-diag.sequence.txt",
        directory
            .join("noto-sequences.txt")
            .to_str()
            .ok_or("path")?,
    ]))?;
    let sequences = fs::read_to_string(directory.join("noto-sequences.txt"))?;
    if !sequences.contains("Lebanon selected=Noto Color Emoji")
        || !sequences.contains("England selected=Noto Color Emoji")
    {
        return Err(format!("flag sequence fallback: {sequences}").into());
    }
    let report = fs::read_to_string(directory.join("noto-candidate.bmp.txt"))?;
    if !report.contains("missing-clusters=0") || report.contains("color-glyphs=0") {
        return Err(format!("Noto candidate failed: {report}").into());
    }
    Ok(())
}
