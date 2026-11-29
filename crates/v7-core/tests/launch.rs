use v7_core::launch::surface_arguments;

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
