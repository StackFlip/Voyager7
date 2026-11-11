//! Build the independently loaded hook artifact and enforce its import boundary.
use crate::{TARGET, TaskResult, check_imports, run};
use std::{fs, process::Command};

pub fn build() -> TaskResult {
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
        "v7_hook_dll",
    ]))?;
    fs::create_dir_all("build/h8")?;
    let dll = "build/h8/v7-hook.dll";
    fs::copy(
        "target/x86_64-pc-windows-gnu/release/examples/v7_hook_dll.dll",
        dll,
    )?;
    check_imports(&[dll.into()])?;
    // Enforce the stricter hook boundary in addition to the general Win7 allowlist.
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
    check_imports(&["build/h8/late-writer.dll".into()])?;
    let executable = "target/x86_64-pc-windows-gnu/release/examples/h8_probe.exe";
    check_imports(&[executable.into()])?;
    let session = vm_command(domain).args(["exec", "query user"]).output()?;
    if !String::from_utf8_lossy(&session.stdout).contains("Active") {
        return Err("guest has no active owner session; stopping VM work".into());
    }
    run(vm_command(domain).args(["exec", r"if not exist C:\v7\h8 mkdir C:\v7\h8"]))?;
    run(vm_command(domain).args(["push", executable, r"C:\v7\h8\h8_probe.exe"]))?;
    run(vm_command(domain).args(["push", "build/h8/v7-hook.dll", r"C:\v7\h8\v7-hook.dll"]))?;
    run(vm_command(domain).args([
        "push",
        "build/h8/late-writer.dll",
        r"C:\v7\h8\late-writer.dll",
    ]))?;
    run(vm_command(domain).args([
        "exec",
        r"if exist C:\v7\h8\probe.csv del C:\v7\h8\probe.csv",
    ]))?;
    let xml = r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><ExecutionTimeLimit>PT1M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>C:\v7\h8\h8_probe.exe</Command></Exec></Actions></Task>"#;
    let mut encoded = vec![0xff, 0xfe];
    for unit in xml.encode_utf16() {
        encoded.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write("build/h8/task.xml", encoded)?;
    run(vm_command(domain).args(["push", "build/h8/task.xml", r"C:\v7\h8\task.xml"]))?;
    run(vm_command(domain).args([
        "exec",
        r"schtasks /create /tn Voyager7H8Probe /xml C:\v7\h8\task.xml /f",
    ]))?;
    run(vm_command(domain).args(["exec", r"schtasks /run /tn Voyager7H8Probe"]))?;
    let result = collect_probe(domain);
    let cleanup =
        run(vm_command(domain).args(["exec", r"schtasks /delete /tn Voyager7H8Probe /f"]));
    let removed = run(vm_command(domain).args(["exec", r"rmdir /s /q C:\v7\h8"]));
    result?;
    cleanup?;
    removed
}
fn collect_probe(domain: &str) -> TaskResult {
    for _ in 0..30 {
        let output = crate::vm_command(domain)
            .args([
                "exec",
                r"if exist C:\v7\h8\probe.csv type C:\v7\h8\probe.csv",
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
