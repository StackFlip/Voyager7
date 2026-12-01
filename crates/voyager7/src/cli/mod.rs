//! One-way CLI compatibility with pinned Ghostty. No window is created here.
mod boo;
pub mod config;
mod config_docs;
mod help;
mod inventory;
mod list_themes;
mod lists;
mod presentation;
mod ssh;
mod terminfo;
pub mod version;
use crate::platform;
use alloc::{format, string::String, vec::Vec};

pub fn dispatch(arguments: &[String]) -> Option<u32> {
    let args = arguments.get(1..).unwrap_or_default();
    let action = if args.iter().any(|a| a == "--version") {
        "version"
    } else if let Some(a) = args
        .iter()
        .take_while(|a| a.as_str() != "-e")
        .find_map(|a| a.strip_prefix('+'))
    {
        a
    } else if args.iter().any(|a| a == "--list-fonts") && !args.iter().any(|a| !a.starts_with('-'))
    {
        "list-fonts"
    } else if args
        .iter()
        .take_while(|a| a.as_str() != "-e")
        .any(|a| a == "--help" || a == "-h")
    {
        "help"
    } else {
        return None;
    };
    if matches!(action, "ssh" | "ssh-cache") {
        return Some(ssh::run(action, args));
    }
    platform::cli::attach();
    let result = execute(action, args);
    if let Err(message) = &result {
        let text = format!("Voyager7: {message}\n");
        if platform::cli::output(&text, true).is_err() {
            platform::cli::error_dialog(&text);
        }
    }
    Some(u32::from(result.is_err()))
}
fn execute(action: &str, args: &[String]) -> Result<(), String> {
    let Some((_, options)) = inventory::ACTIONS.iter().find(|(name, _)| *name == action) else {
        return Err(unsupported(&format!("+{action}")));
    };
    let help_requested = args
        .iter()
        .take_while(|a| a.as_str() != "-e")
        .any(|a| a == "--help" || a == "-h");
    // --version wins over everything, as upstream; +version --help shows help.
    if action == "version" && (!help_requested || args.iter().any(|a| a == "--version")) {
        for arg in args {
            if ["+version", "--version", "--help", "-h", "--full"].contains(&arg.as_str())
                || arg.starts_with("--full=")
            {
                continue;
            }
            return Err(if arg.starts_with('+') {
                String::from("multiple actions are not allowed")
            } else {
                format!("invalid argument: {arg} (+version takes only --full)")
            });
        }
        return output(&version::text(flag(args, "full", false)?));
    }
    if help_requested {
        return help(action);
    }
    if !help::implemented(action) {
        return Err(unsupported(&format!("+{action}")));
    }
    if matches!(action, "new-window" | "new-tab" | "toggle-quick-terminal") {
        return crate::instances::action(args);
    }
    validate_options(action, options, args)?;
    match action {
        "help" => help("help"),
        "show-config" | "validate-config" | "explain-config" | "edit-config" => {
            config::run(action, args)
        }
        "list-fonts" => fonts(args),
        "show-face" => faces(args),
        "list-colors" => output(&v7_core::colors::x11()),
        "list-themes" => list_themes::run(args),
        "list-keybinds" => lists::keybinds(args),
        "list-actions" => lists::actions(args),
        "crash-report" => lists::crash_reports(),
        "boo" => boo::run(),
        // LICENSE and NOTICE as packaged (xtask/src/licenses.rs): the
        // standalone exe has no files beside it.
        "show-licenses" => output(&config::unpack(include_bytes!("data/licenses.z"))?),
        _ => Err(unsupported(&format!("+{action}"))),
    }
}
fn validate_options(action: &str, options: &[&str], args: &[String]) -> Result<(), String> {
    for (i, arg) in args.iter().enumerate() {
        if action == "show-config"
            && (arg == "--config"
                || i.checked_sub(1)
                    .and_then(|i| args.get(i))
                    .is_some_and(|p| p == "--config"))
        {
            continue;
        }
        if action == "list-fonts" && arg == "--list-fonts" {
            continue;
        }
        if let Some(name) = arg.strip_prefix('+') {
            if name != action {
                return Err(String::from("multiple actions are not allowed"));
            }
            continue;
        }
        if let Some(key) = arg.strip_prefix("--") {
            let key = key.split('=').next().unwrap_or(key);
            let config_key = (matches!(action, "show-config")
                && (v7_core::config::GHOSTTY_KEYS.contains(&key)
                    || v7_core::config::EXTENSION_KEYS.contains(&key)))
                // ADR 0013: one profile's effective configuration.
                || (matches!(action, "show-config" | "validate-config") && key == "v7-profile");
            if [
                "family",
                "style",
                "cp",
                "string",
                "presentation",
                "option",
                "keybind",
                "config-file",
                "v7-profile",
            ]
            .contains(&key)
                && !arg.contains('=')
            {
                return Err(format!("--{key} requires a value (--{key}=value)"));
            }
            if [
                "default",
                "changes-only",
                "docs",
                "no-pager",
                "plain",
                "bold",
                "italic",
            ]
            .contains(&key)
            {
                flag(args, key, false)?;
            }
            if !(options.contains(&key) || config_key) {
                return Err(unsupported(arg));
            }
        } else if action != "explain-config" && action != "show-config" {
            return Err(format!("invalid argument: {arg}"));
        }
    }
    Ok(())
}
fn help(action: &str) -> Result<(), String> {
    let docs = config::unpack(include_bytes!("data/action-docs.z"))?;
    let mut text = help::render(action, &docs).ok_or_else(|| format!("+{action}: missing help"))?;
    if action == "list-actions" {
        text.push_str(&lists::missing_actions_help());
    }
    output(&text)
}
pub(super) fn unsupported(value: &str) -> String {
    format!("{value}: not supported yet in Voyager7")
}
pub(super) fn output(value: &str) -> Result<(), String> {
    platform::cli::output(value, false).map_err(|e| format!("stdout: Windows error {e}"))
}
pub(super) fn value<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    let prefix = format!("--{key}=");
    args.iter().rev().find_map(|a| a.strip_prefix(&prefix))
}
pub(super) fn flag(args: &[String], key: &str, default: bool) -> Result<bool, String> {
    let bare = format!("--{key}");
    let prefix = format!("{bare}=");
    for arg in args.iter().rev() {
        if arg == &bare {
            return Ok(true);
        }
        if let Some(value) = arg.strip_prefix(&prefix) {
            return match value {
                "true" | "t" | "T" | "1" => Ok(true),
                "false" | "f" | "F" | "0" => Ok(false),
                _ => Err(format!("invalid --{key} value: {value}")),
            };
        }
    }
    Ok(default)
}
/// Ghostty's listing: each family once with its faces' styles below it,
/// sorted by name unless `--family` asks for discovery (priority) order.
fn fonts(args: &[String]) -> Result<(), String> {
    let bold = flag(args, "bold", false)?;
    let italic = flag(args, "italic", false)?;
    let family = value(args, "family");
    let index = crate::fonts::cli_index();
    let mut families: Vec<(&str, Vec<&str>)> = Vec::new();
    for face in &index.faces {
        let style = style_name(face.style);
        if family.is_some_and(|f| !face.family.to_lowercase().contains(&f.to_lowercase()))
            || value(args, "style").is_some_and(|s| !style.eq_ignore_ascii_case(s))
            || (bold && face.style & 0x7fff < 700)
            || (italic && face.style & 0x8000 == 0)
        {
            continue;
        }
        match families.iter_mut().find(|(name, _)| *name == face.family) {
            Some((_, styles)) if styles.contains(&style) => {}
            Some((_, styles)) => styles.push(style),
            None => families.push((&face.family, alloc::vec![style])),
        }
    }
    if family.is_none() {
        v7_core::crash_report::sort(&mut families, |a, b| a.0 < b.0);
        // As Ghostty's sorted full names: "X", "X Bold", "X Bold Italic", "X Italic".
        let rank = |s: &&str| {
            ["Regular", "Bold", "Bold Italic", "Italic"]
                .iter()
                .position(|r| r == s)
        };
        for (_, styles) in &mut families {
            v7_core::crash_report::sort(styles, |a, b| rank(a) < rank(b));
        }
    }
    let mut text = String::new();
    for (name, styles) in families {
        text.push_str(name);
        text.push('\n');
        for style in styles {
            text.push_str("  ");
            text.push_str(style);
            text.push('\n');
        }
        text.push('\n');
    }
    output(&text)
}
fn style_name(style: u16) -> &'static str {
    match (style & 0x7fff >= 700, style & 0x8000 != 0) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    }
}
fn faces(args: &[String]) -> Result<(), String> {
    let text = query_text(args)?;
    let style = value(args, "style").unwrap_or("regular");
    if !["regular", "bold", "italic", "bold_italic"].contains(&style) {
        return Err(format!("invalid --style: {style}"));
    }
    let presentation = value(args, "presentation");
    if presentation.is_some_and(|p| p != "text" && p != "emoji") {
        return Err("invalid --presentation".into());
    }
    let index = crate::fonts::cli_index();
    for cp in text.chars() {
        let mut mask = [0_u8; 64];
        if v7_text::sprite::rasterize(cp, 8, 8, &mut mask) {
            output(&format!(
                "U+{:02X} « {cp} » is handled by Voyager7's internal sprites.\n",
                u32::from(cp)
            ))?;
            continue;
        }
        let cluster = format!(
            "{cp}{}",
            match presentation {
                Some("text") => "\u{fe0e}",
                Some("emoji") => "\u{fe0f}",
                _ => "",
            }
        );
        let mut candidates = v7_text::discovery::candidates(&index, &cluster, "Cascadia Mono", &[]);
        v7_core::sort::by_key(&mut candidates, |i| {
            index
                .faces
                .get(*i)
                .is_none_or(|f| style_name(f.style).replace(' ', "_").to_lowercase() != style)
        });
        let mut found = None;
        for i in candidates {
            let face = index.faces.get(i).ok_or("invalid face index")?;
            if let Ok(data) = platform::fonts::map(&face.path)
                && crate::fonts::covers(&index, data.as_ref().as_ref(), face.index, &cluster)
                && presentation::matches(data.as_ref().as_ref(), face.index, presentation)
            {
                found = Some(face);
                break;
            }
        }
        output(&format!(
            "U+{:02X} « {cp} » {}\n",
            u32::from(cp),
            found.map_or_else(
                || String::from("not found."),
                |f| format!("found in face “{} {}”.", f.family, style_name(f.style))
            )
        ))?;
    }
    Ok(())
}

fn query_text(args: &[String]) -> Result<String, String> {
    Ok(if let Some(cp) = value(args, "cp") {
        let (digits, radix) = cp
            .strip_prefix("U+")
            .or_else(|| cp.strip_prefix("0x"))
            .map(|digits| (digits, 16))
            .or_else(|| cp.strip_prefix("0b").map(|digits| (digits, 2)))
            .or_else(|| cp.strip_prefix("0o").map(|digits| (digits, 8)))
            .unwrap_or((cp, 10));
        let cp = u32::from_str_radix(&digits.replace('_', ""), radix)
            .ok()
            .and_then(char::from_u32)
            .ok_or("invalid --cp")?;
        String::from(cp)
    } else {
        value(args, "string")
            .ok_or("You must specify a codepoint with --cp or a string with --string")?
            .into()
    })
}
