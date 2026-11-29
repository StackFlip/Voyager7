//! What a new Surface runs (ADR 0013): the chosen profile's command,
//! starting directory and tab title, or a launch option's.
use crate::platform;
use crate::render::Session;
use crate::settings::Settings;
use alloc::{format, string::String};
use v7_core::bindings::Action;
use v7_core::profiles::{Directory, Profile};

/// An owned profile launch that a [`Session`] borrows.
#[derive(Debug, Clone, Default)]
pub struct Launch {
    pub command: String,
    /// The profile's own directory; it wins over inherited ones.
    pub directory: Option<String>,
    pub title: Option<String>,
    /// The profile's key, for its tab icon and colour.
    pub profile: Option<String>,
    pub elevate: bool,
}
impl Launch {
    #[must_use]
    pub fn of(profile: &Profile) -> Self {
        Self {
            command: profile.command.clone(),
            directory: directory(&profile.directory),
            title: profile.title.clone(),
            profile: Some(profile.key.clone()),
            elevate: profile.elevate,
        }
    }
    /// The default profile: what +, `new_tab`, `new_window` and `new_split`
    /// start.
    #[must_use]
    pub fn default_for(settings: &Settings) -> Self {
        settings
            .profiles
            .default_profile()
            .map_or_else(Self::shell, Self::of)
    }
    /// The platform shell, when there is no profile at all.
    fn shell() -> Self {
        Self {
            command: platform::shell(),
            ..Self::default()
        }
    }
    /// `base` with this launch's command, directory, title and profile.
    #[must_use]
    pub fn session<'a>(&'a self, base: Session<'a>) -> Session<'a> {
        Session {
            shell: Some(&self.command),
            directory: self.directory.as_deref(),
            title: self.title.as_deref(),
            ..base
        }
    }
    /// Whether this launch must go to an elevated Voyager7 instead.
    #[must_use]
    pub fn elsewhere(&self) -> bool {
        self.elevate && !platform::profiles::elevated()
    }
    /// Open this profile in an elevated Voyager7 window (ADR 0013, "Run as
    /// Administrator"). Declining the UAC prompt does nothing.
    pub fn run_elevated(&self, owner: Option<&platform::Window>, class: &str, cwd: Option<&str>) {
        let Some(profile) = &self.profile else {
            return;
        };
        let mut arguments = crate::instances::quote(&format!("--class={class}"));
        arguments.push(' ');
        arguments.push_str(&crate::instances::quote(&format!("--v7-profile={profile}")));
        if let Some(cwd) = cwd.or(self.directory.as_deref()) {
            arguments.push(' ');
            arguments.push_str(&crate::instances::quote(&format!(
                "--working-directory={cwd}"
            )));
        }
        if !platform::profiles::run_elevated(owner, &arguments) {
            platform::debug("Voyager7: the elevated profile did not start\n");
        }
    }
}

/// A profile's fixed starting directory: None for `inherit`.
#[must_use]
pub fn directory(directory: &Directory) -> Option<String> {
    let home = platform::fonts::environment("USERPROFILE");
    match directory {
        Directory::Inherit => None,
        Directory::Home => (!home.is_empty()).then_some(home),
        Directory::Path(path) => Some(v7_core::profiles::expand(path, &home, |name| {
            platform::fonts::environment(name)
        })),
    }
}

/// What a creating action starts: the profile and the plain action that
/// makes its tab, split or window. None for any other action.
#[must_use]
pub fn creating(settings: &Settings, action: Action) -> Option<(Launch, Action)> {
    let profiles = &settings.profiles;
    let launch = |n| profiles.nth(n).map(Launch::of);
    match action {
        Action::NewTab | Action::NewWindow | Action::NewSplit(_) => {
            Some((Launch::default_for(settings), action))
        }
        Action::NewTabProfile(n) => Some((launch(n)?, Action::NewTab)),
        Action::NewSplitProfile(n) => Some((launch(n)?, Action::NewSplit(None))),
        Action::NewWindowProfile(n) => Some((launch(n)?, Action::NewWindow)),
        _ => None,
    }
}
/// The launch a `--v7-profile=`, `--command=`, `--working-directory=` and
/// `--title=` request names, over the default profile.
#[must_use]
pub fn requested(settings: &Settings, options: &crate::instances::Options) -> Launch {
    let mut launch = options
        .profile
        .as_deref()
        .and_then(|name| settings.profiles.find(name))
        .map_or_else(|| Launch::default_for(settings), Launch::of);
    if let Some(command) = &options.command {
        launch.command.clone_from(command);
        // An explicit command is not the profile's program.
        if options.profile.is_none() {
            launch.profile = None;
        }
    }
    if options.cwd.is_some() {
        launch.directory = None;
    }
    if let Some(title) = &options.title {
        launch.title = Some(title.clone());
    }
    launch
}
