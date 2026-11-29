use v7_core::drop_paths::{Refused, Style, format};

fn one(path: &str, style: &Style) -> String {
    let text = format(&[path.into()], style);
    assert!(text.is_ok(), "{path}: {text:?}");
    text.unwrap_or_default()
}

#[test]
fn detects_the_shell_a_command_starts() {
    let cases = [
        (r"C:\Windows\system32\cmd.exe", Style::Cmd),
        ("cmd /d", Style::Cmd),
        (
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            Style::PowerShell,
        ),
        (
            r#""C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo"#,
            Style::PowerShell,
        ),
        (r#""C:\Program Files\nu\bin\nu.exe""#, Style::Nushell),
        (
            "wsl.exe -d Ubuntu --cd ~",
            Style::Wsl(Some("Ubuntu".into())),
        ),
        ("wsl", Style::Wsl(None)),
        (r"C:\Windows\System32\bash.exe", Style::Wsl(None)),
        ("bash", Style::Wsl(None)),
        (
            r#""C:\Program Files\Git\bin\bash.exe" --login -i"#,
            Style::Msys,
        ),
        (
            r"C:\msys64\msys2_shell.cmd -defterm -here -no-start -ucrt64",
            Style::Msys,
        ),
        (r"C:\msys64\usr\bin\zsh.exe", Style::Msys),
        (r#""C:\cygwin64\bin\bash.exe" --login -i"#, Style::Cygwin),
        ("C:/cygwin/bin/fish.exe", Style::Cygwin),
        ("ssh.exe me@host", Style::Windows),
        ("python", Style::Windows),
        ("", Style::Windows),
    ];
    for (command, style) in cases {
        assert_eq!(Style::detect(command), style, "{command}");
    }
}

#[test]
fn a_profile_names_its_style() {
    for value in v7_core::drop_paths::VALUES {
        assert_eq!(Style::named(value).is_some(), value != "auto", "{value}");
    }
    assert_eq!(Style::named(" MSYS2 "), Some(Style::Msys));
    assert_eq!(Style::named("bash"), None);
}

#[test]
fn plain_paths_stay_unquoted() {
    let path = r"C:\Users\me\src\main.rs";
    assert_eq!(one(path, &Style::Cmd), path);
    assert_eq!(one(path, &Style::PowerShell), path);
    assert_eq!(one(path, &Style::Nushell), path);
    assert_eq!(one(path, &Style::Windows), path);
    assert_eq!(one(path, &Style::Wsl(None)), "/mnt/c/Users/me/src/main.rs");
    assert_eq!(
        one(path, &Style::Cygwin),
        "/cygdrive/c/Users/me/src/main.rs"
    );
    assert_eq!(one(path, &Style::Msys), "/c/Users/me/src/main.rs");
    assert_eq!(one(path, &Style::Mingw), "C:/Users/me/src/main.rs");
}

#[test]
fn drive_roots_and_long_paths() {
    assert_eq!(one(r"D:\", &Style::Wsl(None)), "/mnt/d/");
    assert_eq!(one(r"D:\", &Style::Msys), "/d/");
    assert_eq!(one(r"\\?\C:\x", &Style::Cygwin), "/cygdrive/c/x");
    assert_eq!(one(r"\\?\UNC\srv\share\a", &Style::Cmd), r"\\srv\share\a");
}

#[test]
fn unc_paths() {
    let unc = r"\\srv\share\a b";
    assert_eq!(one(unc, &Style::Cmd), r#""\\srv\share\a b""#);
    assert_eq!(one(unc, &Style::Cygwin), "'//srv/share/a b'");
    assert_eq!(one(unc, &Style::Msys), "'//srv/share/a b'");
    // WSL has no mount for a share: the Windows path, POSIX-quoted.
    assert_eq!(one(unc, &Style::Wsl(None)), r"'\\srv\share\a b'");
    let home = r"\\wsl$\Ubuntu\home\me\x.txt";
    assert_eq!(one(home, &Style::Wsl(None)), "/home/me/x.txt");
    assert_eq!(
        one(
            r"\\wsl.localhost\Ubuntu\home",
            &Style::Wsl(Some("ubuntu".into()))
        ),
        "/home"
    );
    assert_eq!(one(r"\\wsl$\Ubuntu", &Style::Wsl(None)), "/");
    assert_eq!(
        one(home, &Style::Wsl(Some("Debian".into()))),
        r"'\\wsl$\Ubuntu\home\me\x.txt'"
    );
}

/// Every character a Windows file name may hold that a shell treats
/// specially.
const HOSTILE: &str = r"C:\a b\x&y%PATH%'q'$(id)`id`;|<>^!(){}[]#~,=@‘’“”—é😀.txt";

#[test]
fn posix_quotes_hostile_names() {
    let quoted = one(HOSTILE, &Style::Msys);
    assert_eq!(
        quoted,
        r"'/c/a b/x&y%PATH%'\''q'\''$(id)`id`;|<>^!(){}[]#~,=@‘’“”—é😀.txt'"
    );
    // Removing the quoting gives the path back: single quotes are literal.
    assert_eq!(
        posix_unquote(&quoted),
        "/c/a b/x&y%PATH%'q'$(id)`id`;|<>^!(){}[]#~,=@‘’“”—é😀.txt"
    );
}

#[test]
fn powershell_doubles_every_single_quote() {
    let quoted = one(HOSTILE, &Style::PowerShell);
    assert_eq!(
        quoted,
        r"'C:\a b\x&y%PATH%''q''$(id)`id`;|<>^!(){}[]#~,=@‘‘’’“”—é😀.txt'"
    );
    // PowerShell reads a doubled quote character as one.
    let inner = quoted.get(1..quoted.len() - 1).unwrap_or_default();
    let mut read = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        let single = matches!(c, '\'' | '‘' | '’' | '‚' | '‛');
        if single {
            assert!(
                chars.next().is_some_and(|n| n == c),
                "lone quote in {quoted}"
            );
        }
        read.push(c);
    }
    assert_eq!(read, HOSTILE);
}

#[test]
fn nushell_picks_a_raw_quote() {
    assert_eq!(one(r"C:\a b", &Style::Nushell), r"'C:\a b'");
    assert_eq!(one(r"C:\Bob's", &Style::Nushell), r"`C:\Bob's`");
    assert_eq!(one(r"C:\a'b`c", &Style::Nushell), r#""C:\\a'b`c""#);
    assert_eq!(one(r"C:\$(x)", &Style::Nushell), r"'C:\$(x)'");
}

#[test]
fn cmd_keeps_percent_from_expanding() {
    assert_eq!(one(r"C:\a b\x&y", &Style::Cmd), r#""C:\a b\x&y""#);
    assert_eq!(
        one(r"C:\100%PATH%.txt", &Style::Cmd),
        r#""C:\100"^%"PATH"^%".txt""#
    );
    assert_eq!(one(r"C:\a%", &Style::Cmd), r#""C:\a"^%"""#);
    // A backslash before a closing quote is doubled for programs' parsers.
    assert_eq!(one(r"C:\a\%b", &Style::Cmd), r#""C:\a\\"^%"b""#);
    assert_eq!(one(r"\\srv\a b\", &Style::Windows), r#""\\srv\a b\\""#);
    // A program's command-line parser joins the pieces into one argument.
    assert_eq!(
        windows_argument(&one(r"C:\100%PATH%.txt", &Style::Cmd)),
        r"C:\100%PATH%.txt"
    );
    // Every name cmd could look up between two `%` starts with a quote.
    let quoted = one(r"C:\%a%%b%", &Style::Cmd);
    for name in quoted.split('%').skip(1) {
        assert!(name.starts_with('"'), "{quoted}");
    }
    // Outside the quotes there are only carets before `%`.
    let mut quoted_part = false;
    let mut chars = quoted.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            quoted_part = !quoted_part;
        } else if !quoted_part {
            assert_eq!(c, '^', "{quoted}");
            assert_eq!(chars.next(), Some('%'), "{quoted}");
        }
    }
}

#[test]
fn several_paths_join_with_spaces() {
    let paths = [r"C:\a".to_string(), r"C:\b c".into(), r"D:\".into()];
    assert_eq!(
        format(&paths, &Style::Cmd),
        Ok(r#"C:\a "C:\b c" D:\"#.into())
    );
    assert_eq!(
        format(&paths, &Style::Wsl(None)),
        Ok("/mnt/c/a '/mnt/c/b c' /mnt/d/".into())
    );
    assert_eq!(format(&[], &Style::Cmd), Ok(String::new()));
}

#[test]
fn refuses_what_it_cannot_quote() {
    let too_many: Vec<String> = (0..=v7_core::drop_paths::DROPPED_ITEMS_MAX)
        .map(|i| format!("C:\\{i}"))
        .collect();
    assert_eq!(format(&too_many, &Style::Cmd), Err(Refused::TooMany));
    for style in [
        Style::Cmd,
        Style::Wsl(None),
        Style::PowerShell,
        Style::Nushell,
    ] {
        assert_eq!(
            format(&["C:\\a\nrm -rf ~".into()], &style),
            Err(Refused::Unquotable)
        );
        assert_eq!(
            format(&["C:\\a\x1b[201~".into()], &style),
            Err(Refused::Unquotable)
        );
    }
    assert_eq!(
        format(&[r#"C:\a" & calc"#.into()], &Style::Cmd),
        Err(Refused::Unquotable)
    );
    assert_eq!(
        format(&[r#"C:\a" & calc"#.into()], &Style::Windows),
        Err(Refused::Unquotable)
    );
    assert_eq!(
        format(&[r#"C:\a" & calc"#.into()], &Style::PowerShell),
        Ok(r#"'C:\a" & calc'"#.into())
    );
}

/// The words of a POSIX shell's single-quoted text, joined.
fn posix_unquote(text: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => quoted = !quoted,
            '\\' if !quoted => out.extend(chars.next()),
            c => {
                assert!(
                    quoted || !" &;|<>$`()".contains(c),
                    "unquoted {c} in {text}"
                );
                out.push(c);
            }
        }
    }
    assert!(!quoted);
    out
}

/// One argument as `CommandLineToArgvW` reads it (no backslash-quote runs:
/// Windows paths have none before a quote here).
fn windows_argument(text: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            // cmd removes a caret outside quotes before the program runs.
            '^' if !quoted => out.extend(chars.next()),
            '\\' if chars.as_str().starts_with("\\\"") => {
                out.push('\\');
                chars.next();
            }
            c => {
                assert!(quoted || c != ' ');
                out.push(c);
            }
        }
    }
    out
}
