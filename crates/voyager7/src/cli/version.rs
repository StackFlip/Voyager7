//! `voyager7 +version` (Version and Build Config, like Ghostty's
//! `src/cli/version.zig`), and `+version --full` and the palette's Copy
//! Version Info: everything a bug report needs, adding Windows, Backend and
//! Install.
//! Read-only and fast: registry reads, file checks and one device-only D3D11
//! probe; no process spawns, and paths are shown relative to `%APPDATA%` etc.
//! This only gathers; `v7_core::version_report` decides and formats.
use crate::platform::{self, system_info};
use alloc::{format, string::String, vec::Vec};
use v7_core::version_report::{self as report, Component};

/// The report text; `full` adds this system's details (Windows, Backend,
/// Install), which are gathered only then.
#[must_use]
pub fn text(full: bool) -> String {
    let vt = v7_vt::build_info();
    report::text(&report::Report {
        version: env!("CARGO_PKG_VERSION"),
        channel: env!("V7_CHANNEL"),
        commit: env!("V7_COMMIT"),
        build: report::Build {
            rust: env!("V7_RUSTC"),
            mode: env!("V7_BUILD_MODE"),
            cosmic_text: env!("V7_COSMIC_TEXT"),
            gpu: v7_gpu_d3d11::probe().map(|p| report::Gpu {
                warp: p.warp,
                feature_level: p.feature_level,
                adapter: p.adapter,
                vendor: p.vendor,
                device: p.device,
            }),
            vt: report::Library {
                version: &vt.version,
                optimize: vt.optimize,
                simd: vt.simd,
                kitty_graphics: vt.kitty_graphics,
                ghostty: v7_vt::GHOSTTY_SOURCE,
                patches: v7_vt::PATCHES,
                zig: v7_vt::ZIG_VERSION,
            },
        },
        system: full.then(|| {
            let directory = executable_directory();
            report::System {
                os: system_info::windows(),
                backend: backend(&directory),
                install: install(&directory),
            }
        }),
    })
}

fn executable_directory() -> String {
    platform::ipc::executable_path()
        .ok()
        .and_then(|p| p.rsplit_once('\\').map(|(d, _)| String::from(d)))
        .unwrap_or_default()
}
fn beside(directory: &str, name: &str) -> String {
    format!("{directory}\\{name}")
}
fn present(directory: &str, name: &str) -> bool {
    system_info::exists(&beside(directory, name))
}
/// The bundled `OpenConsole`'s version when both sidecars are beside the exe.
fn bundled(directory: &str) -> Option<String> {
    (present(directory, "OpenConsole.exe") && present(directory, "conpty.dll"))
        .then(|| platform::file_version(&beside(directory, "OpenConsole.exe")))
}
fn backend(directory: &str) -> report::Backend {
    // This process's own `--config` and `--key=value` overrides count, as
    // they do for the window the palette's copy runs in.
    let config = crate::cli::config::load(&platform::arguments(), false).ok();
    let setting = |key: &str| {
        config.as_ref().and_then(|c| {
            c.entries
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        })
    };
    let default_terminal = platform::defterm::supported().then(|| {
        let (entries, current) = platform::defterm::entries();
        entries
            .into_iter()
            .nth(current)
            .map_or_else(|| "unknown".into(), |(_, name)| name)
    });
    report::Backend {
        conpty_available: v7_backend_conpty::ConPty::available(),
        conpty: setting("v7-conpty")
            .filter(|v| ["bundled", "system", "scraper"].contains(&v.as_str()))
            .unwrap_or_else(|| "auto".into()),
        win7_vt: setting("v7-win7-vt").is_none_or(|v| v != "false"),
        bundled: bundled(directory),
        conhost: platform::file_version(&format!(
            "{}\\conhost.exe",
            system_info::system_directory()
        )),
        default_terminal,
    }
}

/// The font components: label, installer choice slot, file and face.
const FONTS: [(&str, usize, &str, &str); 4] = [
    (
        "terminal font",
        0,
        "fonts\\CascadiaMono.ttf",
        "Cascadia Mono",
    ),
    (
        "emoji font",
        1,
        "fonts\\NotoColorEmoji.ttf",
        "Noto Color Emoji",
    ),
    (
        "Nerd Font",
        voyager7_setup::NERD_FONT,
        "fonts\\SymbolsNerdFont-Regular.ttf",
        "Symbols Nerd Font",
    ),
    (
        "pixel font",
        voyager7_setup::NOSTALGIA_FONT,
        "fonts\\anakron-8x12.v7bf.z",
        "ANAKRON",
    ),
];
/// The setup build whose registration this exe looks for: a test build
/// (`VOYAGER7_SETUP_TEST_ID` at build time, never in `cargo xtask package`)
/// reports the test setup's own names.
const PRODUCT: voyager7_setup::Product =
    voyager7_setup::product(option_env!("VOYAGER7_SETUP_TEST_ID").is_some());
/// The installer registration whose `InstallLocation` is this exe's
/// folder, its recorded choices, and the files actually beside the exe.
fn install(directory: &str) -> report::Install {
    let key = PRODUCT.key;
    let mut scope = None;
    let mut choices: Option<[bool; voyager7_setup::CHOICES]> = None;
    let mut keys = false;
    for (hive, name) in [
        (system_info::Hive::User, "just me"),
        (system_info::Hive::Machine, "all users"),
    ] {
        let location = system_info::string(hive, key, "InstallLocation").unwrap_or_default();
        if voyager7_setup::same_directory(&location, directory) {
            let saved = system_info::string(hive, key, "Choices").unwrap_or_default();
            scope = Some(name);
            choices = Some(voyager7_setup::choices::<&str>(&saved, &[]));
            keys = context_menu_keys(hive, directory);
            break;
        }
    }
    let choice = |slot: usize| choices.and_then(|c| c.get(slot).copied());
    let components = FONTS
        .iter()
        .map(|&(label, slot, file, face)| Component {
            label,
            choice: choice(slot),
            present: present(directory, file),
            detail: face.into(),
        })
        .collect();
    let console = bundled(directory);
    let present_console = console.is_some();
    let (config_files, config_default) = config_files();
    let (fragments, profile_themes) = profile_themes();
    report::Install {
        scope,
        location: private(directory),
        helper: present(directory, "voyager7.com"),
        portable: present(directory, "fonts") || present(directory, "conpty.dll"),
        components,
        console: Some(Component {
            label: "console host",
            choice: choice(4),
            present: present_console,
            detail: console.map_or_else(|| "OpenConsole".into(), |v| format!("OpenConsole {v}")),
        }),
        integration: scope.map(|_| report::Integration {
            start_menu: choice(2) == Some(true),
            path: choice(3) == Some(true),
            context_menu: report::ContextMenu {
                checked: choice(voyager7_setup::CONTEXT_MENU) == Some(true),
                keys,
            },
        }),
        config_files,
        config_default,
        fragments,
        profile_themes,
    }
}
/// Whether every "Open in Voyager7" verb in the registration's hive runs
/// this exe with the command setup writes.
fn context_menu_keys(hive: system_info::Hive, directory: &str) -> bool {
    let command = voyager7_setup::context_menu_command(PRODUCT, directory);
    voyager7_setup::context_menu_keys(PRODUCT)
        .iter()
        .all(|key| {
            system_info::string(hive, &format!("{key}\\command"), "")
                .is_some_and(|value| value.eq_ignore_ascii_case(&command))
        })
}
/// The apps whose Windows Terminal fragments were read, and each profile's
/// default theme with where it comes from (ADR 0016, 0019).
fn profile_themes() -> (Vec<String>, Vec<String>) {
    let Ok(settings) = crate::settings::Settings::load(&platform::arguments()) else {
        return (Vec::new(), Vec::new());
    };
    let profiles = settings.profiles();
    let mut apps: Vec<String> = Vec::new();
    for file in &profiles.fragment_files {
        let app = String::from(v7_core::profiles::app_name(&file.source));
        if !apps.contains(&app) {
            apps.push(app);
        }
    }
    let themes = profiles
        .list
        .iter()
        .filter_map(|p| {
            let theme = p.default_theme.as_ref()?;
            Some(format!("{}: {}", p.name, theme.hint()))
        })
        .collect();
    (apps, themes)
}
/// The configuration files this process reads: `--config <file>`, else the
/// default file and its `.ghostty` twin, as `cli::config::load` reads them.
fn config_files() -> (Vec<String>, String) {
    let Ok(path) = crate::cli::config::active_path() else {
        return (Vec::new(), "APPDATA is unset".into());
    };
    let mut candidates = alloc::vec![path.clone()];
    if crate::cli::config::default_path().is_ok_and(|d| d == path) {
        candidates.push(format!("{path}.ghostty"));
    }
    let found = candidates
        .iter()
        .filter(|p| system_info::exists(p))
        .map(|p| private(p))
        .collect();
    (found, private(&path))
}
fn private(path: &str) -> String {
    let names = ["LOCALAPPDATA", "APPDATA", "USERPROFILE"];
    let values = names.map(platform::fonts::environment);
    let pairs: Vec<(&str, &str)> = names
        .iter()
        .copied()
        .zip(values.iter().map(String::as_str))
        .collect();
    report::private_path(path, &pairs)
}
