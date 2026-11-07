//! Pinned external shells used only by the Win10 acceptance run.
use crate::{TaskResult, run, vm_command};
use std::process::Command;
pub fn prepare() -> TaskResult {
    run(Command::new("python3").args(["-c", FETCH]))?;
    for (local, remote) in [
        (
            "build/vm-shells/PortableGit-2.51.2-64-bit.7z.exe",
            "git.7z.exe",
        ),
        (
            "build/vm-shells/nu-0.109.1-x86_64-pc-windows-msvc.zip",
            "nu.zip",
        ),
        ("xtask/src/package_shells.ps1", "shells.ps1"),
        ("xtask/src/package_check.sh", "check.sh"),
        ("xtask/src/package_check.nu", "check.nu"),
    ] {
        if remote == "git.7z.exe" || remote == "nu.zip" {
            let status = vm_command("win10")
                .args([
                    "exec",
                    &format!(r"if exist C:\v7\package\{remote} (exit /b 0) else (exit /b 1)"),
                ])
                .output()?;
            if status.status.success() {
                continue;
            }
        }
        run(vm_command("win10").args(["push", local, &format!(r"C:\v7\package\{remote}")]))?;
    }
    Ok(())
}
const FETCH: &str = r"
import pathlib, hashlib, urllib.request
root = pathlib.Path('build/vm-shells'); root.mkdir(parents=True, exist_ok=True)
for url, name, expected in [
 ('https://github.com/git-for-windows/git/releases/download/v2.51.2.windows.1/PortableGit-2.51.2-64-bit.7z.exe', 'PortableGit-2.51.2-64-bit.7z.exe', 'f5764d546ff9a2511b50ec4e20424c5f4669de1695abc3fa4128e7f7d4a7b2cd'),
 ('https://github.com/nushell/nushell/releases/download/0.109.1/nu-0.109.1-x86_64-pc-windows-msvc.zip', 'nu-0.109.1-x86_64-pc-windows-msvc.zip', '9e349288ce5b17ca514e0b3aeab64f50919a1a713c27c9e28c902c2cc7df50cf')]:
    path = root / name
    data = path.read_bytes() if path.exists() else urllib.request.urlopen(url, timeout=120).read()
    if hashlib.sha256(data).hexdigest() != expected: raise SystemExit('shell SHA-256 mismatch: ' + name)
    path.write_bytes(data)
    print(name, len(data), expected)
";
