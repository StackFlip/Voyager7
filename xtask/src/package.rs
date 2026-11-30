//! Deterministic ZIP and appended, bounded zlib payloads for the native setup.
use crate::{EXE, TARGET, TaskResult, check_imports, run};
use std::{fs, process::Command};
const RELEASE: &str = "target/x86_64-pc-windows-gnu/release";
pub fn package() -> TaskResult {
    crate::sidecar::sidecar()?;
    crate::hook::build()?;
    run(Command::new("cargo")
        .env_remove("VOYAGER7_SETUP_TEST_ID")
        .args([
            "build",
            "--release",
            "--target",
            TARGET,
            "-p",
            "voyager7",
            "-p",
            "voyager7-console",
            "-p",
            "voyager7-setup",
        ]))?;
    check_imports(&[
        EXE.into(),
        format!("{RELEASE}/voyager7-console.exe"),
        format!("{RELEASE}/voyager7-setup.exe"),
    ])?;
    crate::size::size()?;
    fs::create_dir_all("dist")?;
    run(Command::new("python3").args(["-c", ARCHIVES, env!("CARGO_PKG_VERSION")]))
}
const ARCHIVES: &str = r"
import pathlib, struct, sys, zipfile, zlib, lzma, hashlib
root = pathlib.Path('.')
release = root / 'target/x86_64-pc-windows-gnu/release'
dist = root / 'dist'
version = sys.argv[1]
def pe(data):
    data = bytearray(data)
    offset = struct.unpack_from('<I', data, 60)[0]
    data[offset + 8:offset + 12] = bytes(4)
    return bytes(data)
hook = (root / 'build/h8/v7-hook.dll').read_bytes()
# The exe's own hook copy (hook_overlay.rs): zlib DLL, SHA-256 of the DLL, length, magic.
packed_hook = zlib.compress(hook, 9)
app = pe((release / 'voyager7.exe').read_bytes()) + packed_hook + hashlib.sha256(hook).digest() + struct.pack('<I', len(packed_hook)) + b'V7HOOK02'
files = [('voyager7.exe', 0, app),
         ('voyager7.com', 0, pe((release / 'voyager7-console.exe').read_bytes())),
         ('LICENSE', 0, (root / 'LICENSE').read_bytes() + b'\n' + (root / 'licenses/Distribution.txt').read_bytes()),
         ('NOTICE', 0, (root / 'licenses/Ghostty-MIT.txt').read_bytes())]
files.append(('v7-hook.dll', 0, (root / 'build/h8/v7-hook.dll').read_bytes()))
# The default-terminal hook Explorer loads where Windows has no delegation (ADR 0015).
files.append(('v7-defterm.dll', 0, (root / 'build/h8/v7-defterm.dll').read_bytes()))
conpty = root / 'build/sidecar/conpty'
for name, expected in [('conpty.dll', 'feeef341d891643c62d30b6b07800bc70f0bc148f44cb8c3bee84aa557ae805a'), ('OpenConsole.exe', '3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586'), ('OpenConsoleProxy.dll', 'c83f033fa96c4f16eeed838df4379b61b7330d2334db02f21da8bb69ca98b30a')]:
    data = (conpty / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != expected: raise SystemExit('ConPTY hash mismatch: ' + name)
    files.append((name, 3, data))
files.append(('Microsoft-ConPTY-MIT.txt', 3, (conpty / 'LICENSE.txt').read_bytes()))
notice = files[3][2] + b'\nMicrosoft.Windows.Console.ConPTY 1.25.260930003: Copyright (c) Microsoft Corporation, MIT. See Microsoft-ConPTY-MIT.txt.\n'
notice += b'\nOpenConsoleProxy.dll from Windows Terminal 1.25.2733.0 (the same build as the ConPTY package): Copyright (c) Microsoft Corporation, MIT. See Microsoft-ConPTY-MIT.txt.\n'
notice += b'\nANAKRON 8x12 bitmap font (v7-nostalgia; optional nostalgia pixel font component, fonts/anakron-8x12.v7bf.z): Copyright 2025 The ANAKRON Project Authors (https://github.com/molarmanful/anakron), SIL Open Font License 1.1; see fonts/ANAKRON-OFL.txt.\n'
# The Nerd Font component's own notice: the Symbols Only font Ghostty embeds.
notice += b'\nSymbols Nerd Font 3.4.0 (optional Nerd Font symbols component): Copyright (c) 2014 Ryan L McIntyre, MIT; see fonts/SymbolsNerdFont-LICENSE.txt. Its symbols come from the Nerd Fonts project (https://github.com/ryanoasis/nerd-fonts) and the icon sets it collects.\n'
# Every other bundled third-party component: libghostty-vt's own dependencies,
# the Rust crates (cosmic-text and its tree) and the licence texts they need.
notice += b'\n' + (root / 'licenses/Third-party.txt').read_bytes()
files[3] = ('NOTICE', 0, notice)
# Categories: 0 core, 1 terminal font, 2 emoji font, 3 ConPTY, 4 Nerd Font
# symbols (setup checks 4 by default, /nonerdfont opts out; the portable ZIP carries it),
# 5 ANAKRON, the v7-nostalgia pixel font (checked by default, /noanakron opts out;
# in the ZIP, never in standalone-min, which then draws nostalgia with Terminal).
font_categories = {'CascadiaMono.ttf': 1, 'LICENSE': 1, 'SymbolsNerdFont-Regular.ttf': 4, 'SymbolsNerdFont-LICENSE.txt': 4,
                   'anakron-8x12.v7bf.z': 5, 'ANAKRON-OFL.txt': 5,
                   'NotoColorEmoji.ttf': 2, 'NotoEmoji-Regular.ttf': 2, 'NotoEmoji-OFL.txt': 2, 'NotoEmoji-Mono-OFL.txt': 2}
fonts_dir = sorted((root / 'build/sidecar/fonts').iterdir())
if sorted(p.name for p in fonts_dir) != sorted(font_categories): raise SystemExit('unexpected sidecar fonts: ' + ', '.join(p.name for p in fonts_dir))
for path in fonts_dir:
    files.append(('fonts/' + path.name, font_categories[path.name], path.read_bytes()))
# Win7 Notepad shows LF-only text as one line; shipped text files use CRLF.
def crlf(name, data):
    text = name.split('/')[-1] in ('LICENSE', 'NOTICE') or name.endswith('.txt')
    return data.replace(b'\r\n', b'\n').replace(b'\n', b'\r\n') if text else data
files = [(name, category, crlf(name, data)) for name, category, data in files]
if len(files) > 64 or any(len(data) > 16 * 1024 * 1024 for _, _, data in files):
    raise SystemExit('package exceeds runtime record/file limits')
with zipfile.ZipFile(dist / f'voyager7-{version}-win64.zip', 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for name, category, data in files:
        info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        info.create_system = 0
        info.external_attr = 0x20
        archive.writestr(info, data, compresslevel=9)
(dist / f'voyager7-{version}-win64-standalone-min.exe').write_bytes(files[0][2])
stub = pe((release / 'voyager7-setup.exe').read_bytes())
(root / 'build/Voyager7-Setup-stub.exe').write_bytes(stub)
(root / 'build/voyager7.com').write_bytes(files[1][2])
for fonts, output in [(True, dist / 'Voyager7-Setup.exe'), (False, root / 'build/Voyager7-Setup-nofonts.exe')]:
    raw = bytearray()
    for name, category, data in files:
        if category in (1, 2, 4, 5) and not fonts: continue
        name = name.replace('/', chr(92)).encode()
        raw += struct.pack('<HIB', len(name), len(data), category) + name + data
    if len(raw) > 32 * 1024 * 1024: raise SystemExit('payload exceeds decoder cap')
    packed = zlib.compress(raw, 9)
    setup = len(stub) + len(packed) + 16
    if setup > 16 * 1024 * 1024: raise SystemExit(f'setup {setup} bytes exceeds the 16 MiB file reader cap by {setup - 16 * 1024 * 1024}')
    output.write_bytes(stub + packed + struct.pack('<Q', len(packed)) + b'V7PKG001')
    xz = lzma.compress(raw, preset=9 | lzma.PRESET_EXTREME)
    print(f'fonts={fonts}: raw {len(raw)}, deflate {len(packed)}, xz -9e {len(xz)}, stub {len(stub)}; setup {setup} bytes, {16 * 1024 * 1024 - setup} under the file reader cap')
for path in sorted(dist.iterdir()):
    print(f'{path}: {path.stat().st_size} bytes sha256={hashlib.sha256(path.read_bytes()).hexdigest()}')
";
