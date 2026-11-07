fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=voyager7.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIR missing")?);
    let resource = output.join("voyager7.rc");
    let manifest = std::path::Path::new("voyager7.manifest").canonicalize()?;
    std::fs::write(&resource, format!("1 24 \"{}\"\n", manifest.display()))?;
    let res = output.join("voyager7.res");
    if !std::process::Command::new("llvm-rc")
        .arg("/fo")
        .arg(&res)
        .arg(&resource)
        .status()?
        .success()
    {
        return Err("manifest resource compilation failed".into());
    }
    println!("cargo:rustc-link-arg-bin=voyager7={}", res.display());
    Ok(())
}
