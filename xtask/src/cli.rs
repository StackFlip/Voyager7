//! Real cmd.exe CLI acceptance on both Windows guests.
use crate::{EXE, TARGET, TaskResult, check_imports, run, vm_command};
use std::{fmt::Write, process::Command};
use std::{format, string::String};
#[path = "../../crates/voyager7/src/cli/help.rs"]
mod help;
#[path = "../../crates/voyager7/src/cli/inventory.rs"]
mod inventory;
const REMOTE: &str = r"C:\v7\cli\voyager7.exe";
const CONSOLE: &str = "target/x86_64-pc-windows-gnu/release/voyager7-console.exe";
/// Help invocations compared byte for byte, through voyager7.com, with the host render.
const HELP_PROBES: &[(&str, &str)] = &[
    ("+help", "help"),
    ("--help", "help"),
    ("+list-fonts --help", "list-fonts"),
    ("+new-tab --help", "new-tab"),
];
fn docs() -> Result<String, Box<dyn std::error::Error>> {
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib(include_bytes!(
        "../../crates/voyager7/src/cli/data/action-docs.z"
    ))
    .map_err(|e| format!("action-docs.z: {e:?}"))?;
    Ok(String::from_utf8(bytes)?)
}
pub fn vm_cli() -> TaskResult {
    run(Command::new("cargo").args([
        "build",
        "--release",
        "--target",
        TARGET,
        "-p",
        "voyager7",
        "-p",
        "voyager7-console",
    ]))?;
    check_imports(&[EXE.into(), CONSOLE.into()])?;
    std::fs::create_dir_all("build/vm-cli")?;
    let script = script()?;
    std::fs::write("build/vm-cli/check.cmd", script)?;
    let docs = docs()?;
    for (_, action) in HELP_PROBES {
        let text = help::render(action, &docs).ok_or("missing help")?;
        std::fs::write(format!("build/vm-cli/expected-{action}.txt"), text)?;
    }
    for domain in ["win7", "win10"] {
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\cli mkdir C:\v7\cli"]))?;
        run(vm_command(domain).args(["push", EXE, REMOTE]))?;
        run(vm_command(domain).args(["push", CONSOLE, r"C:\v7\cli\voyager7.com"]))?;
        for (_, action) in HELP_PROBES {
            run(vm_command(domain).args([
                "push",
                &format!("build/vm-cli/expected-{action}.txt"),
                &format!(r"C:\v7\cli\expected-{action}.txt"),
            ]))?;
        }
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
    let mut script = String::from(
        "@echo off\r\nset APPDATA=C:\\v7\\cli\r\nset LOCALAPPDATA=C:\\v7\\cli\\local\r\nset EDITOR=cmd.exe /c rem\r\n",
    );
    for (action, _) in inventory::ACTIONS {
        probe(&mut script, &format!("+{action} --help"), true)?;
        probe(&mut script, &format!("+{action} -h >nul"), true)?;
    }
    for args in SUCCESS_ARGS {
        probe(&mut script, args, true)?;
    }
    // A bare +toggle-quick-terminal would start Voyager7 (ADR 0021).
    for action in ["ssh", "unknown"] {
        probe(&mut script, &format!("+{action}"), false)?;
    }
    for args in [
        "+show-config --unknown",
        "+toggle-quick-terminal --bogus",
        "+list-fonts --family",
        "+show-face --cp=0x110000",
        "+list-actions --docs=invalid",
        "+crash-report --unknown",
        "+boo --unknown",
        "+version --unknown",
        "+version extra",
        "+version --full=maybe",
        "+ssh --bogus host",
        "+ssh-cache --bogus",
        "+ssh-cache --add=bad!host",
        "+ssh-cache --remove=nobody@example.invalid",
    ] {
        probe(&mut script, args, false)?;
    }
    extension_probes(&mut script)?;
    help_probes(&mut script)?;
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
    // Plain +version stops after Build Config; --full adds the system sections.
    script.push_str("C:\\v7\\cli\\voyager7.exe +version | findstr /b /c:Install\r\nif not errorlevel 1 exit /b 1\r\nC:\\v7\\cli\\voyager7.exe +version --full | findstr /b /c:Install\r\nif errorlevel 1 exit /b 1\r\n");
    script.push_str("powershell.exe -NoProfile -Command \"$p = Start-Process C:\\v7\\cli\\voyager7.exe -ArgumentList '+version' -NoNewWindow -Wait -PassThru -RedirectStandardOutput C:\\v7\\cli\\ps.txt; if ($p.ExitCode -ne 0) { exit 1 }; Get-Content C:\\v7\\cli\\ps.txt | Select-String Voyager7\"\r\nif errorlevel 1 exit /b 1\r\necho ALL CLI CHECKS PASSED\r\nexit /b 0\r\n");
    Ok(script)
}

/// cmd and PowerShell both run voyager7.com and must reproduce the rendered help.
fn help_probes(script: &mut String) -> TaskResult {
    for (args, action) in HELP_PROBES {
        let expected = format!(r"C:\v7\cli\expected-{action}.txt");
        writeln!(
            script,
            "echo TEST cmd voyager7.com {args}\r\nC:\\v7\\cli\\voyager7.com {args} >C:\\v7\\cli\\help.txt\r\nif errorlevel 1 exit /b 1\r\ntype C:\\v7\\cli\\help.txt\r\nfc /b C:\\v7\\cli\\help.txt {expected} >nul\r\nif errorlevel 1 exit /b 1\r\necho PASS cmd voyager7.com {args}\r"
        )?;
        writeln!(
            script,
            "echo TEST powershell voyager7.com {args}\r\npowershell.exe -NoProfile -Command \"$o = & C:\\v7\\cli\\voyager7.com {args}; if ($LASTEXITCODE -ne 0) {{ exit 1 }}; if (($o -join [char]10) -ne [IO.File]::ReadAllText('{expected}').TrimEnd([char]10)) {{ exit 1 }}\"\r\nif errorlevel 1 exit /b 1\r\necho PASS powershell voyager7.com {args}\r"
        )?;
    }
    // The help's own --key=value examples must apply without any diagnostic.
    script.push_str("C:\\v7\\cli\\voyager7.exe +show-config --background=#1e1e2e --foreground=#cdd6f4 --palette=1=#f38ba8 --copy-on-select=clipboard --v7-bidi=off --background=navy >C:\\v7\\cli\\examples.txt 2>C:\\v7\\cli\\examples.err\r\nif errorlevel 1 exit /b 1\r\nfor %%I in (C:\\v7\\cli\\examples.err) do if %%~zI GTR 0 exit /b 1\r\nfindstr /l /c:\"copy-on-select = clipboard\" C:\\v7\\cli\\examples.txt\r\nif errorlevel 1 exit /b 1\r\n");
    Ok(())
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
        "# Choose the backend that runs console programs.",
        "# Reorder right-to-left text",
        "# Set the base reading direction",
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
    "+version --full",
    "+help",
    "--version",
    "--version --full",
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
    "+list-themes --plain --path >C:\\v7\\cli\\themes.txt",
    "+list-keybinds --plain",
    "+list-actions --docs",
    "+crash-report",
    "+boo >C:\\v7\\cli\\boo.txt",
    "+show-licenses >C:\\v7\\cli\\licenses.txt",
    "--list-fonts C:\\v7\\cli\\fonts.txt",
];

#[cfg(test)]
mod tests {
    use super::{docs, help, inventory};
    const PENDING: &[&str] = &[];
    #[test]
    fn compressed_help_matches_its_source() -> Result<(), Box<dyn std::error::Error>> {
        let source = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../scripts/voyager7-cli-help.txt"
        ))?;
        assert!(docs()? == source, "rerun scripts/gen-ghostty-cli.py");
        Ok(())
    }
    #[test]
    fn every_action_has_help_within_80_columns() -> Result<(), Box<dyn std::error::Error>> {
        let docs = docs()?;
        for (action, _) in inventory::ACTIONS {
            let text = help::render(action, &docs).ok_or(*action)?;
            let (summary, body) = help::section(&docs, action).ok_or(*action)?;
            assert!(!summary.is_empty() && body.lines().count() > 1, "{action}");
            assert!(text.starts_with("Usage: voyager7 "), "{action}");
            for line in text.lines() {
                assert!(line.chars().count() <= 80, "{action}: {line}");
                assert!(line == line.trim_end(), "{action}: trailing space");
            }
            let pending = PENDING.contains(action);
            assert_eq!(help::implemented(action), !pending, "{action}");
            assert_eq!(
                text.contains("\nNot yet supported in Voyager7"),
                pending,
                "{action}"
            );
        }
        Ok(())
    }
    #[test]
    fn top_level_help_lists_and_marks_actions() -> Result<(), Box<dyn std::error::Error>> {
        let text = help::render("help", &docs()?).ok_or("help")?;
        assert!(text.starts_with("Usage: voyager7 [+action] [options]\n\n"));
        assert!(
            text.ends_with("\nSpecify +<action> --help to see the help for a specific action.\n")
        );
        for (action, _) in inventory::ACTIONS {
            let prefix = format!("  +{action} ");
            let line = text
                .lines()
                .find(|l| l.starts_with(&prefix))
                .ok_or(*action)?;
            assert_eq!(
                line.ends_with(help::PENDING),
                PENDING.contains(action),
                "{line}"
            );
        }
        Ok(())
    }
}
