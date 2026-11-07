//! Package acceptance runs via Sal's `InteractiveToken`, never SYSTEM's HKCU.
use crate::{TaskResult, check_imports, run, vm_command};
use std::{fs, process::Command};
pub fn vm_package() -> TaskResult {
    run_package(false)
}
pub fn vm_shells() -> TaskResult {
    run_package(true)
}
fn run_package(shells: bool) -> TaskResult {
    fs::create_dir_all("build/vm-package")?;
    let output = Command::new("zig").arg("env").output()?;
    let environment = String::from_utf8(output.stdout)?;
    let library = environment
        .lines()
        .find(|line| line.contains(".lib_dir ="))
        .and_then(|line| line.split('"').nth(1))
        .ok_or("zig lib_dir")?;
    for (source, output) in [
        ("package_console_probe.c", "console-probe.exe"),
        ("package_resolve_probe.c", "resolve-probe.exe"),
    ] {
        run(Command::new("zig").args([
            "cc",
            "-isystem",
            &format!("{library}/libc/include/any-windows-any"),
            "-target",
            "x86_64-windows.win7-gnu",
            "-Os",
            "-nostdlib",
            "-Wl,--entry,mainCRTStartup",
            if source == "package_console_probe.c" {
                "-Wl,--subsystem,windows"
            } else {
                "-Wl,--subsystem,console"
            },
            &format!("xtask/src/{source}"),
            "-lkernel32",
            "-o",
            &format!("build/vm-package/{output}"),
        ]))?;
        check_imports(&[format!("build/vm-package/{output}")])?;
    }
    fs::write(
        "build/vm-package/probe.ps1",
        include_str!("package_probe.ps1"),
    )?;
    let xml = r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Triggers/><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\package\probe.ps1</Arguments></Exec></Actions></Task>"#;
    let xml: Vec<u8> = core::iter::once(0xfeff)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write("build/vm-package/task.xml", xml)?;
    fs::write(
        "build/vm-package/wait.cmd",
        "@echo off\r\nfor /l %%i in (1,1,180) do (\r\nif exist C:\\v7\\package\\done exit /b 0\r\nping -n 2 127.0.0.1 >nul\r\n)\r\nexit /b 1\r\n",
    )?;
    for domain in if shells {
        &["win10"][..]
    } else {
        &["win7", "win10"][..]
    } {
        guest(domain, shells)?;
    }
    Ok(())
}
fn guest(domain: &str, shells: bool) -> TaskResult {
    run(vm_command(domain).args(["exec", r"if not exist C:\v7\package mkdir C:\v7\package"]))?;
    for (local, remote) in [
        ("build/vm-package/console-probe.exe", "console-probe.exe"),
        ("build/vm-package/resolve-probe.exe", "resolve-probe.exe"),
        ("dist/Voyager7-Setup.exe", "Setup.exe"),
        ("build/vm-package/probe.ps1", "probe.ps1"),
        ("build/vm-package/task.xml", "task.xml"),
        ("build/vm-package/wait.cmd", "wait.cmd"),
    ] {
        run(vm_command(domain).args(["push", local, &format!(r"C:\v7\package\{remote}")]))?;
    }
    if shells {
        crate::package_shells::prepare()?;
    }
    run(vm_command(domain).args(["exec", r"del C:\v7\package\done 2>nul & schtasks /create /tn Voyager7Package /xml C:\v7\package\task.xml /it /f"]))?;
    run(vm_command(domain).args(["exec", r"schtasks /run /tn Voyager7Package"]))?;
    let result =
        run(vm_command(domain).args(["exec", r"C:\v7\package\wait.cmd", "--timeout", "200"]));
    run(vm_command(domain).args(["exec", r"schtasks /delete /tn Voyager7Package /f"]))?;
    result?;
    run(vm_command(domain).args([
        "pull",
        r"C:\v7\package\dialog.png",
        &format!("build/vm-package/{domain}-dialog.png"),
    ]))?;
    let uninstaller = format!("build/vm-package/{domain}-uninstall.exe");
    run(vm_command(domain).args(["pull", r"C:\v7\package\uninstall.exe", &uninstaller]))?;
    check_imports(&[uninstaller])?;
    let local = format!("build/vm-package/{domain}.log");
    run(vm_command(domain).args(["pull", r"C:\v7\package\report.txt", &local]))?;
    let bytes = fs::read(&local)?;
    let report = String::from_utf8_lossy(&bytes);
    println!("{domain}: {report}");
    if !report.contains("ALL PACKAGE CHECKS PASSED") {
        return Err(format!("{domain}: package checks failed").into());
    }
    Ok(())
}
