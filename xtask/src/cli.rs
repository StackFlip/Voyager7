//! Real cmd.exe CLI acceptance on both Windows guests.
use crate::{EXE, TARGET, TaskResult, check_imports, run, vm_command};
use std::{fmt::Write, process::Command};
#[path = "../../crates/voyager7/src/cli/inventory.rs"]
mod inventory;
const REMOTE: &str = r"C:\v7\cli\voyager7.exe";
pub fn vm_cli() -> TaskResult {
    run(Command::new("cargo").args(["build", "--release", "--target", TARGET, "-p", "voyager7"]))?;
    check_imports(&[EXE.into()])?;
    std::fs::create_dir_all("build/vm-cli")?;
    let script = script()?;
    std::fs::write("build/vm-cli/check.cmd", script)?;
    for domain in ["win7", "win10"] {
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\cli mkdir C:\v7\cli"]))?;
        run(vm_command(domain).args(["push", EXE, REMOTE]))?;
        run(vm_command(domain).args(["push", "build/vm-cli/check.cmd", r"C:\v7\cli\check.cmd"]))?;
        let output = vm_command(domain)
            .args(["exec", r"C:\v7\cli\check.cmd", "--timeout", "180"])
            .output()?;
        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::write(format!("build/vm-cli/{domain}.log"), &log)?;
        println!("{domain}: {log}");
        if !output.status.success() {
            return Err(format!("{domain}: CLI acceptance failed").into());
        }
    }
    Ok(())
}
fn probe(script: &mut String, args: &str, success: bool) -> TaskResult {
    let label = args
        .replace('>', "^>")
        .replace('<', "^<")
        .replace('|', "^|");
    writeln!(
        script,
        "echo TEST {label}\r\n{REMOTE} {args}\r\nif {}errorlevel 1 exit /b 1\r\necho PASS {label}\r",
        if success { "" } else { "not " }
    )?;
    Ok(())
}
fn script() -> Result<String, Box<dyn std::error::Error>> {
    let mut script =
        String::from("@echo off\r\nset APPDATA=C:\\v7\\cli\r\nset EDITOR=cmd.exe /c rem\r\n");
    for (action, _) in inventory::ACTIONS {
        probe(&mut script, &format!("+{action} --help"), true)?;
        probe(&mut script, &format!("+{action} -h >nul"), true)?;
    }
    for args in SUCCESS_ARGS {
        probe(&mut script, args, true)?;
    }
    for action in [
        "list-themes",
        "new-window",
        "new-tab",
        "toggle-quick-terminal",
        "crash-report",
        "ssh-cache",
        "ssh",
        "unknown",
    ] {
        probe(&mut script, &format!("+{action}"), false)?;
    }
    for args in [
        "+show-config --unknown",
        "+list-fonts --family",
        "+show-face --cp=0x110000",
        "+list-actions --docs=invalid",
        "+boo --unknown",
    ] {
        probe(&mut script, args, false)?;
    }
    extension_probes(&mut script)?;
    script.push_str("echo v7-bidi = off>C:\\v7\\cli\\valid.txt\r\n");
    probe(
        &mut script,
        "+validate-config --config-file=C:\\v7\\cli\\valid.txt",
        true,
    )?;
    script.push_str("echo v7-bidi = invalid>C:\\v7\\cli\\invalid.txt\r\n");
    probe(
        &mut script,
        "+validate-config --config-file=C:\\v7\\cli\\invalid.txt",
        false,
    )?;
    probe(
        &mut script,
        "+show-config --config C:\\v7\\cli\\invalid.txt C:\\v7\\cli\\legacy.txt",
        true,
    )?;
    script.push_str("findstr invalid C:\\v7\\cli\\legacy.txt\r\nif errorlevel 1 exit /b 1\r\n");
    script.push_str("findstr /c:\"red = #ff0000\" C:\\v7\\cli\\colors.txt\r\nif errorlevel 1 exit /b 1\r\nfor %%I in (C:\\v7\\cli\\boo.txt) do if %%~zI LSS 900000 exit /b 1\r\nif not exist C:\\v7\\cli\\Voyager7\\config exit /b 1\r\n");
    probe(
        &mut script,
        "+show-face --cp=65 >C:\\v7\\cli\\face.txt",
        true,
    )?;
    script.push_str("findstr /c:U+41 C:\\v7\\cli\\face.txt\r\nif errorlevel 1 exit /b 1\r\n");
    script.push_str(
        "C:\\v7\\cli\\voyager7.exe +version | findstr Voyager7\r\nif errorlevel 1 exit /b 1\r\n",
    );
    script.push_str("powershell.exe -NoProfile -Command \"$p = Start-Process C:\\v7\\cli\\voyager7.exe -ArgumentList '+version' -NoNewWindow -Wait -PassThru -RedirectStandardOutput C:\\v7\\cli\\ps.txt; if ($p.ExitCode -ne 0) { exit 1 }; Get-Content C:\\v7\\cli\\ps.txt | Select-String Voyager7\"\r\nif errorlevel 1 exit /b 1\r\necho ALL CLI CHECKS PASSED\r\nexit /b 0\r\n");
    Ok(script)
}

fn extension_probes(script: &mut String) -> TaskResult {
    for key in ["bidi", "bidi-base", "conpty"] {
        writeln!(script, "echo {key} = off>C:\\v7\\cli\\old.txt\r")?;
        probe(
            script,
            "+validate-config --config-file=C:\\v7\\cli\\old.txt",
            false,
        )?;
        probe(script, &format!("+explain-config {key}"), false)?;
    }
    probe(
        script,
        "+show-config --default --docs >C:\\v7\\cli\\defaults.txt",
        true,
    )?;
    for line in [
        "v7-bidi = implicit",
        "v7-bidi-base = auto",
        "v7-conpty = auto",
        "# Voyager7 ConPTY",
        "# Voyager7 bidirectional",
        "# Voyager7 paragraph",
    ] {
        writeln!(
            script,
            "findstr /c:\"{line}\" C:\\v7\\cli\\defaults.txt\r\nif errorlevel 1 exit /b 1\r"
        )?;
    }
    Ok(())
}

const SUCCESS_ARGS: &[&str] = &[
    "+version",
    "+help",
    "--version",
    "--help",
    "+show-config --default --docs",
    "+show-config --changes-only=false",
    "+validate-config",
    "+explain-config --option=font-size",
    "+explain-config v7-bidi",
    "+explain-config v7-bidi-base",
    "+explain-config v7-conpty",
    "+show-config --v7-bidi=off --v7-bidi-base=rtl --v7-conpty=system",
    "+explain-config --keybind=copy_to_clipboard",
    "+edit-config",
    "+list-fonts --family=Consolas --bold",
    "+list-fonts --family=Consolas --italic",
    "+list-fonts --family=Consolas --style=Regular",
    "+show-face --cp=0x41",
    "+show-face --string=Hello --style=bold --presentation=text",
    "+list-colors --plain >C:\\v7\\cli\\colors.txt",
    "+list-keybinds --plain",
    "+list-actions --docs",
    "+boo >C:\\v7\\cli\\boo.txt",
    "--list-fonts C:\\v7\\cli\\fonts.txt",
];
