extern crate alloc;
#[path = "../../crates/voyager7/src/settings.rs"]
mod settings;
mod platform {
    pub fn debug(_: &str) {}
    pub fn write_file(path: &str, bytes: &[u8]) -> Result<(), u32> {
        std::fs::write(path, bytes).map_err(|_| 1_u32)
    }
    pub mod fonts {
        pub fn environment(_: &str) -> String {
            String::new()
        }
    }
    pub fn read_file(path: &str) -> Result<Vec<u8>, u32> {
        std::fs::read(path).map_err(|_| 1_u32)
    }
    pub fn shell() -> String {
        String::from(r"C:\Windows\system32\cmd.exe")
    }
    pub mod profiles {
        use v7_core::profiles::{Detected, Directory, Icon};
        /// A Windows 10 with Git for Windows.
        pub fn detect(all: bool) -> Vec<Detected> {
            let shell = |name: &str, command: &str| Detected {
                name: name.into(),
                command: command.into(),
                icon: Icon::of_command(command),
                directory: Directory::Inherit,
            };
            let mut found = vec![shell("Command Prompt", &super::shell())];
            if all {
                found.push(shell(
                    "Git Bash",
                    r#""C:\Program Files\Git\bin\bash.exe" --login -i"#,
                ));
            }
            found
        }
    }
}

#[test]
fn display_configuration_and_cli_precedence() -> Result<(), Box<dyn std::error::Error>> {
    use v7_text::bidi::BaseSetting;
    assert!(settings::Settings::load(&["--config".into()]).is_err());
    let defaults = settings::Settings::load(&[]).map_err(|_| "defaults")?;
    assert!(defaults.implicit);
    assert_eq!(defaults.base, BaseSetting::Auto);
    let path = std::env::temp_dir().join(format!(
        "voyager7-bidi-settings-{}.conf",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "# Arabic policy\nv7-bidi = off\nv7-bidi-base = rtl\n",
    )?;
    let mut args = vec!["--config".into(), path.to_str().ok_or("path")?.into()];
    let config = settings::Settings::load(&args).map_err(|_| "config")?;
    assert!(!config.implicit);
    assert_eq!(config.base, BaseSetting::Rtl);
    args.extend([
        "--v7-bidi".into(),
        "implicit".into(),
        "--v7-bidi-base".into(),
        "ltr".into(),
    ]);
    let cli = settings::Settings::load(&args).map_err(|_| "CLI")?;
    assert!(cli.implicit);
    assert_eq!(cli.base, BaseSetting::Ltr);
    args.push("--no-bidi".into());
    assert!(!settings::Settings::load(&args).map_err(|_| "off")?.implicit);
    for text in [
        "v7-bidi = yes",
        "v7-bidi-base = first",
        "other = auto",
        "bidi off",
    ] {
        std::fs::write(&path, text)?;
        assert_eq!(
            settings::Settings::load(&args).is_err(),
            text.starts_with("v7-")
        );
    }
    std::fs::write(&path, "#".repeat(65537))?;
    assert!(settings::Settings::load(&args).is_ok());
    std::fs::remove_file(path)?;
    assert!(settings::Settings::load(&["--v7-bidi-base".into()]).is_err());
    Ok(())
}

#[test]
fn equals_cli_reset_and_report() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("v7-config-report-{}", std::process::id()));
    let args = vec![
        "voyager7".into(),
        "--v7-bidi=off".into(),
        "--v7-bidi=".into(),
        "--font-family=A".into(),
        "--font-family=B".into(),
        "+show-config".into(),
        path.to_str().ok_or("path")?.into(),
    ];
    assert!(
        settings::Settings::load(&args)
            .map_err(|_| "config")?
            .implicit
    );
    let report = std::fs::read_to_string(&path)?;
    assert!(report.contains("font-family = B"));
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn extensions_reset_and_unprefixed_keys_do_not_change_settings() -> Result<(), &'static str> {
    use v7_text::bidi::BaseSetting;
    let configured = settings::Settings::load(&[
        "--v7-bidi=off".into(),
        "--v7-bidi-base=rtl".into(),
        "--v7-conpty=system".into(),
    ])
    .map_err(|_| "configured")?;
    assert!(!configured.implicit);
    assert_eq!(configured.base, BaseSetting::Rtl);
    assert_eq!(configured.conpty, "system");
    let reset = settings::Settings::load(&[
        "--v7-bidi=off".into(),
        "--v7-bidi=".into(),
        "--v7-bidi-base=rtl".into(),
        "--v7-bidi-base=".into(),
        "--v7-conpty=system".into(),
        "--v7-conpty=".into(),
        "--bidi=off".into(),
        "--bidi-base=rtl".into(),
        "--conpty=system".into(),
    ])
    .map_err(|_| "reset")?;
    assert!(reset.implicit);
    assert_eq!(reset.base, BaseSetting::Auto);
    assert_eq!(reset.conpty, "auto");
    Ok(())
}

#[test]
fn profiles_and_ghosttys_command() -> Result<(), &'static str> {
    let load = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| (*a).into()).collect();
        settings::Settings::load(&args)
    };
    let defaults = load(&[]).map_err(|_| "defaults")?;
    let profiles = defaults.profiles();
    assert_eq!(profiles.enabled, cfg!(target_os = "windows"));
    assert_eq!(
        profiles.default_profile().map(|p| p.command.as_str()),
        Some(r"C:\Windows\system32\cmd.exe")
    );
    let configured = load(&[
        "--v7-profiles=true",
        "--v7-profile-command=Work=pwsh.exe -NoLogo",
        "--v7-profile-hidden=Git Bash=true",
        "--v7-default-profile=work",
        // Launch options are not configuration.
        "--v7-profile=Git Bash",
        "--title=x",
    ])
    .map_err(|_| "configured")?;
    // The default is known without detection when configured.
    assert_eq!(
        configured.default_profile().map(|p| p.key),
        Some(String::from("Work"))
    );
    let profiles = configured.profiles();
    let names: Vec<&str> = profiles.visible().map(|(_, p)| p.name.as_str()).collect();
    assert_eq!(names, ["Command Prompt", "Work"]);
    assert_eq!(
        profiles.default_profile().map(|p| p.key.as_str()),
        Some("Work")
    );
    // The CLI's --command= is Ghostty's `command`: every new Surface's.
    let command = load(&["--v7-profiles=true", "--command=nu --login"]).map_err(|_| "command")?;
    assert_eq!(
        command.default_profile().map(|p| p.command),
        Some(String::from("nu --login"))
    );
    // Invalid profile values fail the load like any other invalid value.
    assert!(load(&["--v7-profile-elevate=Work=perhaps"]).is_err());
    assert!(load(&["--v7-profiles=maybe"]).is_err());
    // An unknown default falls back to Command Prompt; a detected one is
    // found after detection.
    let unknown =
        load(&["--v7-profiles=true", "--v7-default-profile=Nobody"]).map_err(|_| "unknown")?;
    assert_eq!(
        unknown.default_profile().map(|p| p.key),
        Some(String::from("Command Prompt"))
    );
    let detected =
        load(&["--v7-profiles=true", "--v7-default-profile=git bash"]).map_err(|_| "detected")?;
    assert_eq!(
        detected.default_profile().map(|p| p.key),
        Some(String::from("Git Bash"))
    );
    Ok(())
}
