#![no_std]
#![no_main]
#![forbid(unsafe_code)]
extern crate alloc;
mod backend;
mod cli;
mod clipboard;
mod conpty_smoke;
mod fonts;
mod inspector;
mod instances;
mod memory;
mod mouse;
mod render;
mod scraper_smoke;
mod screen;
mod selection;
mod settings;
use alloc::{format, string::String};
use v7_platform_windows as platform;
use v7_vt::{Options, Terminal};
platform::entry!(run);
fn run() -> u32 {
    if let Some(code) = v7_backend_conpty::agent() {
        return code;
    }
    platform::app_id::initialize();
    let start = platform::fonts::ticks();
    let arguments = platform::arguments();
    if let Some(code) = scraper_diagnostic(&arguments) {
        return code;
    }
    if let Some(code) = cli::dispatch(&arguments) {
        return code;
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
    if arguments.iter().any(|a| a == "--conpty-smoke") {
        return u32::from(conpty_smoke::run().is_err());
    }
    let smoke = arguments
        .iter()
        .skip(1)
        .any(|argument| argument == "--smoke");
    if !smoke {
        return interactive(&arguments, start);
    }
    platform::smoke_check();
    let mut window = match platform::Window::open(smoke) {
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
fn interactive(arguments: &[String], start: i64) -> u32 {
    let surface_args: alloc::vec::Vec<_> = arguments
        .iter()
        .skip(1)
        .filter(|a| {
            a.starts_with("--command=")
                || a.starts_with("--working-directory=")
                || a.starts_with("--title=")
        })
        .cloned()
        .collect();
    let Ok(options) = instances::Options::parse(&surface_args) else {
        return 1;
    };
    let shell = arguments
        .iter()
        .position(|a| a == "--shell")
        .and_then(|i| arguments.get(i + 1))
        .cloned()
        .unwrap_or_else(platform::shell);
    let font = arguments
        .iter()
        .position(|a| a == "--font")
        .and_then(|i| arguments.get(i + 1))
        .map_or("", String::as_str);
    let Ok(mut terminal) = Terminal::new(80, 24) else {
        return 1;
    };
    let Ok(settings) = settings::Settings::load(arguments) else {
        return 1;
    };
    // A shell/taskbar launch of the standalone exe must join the existing
    // instance just like +new-window, before trying to own its named pipe.
    let mut request = alloc::vec![String::from("+new-window")];
    request.extend(surface_args);
    match platform::ipc::send(&settings.class, &request) {
        Ok(true) => return 0,
        Ok(false) => {}
        Err(error) => {
            platform::debug(&format!("Voyager7: startup IPC failed: {error}\n"));
            return 1;
        }
    }
    if terminal.set_colors(&settings.colors).is_err() {
        return 1;
    }
    let shell = options.command.as_deref().unwrap_or(&shell);
    let session = render::Session {
        cwd: options.cwd.as_deref(),
        title: options.title.as_deref(),
        conpty: settings.conpty,
        interaction: &settings.interaction,
        sprites: !arguments.iter().any(|a| a == "--no-sprites"),
        bidi: settings.implicit,
        bidi_base: settings.base,
        shell: Some(shell),
    };
    u32::from(
        render::render(
            &mut terminal,
            font,
            None,
            arguments.iter().any(|a| a == "--warp"),
            false,
            start,
            session,
        )
        .is_err(),
    )
}

fn replay(arguments: &[String], start: i64) -> Result<(), ()> {
    let (mut input, mut expected, mut output) = (None, None, None);
    let mut font = "";
    let (mut warp, mut smoke, mut sprites) = (false, false, true);
    let settings = settings::Settings::load(arguments).map_err(|_| ())?;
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
        return render::render(
            &mut terminal,
            font,
            output,
            warp,
            smoke,
            start,
            render::Session {
                conpty: settings.conpty,
                interaction: &settings.interaction,
                sprites,
                bidi: settings.implicit,
                bidi_base: settings.base,
                shell: None,
                cwd: None,
                title: None,
            },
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
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-cwd") {
        return Some(match arguments.get(i + 1).map(|p| scraper_smoke::cwd(p)) {
            Some(Ok(())) => 0,
            Some(Err(e)) => e,
            None => 87,
        });
    }
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-history") {
        return Some(
            match arguments.get(i + 1).map(|p| scraper_smoke::history(p)) {
                Some(Ok(())) => 0,
                Some(Err(e)) => e,
                None => 87,
            },
        );
    }
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-mixed") {
        return Some(
            match arguments.get(i + 1).map(|p| scraper_smoke::mixed(p)) {
                Some(Ok(())) => 0,
                Some(Err(e)) => e,
                None => 87,
            },
        );
    }
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-probe") {
        return Some(
            match arguments.get(i + 1).map(|p| v7_backend_conpty::probe(p)) {
                Some(Ok(())) => 0,
                Some(Err(e)) => e,
                None => 87,
            },
        );
    }
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-metrics") {
        return Some(
            match arguments.get(i + 1).map(|p| scraper_smoke::metrics(p)) {
                Some(Ok(())) => 0,
                Some(Err(e)) => e,
                None => 87,
            },
        );
    }
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-query") {
        return Some(
            match arguments.get(i + 1).map(|p| scraper_smoke::query(p)) {
                Some(Ok(())) => 0,
                Some(Err(e)) => e,
                None => 87,
            },
        );
    }
    if let Some(i) = arguments.iter().position(|a| a == "--scraper-seam") {
        return Some(match arguments.get(i + 1).map(|p| scraper_smoke::run(p)) {
            Some(Ok(())) => 0,
            Some(Err(e)) => e,
            None => 87,
        });
    }
    None
}
