//! The Settings window's Profiles editor model (ADR 0013): every profile
//! with its file `profiles\NAME.ghostty` staged as text. Edits change one
//! key with [`crate::config_edit`], so unrelated lines keep their bytes;
//! nothing is written until Apply takes [`ProfileEditor::changes`].
extern crate alloc;
use crate::profiles::{Directory, Profile, Profiles, Source, file_name_valid, same};
use alloc::{format, string::String, vec::Vec};

/// A per-profile option the editor shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Command,
    Directory,
    Icon,
    Title,
    TabColor,
    Elevate,
    Hidden,
}
impl Field {
    /// The key the option writes in the profile file.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Name => "v7-profile-name",
            Self::Command => "command",
            Self::Directory => "working-directory",
            Self::Icon => "v7-profile-icon",
            Self::Title => "title",
            Self::TabColor => "v7-profile-tab-color",
            Self::Elevate => "v7-profile-elevate",
            Self::Hidden => "v7-profile-hidden",
        }
    }
}

/// A profile file's `theme` line (ADR 0016): none (the main
/// configuration's colours, or the profile's built-in default), an empty
/// `theme =` (Ghostty's default colours), or a theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileTheme {
    Inherit,
    None,
    Named(String),
}

/// One profile in the editor.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The file name without its extension: the profile's identity.
    pub key: String,
    /// Detected or `command`'s: it cannot be deleted or renamed, only
    /// overridden or hidden by its file.
    pub base: bool,
    /// The profile as resolved when Settings opened.
    pub effective: Profile,
    /// The file name and text on disk when Settings opened.
    disk: Option<(String, String)>,
    /// The file text now; None when there is no file.
    pub text: Option<String>,
}

/// Every profile and its staged file.
#[derive(Debug, Clone, Default)]
pub struct ProfileEditor {
    pub entries: Vec<Entry>,
    /// Files of deleted profiles, removed on Apply.
    deleted: Vec<String>,
}
impl ProfileEditor {
    /// Every profile of `profiles`, with the file `read` returns for its key.
    #[must_use]
    pub fn new(profiles: &Profiles, read: impl Fn(&str) -> Option<String>) -> Self {
        let entries = profiles
            .list
            .iter()
            .map(|profile| {
                let text = read(&profile.key);
                Entry {
                    key: profile.key.clone(),
                    base: profile.source != Source::Config,
                    effective: profile.clone(),
                    disk: text.clone().map(|t| (profile.key.clone(), t)),
                    text,
                }
            })
            .collect();
        Self {
            entries,
            deleted: Vec::new(),
        }
    }
    /// What the file sets for `field`, if anything.
    #[must_use]
    pub fn explicit(&self, index: usize, field: Field) -> Option<String> {
        let text = self.entries.get(index)?.text.as_ref()?;
        let mut config = crate::config::Config::default();
        config.file("", text.as_bytes());
        config
            .entries
            .iter()
            .rev()
            .find(|(key, _)| key == field.key())
            .map(|(_, value)| value.clone())
            .filter(|value| !value.is_empty())
    }
    /// What the editor shows for `field`: the file's value, else what the
    /// profile has without it.
    #[must_use]
    pub fn value(&self, index: usize, field: Field) -> String {
        if let Some(value) = self.explicit(index, field) {
            return value;
        }
        let Some(entry) = self.entries.get(index) else {
            return String::new();
        };
        let profile = &entry.effective;
        match field {
            Field::Name => entry.key.clone(),
            Field::Command if entry.base => profile.command.clone(),
            Field::Directory => match &profile.directory {
                Directory::Inherit => String::new(),
                directory => directory.label().into(),
            },
            Field::Icon if entry.base => profile
                .icon
                .as_ref()
                .map_or_else(String::new, crate::profiles::Icon::label),
            Field::Command | Field::Icon | Field::Title | Field::TabColor => String::new(),
            Field::Hidden => String::from(if profile.hidden_default {
                "true"
            } else {
                "false"
            }),
            Field::Elevate => String::from("false"),
        }
    }
    /// The icon the profile shows with what is staged, as `Profiles`
    /// resolves it: the file's icon, else its command's program; an
    /// installed shell without either keeps its detected icon.
    #[must_use]
    pub fn icon(&self, index: usize) -> Option<crate::profiles::Icon> {
        use crate::profiles::Icon;
        let entry = self.entries.get(index)?;
        if let Some(icon) = self
            .explicit(index, Field::Icon)
            .and_then(|value| Icon::parse(&value))
        {
            return Some(icon);
        }
        match self.explicit(index, Field::Command) {
            Some(command) => Icon::of_command(&command),
            None if entry.base => entry.effective.icon.clone(),
            None => Icon::of_command(&entry.effective.command),
        }
    }
    /// The profile file's `theme` line.
    #[must_use]
    pub fn theme(&self, index: usize) -> ProfileTheme {
        let Some(text) = self.entries.get(index).and_then(|e| e.text.as_ref()) else {
            return ProfileTheme::Inherit;
        };
        let mut config = crate::config::Config::default();
        config.file("", text.as_bytes());
        match config
            .entries
            .iter()
            .rev()
            .find(|(key, _)| key == crate::themes::KEY)
        {
            None => ProfileTheme::Inherit,
            Some((_, value)) if value.is_empty() => ProfileTheme::None,
            Some((_, value)) => ProfileTheme::Named(value.clone()),
        }
    }
    /// The theme a profile has without a `theme` line: its built-in default
    /// (Windows PowerShell's Campbell Powershell), if any.
    #[must_use]
    pub fn default_theme(&self, index: usize) -> Option<&str> {
        let entry = self.entries.get(index)?;
        if self.theme(index) != ProfileTheme::Inherit {
            return None;
        }
        entry
            .effective
            .appearance
            .iter()
            .rev()
            .find(|(key, _)| key == crate::themes::KEY)
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty())
    }
    /// Stage the profile's `theme` line.
    /// # Errors
    /// The line cannot be written.
    pub fn set_theme(&mut self, index: usize, theme: &ProfileTheme) -> Result<(), String> {
        if self.theme(index) == *theme {
            return Ok(());
        }
        let entry = self
            .entries
            .get_mut(index)
            .ok_or("No profile is selected.")?;
        let value = match theme {
            ProfileTheme::Inherit => None,
            ProfileTheme::None => Some(String::new()),
            ProfileTheme::Named(name) => Some(serialized(name)),
        };
        let text = crate::config_edit::edit(
            entry.text.as_deref().unwrap_or(""),
            crate::themes::KEY,
            value.as_deref(),
        )
        .ok_or("The theme cannot be written to the profile file.")?;
        entry.text = Some(text);
        Ok(())
    }
    /// Whether the Name field renames the file (a profile of your own
    /// without a separate shown name) rather than setting `v7-profile-name`.
    #[must_use]
    pub fn renames(&self, index: usize) -> bool {
        self.entries.get(index).is_some_and(|e| !e.base)
            && self.explicit(index, Field::Name).is_none()
    }
    /// Stage `value` for `field`; empty removes the key so the detected or
    /// main configuration's value shows through.
    /// # Errors
    /// An invalid value, with the reason to show.
    pub fn set(&mut self, index: usize, field: Field, value: &str) -> Result<(), String> {
        if value == self.value(index, field) {
            return Ok(());
        }
        if field == Field::Name && self.renames(index) {
            return self.rename(index, value);
        }
        let value = value.trim_end_matches(['\r', '\n']);
        match field {
            Field::TabColor if !value.is_empty() && crate::colors::rgb(value).is_none() => {
                return Err(format!(
                    "\"{value}\" is not a colour. Use #RRGGBB or an X11 colour name."
                ));
            }
            Field::Name if value.contains('=') => {
                return Err(String::from("A profile name cannot contain \"=\"."));
            }
            _ => {}
        }
        let hidden_default = self
            .entries
            .get(index)
            .is_some_and(|e| e.effective.hidden_default);
        let stored = match field {
            Field::Elevate => (value == "true").then_some("true"),
            // `false` is written only to show a profile a fragment hid.
            Field::Hidden => (value != if hidden_default { "true" } else { "false" })
                .then_some(if value == "true" { "true" } else { "false" }),
            _ => (!value.is_empty()).then_some(value),
        };
        let entry = self
            .entries
            .get_mut(index)
            .ok_or("No profile is selected.")?;
        let quoted = stored.map(serialized);
        let text = crate::config_edit::edit(
            entry.text.as_deref().unwrap_or(""),
            field.key(),
            quoted.as_deref(),
        )
        .ok_or("The value cannot be written to the profile file.")?;
        entry.text = Some(text);
        Ok(())
    }
    /// Rename a profile of your own: its file gets the new name on Apply.
    /// # Errors
    /// A name Windows cannot use for a file, or one another profile has.
    pub fn rename(&mut self, index: usize, name: &str) -> Result<(), String> {
        let name = name.trim();
        self.check_name(name, Some(index))?;
        let entry = self
            .entries
            .get_mut(index)
            .ok_or("No profile is selected.")?;
        if entry.base {
            return Err(String::from("An installed shell keeps its name."));
        }
        entry.key = name.into();
        entry.text.get_or_insert_with(String::new);
        Ok(())
    }
    /// A new profile of your own, `name`, running `command`.
    /// # Errors
    /// A name Windows cannot use for a file, or one another profile has.
    pub fn add(&mut self, name: &str, command: &str) -> Result<usize, String> {
        self.check_name(name, None)?;
        if self.entries.len() >= crate::profiles::PROFILES_MAX {
            return Err(format!(
                "At most {} profiles.",
                crate::profiles::PROFILES_MAX
            ));
        }
        let effective = bare(name, command);
        self.entries.push(Entry {
            key: name.into(),
            base: false,
            effective,
            disk: None,
            text: Some(format!("command = {}\n", serialized(command))),
        });
        Ok(self.entries.len() - 1)
    }
    /// Delete a profile of your own (its file goes on Apply). False for an
    /// installed shell, which can only be hidden.
    pub fn remove(&mut self, index: usize) -> bool {
        if self.entries.get(index).is_none_or(|e| e.base) {
            return false;
        }
        let entry = self.entries.remove(index);
        if let Some((key, _)) = entry.disk {
            self.deleted.push(key);
        }
        true
    }
    /// Swap profile `index` with the one `offset` places away; true when it
    /// moved. The caller writes the new order to `v7-profile-order`.
    pub fn shift(&mut self, index: usize, up: bool) -> bool {
        let Some(other) = (if up {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        }) else {
            return false;
        };
        if other >= self.entries.len() || index >= self.entries.len() {
            return false;
        }
        self.entries.swap(index, other);
        true
    }
    /// The file changes Apply makes: (file name, new text, or None to delete).
    #[must_use]
    pub fn changes(&self) -> Vec<(String, Option<String>)> {
        let mut changes: Vec<(String, Option<String>)> =
            self.deleted.iter().map(|key| (key.clone(), None)).collect();
        for entry in &self.entries {
            match &entry.disk {
                Some((key, text)) if *key == entry.key => {
                    if entry.text.as_ref() != Some(text) {
                        changes.push((key.clone(), entry.text.clone()));
                    }
                }
                Some((key, _)) => {
                    changes.push((key.clone(), None));
                    changes.push((entry.key.clone(), entry.text.clone()));
                }
                None => {
                    if let Some(text) = &entry.text {
                        changes.push((entry.key.clone(), Some(text.clone())));
                    }
                }
            }
        }
        changes
    }
    /// Whether profile `index` has unsaved changes.
    #[must_use]
    pub fn modified(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .is_some_and(|entry| match &entry.disk {
                Some((key, text)) => *key != entry.key || entry.text.as_ref() != Some(text),
                None => entry.text.is_some(),
            })
    }
    /// Whether anything waits for Apply.
    #[must_use]
    pub fn dirty(&self) -> bool {
        !self.deleted.is_empty() || (0..self.entries.len()).any(|i| self.modified(i))
    }
    /// After Apply wrote [`Self::changes`]: what is staged is now on disk.
    pub fn committed(&mut self) {
        self.deleted.clear();
        for entry in &mut self.entries {
            entry.disk = entry.text.clone().map(|text| (entry.key.clone(), text));
        }
    }
    /// The profile keys in list order, for `v7-profile-order`.
    #[must_use]
    pub fn order(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.key.as_str()).collect()
    }
    fn check_name(&self, name: &str, except: Option<usize>) -> Result<(), String> {
        if !file_name_valid(name) {
            return Err(format!(
                "\"{name}\" cannot be a file name. Avoid \\ / : * ? \" < > | =, a trailing dot or space, and names like CON or NUL."
            ));
        }
        let taken = self
            .entries
            .iter()
            .enumerate()
            .any(|(i, e)| Some(i) != except && same(&e.key, name));
        if taken {
            return Err(format!("A profile named \"{name}\" already exists."));
        }
        Ok(())
    }
}
/// A new profile of your own before Apply resolves it.
fn bare(name: &str, command: &str) -> Profile {
    Profile {
        key: name.into(),
        name: name.into(),
        command: command.into(),
        directory: Directory::Inherit,
        icon: crate::profiles::Icon::of_command(command),
        title: None,
        tab_color: None,
        elevate: false,
        hidden: false,
        path_style: None,
        source: Source::Config,
        integration: Vec::new(),
        appearance: Vec::new(),
        surface: Vec::new(),
        default_theme: None,
        hidden_default: false,
        fragment: None,
    }
}
/// A value as the config parser reads it back: surrounding whitespace and a
/// pair of outer quotes are protected by one more pair of quotes.
fn serialized(value: &str) -> String {
    if value.trim() != value || (value.len() > 1 && value.starts_with('"') && value.ends_with('"'))
    {
        format!("\"{value}\"")
    } else {
        value.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{Detected, Icon, ProfileConfig, ProfileFile};
    use alloc::vec;

    const WORK: &str = "# my work shell\ncommand = pwsh.exe\n\n# keep me\ntitle = Build\n";

    fn editor() -> ProfileEditor {
        let mut config = ProfileConfig::default();
        assert!(config.set("v7-profiles", "true"));
        let detected = vec![Detected {
            name: "Git Bash".into(),
            command: r#""C:\Program Files\Git\bin\bash.exe" --login -i"#.into(),
            icon: Icon::parse(r"C:\Program Files\Git\git-bash.exe"),
            directory: Directory::Inherit,
            ..Detected::default()
        }];
        let mut parsed = crate::config::Config::default();
        parsed.file("Work.ghostty", WORK.as_bytes());
        let (work, _) = ProfileFile::parse("Work", &parsed);
        let profiles = Profiles::resolve(&config, &detected, &[work], "cmd.exe");
        ProfileEditor::new(&profiles, |key| (key == "Work").then(|| String::from(WORK)))
    }

    #[test]
    fn fields_show_the_file_else_the_profile() {
        let e = editor();
        assert_eq!(e.entries[0].key, "Git Bash");
        assert!(e.entries[0].base);
        assert_eq!(
            e.value(0, Field::Command),
            r#""C:\Program Files\Git\bin\bash.exe" --login -i"#
        );
        assert_eq!(
            e.value(0, Field::Icon),
            r"C:\Program Files\Git\git-bash.exe"
        );
        assert_eq!(e.value(0, Field::Name), "Git Bash");
        assert_eq!(e.value(1, Field::Command), "pwsh.exe");
        assert_eq!(e.value(1, Field::Title), "Build");
        assert_eq!(e.value(1, Field::Hidden), "false");
        assert!(!e.dirty());
        assert!(e.changes().is_empty());
    }

    #[test]
    fn the_icon_follows_the_staged_fields() {
        let mut e = editor();
        // Detected: its own icon until the file sets one.
        assert_eq!(e.icon(0), Icon::parse(r"C:\Program Files\Git\git-bash.exe"));
        e.set(0, Field::Icon, r"C:\tools\git.ico").unwrap();
        assert_eq!(e.icon(0), Icon::parse(r"C:\tools\git.ico"));
        // Yours: the command's program, then the icon typed for it.
        assert_eq!(e.icon(1), Icon::parse("pwsh.exe"));
        e.set(1, Field::Command, r"C:\v7\nushell-fork\nu.exe")
            .unwrap();
        assert_eq!(e.icon(1), Icon::parse(r"C:\v7\nushell-fork\nu.exe"));
        e.set(1, Field::Icon, r"C:\Windows\System32\shell32.dll,3")
            .unwrap();
        assert_eq!(e.icon(1), Icon::parse(r"C:\Windows\System32\shell32.dll,3"));
        // A new profile runs the shell until its command changes.
        let new = e.add("Nushell", "cmd.exe").unwrap();
        assert_eq!(e.icon(new), Icon::parse("cmd.exe"));
        e.set(new, Field::Icon, r"C:\v7\nushell-fork\nu.exe")
            .unwrap();
        assert_eq!(e.icon(new), Icon::parse(r"C:\v7\nushell-fork\nu.exe"));
    }

    #[test]
    fn a_profile_picks_its_theme() {
        let mut e = editor();
        assert_eq!(e.theme(1), ProfileTheme::Inherit);
        e.set_theme(1, &ProfileTheme::Named("Dracula".into()))
            .unwrap();
        assert_eq!(e.theme(1), ProfileTheme::Named("Dracula".into()));
        assert!(
            e.entries[1]
                .text
                .as_ref()
                .unwrap()
                .contains("theme = Dracula\n")
        );
        // An empty line drops the main configuration's theme.
        e.set_theme(1, &ProfileTheme::None).unwrap();
        assert_eq!(e.theme(1), ProfileTheme::None);
        e.set_theme(1, &ProfileTheme::Inherit).unwrap();
        assert_eq!(e.entries[1].text.as_deref(), Some(WORK));
        assert!(!e.dirty());
        // A profile without a file gets one.
        e.set_theme(0, &ProfileTheme::Named("Campbell".into()))
            .unwrap();
        assert_eq!(e.entries[0].text.as_deref(), Some("theme = Campbell\n"));
        // A built-in default shows while the file sets none.
        let mut p = e.entries[0].effective.clone();
        p.appearance
            .push(("theme".into(), "Campbell Powershell".into()));
        e.entries[0].effective = p;
        assert_eq!(e.default_theme(0), None);
        e.set_theme(0, &ProfileTheme::Inherit).unwrap();
        assert_eq!(e.default_theme(0), Some("Campbell Powershell"));
    }

    #[test]
    fn edits_change_one_line_and_keep_the_rest() {
        let mut e = editor();
        e.set(1, Field::Title, "Release").unwrap();
        e.set(1, Field::TabColor, "#2d6cdf").unwrap();
        e.set(1, Field::Elevate, "true").unwrap();
        e.set(1, Field::Directory, r"D:\work").unwrap();
        let text = e.entries[1].text.clone().unwrap();
        assert!(
            text.starts_with("# my work shell\ncommand = pwsh.exe\n\n# keep me\ntitle = Release\n"),
            "{text}"
        );
        assert!(text.contains("v7-profile-tab-color = #2d6cdf\n"));
        assert!(text.contains("v7-profile-elevate = true\n"));
        // Clearing a field removes its line; false removes a switch.
        e.set(1, Field::Elevate, "false").unwrap();
        e.set(1, Field::Title, "").unwrap();
        let text = e.entries[1].text.clone().unwrap();
        assert!(!text.contains("v7-profile-elevate"));
        assert!(!text.contains("title"));
        assert!(text.contains("# keep me"));
        assert!(e.set(1, Field::TabColor, "blurple-ish").is_err());
        assert!(e.modified(1));
        assert_eq!(e.changes(), [(String::from("Work"), Some(text))]);
    }

    #[test]
    fn installed_shells_get_an_override_file() {
        let mut e = editor();
        // Unchanged values write nothing.
        let command = e.value(0, Field::Command);
        e.set(0, Field::Command, &command).unwrap();
        assert!(!e.dirty());
        e.set(0, Field::Hidden, "true").unwrap();
        e.set(0, Field::Name, "Bash").unwrap();
        assert_eq!(
            e.changes(),
            [(
                String::from("Git Bash"),
                Some(String::from(
                    "v7-profile-hidden = true\nv7-profile-name = Bash\n"
                ))
            )]
        );
        assert!(!e.remove(0));
        assert!(e.rename(0, "Other").is_err());
        // A quoted command keeps its quotes through the parser.
        e.set(0, Field::Command, r#""C:\x y\bash.exe""#).unwrap();
        assert_eq!(
            e.explicit(0, Field::Command).as_deref(),
            Some(r#""C:\x y\bash.exe""#)
        );
    }

    #[test]
    fn new_renamed_and_deleted_profiles() {
        let mut e = editor();
        let new = e.add("Admin", "cmd.exe").unwrap();
        assert_eq!(e.value(new, Field::Command), "cmd.exe");
        assert!(e.add("admin", "x").is_err());
        assert!(e.add("a/b", "x").is_err());
        // Renaming your own profile renames its file.
        e.set(1, Field::Name, "Office").unwrap();
        assert_eq!(e.entries[1].key, "Office");
        assert!(e.set(1, Field::Name, "Git Bash").is_err());
        let changes = e.changes();
        assert!(changes.contains(&(String::from("Work"), None)));
        assert!(changes.contains(&(String::from("Office"), Some(String::from(WORK)))));
        assert!(changes.contains(&(
            String::from("Admin"),
            Some(String::from("command = cmd.exe\n"))
        )));
        assert!(e.remove(1));
        assert!(e.changes().contains(&(String::from("Work"), None)));
        assert!(!e.changes().iter().any(|(k, _)| k == "Office"));
        assert_eq!(e.order(), ["Git Bash", "Admin"]);
        assert!(e.shift(1, true));
        assert_eq!(e.order(), ["Admin", "Git Bash"]);
        assert!(!e.shift(0, true));
        assert!(!e.shift(1, false));
        e.committed();
        assert!(!e.dirty());
    }

    #[test]
    fn a_profile_a_fragment_hid_is_shown_with_false() {
        let detected = vec![Detected {
            name: "Debian".into(),
            command: "wsl.exe -d Debian".into(),
            hidden: true,
            ..Detected::default()
        }];
        let profiles = Profiles::resolve(&ProfileConfig::default(), &detected, &[], "cmd.exe");
        let mut e = ProfileEditor::new(&profiles, |_| None);
        assert_eq!(e.value(0, Field::Hidden), "true");
        e.set(0, Field::Hidden, "false").expect("show");
        assert_eq!(
            e.entries[0].text.as_deref(),
            Some("v7-profile-hidden = false\n")
        );
        e.set(0, Field::Hidden, "true").expect("hide");
        assert_eq!(e.explicit(0, Field::Hidden), None);
    }
}
