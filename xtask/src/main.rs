#![forbid(unsafe_code)]

use std::env;
use std::error::Error;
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
        Some("check-imports") => {
            let mut paths: Vec<String> = args.collect();
            if paths.is_empty() {
                paths.push(EXE.into());
            }
            check_imports(&paths)
        }
        Some("lint") => lint(),
        Some("vm-smoke") => vm_smoke(),
        _ => Err("usage: cargo xtask {check-imports [paths...]|lint|vm-smoke}".into()),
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
    // Windows-only entry points cannot be linked as a host binary or test harness.
    run(Command::new("cargo").args([
        "clippy",
        "--workspace",
        "--exclude",
        "voyager7",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]))
}

fn vm_command(domain: &str) -> Command {
    let mut command = Command::new("python3");
    command
        .arg("scripts/win7vm.py")
        .env("WIN7VM_DOMAIN", domain);
    command
}

fn vm_smoke() -> TaskResult {
    run(Command::new("cargo").args(["build", "--release", "--target", TARGET, "-p", "voyager7"]))?;
    check_imports(&[EXE.into()])?;
    for domain in ["win7", "win10"] {
        run(vm_command(domain).arg("ping"))?;
        // `if not exist` is idempotent and returns success when the directory exists.
        run(vm_command(domain).args(["exec", r"if not exist C:\v7\t2 mkdir C:\v7\t2"]))?;
        run(vm_command(domain).args(["push", EXE, r"C:\v7\t2\voyager7.exe"]))?;
        let start = Instant::now();
        run(vm_command(domain).args([
            "exec",
            r"C:\v7\t2\voyager7.exe --smoke",
            "--timeout",
            "30",
        ]))?;
        println!(
            "{domain}: --smoke exited 0 (guest-agent round trip: {:?})",
            start.elapsed()
        );
    }
    Ok(())
}
