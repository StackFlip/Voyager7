//! Pack the pinned ANAKRON BDF into v7-text's bitmap table (`v7-nostalgia`).
//!
//! The table and its OFL notice are checked in under `crates/v7-text/data/`, so
//! packaging and the tests (which draw real ANAKRON pixels) need no download.
//! They are not compiled into the exe: `cargo xtask sidecar` copies both into
//! `fonts\` as the optional nostalgia font component, and the exe reads the table
//! from there when nostalgia turns on. `cargo xtask anakron` regenerates both
//! from the pinned source; `--check` fails if the checked-in files differ from
//! what the source produces.
use crate::{TaskResult, run};
use std::{fs, path::Path, process::Command};
use v7_text::nostalgia::BitmapFont;

const COMMIT: &str = "6308ba734086d8e50780ce114cf17a718df0a2a7";
const BDF_SHA: &str = "d792885acf2043beb7e16bd0a85fce498e3e072e2ce828c750d14b074474f119";
const LICENSE_SHA: &str = "40517c13f97004143349125aec4dddbe1323039d2946e75d78956bd34eec952d";
pub const TABLE: &str = "crates/v7-text/data/anakron-8x12.v7bf.z";
pub const NOTICE: &str = "crates/v7-text/data/ANAKRON-OFL.txt";
/// Their names in the `fonts` folder beside the exe.
pub const SIDECAR_TABLE: &str = v7_text::nostalgia::ANAKRON_FILE;
pub const SIDECAR_NOTICE: &str = "ANAKRON-OFL.txt";

pub fn anakron(check: bool) -> TaskResult {
    let directory = "build/anakron-6308ba7";
    fs::create_dir_all(directory)?;
    let base = format!("https://raw.githubusercontent.com/molarmanful/ANAKRON/{COMMIT}");
    let bdf = fetch(
        &format!("{base}/src/ANAKRON.bdf"),
        &format!("{directory}/ANAKRON.bdf"),
        BDF_SHA,
    )?;
    let license = fetch(
        &format!("{base}/LICENSE"),
        &format!("{directory}/LICENSE"),
        LICENSE_SHA,
    )?;
    let font = parse_bdf(&String::from_utf8_lossy(&bdf))?;
    let table = miniz_oxide::deflate::compress_to_vec_zlib(&font.encode(), 10);
    let notice = notice(&String::from_utf8_lossy(&license), font.glyph_count());
    if check {
        if fs::read(TABLE)? != table || fs::read_to_string(NOTICE)? != notice {
            return Err(format!("{TABLE} or {NOTICE} differs from the pinned ANAKRON source; run cargo xtask anakron").into());
        }
        println!(
            "ANAKRON table matches the pinned source ({} glyphs)",
            font.glyph_count()
        );
        return Ok(());
    }
    fs::write(TABLE, &table)?;
    fs::write(NOTICE, notice)?;
    println!(
        "{TABLE}: {} glyphs, {} bytes packed, {} bytes compressed",
        font.glyph_count(),
        font.encode().len(),
        table.len()
    );
    Ok(())
}

fn fetch(url: &str, path: &str, sha: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if !Path::new(path).exists() {
        let temporary = format!("{path}.download");
        run(Command::new("curl").args([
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

fn notice(license: &str, glyphs: usize) -> String {
    format!(
        "ANAKRON 8x12 bitmap font, shipped with Voyager7 for v7-nostalgia as\n\
         fonts\\anakron-8x12.v7bf.z (the optional nostalgia pixel font component).\n\
         Source: https://github.com/molarmanful/ANAKRON at commit {COMMIT},\n\
         src/ANAKRON.bdf (SHA-256 {BDF_SHA}), {glyphs} glyphs.\n\
         Voyager7 converts the BDF into its own packed bitmap table with\n\
         `cargo xtask anakron` (a change of format only; every glyph's pixels are\n\
         unchanged). The BDF reads: Copyright 2024 The ANAKRON Project Authors\n\
         (https://github.com/molarmanful/ANAKRON). The licence at the same commit:\n\n{license}"
    )
}

/// Read a BDF 2.1 strike whose glyphs all fit its font bounding box. Each glyph
/// is placed in the cell from its BBX offsets; negative encodings are skipped.
pub fn parse_bdf(text: &str) -> Result<BitmapFont, String> {
    let mut lines = text.lines();
    let (mut cell, mut ascent) = (None, None);
    let mut glyphs: Vec<(char, Vec<u8>)> = Vec::new();
    while let Some(line) = lines.next() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("FONTBOUNDINGBOX") => {
                let [width, height, _, descent] = numbers(words)?[..] else {
                    return Err(format!("bad {line}"));
                };
                if width <= 0 || height <= 0 {
                    return Err(format!("bad {line}"));
                }
                cell = Some((width, height, descent));
            }
            Some("FONT_ASCENT") => {
                ascent = Some(numbers(words)?.first().copied().ok_or("FONT_ASCENT")?);
            }
            Some("STARTCHAR") => {
                let (width, height, descent) = cell.ok_or("glyph before FONTBOUNDINGBOX")?;
                let ascent = ascent.unwrap_or(height + descent);
                if let Some(glyph) = glyph(&mut lines, (width, height, ascent))? {
                    glyphs.push(glyph);
                }
            }
            _ => {}
        }
    }
    let (width, height, descent) = cell.ok_or("no FONTBOUNDINGBOX")?;
    let ascent = ascent.unwrap_or(height + descent);
    let dimension = |v: i32| u16::try_from(v).map_err(|_| format!("bad dimension {v}"));
    BitmapFont::from_masks(
        dimension(width)?,
        dimension(height)?,
        dimension(ascent)?,
        glyphs.iter().map(|(c, mask)| (*c, mask.as_slice())),
    )
    .ok_or_else(|| "BDF does not fit the bitmap table limits".into())
}

fn numbers<'a>(words: impl Iterator<Item = &'a str>) -> Result<Vec<i32>, String> {
    words
        .map(|w| w.parse().map_err(|_| format!("bad number {w}")))
        .collect()
}

/// One STARTCHAR..ENDCHAR block as a cell-sized mask (0 or 255).
fn glyph<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
    (width, height, ascent): (i32, i32, i32),
) -> Result<Option<(char, Vec<u8>)>, String> {
    let (mut encoding, mut bbx) = (None, None);
    let mut mask = vec![0_u8; usize::try_from(width * height).map_err(|_| "cell")?];
    for line in lines.by_ref() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("ENCODING") => encoding = numbers(words)?.first().copied(),
            Some("BBX") => bbx = Some(numbers(words)?),
            Some("BITMAP") => break,
            Some("ENDCHAR") => return Err("glyph without BITMAP".into()),
            _ => {}
        }
    }
    let [w, h, x, y] = bbx.as_deref().ok_or("glyph without BBX")? else {
        return Err("bad BBX".into());
    };
    let top = ascent - (y + h);
    if *x < 0 || x + w > width || top < 0 || top + h > height {
        return Err(format!(
            "glyph {encoding:?} BBX {bbx:?} leaves the {width}x{height} cell"
        ));
    }
    for (row, line) in lines.by_ref().enumerate() {
        if line.trim() == "ENDCHAR" {
            let character = encoding
                .and_then(|e| u32::try_from(e).ok())
                .and_then(char::from_u32);
            return Ok(character.map(|c| (c, mask)));
        }
        let row = i32::try_from(row).map_err(|_| "row")?;
        if row >= *h {
            return Err(format!("glyph {encoding:?} has too many rows"));
        }
        let bits = u64::from_str_radix(line.trim(), 16).map_err(|_| format!("bad row {line}"))?;
        let digits = i32::try_from(line.trim().len()).map_err(|_| "row")?;
        for column in 0..*w {
            if bits >> (digits * 4 - 1 - column) & 1 != 0 {
                let index =
                    usize::try_from((top + row) * width + x + column).map_err(|_| "index")?;
                *mask.get_mut(index).ok_or("index")? = 255;
            }
        }
    }
    Err("glyph without ENDCHAR".into())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::parse_bdf;
    const SAMPLE: &str = "STARTFONT 2.1\nFONTBOUNDINGBOX 8 12 0 -2\nFONT_ASCENT 10\nFONT_DESCENT 2\n\
        STARTCHAR A\nENCODING 65\nDWIDTH 8 0\nBBX 6 7 1 0\nBITMAP\n30\n48\n84\nFC\n84\n84\n84\nENDCHAR\n\
        STARTCHAR g\nENCODING 103\nDWIDTH 8 0\nBBX 6 7 1 -2\nBITMAP\n7C\n84\n84\n7C\n04\n84\n78\nENDCHAR\n\
        STARTCHAR unencoded\nENCODING -1\nBBX 1 1 0 0\nBITMAP\n80\nENDCHAR\nENDFONT\n";

    #[test]
    fn places_glyphs_in_the_cell_from_their_bbx() {
        let font = parse_bdf(SAMPLE).unwrap();
        assert_eq!((font.width(), font.height(), font.ascent()), (8, 12, 10));
        assert_eq!(font.glyph_count(), 2);
        // 'A' sits on the baseline: rows 3..10, starting one pixel in.
        let row = |c, y| {
            (0..8)
                .map(|x| if font.pixel(c, x, y) { '#' } else { '.' })
                .collect::<String>()
        };
        assert_eq!(row('A', 3), "...##...");
        assert_eq!(row('A', 6), ".######.");
        assert_eq!(row('A', 9), ".#....#.");
        assert_eq!(row('A', 10), "........");
        // 'g' descends two rows below it.
        assert_eq!(row('g', 11), "..####..");
        assert!(!font.contains('\u{ffff}'));
    }

    #[test]
    fn rejects_glyphs_outside_the_cell() {
        let bad = SAMPLE.replace("BBX 6 7 1 0", "BBX 6 7 3 0");
        assert!(parse_bdf(&bad).unwrap_err().contains("leaves"));
    }
}
