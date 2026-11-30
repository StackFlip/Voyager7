fn main() {
    provenance();
}

/// Build facts for `voyager7 +version` (cli/version.rs). Build-time spawns
/// only; the running exe never starts a process for them.
fn provenance() {
    let run = |program: &str, args: &[&str]| {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    println!("cargo:rerun-if-env-changed=VOYAGER7_COMMIT");
    println!("cargo:rerun-if-env-changed=VOYAGER7_CHANNEL");
    let commit = std::env::var("VOYAGER7_COMMIT")
        .ok()
        .or_else(|| run("git", &["rev-parse", "--short=12", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    // Rebuild when HEAD moves: its file, the branch ref and packed refs.
    let mut watched = vec![String::from("HEAD"), String::from("packed-refs")];
    if let Some(reference) = run("git", &["symbolic-ref", "-q", "HEAD"]) {
        watched.push(reference);
    }
    for name in watched {
        if let Some(path) = run("git", &["rev-parse", "--git-path", &name])
            && std::path::Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let compiler = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let toolchain = run(&compiler, &["--version"]).unwrap_or_else(|| "unknown".into());
    let lock = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let cosmic = std::fs::read_to_string(&lock)
        .ok()
        .and_then(|text| {
            let rest = text.split("name = \"cosmic-text\"\nversion = \"").nth(1)?;
            Some(rest.split('"').next()?.to_owned())
        })
        .unwrap_or_else(|| "unknown".into());
    let profile = std::env::var("PROFILE").unwrap_or_default();
    let opt = std::env::var("OPT_LEVEL").unwrap_or_default();
    let channel = std::env::var("VOYAGER7_CHANNEL").unwrap_or_else(|_| "stable".into());
    println!("cargo:rustc-env=V7_COMMIT={commit}");
    println!(
        "cargo:rustc-env=V7_RUSTC={}",
        toolchain.trim_start_matches("rustc ")
    );
    println!("cargo:rustc-env=V7_BUILD_MODE={profile} (opt-level {opt})");
    println!("cargo:rustc-env=V7_COSMIC_TEXT={cosmic}");
    println!("cargo:rustc-env=V7_CHANNEL={channel}");
}
