//! `+show-config` with `--changes-only` (its default), as in Ghostty.
use v7_core::{
    colors::{Colors, KEYS},
    settings_editor::{changed_entries, defaults_entries},
};
/// The entries `+show-config` builds: the defaults with `config` over them,
/// and the colours last.
fn shown(config: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut entries = defaults_entries();
    entries.retain(|(k, _)| !KEYS.contains(&k.as_str()));
    let mut colors = Colors::default();
    for (key, val) in config {
        if KEYS.contains(key) {
            colors.set(key, val);
        } else if let Some((_, current)) = entries.iter_mut().find(|(k, _)| k == key) {
            *current = String::from(*val);
        } else {
            entries.push((String::from(*key), String::from(*val)));
        }
    }
    entries.extend(colors.entries());
    changed_entries(entries)
}
#[test]
fn an_empty_configuration_shows_nothing() {
    assert_eq!(shown(&[]), Vec::new());
}
#[test]
fn a_changed_palette_entry_shows_the_whole_palette() {
    let changed = shown(&[("palette", "5=#123456")]);
    assert_eq!(changed.len(), 256);
    assert!(changed.iter().all(|(k, _)| k == "palette"));
    assert!(changed.contains(&("palette".into(), "5=#123456".into())));
}
#[test]
fn only_changed_keys_show() {
    assert_eq!(
        shown(&[("font-size", "14"), ("background", "#000000")]),
        vec![
            ("font-size".into(), "14".into()),
            ("background".into(), "#000000".into()),
        ]
    );
}
