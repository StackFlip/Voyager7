extern crate alloc;
#[path = "../../crates/voyager7/src/settings.rs"]
mod settings;
#[path = "../../crates/voyager7/src/themes.rs"]
#[allow(dead_code)]
mod themes;
mod platform {
    pub fn debug(_: &str) {}
    pub mod theme {
        pub fn configure(_: v7_core::window_theme::WindowTheme, _: [u8; 3]) {}
        pub fn system_dark() -> bool {
            std::env::var_os("V7_TEST_DARK").is_some()
        }
    }
    /// pwsh 6 under `tools6`; nothing else has a version resource here.
    pub fn file_version(path: &str) -> String {
        if path.contains("tools6") {
            "6.2.7.0"
        } else {
            "unavailable"
        }
        .into()
    }
    pub fn write_file(path: &str, bytes: &[u8]) -> Result<(), u32> {
        std::fs::write(path, bytes).map_err(|_| 1_u32)
    }
    pub mod fonts {
        pub fn environment(_: &str) -> String {
            String::new()
        }
        pub fn create_directory(_: &str) {}
    }
    pub fn create_file(_: &str, _: &[u8]) -> Result<(), u32> {
        Err(1)
    }
    pub fn read_file(path: &str) -> Result<Vec<u8>, u32> {
        // Profile paths are joined with Windows separators.
        std::fs::read(path.replace('\\', "/")).map_err(|_| 2_u32)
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
                ..Detected::default()
            };
            let mut found = vec![shell("Command Prompt", &super::shell())];
            if all {
                found.push(shell(
                    "Windows PowerShell",
                    r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
                ));
                found.push(shell(
                    "PowerShell",
                    r#""C:\Program Files\PowerShell\7\pwsh.exe""#,
                ));
                found.push(shell("PowerShell (path)", r"C:\tools6\pwsh.exe"));
                found.push(shell(
                    "Git Bash",
                    r#""C:\Program Files\Git\bin\bash.exe" --login -i"#,
                ));
            }
            found
        }
        /// A fragment that gives Git Bash a scheme, as Ubuntu's does.
        pub fn fragments() -> v7_core::wt_fragments::Fragments {
            use v7_core::wt_fragments::{FragmentProfile, Fragments, Scheme, generated_guid};
            Fragments {
                schemes: vec![Scheme {
                    name: "Dracula".into(),
                    source: "Git".into(),
                    text: "background = #102030\npalette = 1=#aa0000\n".into(),
                }],
                profiles: vec![FragmentProfile {
                    updates: Some(generated_guid("Git Bash")),
                    scheme: Some(("Dracula".into(), "Dracula".into())),
                    source: "Git".into(),
                    ..FragmentProfile::default()
                }],
                ..Fragments::default()
            }
        }
        pub fn files(folder: &str) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(folder.replace('\\', "/"))
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok()?.file_name().into_string().ok())
                        .filter_map(|n| n.strip_suffix(".ghostty").map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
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
fn profiles_and_ghosttys_command() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("v7-profiles-{}", std::process::id()));
    std::fs::create_dir_all(root.join("profiles"))?;
    let main = root.join("config");
    let main = main.to_str().ok_or("path")?;
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text);
    let load = |args: &[&str]| {
        let mut all: Vec<String> = vec!["--config".into(), main.into()];
        all.extend(args.iter().map(|a| String::from(*a)));
        settings::Settings::load(&all).map_err(|_| "load")
    };
    write("config", "v7-profiles = true\n")?;
    let defaults = load(&[])?;
    assert_eq!(
        defaults.default_profile().map(|p| p.command),
        Some(String::from(r"C:\Windows\system32\cmd.exe"))
    );
    write(
        "profiles/Work.ghostty",
        "command = pwsh.exe -NoLogo\ntitle = Build\nkeybind = ctrl+a=ignore\n",
    )?;
    write("profiles/Git Bash.ghostty", "v7-profile-hidden = true\n")?;
    write("profiles/Plain.ghostty", "title = Plain\n")?;
    write("config", "v7-profiles = true\nv7-default-profile = work\n")?;
    // Launch options are not configuration.
    let configured = load(&["--v7-profile=Git Bash", "--title=x"])?;
    assert!(
        configured.diagnostics.is_empty(),
        "{}",
        configured.diagnostics
    );
    // The default is read from its own file, without detection.
    let work = configured.default_profile().ok_or("default")?;
    assert_eq!(work.command, "pwsh.exe -NoLogo");
    assert_eq!(work.title.as_deref(), Some("Build"));
    let profiles = configured.profiles();
    let names: Vec<&str> = profiles.visible().map(|(_, p)| p.name.as_str()).collect();
    let shells = ["Command Prompt", "Windows PowerShell", "PowerShell"];
    assert_eq!(names[..3], shells);
    assert_eq!(names[3..], ["PowerShell (path)", "Plain", "Work"]);
    assert_eq!(
        profiles.default_profile().map(|p| p.key.as_str()),
        Some("Work")
    );
    assert_eq!(
        profiles.find("plain").map(|p| p.command.as_str()),
        Some(r"C:\Windows\system32\cmd.exe")
    );
    // The CLI's --command= is Ghostty's `command`: the default and what
    // profile files without one run.
    write("config", "v7-profiles = true\n")?;
    let command = load(&["--command=nu --login"])?;
    assert_eq!(
        command.default_profile().map(|p| p.command),
        Some(String::from("nu --login"))
    );
    assert_eq!(
        command.profiles().find("Plain").map(|p| p.command.as_str()),
        Some("nu --login")
    );
    // Profile metadata in the main file is a warning; bad values still fail.
    let misplaced = load(&["--v7-profile-hidden=true"])?;
    assert!(misplaced.diagnostics.contains("only in a profile file"));
    assert!(load(&["--v7-profiles=maybe"]).is_err());
    // An unknown default falls back to Command Prompt; a detected one is
    // found after detection.
    let unknown = load(&["--v7-default-profile=Nobody"])?;
    assert_eq!(
        unknown.default_profile().map(|p| p.key),
        Some(String::from("Command Prompt"))
    );
    let detected = load(&["--v7-default-profile=git bash"])?;
    assert_eq!(
        detected.default_profile().map(|p| p.key),
        Some(String::from("Git Bash"))
    );
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn themes_follow_ghostty_and_profiles() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("v7-themes-{}", std::process::id()));
    std::fs::create_dir_all(root.join("profiles"))?;
    std::fs::create_dir_all(root.join("themes"))?;
    let main = root.join("config");
    let main = main.to_str().ok_or("path")?;
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text);
    let load = |args: &[&str]| {
        let mut all: Vec<String> = vec!["--config".into(), main.into()];
        all.extend(args.iter().map(|a| String::from(*a)));
        settings::Settings::load(&all)
    };
    // A built-in theme; the configuration's colours win wherever they are.
    write("config", "background = #010203\ntheme = Campbell\n")?;
    let campbell = load(&[])?;
    assert_eq!(campbell.colors.background, [1, 2, 3]);
    assert_eq!(campbell.colors.foreground, [0xcc; 3]);
    assert_eq!(campbell.colors.palette[4], [0x00, 0x37, 0xda]);
    // The themes folder wins over the collection; theme and config-file
    // are ignored inside a theme.
    write(
        "themes/Campbell",
        "theme = Dracula\nconfig-file = x\nforeground = #0a0b0c\n",
    )?;
    let user = load(&[])?;
    assert_eq!(user.colors.foreground, [10, 11, 12]);
    assert_eq!(
        user.colors.palette[4],
        v7_core::colors::Colors::default().palette[4]
    );
    // Light and dark follow Windows' app mode; `auto` becomes `system`.
    write("config", "theme = light:Campbell Powershell,dark:Dracula\n")?;
    let light = load(&[])?;
    assert_eq!(light.colors.background, [0x01, 0x24, 0x56]);
    assert_eq!(
        light.window_theme,
        v7_core::window_theme::WindowTheme::System
    );
    // An unknown theme is a warning, never fatal.
    write("config", "theme = Nope\n")?;
    let unknown = load(&[])?;
    assert!(
        unknown.theme_problems.contains("theme \"Nope\" not found"),
        "{}",
        unknown.theme_problems
    );
    assert!(load(&["--theme=light:x"]).is_err());
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn profiles_have_their_own_colours() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("v7-profile-themes-{}", std::process::id()));
    std::fs::create_dir_all(root.join("profiles"))?;
    let main = root.join("config");
    let main = main.to_str().ok_or("path")?;
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text);
    let load = || settings::Settings::load(&["--config".into(), main.into()]);
    // PowerShell before 7, not the default, gets Campbell Powershell.
    write("config", "v7-profiles = true\n")?;
    let plain = load()?;
    let colors = |s: &settings::Settings, key: &str| {
        let profile = s.profiles().find(key).cloned().ok_or("profile")?;
        Ok::<_, &str>(s.profile_colors_of(&profile))
    };
    let ps = colors(&plain, "Windows PowerShell")?.ok_or("themed")?;
    assert_eq!(ps.background, [0x01, 0x24, 0x56]);
    assert!(colors(&plain, "PowerShell (path)")?.is_some());
    assert!(colors(&plain, "PowerShell")?.is_none());
    assert!(colors(&plain, "Command Prompt")?.is_none());
    // A Windows Terminal fragment's scheme, by the same rules (ADR 0018),
    // even where a built-in theme has its name (Dracula's is #282a36).
    let git = colors(&plain, "Git Bash")?.ok_or("fragment theme")?;
    assert_eq!(git.background, [0x10, 0x20, 0x30]);
    write(
        "config",
        "v7-profiles = true\nv7-profile-fragments = false\n",
    )?;
    assert!(colors(&load()?, "Git Bash")?.is_none());
    // ... unless it is the default, or colours are configured anywhere.
    write(
        "config",
        "v7-profiles = true\nv7-default-profile = Windows PowerShell\n",
    )?;
    assert!(colors(&load()?, "Windows PowerShell")?.is_none());
    write("config", "v7-profiles = true\npalette = 3=#333333\n")?;
    assert!(colors(&load()?, "Windows PowerShell")?.is_none());
    // A profile's own theme and colours, over the main configuration's.
    write(
        "config",
        "v7-profiles = true\nforeground = #111111\nselection-background = #222222\n",
    )?;
    write(
        "profiles/Work.ghostty",
        "command = cmd.exe\nbackground = #444444\ntheme = Campbell Powershell\n",
    )?;
    let layered = load()?;
    let work = colors(&layered, "Work")?.ok_or("work")?;
    assert_eq!(work.background, [0x44; 3]);
    assert_eq!(work.foreground, [0xcc; 3]);
    assert_eq!(
        work.selection_background,
        Some(v7_core::colors::Color::Rgb([0x22; 3]))
    );
    assert_eq!(layered.colors.foreground, [0x11; 3]);
    std::fs::remove_dir_all(root)?;
    Ok(())
}
