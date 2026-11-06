//! Pinned, verified font sidecars. Python supplies ZIP/SHA-256 without Rust deps.
use crate::{TaskResult, run};
use std::{fs, path::Path, process::Command};
const RELEASE: &str = "https://github.com/microsoft/cascadia-code/releases/download/v2407.24/CascadiaCode-2407.24.zip";
const ARCHIVE: &str = "build/CascadiaCode-2407.24.zip";
const LICENSE: &str = "https://raw.githubusercontent.com/microsoft/cascadia-code/v2407.24/LICENSE";
const LICENSE_PATH: &str = "build/CascadiaCode-2407.24.LICENSE";
const ARCHIVE_SHA: &str = "e67a68ee3386db63f48b9054bd196ea752bc6a4ebb4df35adce6733da50c8474";
const LICENSE_SHA: &str = "51882cd3cdba4e16f220f44ddb08a635c38c44ea6e0975db2574f4be6f958238";

pub fn sidecar() -> TaskResult {
    fs::create_dir_all("build")?;
    fetch(RELEASE, ARCHIVE)?;
    fetch(LICENSE, LICENSE_PATH)?;
    run(Command::new("python3")
        .arg("-c")
        .arg(
            r"
import hashlib, pathlib, sys, zipfile
archive, license_path, archive_sha, license_sha = sys.argv[1:]
for path, expected in [(archive, archive_sha), (license_path, license_sha)]:
    actual = hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()
    if actual != expected:
        sys.exit(f'SHA-256 mismatch for {path}: {actual}; remove it and retry')
# Verify both inputs before writing any shipping output; extract named members only.
font = zipfile.ZipFile(archive).read('ttf/CascadiaMono.ttf')
output = pathlib.Path('build/sidecar/fonts')
output.mkdir(parents=True, exist_ok=True)
(output / 'CascadiaMono.ttf').write_bytes(font)
(output / 'LICENSE').write_bytes(pathlib.Path(license_path).read_bytes())
print(f'Cascadia Mono v2407.24 variable (wght 200..700): {len(font)} bytes')
print(f'archive SHA-256: {archive_sha}')
",
        )
        .args([ARCHIVE, LICENSE_PATH, ARCHIVE_SHA, LICENSE_SHA]))
}
fn fetch(url: &str, path: &str) -> TaskResult {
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
    Ok(())
}
