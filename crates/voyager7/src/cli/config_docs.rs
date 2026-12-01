//! Configuration key documentation: Voyager7's own text for its `v7-*` keys
//! and `theme`, and its Windows notes on Ghostty's keys. `+show-config --docs`,
//! `+explain-config`, Settings and `cargo xtask docs-reference` all read it.
// String comes from the parent, so xtask can include this file.
use super::String;

/// A key's text: Voyager7's own, else Ghostty's from `config-docs.z`.
pub fn lookup<'a>(docs: &'a str, key: &str) -> Option<&'a str> {
    extension(key)
        .or_else(|| profile_extension(key))
        .or_else(|| theme(key))
        .or_else(|| replaced(key))
        .or_else(|| {
            docs.split('\0')
                .filter_map(|d| d.split_once('\n'))
                .find(|(k, _)| *k == key)
                .map(|(_, text)| text)
        })
}
/// What Settings and the reference page show for a key: its text, then the
/// Windows note, if any.
pub fn documentation(docs: &str, key: &str) -> String {
    let mut text = without_versions(lookup(docs, key).unwrap_or(""));
    if let Some(note) = windows_note(key) {
        text.push_str("\n\n");
        text.push_str(note);
    }
    text
}

/// The text without Ghostty's release notes ("Available since: 1.2.0"):
/// those are Ghostty's versions, not Voyager7's.
fn without_versions(text: &str) -> String {
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        let kept = if let Some(at) = body.find("(Available since") {
            let close = body[at..].find(')').map_or(body.len(), |end| at + end + 1);
            let mut kept = String::from(body[..at].trim_end());
            kept.push_str(&body[close..]);
            kept
        } else if let Some(at) = body.find("Available since") {
            String::from(body[..at].trim_end())
        } else {
            out.push_str(line);
            continue;
        };
        // A line that was only the note goes, with the blank line after it.
        if kept.trim().is_empty() {
            continue;
        }
        out.push_str(&kept);
        if line.ends_with('\n') {
            out.push('\n');
        }
    }
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}
/// Ghostty keys whose Ghostty text would mislead on Windows: Voyager7's own.
fn replaced(key: &str) -> Option<&'static str> {
    (key == "window-show-tab-bar").then_some(TAB_BAR_DOCS)
}
const TAB_BAR_DOCS: &str = "Whether to show the tab bar.\n\nValid values:\n\n - `always` (default)\n\n   Always show the tabs, even when there is only one tab.\n\n - `auto`\n\n   Show the tabs only when there are two or more. With one tab, Windows 10 and 11 show its title in the title bar instead, and Windows 7 shows only the title bar.\n\n - `never`\n\n   Never show the tabs. Switch tabs with key bindings or the Command Palette.\n";

pub fn extension(key: &str) -> Option<&'static str> {
    match key {
        "v7-tab-animations" => Some(
            "Animate tab opening, scrolling and reordering. Values: true, false. Default: true. Windows reduced motion also disables them.\n",
        ),
        "v7-taskbar-progress" => Some(
            "Show program progress on the Windows taskbar button. Values: true, false. Default: true. Follows the active tab, or the most urgent background tab (error, running, then paused). Disabled when progress-style is false.\n",
        ),
        "v7-clipboard-paste-trim" => Some(
            "Paste one line without the line break copied after it, so a copied command does not run at once. Values: true, false. Default: true. Applies only when the clipboard holds a single line followed by a line break; multi-line text is pasted unchanged.\n",
        ),
        "v7-taskbar-tabs" => Some(
            "Show a separate Windows taskbar thumbnail for each tab when a window has two or more tabs. Values: true, false. Default: true. Click a thumbnail to switch tabs, hover to preview, or close it from the thumbnail. Requires Windows desktop composition (Aero on Windows 7).\n",
        ),
        "v7-title-progress" => Some(
            "Show progress bars when a program puts a percentage in the window title, such as [35%] or {35%}. Values: true, false. Default: true. The percentage must be from 0 to 100 at the start or end of the title, separated by a space. Disabled when progress-style is false.\n",
        ),
        "v7-legacy-default-colors" => Some(
            "Fix default text and background colors for older PowerShell (PSReadLine) prompts on bundled ConPTY. Values: true, false. Default: true. Turn off to leave program color output untouched.\n",
        ),
        "v7-win7-vt" => Some(
            "Interpret ANSI/VT color and formatting codes from console programs on Windows 7. Values: true, false. Default: true. Set to false to read only the plain console buffer (for troubleshooting). Applies to new tabs; ignored on Windows 10+.\n",
        ),
        "v7-nostalgia" => Some(
            "Draw terminal text with a crisp bitmap font, like the classic Windows console. Values: true, false. Default: false. Scales in whole pixels from font-size and display DPI; missing characters fall back to normal fonts. Pick the font with v7-nostalgia-font.\n",
        ),
        "v7-nostalgia-font" => Some(
            "Choose the bitmap font for v7-nostalgia. Values: anakron, terminal. Default: anakron. anakron is the bundled ANAKRON 8x12 font; terminal is the classic Windows Terminal raster font. If one is unavailable, Voyager7 falls back to the other.\n",
        ),
        "v7-conpty" => Some(
            "Choose the backend that runs console programs. Values: auto, bundled, system, scraper. Default: auto. auto and bundled try bundled ConPTY on Windows 10+ before Windows ConPTY, system uses Windows ConPTY only, and scraper forces the Windows 7 Scraper. Windows 7 always uses the Scraper; restart to apply.\n",
        ),
        "v7-bidi" => Some(
            "Reorder right-to-left text (such as Arabic and Hebrew) automatically. Values: implicit, off. Default: implicit. Use off for raw logical order.\n",
        ),
        "v7-bidi-base" => Some(
            "Set the base reading direction for bidirectional text. Values: auto, ltr, rtl. Default: auto. auto detects direction per paragraph (a row and its soft-wrapped continuations); used when v7-bidi is implicit.\n",
        ),
        "v7-window-save-scrollback" => Some(
            "Keep each terminal's recent output in saved window state, and show it again when the window comes back. Values: true, false. Default: true. Saved only when window-save-state saves; at most 512 KiB per terminal and 16 MiB in all, in %LOCALAPPDATA%\\Voyager7\\session, read once and then deleted.\n",
        ),
        "v7-default-terminal-exclude" => Some(
            "Programs that keep their own console window when Voyager7 is the default terminal through its hook (Windows 7, 8.1 and older Windows 10). Value: program file names, separated by commas, such as far.exe, game.exe. Default: empty. Read when the hook starts: at logon, or when you choose Voyager7 (hook) in Settings.\n",
        ),
        _ => None,
    }
}

/// Shell profiles (ADR 0013).
pub fn profile_extension(key: &str) -> Option<&'static str> {
    Some(match key {
        "v7-profiles" => {
            "Enable shell profiles in the tab bar dropdown, menus and Command Palette. Values: true, false. Default: true on Windows, false elsewhere. When false, every new terminal runs your configured command or default shell.\n"
        }
        "v7-profile-detect" => {
            "Automatically add installed shells to your profiles list. Values: true, false. Default: true. Detects PowerShell, Git Bash, Nushell, MSYS2, Cygwin and WSL without running them. When false, only Command Prompt and your profile files appear. A detected PowerShell older than 7 uses the Campbell Powershell theme, and a WSL distribution its Windows Terminal colour scheme (the Ubuntu theme for an Ubuntu without one), unless it is the default profile or you set theme or a colour in your configuration or its profile file.\n"
        }
        "v7-profile-fragments" => {
            "Add the profiles, icons and colour schemes that other apps give Windows Terminal in JSON fragments, such as Ubuntu's, on Windows 10 and later. Values: true, false. Default: true.\n"
        }
        "v7-default-profile" => {
            "Choose which profile opens for new tabs, windows and splits. Value: a profile name (case-insensitive). Default: unset (uses your configured command, or Command Prompt).\n"
        }
        "v7-profile-order" => {
            "Set the order of profiles in menus and Ctrl+Shift+1 to 9 shortcuts. Value: profile name (repeatable; empty clears the list). Default: unset. Named profiles appear first; all others follow.\n"
        }
        "v7-profile-name" => {
            "Set a profile's display name in menus and tabs (profile files only). Value: any name. Default: the file name.\n"
        }
        "v7-profile-icon" => {
            "Set a profile's icon (profile files only). Value: path to an .ico or .png, or an .exe/.dll with optional ,INDEX. Default: the shell or program icon.\n"
        }
        "v7-profile-tab-color" => {
            "Set a profile's tab color (profile files only). Value: #RRGGBB or an X11 color name. Default: unset.\n"
        }
        "v7-profile-elevate" => {
            "Run a profile as Administrator (profile files only). Values: true, false. Default: false. Prompts for UAC and opens in an Administrator window (or in place if already Administrator).\n"
        }
        "v7-profile-hidden" => {
            "Hide a profile from menus and Ctrl+Shift+1 to 9 shortcuts (profile files only). Values: true, false. Default: false. Use this to hide an auto-detected shell.\n"
        }
        "v7-profile-path-style" => {
            "Set how files dropped on a profile's terminals are pasted (profile files only). Values: auto, windows, cmd, powershell, nushell, wsl, cygwin, msys2, mingw. Default: auto (from the profile's command: cmd, PowerShell, Nushell, WSL /mnt/c, Cygwin /cygdrive/c, MSYS2 and Git Bash /c, else quoted Windows paths).\n"
        }
        _ => return None,
    })
}

/// `+explain-config theme`: Ghostty's text with Windows' folders.
#[must_use]
pub fn theme(key: &str) -> Option<&'static str> {
    (key == v7_core::themes::KEY).then_some(THEME_DOCS)
}
const THEME_DOCS: &str = "A theme to use. This can be a built-in theme name, a custom theme name, or an absolute path to a custom theme file. Voyager7 also supports specifying a different theme to use for light and dark mode.\n\nIf the theme is an absolute pathname, Voyager7 loads that file as a theme. If that file does not exist or is inaccessible, an error is reported and no other folders are searched.\n\nIf the theme is not an absolute pathname, two places are searched for a theme of that name. It is an error for a theme name to include path separators unless it is an absolute pathname.\n\nThe first is the themes folder beside your configuration: %APPDATA%\\Voyager7\\themes (Ghostty's $XDG_CONFIG_HOME/ghostty/themes), or themes beside the file --config names.\n\nThe second is the collection built into Voyager7: the themes Ghostty v1.4.0 ships, plus Campbell, Campbell Powershell and Vintage from Windows Terminal. To see the list, run voyager7 +list-themes.\n\nA theme file is simply another configuration file in Ghostty's syntax. A theme can set any valid configuration option, so do not use a theme file from an untrusted source. A theme file cannot set theme or config-file; they are silently ignored there.\n\nAny additional colors specified via background, foreground, palette, etc. override the colors specified in the theme.\n\nTo specify a different theme for light and dark mode, use light:theme-name,dark:theme-name, for example light:Rose Pine Dawn,dark:Rose Pine. Whitespace around all values is trimmed and the order of light and dark does not matter. Both must be given. The theme then follows Windows' app mode (Settings > Personalization > Colors), and switches when it changes; Windows 7 is always light.\n\nA profile file may set theme and colors for that profile's tabs. Without any theme or color setting, detected PowerShell older than 7 uses Campbell Powershell unless it is the default profile.\n";

/// What Voyager7 adds to Ghostty's own documentation of a key on Windows.
pub fn windows_note(key: &str) -> Option<&'static str> {
    Some(match key {
        "env" => {
            "On Windows: variable names ignore case, so Path and PATH are one entry. A profile file can set env for its own tabs. When Windows' environment changes (System Properties, setx), new tabs see the change without restarting Voyager7.\n"
        }
        "link-url" => {
            "On Windows: file paths are links too, with backslashes and drives, such as C:\\src\\main.rs:12:5 or src\\main.rs. Ctrl+click opens the file in its application, relative to the terminal's directory; programs are never run.\n"
        }
        "link-previews" => {
            "On Windows: the target shows in a small label at the bottom of the terminal while Ctrl is held over a link.\n"
        }
        "cursor-style-blink" => {
            "On Windows: the cursor blinks every 600 ms, as in Ghostty. DEC mode 12 is honoured whatever this is set to.\n"
        }
        "scrollback-limit" | "scrollback-limit-bytes" | "scrollback-limit-lines" => {
            "On Windows: applies to new tabs. scrollback-limit is the older name of scrollback-limit-bytes.\n"
        }
        "font-variation"
        | "font-variation-bold"
        | "font-variation-italic"
        | "font-variation-bold-italic" => {
            "On Windows: works with variable fonts such as Cascadia Mono, for every axis the font has. A profile file can set it for its own tabs.\n"
        }
        "font-style" | "font-style-bold" | "font-style-italic" | "font-style-bold-italic" => {
            "On Windows: false draws that style as regular. A style name picks the face of the regular style only; Voyager7 draws bold and italic from the regular face.\n"
        }
        "font-family" | "font-size" | "font-feature" | "cursor-style" => {
            "On Windows: a profile file can set this for its own tabs and splits.\n"
        }
        "working-directory" => {
            "On Windows: works on the command line (--working-directory=) and in profile files (profiles\\NAME.ghostty), not in the main config file.\n"
        }
        _ => return None,
    })
}
