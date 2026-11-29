//! `voyager7 +version`: the bug-report text, laid out like Ghostty's
//! `src/cli/version.zig`. The platform gathers the facts; this renders them.
//! Nothing here may carry personal data: paths go through [`private_path`].
extern crate alloc;
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;

/// One titled block of `  - label : value` rows.
#[derive(Debug)]
pub struct Section {
    pub title: &'static str,
    pub rows: Vec<(&'static str, String)>,
}

/// `Voyager7 <version>`, a blank line, then the sections, in Ghostty's
/// `label : value` style. Every row pads its label to the longest label in
/// the printed report, so all colons and values share one column.
#[must_use]
pub fn render(version: &str, sections: &[Section]) -> String {
    let width = sections
        .iter()
        .flat_map(|s| s.rows.iter())
        .map(|(label, _)| label.chars().count())
        .max()
        .unwrap_or(0);
    let mut text = format!("Voyager7 {version}\n\n");
    for section in sections {
        text.push_str(section.title);
        text.push('\n');
        for (label, value) in &section.rows {
            let pad = width.saturating_sub(label.chars().count());
            text.push_str("  - ");
            text.push_str(label);
            text.extend(core::iter::repeat_n(' ', pad));
            text.push_str(" : ");
            text.push_str(value);
            text.push('\n');
        }
    }
    text
}

/// `path` with the longest matching variable folder (`(name, value)`, e.g.
/// `("APPDATA", …)`) replaced by `%NAME%`, and any remaining
/// `\Users\<name>` folder masked as `%USERNAME%`.
#[must_use]
pub fn private_path(path: &str, variables: &[(&str, &str)]) -> String {
    let mut best: Option<(&str, usize)> = None;
    for (name, value) in variables {
        let value = value.trim_end_matches('\\');
        if value.is_empty() || best.is_some_and(|(_, len)| len >= value.len()) {
            continue;
        }
        let matches = path
            .get(..value.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(value))
            && path
                .as_bytes()
                .get(value.len())
                .is_none_or(|next| *next == b'\\');
        if matches {
            best = Some((name, value.len()));
        }
    }
    let text = match best {
        Some((name, len)) => format!("%{name}%{}", path.get(len..).unwrap_or_default()),
        None => String::from(path),
    };
    mask_users(&text)
}
fn mask_users(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    let Some(start) = lower.find("\\users\\").map(|i| i + 7) else {
        return String::from(path);
    };
    let rest = path.get(start..).unwrap_or_default();
    if rest.is_empty() || rest.starts_with('%') {
        return String::from(path);
    }
    let end = rest.find('\\').map_or(path.len(), |i| start + i);
    format!(
        "{}%USERNAME%{}",
        path.get(..start).unwrap_or_default(),
        path.get(end..).unwrap_or_default()
    )
}

/// The registry's `ProductName`, corrected for Windows 11 (build 22000 and
/// later), which still calls itself Windows 10 there.
#[must_use]
pub fn product_name(name: &str, build: u32) -> String {
    if name.is_empty() {
        return String::from("Windows");
    }
    if build >= 22000
        && let Some(rest) = name.strip_prefix("Windows 10")
    {
        return format!("Windows 11{rest}");
    }
    String::from(name)
}

/// `22H2 (10.0.19045.6456)`: the marketing release (or service pack), then
/// major.minor.build and the update revision when known.
#[must_use]
pub fn windows_version(
    release: &str,
    (major, minor, build): (u32, u32, u32),
    revision: Option<u32>,
) -> String {
    let number = match revision {
        Some(revision) => format!("{major}.{minor}.{build}.{revision}"),
        None => format!("{major}.{minor}.{build}"),
    };
    if release.is_empty() {
        number
    } else {
        format!("{release} ({number})")
    }
}

/// The desktop's look: on Windows 7 the visual style (Aero needs DWM
/// composition), later the apps' light/dark mode. High Contrast, which
/// overrides both, is the caller's.
#[must_use]
pub fn desktop_theme(
    win7: bool,
    composition: bool,
    themed: bool,
    apps_dark: Option<bool>,
) -> &'static str {
    if !win7 {
        if apps_dark == Some(true) {
            "dark apps"
        } else {
            "light apps"
        }
    } else if !themed {
        "Windows Classic"
    } else if composition {
        "Aero"
    } else {
        "Windows 7 Basic"
    }
}

/// The desktop's DPI and scale; what Voyager7 sees when Windows scales it
/// instead (not DPI aware); how it is DPI aware; and each monitor's scale
/// when one differs from the desktop's (ADR 0019).
#[must_use]
pub fn dpi(system: u32, process: u32, awareness: &str, monitors: &[u32]) -> String {
    let named = |dpi: u32| format!("{dpi} ({}%)", (dpi * 100 + 48) / 96);
    let mut text = named(system);
    if system != process {
        let _ = write!(text, ", Voyager7 sees {process} (scaled by Windows)");
    }
    if !awareness.is_empty() {
        text.push_str(", ");
        text.push_str(awareness);
    }
    if monitors.iter().any(|m| *m != system) {
        text.push_str("; monitors ");
        let list: Vec<String> = monitors.iter().map(|m| named(*m)).collect();
        text.push_str(&list.join(", "));
    }
    text
}

/// A `D3D_FEATURE_LEVEL` as Direct3D names it: 0xb000 is `11_0`.
#[must_use]
pub fn feature_level(level: u32) -> String {
    format!("{}_{}", level >> 12, (level >> 8) & 0xf)
}

/// One installer component: its recorded checkbox (`None` without an
/// installer registration) against the files actually beside the exe.
#[must_use]
pub fn component(choice: Option<bool>, present: bool, detail: &str) -> String {
    match (choice, present) {
        (Some(true), true) => format!("on ({detail})"),
        (Some(true), false) => format!("on, files missing ({detail})"),
        (Some(false), true) => format!("off, files present ({detail})"),
        (Some(false), false) => String::from("off"),
        (None, true) => format!("present ({detail})"),
        (None, false) => String::from("absent"),
    }
}

/// Everything `+version` reports, gathered by the platform. Formatting
/// lives here, in a size-optimized crate, so the terminal stays small.
#[derive(Debug)]
pub struct Report<'a> {
    pub version: &'a str,
    pub channel: &'a str,
    pub commit: &'a str,
    pub build: Build<'a>,
    /// `+version --full` and the palette's copy: this system's details.
    pub system: Option<System>,
}
/// The `--full` sections: Windows, Backend and Install.
#[derive(Debug)]
pub struct System {
    pub os: Os,
    pub backend: Backend,
    pub install: Install,
}
/// Build Config: toolchains and libraries, and the D3D11 device probe.
#[derive(Debug)]
pub struct Build<'a> {
    pub rust: &'a str,
    pub mode: &'a str,
    pub cosmic_text: &'a str,
    /// The device a new Renderer would get, or the creation HRESULT.
    pub gpu: Result<Gpu, i32>,
    pub vt: Library<'a>,
}
/// A created D3D11 device.
#[derive(Debug, Default)]
pub struct Gpu {
    pub warp: bool,
    pub feature_level: u32,
    pub adapter: String,
    pub vendor: u32,
    pub device: u32,
}
/// libghostty-vt: what it reports about itself, and how it was built.
#[derive(Debug, Default)]
pub struct Library<'a> {
    pub version: &'a str,
    pub optimize: &'a str,
    pub simd: bool,
    pub kitty_graphics: bool,
    /// `git describe` of the vendored Ghostty.
    pub ghostty: &'a str,
    pub patches: &'a str,
    pub zig: &'a str,
}
/// This Windows.
#[derive(Debug, Default)]
pub struct Os {
    /// Registry `ProductName`, e.g. "Windows 7 Ultimate".
    pub product: String,
    /// `DisplayVersion` (22H2), `ReleaseId` or the service pack.
    pub release: String,
    /// `EditionID`, e.g. "Professional".
    pub edition: String,
    /// The real major, minor and build.
    pub version: (u32, u32, u32),
    /// The update build revision, when known.
    pub revision: Option<u32>,
    pub architecture: &'static str,
    pub composition: bool,
    /// A visual style is active (not Windows Classic).
    pub themed: bool,
    pub high_contrast: bool,
    /// Apps use dark mode; `None` where Windows has no such setting.
    pub apps_dark: Option<bool>,
    /// The desktop's DPI setting.
    pub dpi: u32,
    /// The system DPI this process sees: lower when Windows scales it.
    pub process_dpi: u32,
    /// How this process is DPI aware ("per-monitor v2", "system aware").
    pub awareness: &'static str,
    /// Each monitor's effective DPI.
    pub monitors: Vec<u32>,
}
/// What decides the Backend a new Surface gets.
#[derive(Debug, Default)]
pub struct Backend {
    /// kernel32 has `CreatePseudoConsole` (Windows 10 1809+).
    pub conpty_available: bool,
    /// The effective `v7-conpty` value.
    pub conpty: String,
    /// The effective `v7-win7-vt` value.
    pub win7_vt: bool,
    /// The bundled `OpenConsole`'s version, when both sidecars are beside the exe.
    pub bundled: Option<String>,
    /// The inbox conhost.exe version.
    pub conhost: String,
    /// The default terminal's name; `None` where Windows has no such choice.
    pub default_terminal: Option<String>,
}
/// One optional install component.
#[derive(Debug)]
pub struct Component {
    pub label: &'static str,
    /// The installer's recorded checkbox; `None` without a registration.
    pub choice: Option<bool>,
    /// Its files are beside the exe.
    pub present: bool,
    pub detail: String,
}
/// The installer's Integration choices.
#[derive(Debug, Default, Clone, Copy)]
pub struct Integration {
    pub start_menu: bool,
    pub path: bool,
    pub context_menu: ContextMenu,
}
/// "Open in Voyager7" in Explorer's context menu.
#[derive(Debug, Default, Clone, Copy)]
pub struct ContextMenu {
    /// The installer's checkbox.
    pub checked: bool,
    /// Every Explorer verb key exists and opens this exe.
    pub keys: bool,
}
/// The Explorer menu row: the recorded checkbox against the registry keys.
#[must_use]
pub fn context_menu(choice: bool, keys: bool) -> &'static str {
    match (choice, keys) {
        (true, true) => "on",
        (true, false) => "on, keys missing",
        (false, true) => "off, keys present",
        (false, false) => "off",
    }
}
/// How this copy was installed.
#[derive(Debug, Default)]
pub struct Install {
    /// The installer registration's scope ("just me", "all users").
    pub scope: Option<&'static str>,
    /// The exe's folder, already passed through [`private_path`].
    pub location: String,
    /// `voyager7.com` is beside the exe.
    pub helper: bool,
    /// Portable-ZIP files (fonts, `ConPTY` sidecars) are beside the exe.
    pub portable: bool,
    /// The font components.
    pub components: Vec<Component>,
    /// The modern console host (bundled `OpenConsole`).
    pub console: Option<Component>,
    /// The installer's Integration checkboxes; `None` without a registration.
    pub integration: Option<Integration>,
    /// Configuration files that exist, already private.
    pub config_files: Vec<String>,
    /// The default configuration path, already private.
    pub config_default: String,
    /// The apps whose Windows Terminal fragments were read (ADR 0019).
    pub fragments: Vec<String>,
    /// Each profile with a default theme: "NAME: THEME, ORIGIN".
    pub profile_themes: Vec<String>,
}

/// The `+version` text: Version and Build Config, then Windows, Backend
/// and Install when the report carries the [`System`] details.
#[must_use]
pub fn text(report: &Report<'_>) -> String {
    let mut sections = alloc::vec![
        Section {
            title: "Version",
            rows: alloc::vec![
                ("version", report.version.into()),
                ("channel", report.channel.into()),
                ("commit", report.commit.into()),
            ],
        },
        build_section(&report.build),
    ];
    if let Some(system) = &report.system {
        let build = system.os.version.2;
        sections.push(os_section(&system.os));
        sections.push(backend_section(&system.backend, build));
        sections.push(install_section(&system.install, build));
    }
    render(report.version, &sections)
}
fn on(value: bool) -> String {
    String::from(if value { "on" } else { "off" })
}
fn build_section(build: &Build<'_>) -> Section {
    let vt = &build.vt;
    let mut library = format!("{} ({}", vt.version, vt.optimize);
    if vt.simd {
        library.push_str(", SIMD");
    }
    if vt.kitty_graphics {
        library.push_str(", Kitty graphics");
    }
    library.push_str("), Ghostty ");
    library.push_str(vt.ghostty);
    library.push_str(" + ");
    library.push_str(vt.patches);
    library.push_str(" patches");
    Section {
        title: "Build Config",
        rows: alloc::vec![
            ("Rust version", build.rust.into()),
            ("build mode", build.mode.into()),
            ("app runtime", "Win32".into()),
            ("text engine", format!("cosmic-text {}", build.cosmic_text)),
            ("renderer", renderer(&build.gpu)),
            ("libghostty-vt", library),
            ("Zig version", vt.zig.into()),
        ],
    }
}
/// `D3D11 hardware, feature level 11_0, <adapter> (vendor:device)`;
/// zero PCI ids (Windows 7 WARP) are left out.
#[must_use]
pub fn renderer(gpu: &Result<Gpu, i32>) -> String {
    match gpu {
        Ok(gpu) => {
            let kind = if gpu.warp {
                "WARP (software)"
            } else {
                "hardware"
            };
            let mut text = format!(
                "D3D11 {kind}, feature level {}",
                feature_level(gpu.feature_level)
            );
            if !gpu.adapter.is_empty() {
                text.push_str(", ");
                text.push_str(&gpu.adapter);
            }
            if gpu.vendor != 0 || gpu.device != 0 {
                let _ = write!(text, " ({:04x}:{:04x})", gpu.vendor, gpu.device);
            }
            // Microsoft's Basic Render Driver: a hardware driver type that
            // rasterizes in software (no GPU driver, e.g. in a VM).
            if !gpu.warp && gpu.vendor == 0x1414 && gpu.device == 0x8c {
                text.push_str(", software rasterizer");
            }
            text
        }
        Err(code) => format!("D3D11 unavailable (HRESULT {code:#010x})"),
    }
}
fn os_section(os: &Os) -> Section {
    let win7 = os.version.0 == 6 && os.version.1 == 1;
    let theme = if os.high_contrast {
        "High Contrast"
    } else {
        desktop_theme(win7, os.composition, os.themed, os.apps_dark)
    };
    Section {
        title: "Windows",
        rows: alloc::vec![
            ("product", product_name(&os.product, os.version.2)),
            (
                "version",
                windows_version(&os.release, os.version, os.revision)
            ),
            ("edition", os.edition.clone()),
            ("architecture", os.architecture.into()),
            ("composition", on(os.composition)),
            ("theme", theme.into()),
            (
                "DPI",
                dpi(os.dpi, os.process_dpi, os.awareness, &os.monitors)
            ),
        ],
    }
}
/// The Backend a new Surface would start with, as `ConPty::start_configured`
/// chooses it: `scraper` always scrapes; without `ConPTY` (Windows 7) the Hook
/// runs over the Scraper unless `v7-win7-vt = false`; otherwise the bundled
/// `OpenConsole` (Windows 10 1809+, both sidecars) unless `system`.
#[must_use]
pub fn backend_name(backend: &Backend, build: u32) -> String {
    if backend.conpty == "scraper" {
        return "Scraper".into();
    }
    if !backend.conpty_available {
        return String::from(if backend.win7_vt {
            "Hook (Scraper fallback)"
        } else {
            "Scraper"
        });
    }
    match &backend.bundled {
        Some(version) if backend.conpty != "system" && build >= 17763 => {
            format!("ConPTY, bundled OpenConsole {version}")
        }
        _ => format!("ConPTY, system (conhost {})", backend.conhost),
    }
}
fn backend_section(backend: &Backend, build: u32) -> Section {
    let mut rows = alloc::vec![
        ("backend", backend_name(backend, build)),
        ("v7-conpty", backend.conpty.clone()),
    ];
    if !backend.conpty_available {
        rows.push((
            "v7-win7-vt",
            String::from(if backend.win7_vt { "true" } else { "false" }),
        ));
    }
    rows.push((
        "default terminal",
        backend
            .default_terminal
            .clone()
            .unwrap_or_else(|| "not supported by this Windows".into()),
    ));
    Section {
        title: "Backend",
        rows,
    }
}
/// The package this exe came from: a registered installer, the portable
/// ZIP (helper or sidecars beside it), else the lone standalone-min exe.
#[must_use]
pub fn package(install: &Install) -> String {
    match install.scope {
        Some(scope) => format!("installer, {scope}"),
        None if install.helper || install.portable => "zip (portable)".into(),
        None => "standalone-min".into(),
    }
}
fn install_section(install: &Install, build: u32) -> Section {
    let mut rows = alloc::vec![
        ("package", package(install)),
        ("location", install.location.clone()),
        (
            "console helper",
            String::from(if install.helper {
                "voyager7.com present"
            } else {
                "absent"
            }),
        ),
    ];
    for c in &install.components {
        rows.push((c.label, component(c.choice, c.present, &c.detail)));
    }
    if let Some(c) = &install.console {
        // Setup neither offers nor installs it before Windows 10 1809.
        let value = if build < 17763 && !c.present {
            "not offered on this Windows".into()
        } else {
            component(c.choice, c.present, &c.detail)
        };
        rows.push((c.label, value));
    }
    if let Some(integration) = install.integration {
        rows.push(("Start menu", on(integration.start_menu)));
        rows.push(("PATH", on(integration.path)));
        rows.push((
            "Explorer menu",
            context_menu(
                integration.context_menu.checked,
                integration.context_menu.keys,
            )
            .into(),
        ));
    }
    let config = if install.config_files.is_empty() {
        format!("none, defaults ({} not created)", install.config_default)
    } else {
        install.config_files.join(", ")
    };
    rows.push(("config file", config));
    if !install.fragments.is_empty() {
        rows.push(("WT fragments", install.fragments.join(", ")));
    }
    if !install.profile_themes.is_empty() {
        rows.push(("profile themes", install.profile_themes.join("; ")));
    }
    Section {
        title: "Install",
        rows,
    }
}
