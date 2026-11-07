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
    if args.iter().skip(1).any(|a| {
        !a.starts_with("/D=")
            && !matches!(
                a.as_str(),
                "/S" | "/nofonts"
                    | "/noemoji"
                    | "/noshortcut"
                    | "/nopath"
                    | "/noconpty"
                    | "/settings"
            )
    }) {
        return 87;
    }
    let uninstall = util::own_path()
        .to_ascii_lowercase()
        .ends_with("\\uninstall.exe");
    let options = install::Options::load(&args);
    if args.iter().any(|a| a == "/S") {
        return install::execute(&options, uninstall).err().unwrap_or(0);
    }
    ui::show(options, uninstall)
}
