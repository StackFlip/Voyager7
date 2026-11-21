#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
extern crate alloc;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod shortcut;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod util;
#[cfg(windows)]
v7_platform_windows::entry!(run);
#[cfg(windows)]
fn run() -> u32 {
    let args = v7_platform_windows::arguments();
    if let Some(pid) = args.iter().find_map(|a| a.strip_prefix("/cleanup=")) {
        let Ok(pid) = pid.parse() else {
            return 87;
        };
        return install::cleanup(&install::Options::load(&args).directory, pid)
            .err()
            .unwrap_or(0);
    }
    if args.iter().skip(1).any(|a| {
        !a.starts_with("/D=")
            && !a
                .strip_prefix("/waitpid=")
                .is_some_and(|s| s.parse::<u32>().is_ok_and(|pid| pid > 0))
            && !(a.strip_prefix("/choices=").is_some_and(|s| {
                (5..=voyager7_setup::CHOICES).contains(&s.len())
                    && s.bytes().all(|b| b == b'0' || b == b'1')
            }))
            && !matches!(
                a.as_str(),
                "/ALLUSERS"
                    | "/CURRENTUSER"
                    | "/S"
                    | "/nofonts"
                    | "/noemoji"
                    | "/noshortcut"
                    | "/nopath"
                    | "/noconpty"
                    | "/nerdfont"
                    | "/nonerdfont"
                    | "/settings"
            )
    }) {
        return 87;
    }
    if args.iter().any(|a| a == "/ALLUSERS") && args.iter().any(|a| a == "/CURRENTUSER") {
        return 87;
    }
    let uninstall = util::own_path()
        .to_ascii_lowercase()
        .ends_with("\\uninstall.exe");
    let options = install::Options::load(&args);
    if args.iter().any(|a| a == "/S") {
        return install::execute(&options, uninstall, &mut |_| {})
            .err()
            .unwrap_or(0);
    }
    ui::show(options, uninstall)
}
