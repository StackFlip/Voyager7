//! Build the independently loaded hook artifact and enforce its import boundary.
use crate::{TARGET, TaskResult, check_imports, run};
use std::{fs, io::Write, process::Command};

pub fn build() -> TaskResult {
    let features = if std::env::var_os("VOYAGER7_HOOK_LOADER_EXPERIMENT").is_some() {
        "dll,loader-experiment"
    } else {
        "dll"
    };
    run(Command::new("cargo").args([
        "build",
        "--release",
        "--target",
        TARGET,
        "-p",
        "v7-hook",
        "--features",
        features,
        "--example",
        "v7_hook_dll",
    ]))?;
    fs::create_dir_all("build/h8")?;
    let dll = "build/h8/v7-hook.dll";
    fs::copy(
        "target/x86_64-pc-windows-gnu/release/examples/v7_hook_dll.dll",
        dll,
    )?;
    kernel32_only(dll)?;
    // The default-terminal hook Explorer loads (ADR 0015), and its VM test host.
    run(Command::new("cargo").args([
        "build",
        "--release",
        "--target",
        TARGET,
        "-p",
        "v7-defterm",
        "--features",
        "dll",
        "--example",
        "v7_defterm_dll",
        "--example",
        "v7dt_host",
    ]))?;
    let defterm = "build/h8/v7-defterm.dll";
    fs::copy(
        "target/x86_64-pc-windows-gnu/release/examples/v7_defterm_dll.dll",
        defterm,
    )?;
    kernel32_only(defterm)
}

/// Check the Win7 allowlist and the stricter hook boundary: kernel32 only.
fn kernel32_only(dll: &str) -> TaskResult {
    check_imports(&[dll.into()])?;
    let output = Command::new("llvm-readobj")
        .args(["--coff-imports", dll])
        .output()?;
    if !output.status.success() {
        return Err("cannot inspect hook DLL imports".into());
    }
    let report = String::from_utf8(output.stdout)?;
    for line in report.lines() {
        if let Some(name) = line.trim().strip_prefix("Name: ")
            && !name.eq_ignore_ascii_case("kernel32.dll")
        {
            return Err(format!("hook DLL imports forbidden library {name}").into());
        }
    }
    println!(
        "Hook DLL: {dll}, {} bytes, kernel32 imports only",
        fs::metadata(dll)?.len()
    );
    Ok(())
}

/// Run the development observer in a fresh console owned by our scheduled task.
pub fn probe(domain: &str) -> TaskResult {
    use crate::vm_command;
    build()?;
    run(Command::new("cargo").args([
        "build",
        "--release",
        "--target",
        TARGET,
        "-p",
        "v7-hook",
        "--features",
        "dll",
        "--example",
        "h8_probe",
    ]))?;
    fixtures()?;
    let executable = "target/x86_64-pc-windows-gnu/release/examples/h8_probe.exe";
    check_imports(&[executable.into()])?;
    let session = vm_command(domain).args(["exec", "query user"]).output()?;
    if !String::from_utf8_lossy(&session.stdout).contains("Active") {
        return Err("guest has no active owner session; stopping VM work".into());
    }
    run(vm_command(domain).args(["exec", r"if not exist C:\v7\b8\h8 mkdir C:\v7\b8\h8"]))?;
    run(vm_command(domain).args(["push", executable, r"C:\v7\b8\h8\h8_probe.exe"]))?;
    run(vm_command(domain).args(["push", "build/h8/v7-hook.dll", r"C:\v7\b8\h8\v7-hook.dll"]))?;
    run(vm_command(domain).args([
        "push",
        "build/h8/late-writer.dll",
        r"C:\v7\b8\h8\late-writer.dll",
    ]))?;
    run(vm_command(domain).args([
        "exec",
        r"if exist C:\v7\b8\h8\probe.csv del C:\v7\b8\h8\probe.csv",
    ]))?;
    run(vm_command(domain).args(["push", "build/h8/h8-child.exe", r"C:\v7\b8\h8\h8-child.exe"]))?;
    run(vm_command(domain).args(["push", "build/h8/h8-wow64.exe", r"C:\v7\b8\h8\h8-wow64.exe"]))?;
    let xml = r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT1M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>C:\v7\b8\h8\h8_probe.exe</Command></Exec></Actions></Task>"#;
    let mut encoded = vec![0xff, 0xfe];
    for unit in xml.encode_utf16() {
        encoded.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write("build/h8/task.xml", encoded)?;
    run(vm_command(domain).args(["push", "build/h8/task.xml", r"C:\v7\b8\h8\task.xml"]))?;
    run(vm_command(domain).args([
        "exec",
        r"schtasks /create /tn Voyager7H8Probe /xml C:\v7\b8\h8\task.xml /f",
    ]))?;
    run(vm_command(domain).args(["exec", r"schtasks /run /tn Voyager7H8Probe"]))?;
    let result = collect_probe(domain);
    if result
        .as_ref()
        .err()
        .is_some_and(|error| error.is::<InactiveSession>())
    {
        return result;
    }
    wait_finished(domain, "Voyager7H8Probe")?;
    let cleanup =
        run(vm_command(domain).args(["exec", r"schtasks /delete /tn Voyager7H8Probe /f"]));
    let removed = run(vm_command(domain).args(["exec", r"rmdir /s /q C:\v7\b8\h8"]));
    result?;
    cleanup?;
    removed
}
pub fn suite(domain: &str, mode: &str) -> TaskResult {
    use crate::vm_command;
    if !["win7", "win10"].contains(&domain)
        || !["soak", "fault", "micro", "throughput"].contains(&mode)
    {
        return Err(
            "usage: cargo xtask vm-hook-suite {win7|win10} {soak|fault|micro|throughput}".into(),
        );
    }
    let _sweep = Sweep::begin(domain, mode)?;
    build()?;
    fixtures()?;
    run(Command::new("cargo").args([
        "build",
        "--release",
        "--target",
        TARGET,
        "-p",
        "v7-hook",
        "--features",
        "dll,fault-tests",
        "--example",
        "h8_suite",
    ]))?;
    let executable = "target/x86_64-pc-windows-gnu/release/examples/h8_suite.exe";
    check_imports(&[executable.into()])?;
    let session = vm_command(domain).args(["exec", "query user"]).output()?;
    if !String::from_utf8_lossy(&session.stdout).contains("Active") {
        return Err("guest is not in an active owner session".into());
    }
    run(vm_command(domain).args(["exec", r"if not exist C:\v7\b8\h8 mkdir C:\v7\b8\h8"]))?;
    for (host, guest) in [
        (executable, "h8_suite.exe"),
        ("build/h8/v7-hook.dll", "v7-hook.dll"),
        ("build/h8/h8-child.exe", "h8-child.exe"),
        ("build/h8/h8-workload.exe", "h8-workload.exe"),
    ] {
        run(vm_command(domain).args(["push", host, &format!(r"C:\v7\b8\h8\{guest}")]))?;
    }
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT40M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>C:\v7\b8\h8\h8_suite.exe</Command><Arguments>{mode}</Arguments></Exec></Actions></Task>"#
    );
    let mut encoded = vec![0xff, 0xfe];
    for unit in xml.encode_utf16() {
        encoded.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write("build/h8/suite.xml", encoded)?;
    run(vm_command(domain).args(["push", "build/h8/suite.xml", r"C:\v7\b8\h8\suite.xml"]))?;
    run(vm_command(domain).args([
        "exec",
        r"schtasks /create /tn Voyager7H8Suite /xml C:\v7\b8\h8\suite.xml /f",
    ]))?;
    run(vm_command(domain).args([
        "exec",
        r"if exist C:\v7\b8\h8\results.csv del C:\v7\b8\h8\results.csv",
    ]))?;
    run(vm_command(domain).args(["exec", r"schtasks /run /tn Voyager7H8Suite"]))?;
    let result = collect_suite(domain, mode);
    if result
        .as_ref()
        .err()
        .is_some_and(|error| error.is::<InactiveSession>())
    {
        return result;
    }
    wait_finished(domain, "Voyager7H8Suite")?;
    let cleaned = cleanup_suite(domain);
    result?;
    cleaned
}
fn cleanup_suite(domain: &str) -> TaskResult {
    let deleted =
        run(crate::vm_command(domain).args(["exec", r"schtasks /delete /tn Voyager7H8Suite /f"]));
    let removed = run(crate::vm_command(domain).args(["exec", r"rmdir /s /q C:\v7\b8\h8"]));
    deleted?;
    removed
}
fn collect_suite(domain: &str, mode: &str) -> TaskResult {
    let path = format!("build/h8/{domain}-{mode}.csv");
    if std::path::Path::new(&path).exists() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        fs::create_dir_all("build/h8/runs")?;
        fs::copy(&path, format!("build/h8/runs/{domain}-{mode}-{stamp}.csv"))?;
    }
    for attempt in 0..480 {
        let output = crate::vm_command(domain)
            .args([
                "exec",
                r"if exist C:\v7\b8\h8\results.csv type C:\v7\b8\h8\results.csv",
            ])
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        if !text.is_empty() {
            fs::write(&path, text.as_bytes())?;
        }
        if let Some(done) = text.lines().find(|line| line.starts_with("DONE,suite,")) {
            println!("{domain} {mode}: {done}; saved {path}");
            if done.trim() != "DONE,suite,0,0" {
                return Err("guest suite failed".into());
            }
            return Ok(());
        }
        if attempt % 6 == 0 {
            let session = crate::vm_command(domain)
                .args(["exec", "query user"])
                .output()?;
            if !String::from_utf8_lossy(&session.stdout).contains("Active") {
                return Err(Box::new(InactiveSession));
            }
            println!("{domain} {mode}: {} rows collected", text.lines().count());
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    Err("guest suite exceeded its 40-minute deadline".into())
}

pub(super) fn fixtures() -> TaskResult {
    run(Command::new("zig")
        .arg("cc")
        .args(["-isystem", &crate::desktop::zig_headers()?])
        .args([
            "-target",
            "x86_64-windows.win7-gnu",
            "-Os",
            "-nostdlib",
            "-shared",
            "-Wl,--entry,mainCRTStartup",
            "xtask/src/hook_late_writer.c",
            "-lkernel32",
            "-o",
            "build/h8/late-writer.dll",
        ]))?;
    run(Command::new("zig")
        .arg("cc")
        .args(["-isystem", &crate::desktop::zig_headers()?])
        .args([
            "-target",
            "x86_64-windows.win7-gnu",
            "-Os",
            "-fno-builtin",
            "-nostdlib",
            "-Wl,--entry,mainCRTStartup",
            "-Wl,--subsystem,console",
            "xtask/src/hook_child.c",
            "-lkernel32",
            "-o",
            "build/h8/h8-child.exe",
        ]))?;
    check_imports(&["build/h8/h8-child.exe".into()])?;
    check_imports(&["build/h8/late-writer.dll".into()])?;
    run(Command::new("zig")
        .arg("cc")
        .args(["-isystem", &crate::desktop::zig_headers()?])
        .args([
            "-target",
            "x86-windows.win7-gnu",
            "-Os",
            "-fno-builtin",
            "-nostdlib",
            "-Wl,--entry,mainCRTStartup",
            "-Wl,--subsystem,console",
            "xtask/src/hook_child.c",
            "-lkernel32",
            "-o",
            "build/h8/h8-wow64.exe",
        ]))?;
    run(Command::new("zig")
        .arg("cc")
        .args(["-isystem", &crate::desktop::zig_headers()?])
        .args([
            "-target",
            "x86_64-windows.win7-gnu",
            "-Os",
            "-fno-builtin",
            "-nostdlib",
            "-Wl,--entry,mainCRTStartup",
            "-Wl,--subsystem,console",
            "xtask/src/hook_workload.c",
            "-lkernel32",
            "-o",
            "build/h8/h8-workload.exe",
        ]))?;
    check_imports(&["build/h8/h8-workload.exe".into()])?;
    check_imports(&["build/h8/h8-wow64.exe".into()])?;
    Ok(())
}
fn collect_probe(domain: &str) -> TaskResult {
    for _ in 0..30 {
        let output = crate::vm_command(domain)
            .args([
                "exec",
                r"if exist C:\v7\b8\h8\probe.csv type C:\v7\b8\h8\probe.csv",
            ])
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        if text.contains("status,modules") {
            let path = format!("build/h8/{domain}-probe.csv");
            fs::write(&path, text.as_bytes())?;
            println!("{domain}: {text}");
            if text
                .lines()
                .nth(1)
                .and_then(|line| line.split(',').nth(4))
                .map(str::trim)
                != Some("0")
            {
                return Err(format!("guest hook coverage probe failed; see {path}").into());
            }
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    Err("probe did not produce its result within 30 seconds".into())
}

struct Sweep(Option<std::path::PathBuf>);
impl Sweep {
    fn begin(domain: &str, mode: &str) -> Result<Self, Box<dyn std::error::Error>> {
        if domain != "win7" || mode == "fault" {
            return Ok(Self(None));
        }
        fs::create_dir_all("build/h8")?;
        let path = std::path::PathBuf::from("build/h8/sweep.active");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let marker = Self(Some(path));
        writeln!(file, "{} {mode}", std::process::id())?;
        Ok(marker)
    }
}
impl Drop for Sweep {
    fn drop(&mut self) {
        if let Some(path) = &self.0
            && let Err(error) = fs::remove_file(path)
        {
            eprintln!("cannot remove sweep marker: {error}");
        }
    }
}

#[derive(Debug)]
struct InactiveSession;
impl std::fmt::Display for InactiveSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("guest lost its active owner session; stopping VM work immediately")
    }
}
impl std::error::Error for InactiveSession {}

fn wait_finished(domain: &str, name: &str) -> TaskResult {
    for _ in 0..30 {
        let output = crate::vm_command(domain)
            .args(["exec", &format!("schtasks /query /tn {name} /fo list /v")])
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        if text.contains("Ready") {
            return Ok(());
        }
        let session = crate::vm_command(domain)
            .args(["exec", "query user"])
            .output()?;
        if !String::from_utf8_lossy(&session.stdout).contains("Active") {
            return Err(Box::new(InactiveSession));
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    Err("owned scheduled task did not finish after writing its report".into())
}
