use v7_core::version_report::{
    Section, component, desktop_theme, dpi, feature_level, private_path, product_name, render,
    windows_version,
};

#[test]
fn layout_follows_ghostty_version_command() {
    let sections = [
        Section {
            title: "Version",
            rows: vec![("version", "0.0.0".into()), ("channel", "alpha".into())],
        },
        Section {
            title: "Build Config",
            rows: vec![
                ("Rust version", "1.96.0".into()),
                ("libghostty-vt", "1.4.1-dev".into()),
            ],
        },
        Section {
            title: "Windows",
            rows: vec![("DPI", "96 (100%)".into())],
        },
    ];
    // One column for every section, the Version block included.
    assert_eq!(
        render("0.0.0", &sections),
        "Voyager7 0.0.0\n\n\
         Version\n  - version       : 0.0.0\n  - channel       : alpha\n\
         Build Config\n  - Rust version  : 1.96.0\n  - libghostty-vt : 1.4.1-dev\n\
         Windows\n  - DPI           : 96 (100%)\n"
    );
}

#[test]
fn paths_never_carry_the_user_name() {
    let vars = [
        ("APPDATA", r"C:\Users\Sal\AppData\Roaming"),
        ("LOCALAPPDATA", r"C:\Users\Sal\AppData\Local"),
        ("USERPROFILE", r"C:\Users\Sal"),
    ];
    assert_eq!(
        private_path(r"C:\Users\Sal\AppData\Roaming\Voyager7\config", &vars),
        r"%APPDATA%\Voyager7\config"
    );
    assert_eq!(
        private_path(r"c:\users\sal\appdata\local\Programs\Voyager7", &vars),
        r"%LOCALAPPDATA%\Programs\Voyager7"
    );
    assert_eq!(
        private_path(r"C:\Users\Sal\dev\my.conf", &vars),
        r"%USERPROFILE%\dev\my.conf"
    );
    // A prefix that is not a whole component is not the variable.
    assert_eq!(
        private_path(r"C:\Users\Salamander\x", &vars),
        r"C:\Users\%USERNAME%\x"
    );
    assert_eq!(
        private_path(r"C:\Program Files\Voyager7", &vars),
        r"C:\Program Files\Voyager7"
    );
    assert_eq!(
        private_path(r"D:\Users\Other\x", &[]),
        r"D:\Users\%USERNAME%\x"
    );
}

#[test]
fn windows_names() {
    assert_eq!(product_name("Windows 10 Pro", 19045), "Windows 10 Pro");
    // Windows 11 still names itself Windows 10 in the registry.
    assert_eq!(product_name("Windows 10 Pro", 22631), "Windows 11 Pro");
    assert_eq!(product_name("", 7601), "Windows");
    assert_eq!(
        windows_version("22H2", (10, 0, 19045), Some(6456)),
        "22H2 (10.0.19045.6456)"
    );
    assert_eq!(
        windows_version("Service Pack 1", (6, 1, 7601), Some(24544)),
        "Service Pack 1 (6.1.7601.24544)"
    );
    assert_eq!(windows_version("", (6, 1, 7601), None), "6.1.7601");
}

#[test]
fn desktop_themes() {
    assert_eq!(desktop_theme(true, true, true, None), "Aero");
    assert_eq!(desktop_theme(true, false, true, None), "Windows 7 Basic");
    assert_eq!(desktop_theme(true, false, false, None), "Windows Classic");
    assert_eq!(desktop_theme(false, true, true, Some(true)), "dark apps");
    assert_eq!(desktop_theme(false, true, true, Some(false)), "light apps");
    assert_eq!(desktop_theme(false, true, true, None), "light apps");
}

#[test]
fn scale_and_levels() {
    assert_eq!(dpi(96, 96, "", &[]), "96 (100%)");
    assert_eq!(
        dpi(144, 96, "unaware", &[144]),
        "144 (150%), Voyager7 sees 96 (scaled by Windows), unaware"
    );
    assert_eq!(
        dpi(96, 96, "system aware", &[96]),
        "96 (100%), system aware"
    );
    // Per-monitor: each monitor's own scale, when one differs.
    assert_eq!(
        dpi(144, 144, "per-monitor v2", &[144, 96]),
        "144 (150%), per-monitor v2; monitors 144 (150%), 96 (100%)"
    );
    assert_eq!(
        dpi(120, 120, "per-monitor v2", &[120, 120]),
        "120 (125%), per-monitor v2"
    );
    assert_eq!(feature_level(0xb000), "11_0");
    assert_eq!(feature_level(0xa100), "10_1");
    assert_eq!(feature_level(0x9300), "9_3");
}

#[test]
fn component_states() {
    assert_eq!(
        component(Some(true), true, "Cascadia Mono"),
        "on (Cascadia Mono)"
    );
    assert_eq!(
        component(Some(true), false, "Cascadia Mono"),
        "on, files missing (Cascadia Mono)"
    );
    assert_eq!(
        component(Some(false), true, "Cascadia Mono"),
        "off, files present (Cascadia Mono)"
    );
    assert_eq!(component(Some(false), false, "Cascadia Mono"), "off");
    assert_eq!(
        component(None, true, "Cascadia Mono"),
        "present (Cascadia Mono)"
    );
    assert_eq!(component(None, false, "Cascadia Mono"), "absent");
}

#[test]
fn palette_copies_version_info() {
    use v7_core::bindings::{Action, Bindings};
    assert_eq!(
        Action::parse("v7_copy_version_info"),
        Some(Action::CopyVersionInfo)
    );
    let found = v7_core::app_menu::filter(&Bindings::default(), true, "version info");
    assert!(
        found
            .iter()
            .any(|c| c.action == Some(Action::CopyVersionInfo))
    );
}

fn backend(
    conpty: &str,
    available: bool,
    bundled: Option<&str>,
) -> v7_core::version_report::Backend {
    v7_core::version_report::Backend {
        conpty_available: available,
        conpty: conpty.into(),
        win7_vt: true,
        bundled: bundled.map(Into::into),
        conhost: "10.0.19041.5794".into(),
        default_terminal: None,
    }
}

#[test]
fn backend_follows_conpty_start_configured() {
    use v7_core::version_report::backend_name;
    let bundled = Some("1.25.260930003");
    assert_eq!(
        backend_name(&backend("auto", true, bundled), 19045),
        "ConPTY, bundled OpenConsole 1.25.260930003"
    );
    assert_eq!(
        backend_name(&backend("bundled", true, bundled), 19045),
        "ConPTY, bundled OpenConsole 1.25.260930003"
    );
    assert_eq!(
        backend_name(&backend("system", true, bundled), 19045),
        "ConPTY, system (conhost 10.0.19041.5794)"
    );
    assert_eq!(
        backend_name(&backend("auto", true, None), 19045),
        "ConPTY, system (conhost 10.0.19041.5794)"
    );
    // The sidecar needs Windows 10 1809.
    assert_eq!(
        backend_name(&backend("auto", true, bundled), 17134),
        "ConPTY, system (conhost 10.0.19041.5794)"
    );
    assert_eq!(
        backend_name(&backend("scraper", true, bundled), 19045),
        "Scraper"
    );
    assert_eq!(
        backend_name(&backend("auto", false, None), 7601),
        "Hook (Scraper fallback)"
    );
    let mut scraper_only = backend("auto", false, None);
    scraper_only.win7_vt = false;
    assert_eq!(backend_name(&scraper_only, 7601), "Scraper");
}

#[test]
fn explorer_menu_row_compares_the_choice_with_the_keys() {
    use v7_core::version_report::context_menu;
    assert_eq!(context_menu(true, true), "on");
    assert_eq!(context_menu(true, false), "on, keys missing");
    assert_eq!(context_menu(false, true), "off, keys present");
    assert_eq!(context_menu(false, false), "off");
    let mut report = win7_report(true);
    if let Some(system) = report.system.as_mut() {
        system.install.integration = system.install.integration.map(|i| Integration {
            context_menu: ContextMenu::default(),
            ..i
        });
    }
    let printed = text(&report);
    assert!(
        printed.contains("  - Explorer menu    : off\n"),
        "{printed}"
    );
    // A portable copy has no installer choices, so no Explorer menu row.
    if let Some(system) = report.system.as_mut() {
        system.install.integration = None;
    }
    let report = text(&report);
    assert!(!report.contains("Explorer menu"), "{report}");
}

#[test]
fn package_flavours() {
    use v7_core::version_report::package;
    let mut install = Install::default();
    assert_eq!(package(&install), "standalone-min");
    install.portable = true;
    assert_eq!(package(&install), "zip (portable)");
    install.scope = Some("all users");
    assert_eq!(package(&install), "installer, all users");
}

use v7_core::version_report::{
    Backend, Build, Component, ContextMenu, Gpu, Install, Integration, Library, Os, Report, System,
    text,
};

fn win7_report(full: bool) -> Report<'static> {
    Report {
        version: "0.0.0",
        channel: "alpha",
        commit: "0123456789ab",
        build: Build {
            rust: "1.96.0",
            mode: "release (opt-level 3)",
            text_engine: "harfrust 0.5.2 + swash 0.2.10",
            gpu: Ok(Gpu {
                warp: true,
                feature_level: 0xa100,
                adapter: "Software Adapter".into(),
                vendor: 0,
                device: 0,
            }),
            vt: Library {
                version: "0.1.0-dev",
                optimize: "ReleaseFast",
                simd: true,
                kitty_graphics: false,
                ghostty: "v1.4.0-148-gc7f68a7f4",
                patches: "9",
                zig: "0.17.0",
            },
        },
        system: full.then(|| System {
            os: win7_os(),
            backend: Backend {
                conpty: "auto".into(),
                win7_vt: true,
                ..Backend::default()
            },
            install: win7_install(),
        }),
    }
}

#[test]
fn whole_report_on_windows_7() {
    assert_eq!(text(&win7_report(true)), WIN7);
}

#[test]
fn short_report_is_version_and_build_config() {
    // The column follows the longest printed label (libghostty-vt here).
    assert_eq!(text(&win7_report(false)), WIN7_SHORT);
    for report in [WIN7, WIN7_SHORT] {
        let mut columns = report
            .lines()
            .filter(|l| l.starts_with("  - "))
            .map(|l| l.find(" : "));
        let first = columns.next().flatten();
        assert!(first.is_some() && columns.all(|c| c == first), "{report}");
    }
}

fn win7_os() -> Os {
    Os {
        product: "Windows 7 Ultimate".into(),
        release: "Service Pack 1".into(),
        edition: "Ultimate".into(),
        version: (6, 1, 7601),
        revision: Some(24544),
        architecture: "x64",
        composition: false,
        themed: true,
        high_contrast: false,
        apps_dark: None,
        dpi: 96,
        process_dpi: 96,
        awareness: "system aware",
        monitors: vec![96],
    }
}

fn win7_install() -> Install {
    Install {
        scope: Some("just me"),
        location: r"%LOCALAPPDATA%\Programs\Voyager7".into(),
        helper: true,
        portable: true,
        components: vec![Component {
            label: "terminal font",
            choice: Some(true),
            present: true,
            detail: "Cascadia Mono".into(),
        }],
        console: Some(Component {
            label: "console host",
            choice: Some(true),
            present: false,
            detail: "OpenConsole".into(),
        }),
        integration: Some(Integration {
            start_menu: true,
            path: false,
            context_menu: ContextMenu {
                checked: true,
                keys: true,
            },
        }),
        config_files: vec![],
        config_default: r"%APPDATA%\Voyager7\config".into(),
        ..Install::default()
    }
}

const WIN7_SHORT: &str = r"Voyager7 0.0.0

Version
  - version       : 0.0.0
  - channel       : alpha
  - commit        : 0123456789ab
Build Config
  - Rust version  : 1.96.0
  - build mode    : release (opt-level 3)
  - app runtime   : Win32
  - text engine   : harfrust 0.5.2 + swash 0.2.10
  - renderer      : D3D11 WARP (software), feature level 10_1, Software Adapter
  - libghostty-vt : 0.1.0-dev (ReleaseFast, SIMD), Ghostty v1.4.0-148-gc7f68a7f4 + 9 patches
  - Zig version   : 0.17.0
";

const WIN7: &str = r"Voyager7 0.0.0

Version
  - version          : 0.0.0
  - channel          : alpha
  - commit           : 0123456789ab
Build Config
  - Rust version     : 1.96.0
  - build mode       : release (opt-level 3)
  - app runtime      : Win32
  - text engine      : harfrust 0.5.2 + swash 0.2.10
  - renderer         : D3D11 WARP (software), feature level 10_1, Software Adapter
  - libghostty-vt    : 0.1.0-dev (ReleaseFast, SIMD), Ghostty v1.4.0-148-gc7f68a7f4 + 9 patches
  - Zig version      : 0.17.0
Windows
  - product          : Windows 7 Ultimate
  - version          : Service Pack 1 (6.1.7601.24544)
  - edition          : Ultimate
  - architecture     : x64
  - composition      : off
  - theme            : Windows 7 Basic
  - DPI              : 96 (100%), system aware
Backend
  - backend          : Hook (Scraper fallback)
  - v7-conpty        : auto
  - v7-win7-vt       : true
  - default terminal : not supported by this Windows
Install
  - package          : installer, just me
  - location         : %LOCALAPPDATA%\Programs\Voyager7
  - console helper   : voyager7.com present
  - terminal font    : on (Cascadia Mono)
  - console host     : not offered on this Windows
  - Start menu       : on
  - PATH             : off
  - Explorer menu    : on
  - config file      : none, defaults (%APPDATA%\Voyager7\config not created)
";

#[test]
fn renderer_names_software_adapters() {
    use v7_core::version_report::renderer;
    let gpu = |warp, vendor, device| {
        Ok(Gpu {
            warp,
            feature_level: 0xb100,
            adapter: "Microsoft Basic Render Driver".into(),
            vendor,
            device,
        })
    };
    assert_eq!(
        renderer(&gpu(false, 0x1414, 0x8c)),
        "D3D11 hardware, feature level 11_1, Microsoft Basic Render Driver (1414:008c), software rasterizer"
    );
    assert_eq!(
        renderer(&gpu(false, 0x10de, 0x2191)),
        "D3D11 hardware, feature level 11_1, Microsoft Basic Render Driver (10de:2191)"
    );
    assert_eq!(
        renderer(&Err(-2_005_270_524)),
        "D3D11 unavailable (HRESULT 0x887a0004)"
    );
}
