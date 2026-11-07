//! Repeatable `no_std` decoder size comparison, isolated from shipping artifacts.
use crate::{TARGET, TaskResult, check_imports, run};
use std::{fmt::Write, fs, process::Command};
const DIRECTORY: &str = "build/decoder-compare";
pub fn decoder_size() -> TaskResult {
    fs::create_dir_all(format!("{DIRECTORY}/src"))?;
    fs::write(format!("{DIRECTORY}/Cargo.toml"), MANIFEST)?;
    fs::write(
        format!("{DIRECTORY}/src/main.rs"),
        include_str!("decoder_probe.rs"),
    )?;
    let mut report = String::new();
    let mut baseline = 0;
    for feature in ["baseline", "deflate", "xz"] {
        let mut command = Command::new("cargo");
        command.args([
            "build",
            "--manifest-path",
            &format!("{DIRECTORY}/Cargo.toml"),
            "--release",
            "--target",
            TARGET,
        ]);
        if feature != "baseline" {
            command.args(["--features", feature]);
        }
        run(&mut command)?;
        let path = format!("build/decoder-probe-{feature}.exe");
        fs::copy(
            format!("{DIRECTORY}/target/{TARGET}/release/decoder-compare.exe"),
            &path,
        )?;
        check_imports(std::slice::from_ref(&path))?;
        let size = fs::metadata(path)?.len();
        if feature == "baseline" {
            baseline = size;
        }
        writeln!(
            report,
            "probe {feature}: {size} bytes; delta {}",
            size - baseline
        )?;
    }
    let without = shipping(false)?;
    let with = shipping(true)?;
    writeln!(
        report,
        "shipping stub: {with}; without decode: {without}; decoder delta {} bytes",
        with - without
    )?;
    fs::write("build/decoder-sizes.txt", &report)?;
    print!("{report}");
    Ok(())
}
fn shipping(decode: bool) -> Result<u64, Box<dyn std::error::Error>> {
    let mut command = Command::new("cargo");
    command.args([
        "build",
        "--release",
        "--target",
        TARGET,
        "--target-dir",
        "build/decoder-cost",
        "-p",
        "voyager7-setup",
    ]);
    if !decode {
        command.arg("--no-default-features");
    }
    run(&mut command)?;
    let output = format!(
        "build/setup-{}.exe",
        if decode {
            "with-decoder"
        } else {
            "without-decoder"
        }
    );
    fs::copy(
        format!("build/decoder-cost/{TARGET}/release/voyager7-setup.exe"),
        &output,
    )?;
    check_imports(std::slice::from_ref(&output))?;
    Ok(fs::metadata(output)?.len())
}
const MANIFEST: &str = r#"
[package]
name = "decoder-compare"
version = "0.0.0"
edition = "2024"
publish = false
[workspace]
[dependencies]
v7-platform-windows = { path = "../../crates/v7-platform-windows" }
miniz_oxide = { version = "=0.8.9", default-features = false, features = ["with-alloc"] }
lzma-rust2 = { version = "=0.25.0", default-features = false, features = ["xz"] }
[features]
deflate = []
xz = []
[profile.release]
panic = "abort"
lto = "fat"
codegen-units = 1
strip = true
opt-level = "s"
"#;
