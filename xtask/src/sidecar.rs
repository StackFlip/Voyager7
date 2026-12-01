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
    fetch(RELEASE, ARCHIVE, ARCHIVE_SHA)?;
    fetch(LICENSE, LICENSE_PATH, LICENSE_SHA)?;
    noto()?;
    conpty()?;
    anakron()?;
    symbols()?;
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
output = pathlib.Path('build/sidecar/fonts')
output.mkdir(parents=True, exist_ok=True)
license = pathlib.Path(license_path).read_bytes()
(output / 'CascadiaMono.ttf').write_bytes(font)
(output / 'LICENSE').write_bytes(license)
# Symbols Nerd Font replaced the Cascadia Mono NF component; drop its old files.
for stale in ('CascadiaMonoNF.ttf', 'CascadiaMonoNF-LICENSE.txt'):
    (output / stale).unlink(missing_ok=True)
print(f'Cascadia Mono v2407.24 variable (wght 200..700): {len(font)} bytes')
print(f'archive SHA-256: {archive_sha}')
",
        )
        .args([ARCHIVE, LICENSE_PATH, ARCHIVE_SHA, LICENSE_SHA]))
}
/// Download `url` to `path` unless a file with the pinned SHA-256 is already
/// there. A cached file that does not match (stale, or cut short) is deleted
/// and fetched again once; a download that does not match is an error. curl
/// gives up on a slow connect, a stalled transfer and a whole transfer that
/// runs too long, and retries a bounded number of times.
fn fetch(url: &str, path: &str, sha: &str) -> TaskResult {
    if Path::new(path).exists() {
        if sha256(path)? == sha {
            return Ok(());
        }
        println!("{path}: SHA-256 differs from the pin; downloading it again");
        fs::remove_file(path)?;
    }
    let temporary = format!("{path}.download");
    run(Command::new("curl").args([
        "--fail",
        "--location",
        "--silent",
        "--show-error",
        "--connect-timeout",
        "30",
        // Abort a transfer slower than 10 KB/s for a minute; the largest
        // file (Cascadia, 143 MiB) gets 15 minutes per attempt.
        "--speed-limit",
        "10000",
        "--speed-time",
        "60",
        "--max-time",
        "900",
        "--retry",
        "3",
        "--retry-delay",
        "10",
        "--output",
        &temporary,
        url,
    ]))?;
    let actual = sha256(&temporary)?;
    if actual != sha {
        fs::remove_file(&temporary)?;
        return Err(format!("SHA-256 mismatch for {url}: {actual}, pinned {sha}").into());
    }
    fs::rename(temporary, path)?;
    Ok(())
}
fn sha256(path: &str) -> Result<String, Box<dyn std::error::Error>> {
    let output = Command::new("python3")
        .args([
            "-c",
            "import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], 'rb').read()).hexdigest())",
            path,
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!("SHA-256 of {path} failed").into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().into())
}

/// Symbols Nerd Font 3.4.0, the Nerd Font component: the exact archive Ghostty
/// pins (`vendor/ghostty/build.zig.zon`, `nerd_fonts_symbols_only`), whose
/// non-Mono font Ghostty embeds as its symbol fallback. MIT.
fn symbols() -> TaskResult {
    const URL: &str = "https://deps.files.ghostty.org/NerdFontsSymbolsOnly-3.4.0.tar.gz";
    const ARCHIVE: &str = "build/NerdFontsSymbolsOnly-3.4.0.tar.gz";
    const SHA: &str = "1164d1b956d4bde248d7b2f0998c43cc94f5202431a1564a793895b1e73b0d04";
    fetch(URL, ARCHIVE, SHA)?;
    run(Command::new("python3").args([
        "-c",
        r"
import hashlib, pathlib, sys, tarfile
archive = pathlib.Path(sys.argv[1])
if hashlib.sha256(archive.read_bytes()).hexdigest() != '1164d1b956d4bde248d7b2f0998c43cc94f5202431a1564a793895b1e73b0d04':
    sys.exit(f'SHA-256 mismatch for {archive}; remove it and retry')
output = pathlib.Path('build/sidecar/fonts')
output.mkdir(parents=True, exist_ok=True)
members = [('./SymbolsNerdFont-Regular.ttf', 'SymbolsNerdFont-Regular.ttf', '71db104aa66567d0efe0b98758f9dfc1895573a453fe85fb53d1c38544a55106'),
           ('./LICENSE', 'SymbolsNerdFont-LICENSE.txt', '84a7a98c82140fb12c37fe42b93805baa16024cb3e5acc599b7ffe612c55d847')]
with tarfile.open(archive) as release:
    # Read named members only; nothing is extracted by path.
    data = {name: release.extractfile(source).read() for source, name, _ in members}
for _, name, expected in members:
    if hashlib.sha256(data[name]).hexdigest() != expected:
        sys.exit(f'Symbols Nerd Font member SHA-256 mismatch: {name}')
for _, name, expected in members:
    (output / name).write_bytes(data[name])
    print(f'{name}: {len(data[name])} bytes; SHA-256 {expected}')
",
        ARCHIVE,
    ]))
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
        fetch(url, &cached, hash)?;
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
/// The `ConPTY` package has no handoff proxy/stub; Windows Terminal's release
/// archive of the same build (its `OpenConsole.exe` is byte-identical) has
/// `OpenConsoleProxy.dll`, which the default-terminal handoff needs (ADR 0014).
fn conpty() -> TaskResult {
    const URL: &str = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/1.25.260930003/microsoft.windows.console.conpty.1.25.260930003.nupkg";
    const PACKAGE: &str = "build/Microsoft.Windows.Console.ConPTY.1.25.260930003.nupkg";
    const TERMINAL_URL: &str = "https://github.com/microsoft/terminal/releases/download/v1.25.2733.0/Microsoft.WindowsTerminal_1.25.2733.0_x64.zip";
    const TERMINAL: &str = "build/Microsoft.WindowsTerminal_1.25.2733.0_x64.zip";
    fetch(
        URL,
        PACKAGE,
        "02b07b349af66d801159bdf9e440d4a1ce78bb951f37fc8609731665afdae7ee",
    )?;
    fetch(
        TERMINAL_URL,
        TERMINAL,
        "bf3ef2012f6c44d8340a4c58125acc9498d19b580f9890dc043cdf831852e796",
    )?;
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
terminal = pathlib.Path(sys.argv[2]).read_bytes()
if hashlib.sha256(terminal).hexdigest() != 'bf3ef2012f6c44d8340a4c58125acc9498d19b580f9890dc043cdf831852e796':
    sys.exit('Windows Terminal archive SHA-256 mismatch; refusing extraction')
with zipfile.ZipFile(sys.argv[2]) as archive:
    # Same build as the ConPTY package: its OpenConsole.exe matches byte for byte.
    if hashlib.sha256(archive.read('terminal-1.25.2733.0/OpenConsole.exe')).hexdigest() != '3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586':
        sys.exit('Windows Terminal OpenConsole.exe is not the ConPTY package build')
    data = archive.read('terminal-1.25.2733.0/OpenConsoleProxy.dll')
    if hashlib.sha256(data).hexdigest() != 'c83f033fa96c4f16eeed838df4379b61b7330d2334db02f21da8bb69ca98b30a':
        sys.exit('OpenConsoleProxy.dll SHA-256 mismatch')
    (output / 'OpenConsoleProxy.dll').write_bytes(data)
    print(f'{output}/OpenConsoleProxy.dll: {len(data)} bytes')
(output / 'LICENSE.txt').write_bytes(pathlib.Path('licenses/ConPTY-MIT.txt').read_bytes())
", PACKAGE, TERMINAL,
    ]))
}
