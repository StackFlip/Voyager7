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
    /// The main configuration's shell integration with the profile file's
    /// `shell-integration*` entries applied; None when it has none.
    pub integration: Option<v7_core::shell_integration::Integration>,
    /// The tab's icon and colour; none when profiles are off.
    pub icon: Option<v7_core::profiles::Icon>,
    pub tab_color: Option<[u8; 3]>,
    /// The profile's own colours (ADR 0016); None: the configuration's.
    pub colors: Option<v7_core::colors::Colors>,
    /// The profile's own font, cursor and `env` (ADR 0013).
    pub look: v7_core::profiles::SurfaceLook,
}
impl Launch {
    #[must_use]
    pub fn of(settings: &Settings, profile: &Profile) -> Self {
        let integration = (!profile.integration.is_empty()).then(|| {
            let mut integration = settings.integration.clone();
            for (key, value) in &profile.integration {
                integration.set(key, value);
            }
            integration
        });
        Self {
            command: profile.command.clone(),
            directory: directory(&profile.directory),
            title: profile.title.clone(),
            profile: Some(profile.key.clone()),
            elevate: profile.elevate,
            integration,
            icon: profile
                .icon
                .clone()
                .filter(|_| settings.profile_config.enabled),
            tab_color: profile
                .tab_color
                .filter(|_| settings.profile_config.enabled),
            colors: settings.profile_colors_of(profile),
            look: look(settings, Some(profile)),
        }
    }
    /// The default profile: what +, `new_tab`, `new_window` and `new_split`
    /// start.
    #[must_use]
    pub fn default_for(settings: &Settings) -> Self {
        settings
            .default_profile()
            .as_ref()
            .map_or_else(Self::shell, |profile| Self::of(settings, profile))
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
            integration: self.integration.as_ref(),
            tab_icon: self.icon.as_ref(),
            tab_color: self.tab_color,
            colors: self.colors.as_ref(),
            profile: self.profile.as_deref(),
            font: self.look.font.as_ref(),
            cursor: self.look.cursor.as_ref(),
            env: self.look.env.as_ref(),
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

/// `profile`'s font, cursor and `env` over the configuration's; nothing of
/// its own without a profile or without such keys.
#[must_use]
pub fn look(settings: &Settings, profile: Option<&Profile>) -> v7_core::profiles::SurfaceLook {
    profile.map_or_else(v7_core::profiles::SurfaceLook::default, |profile| {
        v7_core::profiles::SurfaceLook::over(
            &profile.surface,
            &settings.font,
            &settings.cursor,
            &settings.env,
        )
    })
}

/// Give `window`'s menus these settings' profiles, detected on first use.
pub fn serve(window: &platform::Window, settings: &alloc::rc::Rc<Settings>) {
    let settings = settings.clone();
    window.profile_source(alloc::rc::Rc::new(move || settings.profiles().clone()));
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
    let profiles = settings.profiles();
    let launch = |n| profiles.nth(n).map(|profile| Launch::of(settings, profile));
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
        .and_then(|name| settings.profiles().find(name))
        .map_or_else(
            || Launch::default_for(settings),
            |p| Launch::of(settings, p),
        );
    if let Some(command) = &options.command {
        launch.command.clone_from(command);
        // An explicit command is not the profile's program.
        if options.profile.is_none() {
            launch.profile = None;
            launch.colors = None;
            launch.look = v7_core::profiles::SurfaceLook::default();
        }
    }
    if options.cwd.is_some() {
        launch.directory = None;
    }
    if let Some(title) = &options.title {
        launch.title = Some(title.clone());
    }
    if let Some(mode) = &options.integration {
        let mut integration = launch
            .integration
            .take()
            .unwrap_or_else(|| settings.integration.clone());
        integration.set("shell-integration", mode);
        launch.integration = Some(integration);
    }
    launch
}

/// `--diag-profiles PATH`: write every profile, the default and how long
/// detection took, for tests on the Windows VMs.
/// # Errors
/// When the configuration is invalid or the report cannot be written.
pub fn report(path: &str) -> Result<(), u32> {
    report_to(path).map_err(|()| 1)
}
fn report_to(path: &str) -> Result<(), ()> {
    use core::fmt::Write;
    let settings = Settings::load(&platform::arguments()).map_err(|_| ())?;
    let profiles = settings.profiles();
    let mut text = String::new();
    writeln!(
        text,
        "enabled={} detect_us={} fragments_us={} default={}",
        profiles.enabled,
        platform::profiles::detect_us(),
        platform::profiles::fragments_us(),
        profiles.default_profile().map_or("", |p| p.key.as_str())
    )
    .map_err(|_| ())?;
    for profile in &profiles.list {
        let icon = profile.icon.as_ref().map(v7_core::profiles::Icon::label);
        let loaded = profile
            .icon
            .as_ref()
            .is_some_and(|icon| !platform::profiles::icon(icon, 16).is_null());
        writeln!(
            text,
            "{}\t{}\t{:?}\t{}\ticon={} loaded={loaded} hidden={} elevate={} dir={} fragment={} theme_from={} colors=[{}]",
            profile.key,
            profile.name,
            profile.source,
            profile.command,
            icon.unwrap_or_default(),
            profile.hidden,
            profile.elevate,
            profile.directory.label(),
            profile.fragment.as_deref().unwrap_or(""),
            profile
                .default_theme
                .as_ref()
                .map(v7_core::profiles::DefaultTheme::hint)
                .unwrap_or_default(),
            profile
                .appearance
                .iter()
                .map(|(key, value)| format!("{key} = {value}"))
                .collect::<alloc::vec::Vec<_>>()
                .join("; ")
        )
        .map_err(|_| ())?;
    }
    for file in &profiles.fragment_files {
        writeln!(text, "fragment-file\t{}\t{}", file.source, file.path).map_err(|_| ())?;
    }
    for scheme in &profiles.schemes {
        writeln!(text, "fragment-scheme\t{}\t{}", scheme.name, scheme.source).map_err(|_| ())?;
    }
    text.push_str(&settings.diagnostics);
    platform::write_file(path, text.as_bytes()).map_err(|_| ())
}
