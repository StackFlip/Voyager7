#![forbid(unsafe_code)]

mod anakron;
mod cli;
mod decoder_size;
mod desktop;
mod docs_reference;
mod fonts;
mod hook;
mod hook_report;
mod icon;
mod licenses;
mod package;
mod package_shells;
mod package_vm;
mod policy_gpu;
mod release;
mod render;
mod sidecar;
mod size;
mod themes;
use std::env;
use std::error::Error;
use std::fmt::Write;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::Instant;

const EXE: &str = "target/x86_64-pc-windows-gnu/release/voyager7.exe";
const TARGET: &str = "x86_64-pc-windows-gnu";

type TaskResult = Result<(), Box<dyn Error>>;

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    let result = root
        .ok_or_else(|| "xtask has no workspace parent".into())
        .and_then(|root| {
            env::set_current_dir(root)?;
            dispatch()
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch() -> TaskResult {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("icon") => icon::icon(args),
        Some("check-imports") => {
            let mut paths: Vec<String> = args.collect();
            if paths.is_empty() {
                paths.push(EXE.into());
            }
            check_imports(&paths)
        }
        Some("build-vt") => {
            let targets = args
                .next()
                .unwrap_or_else(|| "x86_64-linux-gnu x86_64-windows.win7-gnu".into());
            run(Command::new("bash")
                .arg("scripts/build-vt.sh")
                .env("TARGETS", targets))
        }
        Some("vm-shells") => package_vm::vm_shells(),
        Some("vm-package") => match args.next().as_deref() {
            None => package_vm::vm_package(),
            Some("--desktop") => package_vm::vm_package_desktop(),
            _ => Err("usage: cargo xtask vm-package [--desktop]".into()),
        },
        Some("package") => package::package(),
        Some("hook-report") => hook_report::report(&args.next().ok_or("usage: cargo xtask hook-report <results.csv>")?),
        Some("build-hook") => hook::build(),
        Some("vm-hook-suite") => {
            let domain = args.next().unwrap_or_else(|| "win10".into());
            let mode = args.next().unwrap_or_else(|| "soak".into());
            hook::suite(&domain, &mode)
        }
        Some("vm-hook-probe") => hook::probe(args.next().as_deref().unwrap_or("win10")),
        Some("decoder-size") => decoder_size::decoder_size(),
        Some("size") => size::size(),
        Some("sidecar") => sidecar::sidecar(),
        Some("licenses") => licenses::licenses(args.next().as_deref() == Some("--check")),
        Some("anakron") => anakron::anakron(args.next().as_deref() == Some("--check")),
        Some("docs-reference") => match args.next().as_deref() {
            None => docs_reference::docs_reference(false),
            Some("--check") => docs_reference::docs_reference(true),
            _ => Err("usage: cargo xtask docs-reference [--check]".into()),
        },
        Some("themes") => themes::themes(args.next().as_deref() == Some("--check")),
        Some("lint") => lint(),
        Some("release-notes") => release::release_notes(args.next().as_deref()),
        Some("vm-smoke") => vm_smoke(),
        Some("vm-cli") => cli::vm_cli(),
        Some("vm-tui") => vm_tui(),
        Some("vm-desktop") => desktop::vm_desktop(args),
        Some("vm-memory") => desktop::vm_memory(),
        Some("shaders") => shaders(),
        Some("vm-render") => fonts::vm_render(),
        _ => Err(
            "usage: cargo xtask {build-vt [zig-targets]|check-imports [paths...]|lint|release-notes [tag]|vm-smoke|vm-render|shaders}"
                .into(),
        ),
    }
}

fn run(command: &mut Command) -> TaskResult {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed: {status}").into())
    }
}

fn check_imports(paths: &[String]) -> TaskResult {
    run(Command::new("python3")
        .arg("scripts/check-win7-imports.py")
        .args(paths))
}

fn lint() -> TaskResult {
    run(Command::new("cargo").args(["fmt", "--all", "--check"]))?;
    run(Command::new("cargo").args([
        "clippy",
        "--workspace",
        "--lib",
        "--bins",
        "--target",
        TARGET,
        "--",
        "-D",
        "warnings",
    ]))?;
    // The VM tests' drivers, which packages leave out.
    run(Command::new("cargo").args([
        "clippy",
        "-p",
        "voyager7",
        "--features",
        "vm-diagnostics",
        "--bins",
        "--target",
        TARGET,
        "--",
        "-D",
        "warnings",
    ]))?;
    for package in ["v7-hook", "v7-defterm"] {
        run(Command::new("cargo").args([
            "clippy",
            "-p",
            package,
            "--features",
            "dll",
            "--examples",
            "--target",
            TARGET,
            "--",
            "-D",
            "warnings",
        ]))?;
    }
    // Windows-only entry points cannot be linked as a host binary or test harness.
    run(Command::new("cargo").args([
        "clippy",
        "--workspace",
        "--exclude",
        "voyager7",
        "--exclude",
        "voyager7-app",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]))
}

fn vm_command(domain: &str) -> Command {
    // Whole-suite callers can hold the lock across calls and explicitly inherit it.
    let mut command = if env::var_os("VOYAGER7_VM_LOCK_HELD").is_some() {
        Command::new("python3")
    } else {
        let mut locked = Command::new("flock");
        locked.arg(vm_lock()).arg("python3");
        locked
    };
    command
        .arg("scripts/win7vm.py")
        .env("WIN7VM_DOMAIN", domain);
    command
}

/// The VM lock every checkout shares: `VOYAGER7_VM_LOCK`, else `build/vm.lock`
/// in the main checkout (git worktrees share its common git directory), else
/// `build/vm.lock` here.
fn vm_lock() -> std::path::PathBuf {
    if let Some(path) = env::var_os("VOYAGER7_VM_LOCK") {
        return path.into();
    }
    let common = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok());
    let root = common
        .as_deref()
        .map(str::trim)
        .map(std::path::Path::new)
        .and_then(std::path::Path::parent);
    root.map_or_else(|| "build/vm.lock".into(), |root| root.join("build/vm.lock"))
}

/// The release exe with the VM tests' drivers (`--conpty-smoke`,
/// `--scraper-*`), which packages leave out.
fn build_vm_exe() -> TaskResult {
    run(Command::new("cargo").args([
        "build",
        "--release",
        "--target",
        TARGET,
        "-p",
        "voyager7",
        "--features",
        "vm-diagnostics",
    ]))
}

fn vm_smoke() -> TaskResult {
    build_vm_exe()?;
    check_imports(&[EXE.into()])?;
    let script = replay_script()?;
    let script_path = env::temp_dir().join("voyager7-w7-replays.cmd");
    std::fs::write(&script_path, script)?;
    for domain in ["win7", "win10"] {
        run(vm_command(domain).arg("ping"))?;
        // `if not exist` is idempotent and returns success when the directory exists.
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\b9\smoke mkdir C:\v7\b9\smoke"]))?;
        run(vm_command(domain).args(["push", EXE, r"C:\v7\b9\smoke\voyager7.exe"]))?;
        run(vm_command(domain).args([
            "push",
            "build/h8/v7-hook.dll",
            r"C:\v7\b9\smoke\v7-hook.dll",
        ]))?;
        run(vm_command(domain).args(["push-dir", "tests/corpus", r"C:\v7\b9\smoke\corpus"]))?;
        run(vm_command(domain)
            .arg("push")
            .arg(&script_path)
            .arg(r"C:\v7\b9\smoke\replays.cmd"))?;
        let start = Instant::now();
        run(vm_command(domain).args([
            "exec",
            r"C:\v7\b9\smoke\voyager7.exe --smoke",
            "--timeout",
            "30",
        ]))?;
        run(vm_command(domain).args(["exec", r"C:\v7\b9\smoke\replays.cmd", "--timeout", "180"]))?;
        run(vm_command(domain).args([
            "exec",
            r"C:\v7\b9\smoke\voyager7.exe --conpty-smoke",
            "--timeout",
            "30",
        ]))?;
        println!(
            "{domain}: 46 replay fixtures and --smoke exited 0 (guest-agent round trip: {:?})",
            start.elapsed()
        );
    }
    Ok(())
}

fn replay_script() -> Result<String, Box<dyn Error>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir("tests/corpus")? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "vt") {
            files.push(path);
        }
    }
    files.sort();
    if files.len() != 46 {
        return Err("expected 46 replay fixtures".into());
    }
    let mut script = String::from("@echo off\r\n");
    for path in files {
        let name = path
            .file_stem()
            .ok_or("fixture name")?
            .to_str()
            .ok_or("fixture name encoding")?;
        write!(
            script,
            r"C:\v7\b9\smoke\voyager7.exe --replay C:\v7\b9\smoke\corpus\{name}.vt --expect C:\v7\b9\smoke\corpus\expected\{name}.txt"
        )?;
        script.push_str("\r\nif errorlevel 1 exit /b 1\r\n");
    }
    script.push_str("echo 46 replay fixtures passed\r\nexit /b 0\r\n");
    Ok(script)
}

fn shaders() -> TaskResult {
    for (stage, profile) in [("vs", "vs_4_0"), ("ps", "ps_4_0"), ("vs_warp", "vs_4_0")] {
        run(Command::new("nix").args([
            "shell",
            "--inputs-from",
            ".",
            "nixpkgs#vkd3d",
            "-c",
            "vkd3d-compiler",
            "-x",
            "hlsl",
            "-b",
            "dxbc-tpf",
            "-p",
            profile,
            "-e",
            stage,
            "-o",
            &format!("crates/v7-gpu-d3d11/shaders/{stage}.dxbc"),
            "crates/v7-gpu-d3d11/shaders/quad.hlsl",
        ]))?;
    }
    Ok(())
}

fn vm_tui() -> TaskResult {
    sidecar::sidecar()?;
    build_vm_exe()?;
    run(Command::new("zig")
        .arg("cc")
        .args(["-isystem", &desktop::zig_headers()?])
        .args([
            "-target",
            "x86_64-windows.win7-gnu",
            "-Os",
            "-nostdlib",
            "-Wl,--entry,mainCRTStartup",
            "-Wl,--subsystem,console",
            "xtask/src/conpty_input_fixture.c",
            "-lkernel32",
            "-o",
            "build/conpty-input-fixture.exe",
        ]))?;
    for domain in ["win7", "win10"] {
        run(vm_command(domain).args(["push", EXE, r"C:\v7\tui.exe"]))?;
        if domain == "win10" {
            for name in ["conpty.dll", "OpenConsole.exe"] {
                run(vm_command(domain).args([
                    "push",
                    &format!("build/sidecar/conpty/{name}"),
                    &format!(r"C:\v7\{name}"),
                ]))?;
            }
            run(vm_command(domain).args([
                "push",
                "build/conpty-input-fixture.exe",
                r"C:\v7\conpty-input-fixture.exe",
            ]))?;
            tui_matrix(domain)?;
        } else {
            run(vm_command(domain).args([
                "exec",
                r"C:\v7\tui.exe --conpty-smoke --tui-stress",
                "--timeout",
                "60",
            ]))?;
        }
    }
    Ok(())
}
fn tui_matrix(domain: &str) -> TaskResult {
    for provider in ["auto", "system"] {
        run(vm_command(domain).args([
            "exec",
            r"if exist C:\v7\tui-results.txt del C:\v7\tui-results.txt",
        ]))?;
        run(vm_command(domain).args([
            "exec",
            r"if exist C:\v7\tui-probes.txt del C:\v7\tui-probes.txt",
        ]))?;
        let result = run(vm_command(domain).args([
            "exec",
            &format!(
                r"C:\v7\tui.exe --conpty-smoke --tui-stress --tui-experiment --extra-probes --v7-conpty={provider}"
            ),
            "--timeout",
            "180",
        ]));
        let probes = format!("build/tui-{provider}-probes.txt");
        run(vm_command(domain).args(["pull", r"C:\v7\tui-probes.txt", &probes]))?;
        if std::fs::read(probes)? != b"PASS" {
            return Err("ConPTY live probes failed".into());
        }
        let report = format!("build/tui-{provider}-results.txt");
        run(vm_command(domain).args(["pull", r"C:\v7\tui-results.txt", &report]))?;
        let report = std::fs::read_to_string(report)?;
        if report.lines().count() != 10 {
            return Err("incomplete TUI storm matrix".into());
        }
        let passes = report
            .lines()
            .filter(|line| line.contains("pass=true"))
            .count();
        println!("{domain} {provider}: strict storm {passes}/10");
        if provider == "auto" {
            result?;
            if passes != 10 {
                return Err("sidecar storm invariant failed".into());
            }
            run(vm_command(domain).args([
                "pull",
                r"C:\v7\tui-native.txt",
                "build/tui-native.txt",
            ]))?;
        } else {
            println!("System resize losses are a known inbox ConPTY limit, not a gate failure.");
        }
    }
    Ok(())
}
