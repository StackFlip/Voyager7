use v7_core::config::Config;
#[test]
fn deferred_includes_optional_repeatable_reset_and_diagnostics() {
    let mut config = Config::default();
    config.file("root/config", b"# comment\nbidi = off\nconfig-file = child\nconfig-file = ?absent\nbidi = implicit\nfont-family=A\nfont-family=B\nfont-family=\nunknown-x=y\n");
    config.includes(|path| match path {
        "root/child" => Ok(b"bidi=off\nconfig-file=child\n".to_vec()),
        _ => Err(2),
    });
    config.classify(&["bidi"]);
    assert_eq!(
        config.entries.last().unwrap(),
        &("bidi".into(), "off".into())
    );
    assert_eq!(
        config
            .entries
            .iter()
            .filter(|(k, _)| k == "font-family")
            .count(),
        3
    );
    assert!(config.diagnostics.iter().any(|d| d.contains("cycle")));
    assert!(!config.diagnostics.iter().any(|d| d.contains("absent")));
    assert_eq!(
        config
            .diagnostics
            .iter()
            .filter(|d| d.contains("font-family"))
            .count(),
        1
    );
    assert!(
        config
            .diagnostics
            .iter()
            .any(|d| d == "unknown-x: unknown key")
    );
}
#[test]
fn comments_are_whole_lines_and_quotes_preserve_hashes() {
    let mut c = Config::default();
    c.file(
        "config",
        b"  # comment\nforeground = #abcdef\ncommand = \"hello # world\"\n",
    );
    assert_eq!(c.entries[0].1, "#abcdef");
    assert_eq!(c.entries[1].1, "hello # world");
}
#[test]
fn cli_quoted_question_mark_path_is_required() {
    let mut c = Config::default();
    c.entry("config-file=\"?literal\"", "");
    c.includes(|path| {
        assert_eq!(path, "?literal");
        Err(2)
    });
    assert!(c.diagnostics.iter().any(|d| d.contains("cannot read")));
}
#[test]
fn includes_expand_the_platform_home() {
    let mut c = Config::default();
    c.home("C:\\Users\\sal");
    c.file("C:\\config", b"config-file=~/next\n");
    c.includes(|path| {
        assert_eq!(path, "C:\\Users\\sal/next");
        Ok(b"bidi=off\n".to_vec())
    });
    assert_eq!(c.entries.last().unwrap().1, "off");
}
