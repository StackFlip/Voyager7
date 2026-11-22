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
    noto()?;
    conpty()?;
    anakron()?;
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
with zipfile.ZipFile(archive) as release:
    font = release.read('ttf/CascadiaMono.ttf')
    # Microsoft's Nerd Font build of the same face, for the optional component.
    nerd = release.read('ttf/CascadiaMonoNF.ttf')
nerd_sha = hashlib.sha256(nerd).hexdigest()
if len(nerd) != 2526924 or nerd_sha != '5b12cbef13b6de9e773f585917783583d40d944a2578c3dae99b5e4fd913a14e':
    sys.exit(f'CascadiaMonoNF.ttf mismatch: {len(nerd)} bytes, SHA-256 {nerd_sha}')
output = pathlib.Path('build/sidecar/fonts')
output.mkdir(parents=True, exist_ok=True)
license = pathlib.Path(license_path).read_bytes()
(output / 'CascadiaMono.ttf').write_bytes(font)
(output / 'LICENSE').write_bytes(license)
(output / 'CascadiaMonoNF.ttf').write_bytes(nerd)
# Its own copy of the same OFL text: the component can be chosen without the plain font.
(output / 'CascadiaMonoNF-LICENSE.txt').write_bytes(license)
print(f'Cascadia Mono v2407.24 variable (wght 200..700): {len(font)} bytes')
print(f'Cascadia Mono NF v2407.24 variable: {len(nerd)} bytes; SHA-256 {nerd_sha}')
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

/// Static upstream releases; SHA verification also covers cached downloads.
fn noto() -> TaskResult {
    const FILES: [(&str, &str, &str); 4] = [
        (
            "https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts/NotoColorEmoji.ttf",
            "NotoColorEmoji.ttf",
            "72a635cb3d2f3524c51620cdde406b217204e8a6a06c6a096ff8ed4b5fd6e27b",
        ),
        (
            "https://raw.githubusercontent.com/google/fonts/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji/NotoEmoji%5Bwght%5D.ttf",
            "NotoEmoji-Regular.ttf",
            "de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551",
        ),
        (
            "https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts/LICENSE",
            "NotoEmoji-OFL.txt",
            "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2",
        ),
        (
            "https://raw.githubusercontent.com/google/fonts/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji/OFL.txt",
            "NotoEmoji-Mono-OFL.txt",
            "500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b",
        ),
    ];
    for (url, name, hash) in FILES {
        let cached = format!("build/noto-{name}");
        fetch(url, &cached)?;
        run(Command::new("python3").args([
            "-c",
            r"
import hashlib, pathlib, sys
source, name, expected = sys.argv[1:]
data = pathlib.Path(source).read_bytes()
actual = hashlib.sha256(data).hexdigest()
if actual != expected:
    sys.exit(f'SHA-256 mismatch for {source}: {actual}; remove it and retry')
output = pathlib.Path('build/sidecar/fonts')
output.mkdir(parents=True, exist_ok=True)
(output / name).write_bytes(data)
print(f'{name}: {len(data)} bytes; SHA-256 {actual}')
",
            &cached,
            name,
            hash,
        ]))?;
    }
    Ok(())
}

/// ANAKRON, the `v7-nostalgia` pixel font: the checked-in table that
/// `cargo xtask anakron` packs from the pinned BDF, and its OFL notice. Both
/// ship in `fonts\` (the optional nostalgia font component); the exe loads the
/// table from there when nostalgia turns on.
fn anakron() -> TaskResult {
    let output = Path::new("build/sidecar/fonts");
    fs::create_dir_all(output)?;
    for (source, name) in [
        (crate::anakron::TABLE, crate::anakron::SIDECAR_TABLE),
        (crate::anakron::NOTICE, crate::anakron::SIDECAR_NOTICE),
    ] {
        let data = fs::read(source)?;
        fs::write(output.join(name), &data)?;
        println!("{name}: {} bytes", data.len());
    }
    Ok(())
}

/// Pinned unmodified Microsoft binaries and the MIT notice for redistribution.
fn conpty() -> TaskResult {
    const URL: &str = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/1.25.260930003/microsoft.windows.console.conpty.1.25.260930003.nupkg";
    const PACKAGE: &str = "build/Microsoft.Windows.Console.ConPTY.1.25.260930003.nupkg";
    fetch(URL, PACKAGE)?;
    run(Command::new("python3").args([
        "-c",
        r"
import hashlib, pathlib, sys, zipfile
package = pathlib.Path(sys.argv[1]).read_bytes()
if hashlib.sha256(package).hexdigest() != '02b07b349af66d801159bdf9e440d4a1ce78bb951f37fc8609731665afdae7ee':
    sys.exit('ConPTY package SHA-256 mismatch; refusing extraction')
output = pathlib.Path('build/sidecar/conpty')
output.mkdir(parents=True, exist_ok=True)
with zipfile.ZipFile(sys.argv[1]) as archive:
    for source, name, expected in [
        ('runtimes/win-x64/native/conpty.dll', 'conpty.dll', 'feeef341d891643c62d30b6b07800bc70f0bc148f44cb8c3bee84aa557ae805a'),
        ('build/native/runtimes/x64/OpenConsole.exe', 'OpenConsole.exe', '3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586')]:
        data = archive.read(source)
        if hashlib.sha256(data).hexdigest() != expected:
            sys.exit(f'ConPTY member SHA-256 mismatch: {name}')
        (output / name).write_bytes(data)
        print(f'{output / name}: {len(data)} bytes; SHA-256 {expected}')
(output / 'LICENSE.txt').write_bytes(pathlib.Path('licenses/ConPTY-MIT.txt').read_bytes())
", PACKAGE,
    ]))
}
