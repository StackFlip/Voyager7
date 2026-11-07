fn main() {
    println!("cargo:rerun-if-env-changed=VOYAGER7_SETUP_TEST_ID");
    println!("cargo:rerun-if-changed=setup.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    let resource = output.join("setup.rc");
    let manifest = std::path::Path::new("setup.manifest")
        .canonicalize()
        .unwrap_or_default();
    let contents = format!("1 24 \"{}\"\n", manifest.display());
    if std::fs::write(&resource, contents).is_err() {
        std::process::exit(1);
    }
    let res = output.join("setup.res");
    let result = std::process::Command::new("llvm-rc")
        .arg("/fo")
        .arg(&res)
        .arg(&resource)
        .status();
    if !result.is_ok_and(|s| s.success()) {
        std::process::exit(1);
    }
    println!("cargo:rustc-link-arg={}", res.display());
}
