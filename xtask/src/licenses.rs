//! The LICENSE and NOTICE texts every package ships, from one source.
//!
//! `cargo xtask package` writes them into the Setup and the ZIP, and
//! `cargo xtask licenses` stores both, zlib-compressed, as
//! `crates/voyager7/src/cli/data/licenses.z`, which `voyager7 +show-licenses`
//! prints. The standalone exe has no files beside it, so that copy is how its
//! notices travel with it. `--check` (also run by `package` and a test) fails
//! when the stored copy differs from the texts assembled here.
use crate::TaskResult;
use std::{fs, path::Path};

pub const DATA: &str = "crates/voyager7/src/cli/data/licenses.z";
/// voyager7.exe inflates the copy with the same cap as its other documentation.
const LIMIT: usize = 256 * 1024;

/// `LICENSE` in the packages: Voyager7's MIT licence and the distribution note.
pub fn license(root: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut text = fs::read(root.join("LICENSE"))?;
    text.push(b'\n');
    text.extend(fs::read(root.join("licenses/Distribution.txt"))?);
    Ok(text)
}

/// `NOTICE` in the packages: Ghostty's MIT notice, the sidecar and font
/// components, then every other bundled third-party component.
pub fn notice(root: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut text = fs::read(root.join("licenses/Ghostty-MIT.txt"))?;
    for line in [
        "Microsoft.Windows.Console.ConPTY 1.25.260930003: Copyright (c) Microsoft Corporation, MIT. See Microsoft-ConPTY-MIT.txt.",
        "OpenConsoleProxy.dll from Windows Terminal 1.25.2733.0 (the same build as the ConPTY package): Copyright (c) Microsoft Corporation, MIT. See Microsoft-ConPTY-MIT.txt.",
        "ANAKRON 8x12 bitmap font (v7-nostalgia; optional nostalgia pixel font component, fonts/anakron-8x12.v7bf.z): Copyright 2025 The ANAKRON Project Authors (https://github.com/molarmanful/anakron), SIL Open Font License 1.1; see fonts/ANAKRON-OFL.txt.",
        // The Nerd Font component's own notice: the Symbols Only font Ghostty embeds.
        "Symbols Nerd Font 3.4.0 (optional Nerd Font symbols component): Copyright (c) 2014 Ryan L McIntyre, MIT; see fonts/SymbolsNerdFont-LICENSE.txt. Its symbols come from the Nerd Fonts project (https://github.com/ryanoasis/nerd-fonts) and the icon sets it collects.",
    ] {
        text.push(b'\n');
        text.extend(line.as_bytes());
        text.push(b'\n');
    }
    // libghostty-vt's own dependencies, the Rust crates (cosmic-text and its
    // tree) and the licence texts they need.
    text.push(b'\n');
    text.extend(fs::read(root.join("licenses/Third-party.txt"))?);
    Ok(text)
}

/// What `+show-licenses` prints: both files, LF line ends, under headings.
pub fn embedded(root: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut text = b"LICENSE\n=======\n\n".to_vec();
    text.extend(license(root)?);
    text.extend(b"\nNOTICE\n======\n\n");
    text.extend(notice(root)?);
    let text = String::from_utf8(text)?.replace("\r\n", "\n");
    Ok(text.into_bytes())
}

pub fn licenses(check: bool) -> TaskResult {
    let root = Path::new(".");
    let text = embedded(root)?;
    if check {
        return if stored(root)? == text {
            Ok(())
        } else {
            Err(format!("{DATA} is stale; run cargo xtask licenses").into())
        };
    }
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&text, 10);
    fs::write(DATA, &packed)?;
    println!("{DATA}: {} bytes -> {} bytes", text.len(), packed.len());
    Ok(())
}

fn stored(root: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&fs::read(root.join(DATA))?, LIMIT)
        .map_err(|e| format!("{DATA}: {e:?}").into())
}

#[cfg(test)]
mod tests {
    use super::{embedded, stored};
    use std::path::Path;
    #[test]
    fn embedded_licenses_match_the_packaged_files() -> Result<(), Box<dyn std::error::Error>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert!(
            stored(&root)? == embedded(&root)?,
            "crates/voyager7/src/cli/data/licenses.z is stale; run cargo xtask licenses"
        );
        Ok(())
    }
}
