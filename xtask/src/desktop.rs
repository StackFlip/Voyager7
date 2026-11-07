//! Interactive-session responsiveness gate, isolated from session-0 render checks.
use crate::{EXE, TARGET, TaskResult, check_imports, run, vm_command};
use std::{fs, process::Command};
const DIRECTORY: &str = "build/vm-desktop";

pub fn vm_desktop() -> TaskResult {
    run_probe("xtask/src/desktop_probe.c", false)
}
pub fn vm_memory() -> TaskResult {
    run_probe("xtask/src/memory_probe.c", true)
}
fn run_probe(source: &str, memory: bool) -> TaskResult {
    fs::create_dir_all(DIRECTORY)?;
    if memory {
        crate::sidecar::sidecar()?;
    }
    run(Command::new("cargo").args(["build", "--release", "--target", TARGET, "-p", "voyager7"]))?;
    run(Command::new("zig")
        .args(["cc", "-isystem", &zig_headers()?])
        .args([
            "-target",
            "x86_64-windows.win7-gnu",
            "-Os",
            "-nostdlib",
            "-Wl,--entry,mainCRTStartup",
            "-Wl,--subsystem,windows",
            source,
            "-lkernel32",
            "-luser32",
            "-lgdi32",
            "-o",
            "build/vm-desktop/probe.exe",
        ]))?;
    mouse_fixture()?;
    check_imports(&[
        EXE.into(),
        format!("{DIRECTORY}/probe.exe"),
        format!("{DIRECTORY}/mouse-fixture.exe"),
    ])?;
    let xml: Vec<u8> = core::iter::once(0xfeff)
        .chain(task_xml().encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(format!("{DIRECTORY}/task.xml"), xml)?;
    fs::write(format!("{DIRECTORY}/run.cmd"), runner())?;
    for domain in ["win7", "win10"] {
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\w18 mkdir C:\v7\w18"]))?;
        run(vm_command(domain).args(["push", EXE, r"C:\v7\w18\voyager7.exe"]))?;
        if memory {
            push_emoji(domain)?;
            run(vm_command(domain).args(["push-dir", "build/sidecar/fonts", r"C:\v7\w18\fonts"]))?;
        }
        push_probe(domain)?;
        let result =
            run(vm_command(domain).args(["exec", r"C:\v7\w18\run.cmd", "--timeout", "60"]));
        let cleanup =
            run(vm_command(domain).args(["exec", r"schtasks /delete /tn Voyager7W18 /f"]));
        result?;
        cleanup?;
        run(vm_command(domain).args([
            "pull",
            r"C:\v7\w18\desktop.log",
            &format!("{DIRECTORY}/{domain}.log"),
        ]))?;
        if memory {
            pull_memory(domain)?;
        }
        let report = fs::read_to_string(format!("{DIRECTORY}/{domain}.log"))?;
        println!("{domain}:\n{report}");
        if !report.contains("RESULT PASS") || report.contains("FAIL") {
            return Err(format!("{domain}: desktop responsiveness gate failed").into());
        }
    }
    Ok(())
}
fn push_probe(domain: &str) -> TaskResult {
    for name in [
        "probe.exe",
        "task.xml",
        "run.cmd",
        "mouse-fixture.exe",
        "mouse.vt",
        "mouse.conf",
        "mouse-modes.vt",
    ] {
        run(vm_command(domain).args([
            "push",
            &format!("{DIRECTORY}/{name}"),
            &format!(r"C:\v7\w18\{name}"),
        ]))?;
    }
    Ok(())
}
fn mouse_fixture() -> TaskResult {
    run(Command::new("zig").args([
        "cc",
        "-isystem",
        &zig_headers()?,
        "-target",
        "x86_64-windows.win7-gnu",
        "-Os",
        "-nostdlib",
        "-Wl,--entry,mainCRTStartup",
        "xtask/src/mouse_fixture.c",
        "-lkernel32",
        "-o",
        "build/vm-desktop/mouse-fixture.exe",
    ]))?;
    let mut replay = "history\r\n".repeat(60);
    replay.push_str("\x1b[2J\x1b[Hmouse selection\r\nمرحبا\r\nC:\\Users\\sal\\file.txt");
    fs::write(
        format!("{DIRECTORY}/mouse.conf"),
        b"selection-word-chars = \" \"\n",
    )?;
    fs::write(format!("{DIRECTORY}/mouse.vt"), replay)?;
    fs::write(format!("{DIRECTORY}/mouse-modes.vt"), b"\x1b[?2004h")?;
    Ok(())
}
pub(crate) fn zig_headers() -> Result<String, Box<dyn std::error::Error>> {
    // -nostdlib omits Zig's MinGW include directory as well as the CRT libraries.
    let output = Command::new("zig").arg("env").output()?;
    if !output.status.success() {
        return Err("zig env failed".into());
    }
    let environment = String::from_utf8(output.stdout)?;
    let library = environment
        .lines()
        .find(|line| line.contains(".lib_dir ="))
        .and_then(|line| line.split('"').nth(1))
        .ok_or("zig lib_dir")?;
    Ok(format!("{library}/libc/include/any-windows-any"))
}
fn task_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers/><Principals><Principal id="Author"><UserId>Sal</UserId>
<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT1M</ExecutionTimeLimit></Settings>
<Actions Context="Author"><Exec><Command>C:\v7\w18\probe.exe</Command><WorkingDirectory>C:\v7\w18</WorkingDirectory></Exec></Actions></Task>"#
}
fn runner() -> &'static str {
    "@echo off\r\ndel C:\\v7\\w18\\done 2>nul\r\nschtasks /create /tn Voyager7W18 /xml C:\\v7\\w18\\task.xml /it /f\r\nif errorlevel 1 exit /b 1\r\nschtasks /run /tn Voyager7W18\r\nif errorlevel 1 exit /b 1\r\nfor /l %%i in (1,1,45) do (\r\nif exist C:\\v7\\w18\\done exit /b 0\r\nping -n 2 127.0.0.1 >nul\r\n)\r\nexit /b 1\r\n"
}

fn push_emoji(domain: &str) -> TaskResult {
    fs::write(
        format!("{DIRECTORY}/emoji.vt"),
        format!("\u{1b}[2J\u{1b}[H{}", "😀👍🏽🇯🇵👨‍👩‍👧‍👦1️⃣♥️ ".repeat(100)),
    )?;
    run(vm_command(domain).args([
        "push",
        &format!("{DIRECTORY}/emoji.vt"),
        r"C:\v7\w18\emoji.vt",
    ]))?;
    Ok(())
}

fn pull_memory(domain: &str) -> TaskResult {
    for name in [
        "memory-idle.txt",
        "memory-tall.txt",
        "memory-emoji.txt",
        "stats.bin.emoji.txt",
    ] {
        run(vm_command(domain).args([
            "pull",
            &format!(r"C:\v7\w18\{name}"),
            &format!("{DIRECTORY}/{domain}-{name}"),
        ]))?;
    }
    Ok(())
}
