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
    Ok(())
}
