use std::{env, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let target = env::var("CARGO_CFG_TARGET_OS")?;
    let arch = env::var("CARGO_CFG_TARGET_ARCH")?;
    if arch != "x86_64" || !["linux", "windows"].contains(&target.as_str()) {
        return Err("v7-vt supports x86_64 Linux and Windows only".into());
    }
    let (directory, name) = if target == "windows" {
        ("x86_64-windows.win7-gnu", "+verbatim=ghostty-vt-static.lib")
    } else {
        ("x86_64-linux-gnu", "ghostty-vt")
    };
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../build/out")
        .join(directory)
        .join("lib");
    println!("cargo:rustc-link-search=native={}", path.display());
    if target == "windows" {
        println!("cargo:rustc-link-lib=static:{name}");
        println!("cargo:rustc-link-lib=ntdll");
    } else {
        println!("cargo:rustc-link-lib=static={name}");
    }
    println!("cargo:rerun-if-changed={}", path.display());
    provenance(&path);
    Ok(())
}

/// Build facts for `voyager7 +version`: the Zig that built the library
/// (recorded by scripts/build-vt.sh), the vendored Ghostty commit and the
/// number of Voyager7 patches applied to it. Unknown stays "unknown".
fn provenance(lib: &std::path::Path) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let recorded = lib.with_file_name("zig-version");
    println!("cargo:rerun-if-changed={}", recorded.display());
    let zig = std::fs::read_to_string(&recorded)
        .ok()
        .or_else(|| command("zig", &["version"], &root))
        .map_or_else(|| "unknown".into(), |v| v.trim().to_owned());
    let vendor = root.join("vendor/ghostty");
    let ghostty = command(
        "git",
        &[
            "-C",
            &vendor.to_string_lossy(),
            "describe",
            "--tags",
            "--always",
        ],
        &root,
    )
    .map_or_else(|| "unknown".into(), |v| v.trim().to_owned());
    let patches_dir = root.join("patches/ghostty");
    println!("cargo:rerun-if-changed={}", patches_dir.display());
    let patches = std::fs::read_dir(&patches_dir).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "patch"))
            .count()
    });
    println!("cargo:rustc-env=V7_VT_ZIG={zig}");
    println!("cargo:rustc-env=V7_VT_GHOSTTY={ghostty}");
    println!("cargo:rustc-env=V7_VT_PATCHES={patches}");
}
fn command(program: &str, args: &[&str], directory: &std::path::Path) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .current_dir(directory)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
