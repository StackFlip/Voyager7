//! Package acceptance uses SYSTEM scratch resources; vm-shells retains its
//! separately requested interactive shell interoperability suite.
use crate::{TaskResult, check_imports, run, vm_command};
use std::{fs, process::Command};
/// SYSTEM/session-0 only: never schedules work on the owner's desktop.
pub fn vm_package() -> TaskResult {
    fs::create_dir_all("build/vm-package")?;
    run(Command::new("cargo")
        .env("VOYAGER7_SETUP_TEST_ID", "acceptance")
        .args([
            "build",
            "--release",
            "--target",
            crate::TARGET,
            "-p",
            "voyager7-setup",
            "--features",
            "acceptance",
        ]))?;
    run(Command::new("python3").args(["-c", "import pathlib,struct; p=pathlib.Path; data=p('dist/Voyager7-Setup.exe').read_bytes(); n=struct.unpack_from('<Q',data,len(data)-16)[0]; p('build/vm-package/setup.exe').write_bytes(p('target/x86_64-pc-windows-gnu/release/voyager7-setup.exe').read_bytes()+data[-n-16:])"]))?;
    check_imports(&[
        "build/vm-package/setup.exe".into(),
        "target/x86_64-pc-windows-gnu/release/setup-path-probe.exe".into(),
    ])?;
    for domain in ["win7", "win10"] {
        run(vm_command(domain).args([
            "exec",
            r"if not exist C:\v7\scope-check mkdir C:\v7\scope-check",
        ]))?;
        for (local, remote) in [
            ("build/vm-package/setup.exe", "setup.exe"),
            (
                "target/x86_64-pc-windows-gnu/release/setup-path-probe.exe",
                "path-probe.exe",
            ),
            ("scripts/check-package-headless.js", "check.js"),
        ] {
            run(vm_command(domain).args(["push", local, &format!(r"C:\v7\scope-check\{remote}")]))?;
        }
        let result = run(vm_command(domain).args([
            "exec",
            r"cscript //nologo C:\v7\scope-check\check.js > C:\v7\scope-check\report.txt 2>&1",
            "--timeout",
            "240",
        ]));
        let log = format!("build/vm-package/{domain}-headless.log");
        run(vm_command(domain).args(["pull", r"C:\v7\scope-check\report.txt", &log]))?;
        println!("{domain}: {}", fs::read_to_string(&log)?);
        result?;
        for view in ["welcome", "progress", "done"] {
            run(vm_command(domain).args([
                "pull",
                &format!(r"C:\v7\scope-check\dialog-{view}.bmp"),
                &format!("build/vm-package/{domain}-{view}.bmp"),
            ]))?;
        }
        let uninstaller = format!("build/vm-package/{domain}-uninstall.exe");
        run(vm_command(domain).args([
            "pull",
            r"C:\v7\scope-check\uninstall-copy.exe",
            &uninstaller,
        ]))?;
        check_imports(&[uninstaller])?;
    }
    Ok(())
}
pub fn vm_package_desktop() -> TaskResult {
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
    let xml = r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Triggers/><Principals><Principal id="Author"><UserId>Sal</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT8M</ExecutionTimeLimit></Settings><Actions Context="Author"><Exec><Command>powershell.exe</Command><Arguments>-NoProfile -ExecutionPolicy Bypass -File C:\v7\package\probe.ps1</Arguments></Exec></Actions></Task>"#;
    let xml: Vec<u8> = core::iter::once(0xfeff)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write("build/vm-package/task.xml", xml)?;
    fs::write(
        "build/vm-package/wait.cmd",
        "@echo off\r\nfor /l %%i in (1,1,360) do (\r\nif exist C:\\v7\\package\\done exit /b 0\r\nping -n 2 127.0.0.1 >nul\r\n)\r\nexit /b 1\r\n",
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
        run(vm_command(domain).args(["exec", r"C:\v7\package\wait.cmd", "--timeout", "380"]));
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
