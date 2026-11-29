//! Starting a WSL profile in the right folder.
//!
//! `wsl.exe` maps a Windows current directory to `/mnt/c/...` itself, but a
//! `\\wsl$\<distro>\...` or `\\wsl.localhost\<distro>\...` folder, or a Linux
//! path a WSL shell reported (OSC 7), is not a usable Windows current
//! directory. `wsl.exe --cd <path>` takes all of them, so a WSL launch passes
//! the folder there instead (as Windows Terminal does), and the caller sets
//! no current directory for it.
use alloc::{format, string::String};

/// `command` started in `directory`, when `command` runs `wsl.exe` and the
/// folder belongs on its `--cd`. `None` leaves the launch as it is: another
/// program, no folder, or a command line that already picks one (`--cd`, a
/// bare `~`).
#[must_use]
pub fn starting_directory(command: &str, directory: Option<&str>) -> Option<String> {
    let directory = directory.filter(|d| !d.is_empty() && !d.contains('"'))?;
    let command = command.trim_start();
    let (program, arguments) = split_program(command)?;
    let name = program
        .trim_matches('"')
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default();
    if !name.eq_ignore_ascii_case("wsl") && !name.eq_ignore_ascii_case("wsl.exe") {
        return None;
    }
    let words = || arguments.split_whitespace();
    if words().any(|w| w == "~" || w == "--cd" || w.starts_with("--cd=")) {
        return None;
    }
    let directory = linux_directory(directory, distribution(arguments));
    let mut line = format!("{program} --cd {}", quote(&directory));
    if !arguments.is_empty() {
        line.push(' ');
        line.push_str(arguments);
    }
    Some(line)
}

/// The program word (quotes kept) and the rest of the line.
fn split_program(command: &str) -> Option<(&str, &str)> {
    let end = if let Some(quoted) = command.strip_prefix('"') {
        quoted.find('"')? + 2
    } else {
        command.find(' ').unwrap_or(command.len())
    };
    let program = command.get(..end)?;
    let arguments = command.get(end..)?.trim();
    (!program.is_empty()).then_some((program, arguments))
}

/// The distribution `-d`/`--distribution` names, if any.
fn distribution(arguments: &str) -> Option<&str> {
    let mut words = arguments.split_whitespace();
    while let Some(word) = words.next() {
        if word == "-d" || word == "--distribution" {
            return words.next().map(|name| name.trim_matches('"'));
        }
        if word == "--" || word == "-e" || word == "--exec" {
            break;
        }
    }
    None
}

/// A folder in `distribution`'s own file system becomes its Linux path;
/// every other folder is passed on for `wsl.exe` to translate. Forward
/// slashes in a `//wsl$/` path are made Windows separators first, or
/// `wsl.exe` would read it as a Linux path.
fn linux_directory(directory: &str, distribution: Option<&str>) -> String {
    let unc = if directory.starts_with("//wsl$/") || directory.starts_with("//wsl.localhost/") {
        directory.replace('/', "\\")
    } else {
        String::from(directory)
    };
    let rest = unc
        .strip_prefix("\\\\wsl$\\")
        .or_else(|| unc.strip_prefix("\\\\wsl.localhost\\"));
    if let (Some(rest), Some(distribution)) = (rest, distribution) {
        let (name, path) = rest.split_once('\\').unwrap_or((rest, ""));
        if name.eq_ignore_ascii_case(distribution) {
            return format!("/{}", path.trim_end_matches('\\').replace('\\', "/"));
        }
    }
    unc
}

/// One command-line argument in quotes (`CommandLineToArgvW` rules): the
/// backslashes before the closing quote are doubled, so `C:\` stays `C:\`.
fn quote(argument: &str) -> String {
    let trailing = argument.len() - argument.trim_end_matches('\\').len();
    format!("\"{argument}{}\"", "\\".repeat(trailing))
}

#[cfg(test)]
mod tests {
    use super::starting_directory;

    #[test]
    fn a_windows_folder_goes_to_wsl_cd() {
        assert_eq!(
            starting_directory("wsl.exe -d Ubuntu", Some(r"C:\Users\me\src")).as_deref(),
            Some(r#"wsl.exe --cd "C:\Users\me\src" -d Ubuntu"#)
        );
        assert_eq!(
            starting_directory(r"C:\Windows\System32\wsl.exe", Some(r"D:\")).as_deref(),
            Some(r#"C:\Windows\System32\wsl.exe --cd "D:\\""#)
        );
        assert_eq!(
            starting_directory(r#""C:\Program Files\WSL\wsl.exe" ~/x.sh"#, Some(r"C:\a b"))
                .as_deref(),
            Some(r#""C:\Program Files\WSL\wsl.exe" --cd "C:\a b" ~/x.sh"#)
        );
    }

    #[test]
    fn a_folder_inside_the_distribution_becomes_its_linux_path() {
        assert_eq!(
            starting_directory("wsl -d Ubuntu", Some(r"\\wsl$\Ubuntu\home\me")).as_deref(),
            Some(r#"wsl --cd "/home/me" -d Ubuntu"#)
        );
        assert_eq!(
            starting_directory(
                "wsl.exe --distribution ubuntu",
                Some(r"\\wsl.localhost\Ubuntu\")
            )
            .as_deref(),
            Some(r#"wsl.exe --cd "/" --distribution ubuntu"#)
        );
        assert_eq!(
            starting_directory("wsl -d Ubuntu", Some("//wsl.localhost/Ubuntu/etc")).as_deref(),
            Some(r#"wsl --cd "/etc" -d Ubuntu"#)
        );
    }

    #[test]
    fn another_distributions_folder_is_left_to_wsl() {
        // No -d: the default distribution's name is not known here.
        assert_eq!(
            starting_directory("wsl", Some(r"\\wsl$\Debian\srv")).as_deref(),
            Some(r#"wsl --cd "\\wsl$\Debian\srv""#)
        );
        assert_eq!(
            starting_directory("wsl -d Ubuntu", Some("//wsl$/Debian/srv")).as_deref(),
            Some(r#"wsl --cd "\\wsl$\Debian\srv" -d Ubuntu"#)
        );
    }

    #[test]
    fn a_linux_folder_from_osc_7_is_passed_on() {
        assert_eq!(
            starting_directory("wsl.exe", Some("/home/me/my project")).as_deref(),
            Some(r#"wsl.exe --cd "/home/me/my project""#)
        );
    }

    #[test]
    fn launches_that_choose_their_own_folder_or_are_not_wsl_are_unchanged() {
        assert_eq!(starting_directory("wsl.exe --cd /tmp", Some(r"C:\")), None);
        assert_eq!(starting_directory("wsl.exe ~", Some(r"C:\")), None);
        assert_eq!(starting_directory("wsl.exe", None), None);
        assert_eq!(starting_directory("wsl.exe", Some("")), None);
        assert_eq!(starting_directory("pwsh.exe", Some(r"C:\")), None);
        assert_eq!(
            starting_directory(r"C:\tools\wslview.exe", Some(r"C:\")),
            None
        );
        assert_eq!(starting_directory("ubuntu.exe", Some(r"C:\")), None);
        assert_eq!(starting_directory("wsl", Some("bad\"path")), None);
    }
}
