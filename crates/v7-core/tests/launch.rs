use v7_core::launch::{
    failure_lines, first_failure_text, parse_surface_id, surface_arguments, surface_id_text,
};

fn args(words: &[&str]) -> Vec<String> {
    core::iter::once("voyager7")
        .chain(words.iter().copied())
        .map(String::from)
        .collect()
}

#[test]
fn shell_travels_as_a_command() {
    assert_eq!(
        surface_arguments(&args(&["--shell", "nu.exe"])),
        ["--command=nu.exe"]
    );
}

#[test]
fn ghostty_e_travels_with_every_word_after_it() {
    assert_eq!(
        surface_arguments(&args(&["--font-size=12", "-e", "nu.exe", "--shell", "x"])),
        ["-e", "nu.exe", "--shell", "x"]
    );
}

#[test]
fn surface_options_pass_and_others_stay_local() {
    assert_eq!(
        surface_arguments(&args(&[
            "--title=T",
            "--font",
            "Consolas",
            "--working-directory=C:\\v7",
            "--command=cmd.exe /k"
        ])),
        [
            "--title=T",
            "--working-directory=C:\\v7",
            "--command=cmd.exe /k"
        ]
    );
}

#[test]
fn a_later_command_overrides_shell() {
    assert_eq!(
        surface_arguments(&args(&["--shell", "nu.exe", "--command=pwsh.exe"])),
        ["--command=nu.exe", "--command=pwsh.exe"]
    );
    assert!(surface_arguments(&args(&[])).is_empty());
    assert!(surface_arguments(&[]).is_empty());
}

#[test]
fn a_profile_travels_with_the_surface() {
    assert_eq!(
        surface_arguments(&args(&[
            "--class=X",
            "--v7-profile=Git Bash",
            "--v7-profiles=true"
        ])),
        ["--v7-profile=Git Bash"]
    );
}

#[test]
fn shell_integration_travels_with_the_surface() {
    assert_eq!(
        surface_arguments(&args(&[
            "--shell-integration=none",
            "--shell-integration-features=no-title"
        ])),
        ["--shell-integration=none"]
    );
}

#[test]
fn surface_ids_round_trip_as_ghostty_writes_them() {
    assert_eq!(surface_id_text(0xab), "0x00000000000000ab");
    assert_eq!(parse_surface_id(&surface_id_text(u64::MAX)), Some(u64::MAX));
    assert_eq!(parse_surface_id("42"), Some(42));
    assert_eq!(parse_surface_id("0x2A"), Some(42));
    assert_eq!(parse_surface_id("0o52"), Some(42));
    assert_eq!(parse_surface_id("0b101010"), Some(42));
    assert_eq!(parse_surface_id("1_000"), Some(1000));
    assert_eq!(parse_surface_id("0"), Some(0));
    for bad in [
        "",
        "0x",
        "-1",
        "x",
        "1__0",
        "_1",
        "1_",
        "0x1g",
        "18446744073709551616",
    ] {
        assert_eq!(parse_surface_id(bad), None, "{bad}");
    }
}

#[test]
fn a_failed_launch_names_its_program_and_folder() {
    assert_eq!(
        failure_lines(Some("no-such-program.exe"), Some("C:\\gone")),
        "Program: no-such-program.exe\nFolder: C:\\gone"
    );
    assert_eq!(failure_lines(None, Some("C:\\gone")), "Folder: C:\\gone");
    assert_eq!(failure_lines(Some("nu.exe"), None), "Program: nu.exe");
    assert_eq!(failure_lines(Some(""), Some("")), "");
}

#[test]
fn a_first_window_that_cannot_start_says_why() {
    assert_eq!(
        first_failure_text(Some("pwsh"), Some("C:\\gone")),
        "Voyager7: the terminal's program could not be started.\nProgram: pwsh\n\
Folder: C:\\gone\nCheck the command or folder given on the command line or in the config \
file.\n"
    );
    // The configured default shell has no program line.
    assert_eq!(
        first_failure_text(None, None),
        "Voyager7: the terminal's program could not be started.\n\
Check the command or folder given on the command line or in the config file.\n"
    );
}
