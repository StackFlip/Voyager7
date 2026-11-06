extern crate alloc;
#[path = "../../crates/voyager7/src/settings.rs"]
mod settings;
mod render {
    pub const IMPLICIT_BIDI: bool = true;
}
mod platform {
    pub fn write_file(path: &str, bytes: &[u8]) -> Result<(), u32> {
        std::fs::write(path, bytes).map_err(|_| 1_u32)
    }
    pub fn debug(_: &str) {}
    pub mod fonts {
        pub fn environment(_: &str) -> String {
            String::new()
        }
    }
    pub fn read_file(path: &str) -> Result<Vec<u8>, u32> {
        std::fs::read(path).map_err(|_| 1_u32)
    }
}

#[test]
fn display_configuration_and_cli_precedence() -> Result<(), Box<dyn std::error::Error>> {
    use v7_text::bidi::BaseSetting;
    assert!(settings::Settings::load(&["--config".into()]).is_err());
    let defaults = settings::Settings::load(&[]).map_err(|()| "defaults")?;
    assert!(defaults.implicit);
    assert_eq!(defaults.base, BaseSetting::Auto);
    let path = std::env::temp_dir().join(format!(
        "voyager7-bidi-settings-{}.conf",
        std::process::id()
    ));
    std::fs::write(&path, "# Arabic policy\nbidi = off\nbidi-base = rtl\n")?;
    let mut args = vec!["--config".into(), path.to_str().ok_or("path")?.into()];
    let config = settings::Settings::load(&args).map_err(|()| "config")?;
    assert!(!config.implicit);
    assert_eq!(config.base, BaseSetting::Rtl);
    args.extend([
        "--bidi".into(),
        "implicit".into(),
        "--bidi-base".into(),
        "ltr".into(),
    ]);
    let cli = settings::Settings::load(&args).map_err(|()| "CLI")?;
    assert!(cli.implicit);
    assert_eq!(cli.base, BaseSetting::Ltr);
    args.push("--no-bidi".into());
    assert!(
        !settings::Settings::load(&args)
            .map_err(|()| "off")?
            .implicit
    );
    for text in [
        "bidi = yes",
        "bidi-base = first",
        "other = auto",
        "bidi off",
    ] {
        std::fs::write(&path, text)?;
        assert!(settings::Settings::load(&args).is_ok());
    }
    std::fs::write(&path, "#".repeat(65537))?;
    assert!(settings::Settings::load(&args).is_ok());
    std::fs::remove_file(path)?;
    assert!(settings::Settings::load(&["--bidi-base".into()]).is_err());
    Ok(())
}

#[test]
fn equals_cli_reset_and_report() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("v7-config-report-{}", std::process::id()));
    let args = vec![
        "voyager7".into(),
        "--bidi=off".into(),
        "--bidi=".into(),
        "--font-family=A".into(),
        "--font-family=B".into(),
        "+show-config".into(),
        path.to_str().ok_or("path")?.into(),
    ];
    assert!(
        settings::Settings::load(&args)
            .map_err(|()| "config")?
            .implicit
    );
    let report = std::fs::read_to_string(&path)?;
    assert_eq!(report.matches("not supported yet").count(), 1);
    std::fs::remove_file(path)?;
    Ok(())
}
