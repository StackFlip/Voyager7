use v7_core::{config::Config, config_template::text, settings_editor::Editor};

const PATH: &str = "C:\\Users\\Owner\\AppData\\Roaming\\Voyager7\\config";

#[test]
fn template_sets_nothing_and_names_its_path() {
    let template = text(PATH, false);
    let mut config = Config::default();
    config.file(PATH, template.as_bytes());
    assert!(config.entries.is_empty());
    assert!(config.diagnostics.is_empty(), "{:?}", config.diagnostics);
    assert!(template.contains(&format!("#   {PATH}\n")));
    for line in template.lines() {
        assert!(line.is_empty() || line.starts_with('#'), "{line}");
    }
    // Ghostty's pointers, adapted: Voyager7's CLI, Ghostty's docs, the README,
    // and Voyager7's reload and Settings keys.
    for needle in [
        "This is the configuration file for Voyager7.",
        "`voyager7 +show-config --default --docs`",
        "https://ghostty.org/docs/config",
        "https://voyager7.stackflip.dev/configuration.html",
        "Control + Shift + comma",
        "Control +\n# comma opens the Settings window",
        "# Config syntax crash course",
        "# resize-overlay-duration = 4s 200ms",
    ] {
        assert!(template.contains(needle), "{needle}");
    }
    assert!(template.ends_with('\n'));
}

#[test]
fn windows_template_uses_crlf_and_a_path_stays_one_line() {
    let template = text("C:\\odd\npath", true);
    assert!(template.contains("#   C:\\odd path\r\n"));
    assert!(!template.replace("\r\n", "").contains('\n'));
    assert!(!template.contains("\r\r"));
}

#[test]
fn settings_apply_without_a_file_starts_from_the_template() {
    let mut model = Editor::new(
        &Config::default(),
        vec![("font-size".into(), "12".into())],
        None,
    );
    model.template = Some(text(PATH, true));
    model.rows[0].stage("14".into());
    let rendered = model.render().unwrap();
    assert!(rendered.starts_with("# This is the configuration file for Voyager7.\r\n"));
    assert!(rendered.ends_with("font-size = 14\r\n") || rendered.ends_with("font-size = 14"));
    let mut config = Config::default();
    config.file(PATH, rendered.as_bytes());
    assert_eq!(config.entries, [("font-size".into(), "14".into())]);
}
