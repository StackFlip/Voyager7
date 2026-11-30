//! Pack the built-in themes (ADR 0016) into `crates/v7-core/data/themes.v7t.z`.
//!
//! Sources, SHA-256 checked: the iTerm2-Color-Schemes release Ghostty v1.4.0
//! pins in its `build.zig.zon` (`iterm2_themes`, Ghostty's theme-file format)
//! and Windows Terminal's defaults.json, which the three checked-in Windows
//! Terminal files (Campbell, Campbell Powershell, Vintage) in
//! `crates/v7-core/data/themes/` must match. `--check` fails when the
//! checked-in table differs from what the sources produce.
use crate::TaskResult;
use std::{fs, path::Path, process::Command};

const RELEASE: &str = "release-20261019-151001-86a776d";
const ARCHIVE_SHA: &str = "ab2513e316372c45c9f86e3e511aebdbfa6c39fa03c210096b19152fe288505b";
const WT_TAG: &str = "v1.25.3131.0";
const WT_SHA: &str = "5abe4fefaf0d0d1cb160924ba55b26677e9c5c41eec4b0ad3d2c57a0e3ccf504";
const TABLE: &str = "crates/v7-core/data/themes.v7t.z";
const EXTRA: &str = "crates/v7-core/data/themes";
/// Windows Terminal's scheme keys in palette order.
const WT_KEYS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "purple",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightPurple",
    "brightCyan",
    "brightWhite",
];

pub fn themes(check: bool) -> TaskResult {
    let directory = format!("build/themes-{RELEASE}");
    fs::create_dir_all(&directory)?;
    let archive = fetch(
        &format!("https://deps.files.ghostty.org/ghostty-themes-{RELEASE}.tgz"),
        &format!("{directory}/ghostty-themes.tgz"),
        ARCHIVE_SHA,
    )?;
    let defaults = fetch(
        &format!(
            "https://raw.githubusercontent.com/microsoft/terminal/{WT_TAG}/src/cascadia/TerminalSettingsModel/defaults.json"
        ),
        &format!("{directory}/wt-defaults.json"),
        WT_SHA,
    )?;
    let mut themes = untar(&gunzip(&archive)?)?;
    let ghostty = themes.len();
    let defaults = String::from_utf8(defaults)?;
    for entry in fs::read_dir(EXTRA)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("bad theme file name")?
            .to_string();
        let text = fs::read_to_string(&path)?;
        matches_windows_terminal(&name, &text, &defaults)?;
        themes.push((name, text));
    }
    let packed = v7_core::themes::encode(&themes)?;
    let table = miniz_oxide::deflate::compress_to_vec_zlib(&packed, 10);
    if check {
        if fs::read(TABLE)? != table {
            return Err(
                format!("{TABLE} differs from the pinned sources; run cargo xtask themes").into(),
            );
        }
        println!(
            "{TABLE} matches the pinned sources ({} themes)",
            themes.len()
        );
        return Ok(());
    }
    fs::write(TABLE, &table)?;
    println!(
        "{TABLE}: {} themes ({ghostty} from Ghostty v1.4.0's {RELEASE}), {} bytes packed, {} bytes compressed",
        themes.len(),
        packed.len(),
        table.len()
    );
    Ok(())
}

fn fetch(url: &str, path: &str, sha: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if !Path::new(path).exists() {
        let temporary = format!("{path}.download");
        crate::run(Command::new("curl").args([
            "--fail",
            "--location",
            "--retry",
            "2",
            "--output",
            &temporary,
            url,
        ]))?;
        fs::rename(temporary, path)?;
    }
    let output = Command::new("sha256sum").arg(path).output()?;
    let actual = String::from_utf8_lossy(&output.stdout);
    if actual.split_whitespace().next() != Some(sha) {
        return Err(format!("{path}: SHA-256 mismatch, expected {sha}").into());
    }
    Ok(fs::read(path)?)
}

/// The deflate stream of a gzip file (RFC 1952), inflated.
fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let header = bytes.get(..10).ok_or("short gzip")?;
    if header.get(..3) != Some(&[0x1f, 0x8b, 8][..]) {
        return Err("not a gzip file".into());
    }
    let flags = header.get(3).copied().unwrap_or(0);
    let mut at = 10;
    if flags & 4 != 0 {
        let length = bytes.get(at..at + 2).ok_or("short gzip")?;
        at += 2 + usize::from(u16::from_le_bytes([
            length.first().copied().unwrap_or(0),
            length.get(1).copied().unwrap_or(0),
        ]));
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            let rest = bytes.get(at..).ok_or("short gzip")?;
            at += rest.iter().position(|b| *b == 0).ok_or("short gzip")? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    miniz_oxide::inflate::decompress_to_vec_with_limit(
        bytes.get(at..).ok_or("short gzip")?,
        16 * 1024 * 1024,
    )
    .map_err(|e| format!("gzip: {e:?}").into())
}

/// The regular files under `ghostty/` in a tar archive: (name, text).
fn untar(bytes: &[u8]) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    let mut at = 0;
    while let Some(header) = bytes.get(at..at + 512) {
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let field = |range: std::ops::Range<usize>| {
            let raw = header.get(range).unwrap_or(&[]);
            let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
            String::from_utf8_lossy(raw.get(..end).unwrap_or(&[]))
                .trim()
                .to_string()
        };
        let name = field(0..100);
        let size = usize::from_str_radix(&field(124..136), 8)?;
        let kind = header.get(156).copied().unwrap_or(0);
        let data = bytes.get(at + 512..at + 512 + size).ok_or("short tar")?;
        match kind {
            b'0' | 0 => {
                let name = name
                    .strip_prefix("ghostty/")
                    .ok_or("file outside ghostty/")?;
                files.push((name.to_string(), String::from_utf8(data.to_vec())?));
            }
            b'5' => {}
            other => return Err(format!("unexpected tar entry type {other} for {name}").into()),
        }
        at += 512 + size.div_ceil(512) * 512;
    }
    Ok(files)
}

/// A checked-in Windows Terminal file has exactly Windows Terminal's values.
fn matches_windows_terminal(name: &str, text: &str, defaults: &str) -> TaskResult {
    let start = defaults
        .find(&format!("\"name\": \"{name}\""))
        .ok_or_else(|| format!("{name}: not in Windows Terminal's defaults.json"))?;
    let scheme = defaults
        .get(start..)
        .and_then(|s| s.split('}').next())
        .ok_or("defaults.json scheme")?;
    let value = |key: &str| -> Result<String, Box<dyn std::error::Error>> {
        let at = scheme
            .find(&format!("\"{key}\": \""))
            .ok_or_else(|| format!("{name}: no {key}"))?;
        let rest = scheme
            .get(at + key.len() + 5..)
            .ok_or("defaults.json value")?;
        Ok(rest.split('"').next().unwrap_or("").to_lowercase())
    };
    let mut expected = Vec::new();
    for (index, key) in WT_KEYS.iter().enumerate() {
        expected.push(format!("palette = {index}={}", value(key)?));
    }
    expected.push(format!("background = {}", value("background")?));
    expected.push(format!("foreground = {}", value("foreground")?));
    expected.push(format!("cursor-color = {}", value("cursorColor")?));
    let actual: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .collect();
    if actual != expected {
        return Err(
            format!("{EXTRA}/{name} differs from Windows Terminal {WT_TAG}: {expected:?}").into(),
        );
    }
    Ok(())
}
