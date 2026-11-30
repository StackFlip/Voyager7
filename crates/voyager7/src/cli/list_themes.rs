//! `+list-themes` (ADR 0016): Ghostty's flags, plain listing and
//! interactive preview, in any Windows console.
use super::{flag, output, value};
use crate::platform;
use alloc::{format, string::String, vec::Vec};
use v7_core::theme_preview::{Effect, Filter, Grid, Preview, UserTheme};

/// At most this many files are read from the themes folder.
const USER_THEMES_MAX: usize = 4096;

pub fn run(args: &[String]) -> Result<(), String> {
    let plain = flag(args, "plain", false)?;
    let path = flag(args, "path", false)?;
    let filter = match value(args, "color") {
        None => Filter::All,
        Some(color) => {
            Filter::parse(color).ok_or_else(|| format!("invalid --color value: {color}"))?
        }
    };
    let folder = crate::themes::folder(None);
    let collection = v7_core::themes::Collection::bundled().ok();
    let themes = v7_core::theme_preview::list(collection.as_ref(), user_themes(&folder));
    if themes.is_empty() {
        return Err(String::from(
            "No themes found, check to make sure that the themes were installed correctly.",
        ));
    }
    if !plain {
        // Voyager7 and Windows Terminal fall back to other fonts; conhost
        // does not.
        let rich = platform::fonts::environment("TERM_PROGRAM") == "Voyager7"
            || !platform::fonts::environment("WT_SESSION").is_empty();
        // Windows 7 draws a console's title bar with no emoji font: a box.
        let title = v7_core::theme_preview::TITLE;
        let title = if rich || platform::native_emoji() {
            title.into()
        } else {
            v7_core::manual_title::without_emoji(title)
        };
        if let Ok(console) = platform::console_tui::Console::open(rich, &title) {
            return interactive(console, themes, filter);
        }
    }
    output(&v7_core::theme_preview::plain(&themes, filter, path))
}

/// Every file in the themes folder, read as a theme.
fn user_themes(folder: &str) -> Vec<UserTheme> {
    platform::console_tui::file_names(folder, USER_THEMES_MAX)
        .into_iter()
        .map(|name| {
            let path = format!("{folder}\\{name}");
            let text = platform::read_file(&path)
                .map_err(|e| format!("Windows error {e}"))
                .and_then(|bytes| String::from_utf8(bytes).map_err(|_| String::from("not UTF-8")));
            (name, path, text)
        })
        .collect()
}

fn interactive(
    mut console: platform::console_tui::Console,
    themes: Vec<v7_core::theme_preview::Theme>,
    filter: Filter,
) -> Result<(), String> {
    use platform::console_tui::Event;
    // Ghostty asks the terminal for its colour scheme (mode 2031) and
    // shades the row highlights to match; a console tells its default
    // background through its colour table. Windows' app mode is the
    // fallback.
    let dark = console.background().map_or_else(
        platform::theme::system_dark,
        v7_core::themes::dark_background,
    );
    let mut preview = Preview::new(themes, filter, dark);
    while !preview.quit && !console.stopped() {
        let (width, height) = console.size();
        let mut grid = Grid::new(width, height);
        preview.draw(&mut grid);
        console
            .draw(&grid)
            .map_err(|e| format!("console: Windows error {e}"))?;
        // Wait for one event, then take every other one already queued.
        let mut timeout = 100;
        while let Some(event) = console
            .next(timeout)
            .map_err(|e| format!("console: Windows error {e}"))?
        {
            timeout = 0;
            match event {
                // Ghostty says nothing about a copy or a save, done or not.
                Event::Key(key) => match preview.key(key) {
                    Effect::None => {}
                    Effect::Copy(text) => copy(&text),
                    Effect::Save(name) => save(&name),
                },
                Event::Mouse(mouse) => preview.mouse(mouse),
                Event::Resize => {}
            }
            if preview.quit {
                break;
            }
        }
    }
    Ok(())
}

/// Ghostty copies with OSC 52; a console has the Windows clipboard.
fn copy(text: &str) {
    if let Err(code) = platform::set_clipboard_owner(core::ptr::null_mut(), text) {
        platform::debug(&format!(
            "Voyager7: +list-themes copy: Windows error {code}\n"
        ));
    }
}

/// Ghostty's `w`: `auto\theme.ghostty` beside the configuration.
fn save(name: &str) {
    let Ok(config) = super::config::default_path() else {
        return;
    };
    let folder = config
        .rfind('\\')
        .map_or(".", |i| config.get(..i).unwrap_or("."));
    let auto = format!("{folder}\\auto");
    platform::fonts::create_directory(folder);
    platform::fonts::create_directory(&auto);
    let path = format!("{auto}\\theme.ghostty");
    if let Err(code) = platform::write_file(&path, format!("theme = {name}\n").as_bytes()) {
        platform::debug(&format!("Voyager7: {path}: Windows error {code}\n"));
    }
}

/// `+explain-config theme`: Ghostty's text with Windows' folders.
#[must_use]
pub fn documentation(key: &str) -> Option<&'static str> {
    (key == v7_core::themes::KEY).then_some(THEME_DOCS)
}
const THEME_DOCS: &str = "A theme to use. This can be a built-in theme name, a custom theme name, or an absolute path to a custom theme file. Voyager7 also supports specifying a different theme to use for light and dark mode.\n\nIf the theme is an absolute pathname, Voyager7 loads that file as a theme. If that file does not exist or is inaccessible, an error is reported and no other folders are searched.\n\nIf the theme is not an absolute pathname, two places are searched for a theme of that name. It is an error for a theme name to include path separators unless it is an absolute pathname.\n\nThe first is the themes folder beside your configuration: %APPDATA%\\Voyager7\\themes (Ghostty's $XDG_CONFIG_HOME/ghostty/themes), or themes beside the file --config names.\n\nThe second is the collection built into Voyager7: the themes Ghostty v1.4.0 ships, plus Campbell, Campbell Powershell and Vintage from Windows Terminal. To see the list, run voyager7 +list-themes.\n\nA theme file is simply another configuration file in Ghostty's syntax. A theme can set any valid configuration option, so do not use a theme file from an untrusted source. A theme file cannot set theme or config-file; they are silently ignored there.\n\nAny additional colors specified via background, foreground, palette, etc. override the colors specified in the theme.\n\nTo specify a different theme for light and dark mode, use light:theme-name,dark:theme-name, for example light:Rose Pine Dawn,dark:Rose Pine. Whitespace around all values is trimmed and the order of light and dark does not matter. Both must be given. The theme then follows Windows' app mode (Settings > Personalization > Colors), and switches when it changes; Windows 7 is always light.\n\nA profile file may set theme and colors for that profile's tabs. Without any theme or color setting, detected PowerShell older than 7 uses Campbell Powershell unless it is the default profile.\n";
