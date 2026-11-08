//! Interactive-session responsiveness gate, isolated from session-0 render checks.
use crate::{EXE, TARGET, TaskResult, check_imports, run, vm_command};
use std::{fs, process::Command};
const DIRECTORY: &str = "build/vm-desktop";

pub fn vm_desktop(args: impl Iterator<Item = String>) -> TaskResult {
    let mut provider = None;
    let mut runs = 1_usize;
    let mut win10 = false;
    for arg in args {
        if let Some(value) = arg.strip_prefix("--conpty=") {
            if !matches!(value, "bundled" | "system" | "alternating") {
                return Err("--conpty must be bundled, system, or alternating".into());
            }
            provider = Some(value.to_owned());
        } else if let Some(value) = arg.strip_prefix("--runs=") {
            runs = value.parse()?;
            if runs == 0 {
                return Err("--runs must be positive".into());
            }
        } else if arg == "--only=win10" {
            win10 = true;
        } else {
            return Err(format!("unknown vm-desktop option: {arg}").into());
        }
    }
    if provider.is_none() && runs == 1 && !win10 {
        return run_probe("xtask/src/desktop_probe.c", false, None);
    }
    if !win10 || provider.is_none() {
        return Err("timing runs require --only=win10 --conpty=bundled|system|alternating [--runs=N]; alternating runs N pairs".into());
    }
    run_probe(
        "xtask/src/desktop_probe.c",
        false,
        Some((provider.as_deref().ok_or("missing provider")?, runs)),
    )
}
pub fn vm_memory() -> TaskResult {
    run_probe("xtask/src/memory_probe.c", true, None)
}
fn run_probe(source: &str, memory: bool, timing: Option<(&str, usize)>) -> TaskResult {
    fs::create_dir_all(DIRECTORY)?;
    if memory || timing.is_some() {
        crate::sidecar::sidecar()?;
    }
    run(Command::new("cargo").args(["build", "--release", "--target", TARGET, "-p", "voyager7"]))?;
    let mut compiler = Command::new("zig");
    compiler.arg("cc");
    if timing.is_some() {
        compiler.arg("-DV7_TIMING");
    }
    run(compiler.args(["-isystem", &zig_headers()?]).args([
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
    let domains: &[&str] = if timing.is_some() {
        &["win10"]
    } else {
        &["win7", "win10"]
    };
    let mut failed = false;
    for &domain in domains {
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\w18 mkdir C:\v7\w18"]))?;
        run(vm_command(domain).args(["push", EXE, r"C:\v7\w18\voyager7.exe"]))?;
        if memory {
            push_emoji(domain)?;
            run(vm_command(domain).args(["push-dir", "build/sidecar/fonts", r"C:\v7\w18\fonts"]))?;
        }
        push_probe(domain)?;
        if let Some((provider, runs)) = &timing {
            failed |= !timing_runs(domain, provider, *runs)?;
        } else {
            failed |= !execute_probe(domain, &format!("{DIRECTORY}/{domain}.log"), memory)?;
            if failed {
                break;
            }
        }
    }
    if failed {
        return Err("desktop responsiveness gate failed (logs retained)".into());
    }
    Ok(())
}
fn timing_runs(
    domain: &str,
    provider: &str,
    runs: usize,
) -> Result<bool, Box<dyn std::error::Error>> {
    fs::create_dir_all(format!("{DIRECTORY}/timing"))?;
    let providers: &[&str] = if provider == "alternating" {
        &["bundled", "system"]
    } else {
        &[provider]
    };
    let measurement = (|| -> Result<bool, Box<dyn std::error::Error>> {
        let mut passed = true;
        for repetition in 1..=runs {
            for &selected in providers {
                configure_provider(domain, selected)?;
                let path = format!("{DIRECTORY}/timing/{domain}-{repetition:02}-{selected}.log");
                passed &= execute_probe(domain, &path, false)?;
                let report = fs::read_to_string(&path)?;
                if !report.contains(&format!("provider-used={selected} (")) {
                    return Err(format!("{path}: requested provider was not observed").into());
                }
            }
        }
        Ok(passed)
    })();
    // Restore the default test directory to inbox ConPTY, including on failure.
    let cleanup = run(vm_command(domain).args(["exec", r"del /q C:\v7\w18\conpty.dll C:\v7\w18\OpenConsole.exe C:\v7\w18\timing.conf 2>nul & exit /b 0"]));
    let passed = measurement?;
    cleanup?;
    Ok(passed)
}
fn configure_provider(domain: &str, provider: &str) -> TaskResult {
    fs::write(
        format!("{DIRECTORY}/timing.conf"),
        format!("v7-conpty = {provider}\nselection-word-chars = \" \"\n"),
    )?;
    run(vm_command(domain).args([
        "push",
        &format!("{DIRECTORY}/timing.conf"),
        r"C:\v7\w18\timing.conf",
    ]))?;
    if provider == "bundled" {
        for name in ["conpty.dll", "OpenConsole.exe"] {
            run(vm_command(domain).args([
                "push",
                &format!("build/sidecar/conpty/{name}"),
                &format!(r"C:\v7\w18\{name}"),
            ]))?;
        }
    } else {
        run(vm_command(domain).args([
            "exec",
            r"del /q C:\v7\w18\conpty.dll C:\v7\w18\OpenConsole.exe 2>nul & exit /b 0",
        ]))?;
    }
    Ok(())
}
fn host_load() -> String {
    let load = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let output = Command::new("ps")
        .args(["-C", "qemu-system-x86_64", "-o", "pid=,pcpu=,args="])
        .output()
        .ok();
    let processes = output
        .as_ref()
        .map(|o| String::from_utf8_lossy(&o.stdout))
        .unwrap_or_default();
    let qemu = processes
        .lines()
        .find(|line| line.contains("guest=win10,"))
        .map_or_else(
            || "unknown".into(),
            |line| {
                line.split_whitespace()
                    .take(2)
                    .collect::<Vec<_>>()
                    .join("/")
            },
        );
    format!(
        "host-load-1m={} win10-qemu-pid/pcpu={} (ps lifetime CPU average)\n",
        load.split_whitespace().next().unwrap_or("unknown"),
        qemu
    )
}
fn execute_probe(
    domain: &str,
    path: &str,
    memory: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let host_start = host_load();
    let result = run(vm_command(domain).args(["exec", r"C:\v7\w18\run.cmd", "--timeout", "60"]));
    let cleanup = run(vm_command(domain).args(["exec", r"schtasks /delete /tn Voyager7W18 /f"]));
    result?;
    cleanup?;
    run(vm_command(domain).args(["pull", r"C:\v7\w18\desktop.log", path]))?;
    if memory {
        pull_memory(domain)?;
    }
    let report = format!(
        "host-start {host_start}{}host-end {}",
        fs::read_to_string(path)?,
        host_load()
    );
    fs::write(path, &report)?;
    println!("{domain} ({path}):\n{report}");
    Ok(report.contains("RESULT PASS") && !report.contains("FAIL"))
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
        b"selection-word-chars = \" \"\nright-click-action = copy-or-paste\n",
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
