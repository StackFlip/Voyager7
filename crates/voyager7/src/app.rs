//! The Voyager7 application. `main.rs` is the executable's entry point and
//! only calls [`run`]; see crates/voyager7-app/Cargo.toml for why.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
mod alerts;
mod backend;
mod cli;
mod clipboard;
// The VM tests' drivers (`--conpty-smoke`, `--scraper-*`): only in builds
// with `vm-diagnostics`, which `cargo xtask vm-smoke` and `vm-tui` make.
// Packages leave them out (docs/guides/size.md).
#[cfg(feature = "vm-diagnostics")]
mod conpty_smoke;
mod defterm;
mod fonts;
mod inspector;
mod instances;
mod jump_list;
mod memory;
mod mouse;
mod profiles;
mod progress;
mod render;
#[cfg(feature = "vm-diagnostics")]
mod scraper_smoke;
mod screen;
mod scrollbar;
mod search;
mod selection;
mod session_files;
mod settings;
mod themes;
use alloc::{format, string::String};
use v7_platform_windows as platform;
use v7_vt::{Options, Terminal};
/// The build, for the first lines of a crash report (ADR 0010). Every role
/// of this executable installs crash reports, helpers included.
const BUILD: &str = concat!(
    "Voyager7 ",
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("V7_CHANNEL"),
    "), commit ",
    env!("V7_COMMIT"),
    ", ",
    env!("V7_BUILD_MODE"),
    " build, ",
    env!("V7_RUSTC")
);
/// The whole program: every role of the executable, returning its exit code.
#[must_use]
pub fn run() -> u32 {
    platform::crash::install(BUILD);
    // A Win7 console agent, or the default-terminal hook's watcher (ADR 0015).
    if let Some(code) = v7_backend_conpty::agent().or_else(defterm::watch) {
        return code;
    }
    platform::app_id::initialize();
    let start = platform::fonts::ticks();
    let arguments = platform::arguments();
    // COM started this process for Windows' default-terminal handoff: register
    // the class before anything slower (ADR 0014).
    let received = match defterm::embedding(&arguments) {
        Some(Err(code)) => return code,
        received => received.and_then(Result::ok),
    };
    if let Some(code) = scraper_diagnostic(&arguments) {
        return code;
    }
    if let Some(code) = cli::dispatch(&arguments) {
        return code;
    }
    if let Some(i) = arguments.iter().position(|a| a == "--diag-toast-sheet") {
        return u32::from(
            arguments
                .get(i + 1)
                .is_none_or(|path| platform::toast_sheet(path).is_err()),
        );
    }
    if arguments.iter().any(|a| a == "--render-burst") {
        return u32::from(render::burst(&arguments).is_err());
    }
    if let Some(i) = arguments.iter().position(|a| a == "--list-fonts") {
        return u32::from(
            arguments
                .get(i + 1)
                .is_none_or(|path| fonts::list(path).is_err()),
        );
    }
    if arguments.iter().any(|argument| argument == "--replay") {
        return if replay(&arguments, start).is_ok() {
            0
        } else {
            platform::debug("Voyager7: replay failed\n");
            1
        };
    }
    #[cfg(feature = "vm-diagnostics")]
    if arguments.iter().any(|a| a == "--conpty-smoke") {
        return u32::from(conpty_smoke::run().is_err());
    }
    let smoke = arguments
        .iter()
        .skip(1)
        .any(|argument| argument == "--smoke");
    if !smoke {
        if let Err(error) = platform::terminal_environment::initialize() {
            platform::debug(&format!(
                "Voyager7: terminal environment setup failed: {error}\n"
            ));
            return 1;
        }
        return interactive(&arguments, start, received);
    }
    smoke_window()
}
/// A launch option or configuration Voyager7 cannot start with: say why on
/// the console that started it, or in a dialog when there is none, and fail.
fn launch_error(error: &str) -> u32 {
    let text = format!("Voyager7: {error}\n");
    platform::debug(&text);
    if platform::cli::output(&text, true).is_err() {
        platform::cli::error_dialog(text.trim_end());
    }
    1
}
/// `--smoke`: the platform checks, then an empty window until it closes.
fn smoke_window() -> u32 {
    platform::smoke_check();
    let mut window =
        match platform::Window::open(true, v7_core::colors::Colors::default().background) {
            Ok(window) => window,
            Err(code) => return code,
        };
    // The application owns the intentionally unbounded OS message loop.
    loop {
        match window.dispatch() {
            Ok(Some(_)) => {}
            Ok(None) => return 0,
            Err(code) => return code,
        }
    }
}
#[allow(clippy::too_many_lines)] // One first-window launch transaction.
fn interactive(
    arguments: &[String],
    start: i64,
    received: Option<platform::defterm::Received>,
) -> u32 {
    // Everything that names the command must travel: a second process hands
    // these to the running instance instead of opening its own window.
    let surface_args = v7_core::launch::surface_arguments(arguments);
    let mut options = match instances::Options::parse(&surface_args) {
        Ok(options) => options,
        Err(error) => return launch_error(&error),
    };
    let font = arguments
        .iter()
        .position(|a| a == "--font")
        .and_then(|i| arguments.get(i + 1))
        .map_or("", String::as_str);
    let settings = match settings::Settings::load(arguments) {
        Ok(settings) => settings,
        Err(error) => return launch_error(&error),
    };
    // The first window keeps this load: the configuration is read once.
    let settings = alloc::rc::Rc::new(settings);
    // `window-width` and `window-height`, else 80 x 24.
    let (columns, rows) = settings.window.initial_grid().unwrap_or((80, 24));
    let Ok(mut terminal) = Terminal::new(columns, rows) else {
        return 1;
    };
    // A shell/taskbar launch of the standalone exe must join the existing
    // instance just like +new-window, before trying to own its named pipe.
    let (quick, request) = startup_request(arguments, surface_args);
    let sent = match received
        .as_ref()
        .and_then(platform::defterm::Received::handoff)
    {
        // A received console goes to the running instance as duplicated handles.
        Some(handoff) => platform::ipc::send_handoff(&settings.class, &request, &handoff),
        None if quick => platform::ipc::send_activating(&settings.class, &request),
        None => platform::ipc::send(&settings.class, &request),
    };
    match sent {
        Ok(true) => return 0,
        Ok(false) => {}
        Err(error) => {
            platform::debug(&format!("Voyager7: startup IPC failed: {error}\n"));
            return 1;
        }
    }
    // This process opens the received console in its own first window.
    let handoff = received
        .and_then(platform::defterm::Received::take)
        .map(|h| h.argument());
    if terminal.set_colors(&settings.colors).is_err() {
        return 1;
    }
    // A quick terminal start opens only the quick terminal (ADR 0021).
    let restore = (!quick)
        .then(|| saved_windows(&settings, &mut options, &mut terminal, handoff.is_some()))
        .flatten();
    // `--shell` arrives as `options.command` through `surface_arguments`.
    let launch = first_launch(&settings, &options);
    if let Some(colors) = &launch.colors
        && terminal.set_colors(colors).is_err()
    {
        return 1;
    }
    if launch.elsewhere() && handoff.is_none() && options.handoff.is_none() {
        // An elevated default profile opens in an Administrator window.
        launch.run_elevated(None, &settings.class, options.cwd.as_deref());
        return 0;
    }
    let session = launch.session(render::Session {
        cwd: options.cwd.as_deref(),
        // COM's console, else one named on the command line (the hook's
        // agent starts this process with `--v7-agent=`, ADR 0015).
        handoff: handoff
            .as_deref()
            .and_then(|a| a.strip_prefix(v7_core::default_terminal::HANDOFF_PREFIX))
            .or(options.handoff.as_deref()),
        ..render::Session::new(&settings, !arguments.iter().any(|a| a == "--no-sprites"))
    });
    let failed = render::render(
        terminal,
        font,
        None,
        arguments.iter().any(|a| a == "--warp"),
        false,
        start,
        session,
        alloc::rc::Rc::clone(&settings),
        restore.as_ref(),
    )
    .is_err();
    if failed {
        platform::trace(format_args!("stopped after an internal error"));
    }
    u32::from(failed)
}

/// `window-save-state`: a plain start (no command, directory, profile or
/// console handed over) opens the saved windows; its first terminal starts
/// as the saved first one did, showing its saved output. `never` deletes
/// what an earlier run saved.
fn saved_windows(
    settings: &settings::Settings,
    options: &mut instances::Options,
    terminal: &mut Terminal,
    handoff: bool,
) -> Option<v7_core::session::Session> {
    if settings.window.save_state == v7_core::window_config::SaveState::Never {
        session_files::discard(&settings.class);
        return None;
    }
    let plain = options.command.is_none()
        && options.cwd.is_none()
        && options.profile.is_none()
        && options.handoff.is_none()
        && !handoff;
    if !plain {
        return None;
    }
    let saved = session_files::take(&settings.class)?;
    if let Some(first) = render::restored_first(&saved) {
        options.profile.clone_from(&first.profile);
        options.cwd = first.cwd.clone().filter(|d| platform::is_folder(d));
        if let Some(output) = session_files::output(&settings.class, first.output.as_deref()) {
            session_files::show_output(terminal, &output);
        }
    }
    Some(saved)
}

/// What a second process sends the running instance: `+new-window` with the
/// launch's Surface options, or `+toggle-quick-terminal` when that action
/// started this one (`--v7-quick-terminal`, ADR 0021). Then this process's
/// own first window, if it opens one, is the quick terminal.
fn startup_request(
    arguments: &[String],
    surface_args: alloc::vec::Vec<String>,
) -> (bool, alloc::vec::Vec<String>) {
    if arguments.iter().any(|a| a == "--v7-quick-terminal") {
        platform::quick::open_next();
        return (true, alloc::vec![String::from("+toggle-quick-terminal")]);
    }
    let mut request = alloc::vec![String::from("+new-window")];
    request.extend(surface_args);
    (false, request)
}

/// The first Surface's launch: the launch options, else Ghostty's
/// `initial-command`, else the default profile (ADR 0013).
fn first_launch(settings: &settings::Settings, options: &instances::Options) -> profiles::Launch {
    let mut launch = profiles::requested(settings, options);
    if options.command.is_none()
        && options.profile.is_none()
        && let Some(initial) = &settings.profile_config.initial
    {
        launch.command = v7_core::profiles::launch_command(initial, &platform::shell());
        launch.profile = None;
        launch.colors = None;
    }
    launch
}

fn replay(arguments: &[String], start: i64) -> Result<(), ()> {
    let (mut input, mut expected, mut output) = (None, None, None);
    let mut font = "";
    let (mut warp, mut smoke, mut sprites) = (false, false, true);
    let settings = alloc::rc::Rc::new(settings::Settings::load(arguments).map_err(|_| ())?);
    let (mut cols, mut rows) = (40, 12);
    let mut args = arguments.iter().skip(1);
    while let Some(flag) = args.next() {
        if skip_replay_flag(flag) {
            continue;
        }
        if flag == "--no-sprites" {
            sprites = false;
            continue;
        }
        if flag == "--smoke" {
            smoke = true;
            continue;
        }
        if flag == "--warp" {
            warp = true;
            continue;
        }
        let value = args.next().ok_or(())?;
        match flag.as_str() {
            "--v7-bidi" | "--v7-bidi-base" | "--config" | "--diag-file" | "--diag-vt"
            | "--diag-input" => {}
            "--replay" => input = Some(value),
            "--expect" => expected = Some(value),
            "--render" => output = Some(value),
            "--font" => font = value,
            "--cols" => cols = value.parse().map_err(|_| ())?,
            "--rows" => rows = value.parse().map_err(|_| ())?,
            _ => return Err(()),
        }
    }
    let input = input.ok_or(())?;
    let bytes = platform::read_file(input).map_err(|_| ())?;

    let options = replay_options(input)?;
    let mut terminal = Terminal::new(cols, rows).map_err(|_| ())?;
    terminal.set_colors(&settings.colors).map_err(|_| ())?;
    terminal.configure(&options).map_err(|_| ())?;
    terminal.write(&bytes);
    terminal.finish(&options).map_err(|_| ())?;
    let Some(expected) = expected else {
        // A rendered replay shows the configured cursor; golden dumps keep
        // libghostty-vt's own defaults.
        terminal
            .set_default_cursor(settings.cursor.style.ffi(), settings.cursor.default_blink())
            .map_err(|_| ())?;
        return render::render(
            terminal,
            font,
            output,
            warp,
            smoke,
            start,
            render::Session::new(&settings, sprites),
            alloc::rc::Rc::clone(&settings),
            None,
        );
    };
    let actual = terminal.dump().map_err(|_| ())?;
    let golden = platform::read_file(expected).map_err(|_| ())?;
    compare(&actual, &golden, expected)
}
fn compare(actual: &str, golden: &[u8], expected: &str) -> Result<(), ()> {
    if actual.as_bytes() == golden {
        return Ok(());
    }
    platform::write_file(&format!("{expected}.actual.txt"), actual.as_bytes()).map_err(|_| ())?;
    let golden = core::str::from_utf8(golden).map_err(|_| ())?;
    for (index, (wanted, got)) in golden
        .lines()
        .chain(core::iter::repeat(""))
        .zip(actual.lines().chain(core::iter::repeat("")))
        .take(golden.lines().count().max(actual.lines().count()))
        .enumerate()
    {
        if wanted != got {
            platform::debug(&format!(
                "Voyager7: line {} expected: {wanted}\nactual: {got}\n",
                index + 1
            ));
            break;
        }
    }
    Err(())
}

fn skip_replay_flag(flag: &str) -> bool {
    ["--no-bidi", "--diag-capture"].contains(&flag)
        || (flag.starts_with("--") && flag.contains('='))
}

fn replay_options(input: &str) -> Result<Options, ()> {
    Ok(match platform::read_file(&format!("{input}.options")) {
        Ok(bytes) => {
            Options::parse(core::str::from_utf8(&bytes).map_err(|_| ())?).map_err(|_| ())?
        }
        Err(2 | 3) => Options::default(),
        Err(_) => return Err(()),
    })
}

fn scraper_diagnostic(arguments: &[String]) -> Option<u32> {
    type Oracle = fn(&str) -> Result<(), u32>;
    if let Some(code) = defterm::diagnostic(arguments) {
        return Some(code);
    }
    #[cfg(not(feature = "vm-diagnostics"))]
    if arguments
        .iter()
        .any(|a| a == "--conpty-smoke" || a.starts_with("--scraper-"))
    {
        // A VM test run on a package: fail at once, not open a window.
        platform::debug("Voyager7: VM diagnostics need a vm-diagnostics build\n");
        return Some(87);
    }
    #[cfg(not(feature = "vm-diagnostics"))]
    let oracles: [(&str, Oracle); 1] = [("--diag-profiles", profiles::report)];
    #[cfg(feature = "vm-diagnostics")]
    let oracles: [(&str, Oracle); 10] = [
        ("--diag-profiles", profiles::report),
        ("--scraper-cwd", scraper_smoke::cwd),
        ("--scraper-history", scraper_smoke::history),
        ("--scraper-mixed", scraper_smoke::mixed),
        ("--scraper-probe", v7_backend_conpty::probe),
        ("--scraper-metrics", scraper_smoke::metrics),
        ("--scraper-query", scraper_smoke::query),
        ("--scraper-seam", scraper_smoke::run),
        ("--scraper-boo", scraper_smoke::boo),
        ("--scraper-large", scraper_smoke::large),
    ];
    for (flag, oracle) in oracles {
        if let Some(i) = arguments.iter().position(|a| a == flag) {
            return Some(match arguments.get(i + 1).map(|p| oracle(p)) {
                Some(Ok(())) => 0,
                Some(Err(e)) => e,
                None => 87,
            });
        }
    }
    None
}
