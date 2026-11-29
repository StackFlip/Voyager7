//! Ghostty's `env` (`Config.zig`, `RepeatableStringMap`): extra environment
//! variables for the commands a terminal surface starts. `env = KEY=VALUE`
//! sets one, `env = KEY=` removes it from the map again, and `env =` empties
//! the map. Windows names are case-insensitive, so `Path` and `PATH` are one
//! entry.
extern crate alloc;
use alloc::{string::String, vec::Vec};

/// The key.
pub const KEY: &str = "env";
/// At most this many variables; more are rejected.
pub const ENTRIES_MAX: usize = 256;
/// Windows' limit on one variable's value (`SetEnvironmentVariable`).
pub const VALUE_CHARS_MAX: usize = 32_767;

/// The variables, in the order first set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Env {
    pub entries: Vec<(String, String)>,
}
impl Env {
    /// Apply one `env` value; false when it is not `KEY=VALUE` or a cap is hit.
    pub fn set(&mut self, value: &str) -> bool {
        if value.is_empty() {
            self.entries.clear();
            return true;
        }
        let Some((name, text)) = value.split_once('=') else {
            return false;
        };
        if !name_valid(name) || text.chars().count() > VALUE_CHARS_MAX || text.contains('\0') {
            return false;
        }
        let existing = self
            .entries
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name));
        match (existing, text.is_empty()) {
            (Some(index), true) => {
                self.entries.remove(index);
            }
            (Some(index), false) => {
                if let Some(entry) = self.entries.get_mut(index) {
                    entry.1 = text.into();
                }
            }
            (None, true) => {}
            (None, false) => {
                if self.entries.len() >= ENTRIES_MAX {
                    return false;
                }
                self.entries.push((name.into(), text.into()));
            }
        }
        true
    }
    /// The value set for `name`, if any.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}
/// What refreshing the environment from Windows' settings changes
/// (`WM_SETTINGCHANGE` "Environment", as Windows Terminal and `ConEmu` do):
/// every variable of the `fresh` user environment whose `current` value
/// differs, and every name that left the registry (`removed`) and is not in
/// `fresh`, deleted. Other variables, such as those Voyager7 was started
/// with, stay.
#[must_use]
pub fn refresh_plan(
    fresh: &[(String, String)],
    current: impl Fn(&str) -> Option<String>,
    removed: &[String],
) -> Vec<(String, Option<String>)> {
    let mut plan = Vec::new();
    for (name, value) in fresh.iter().take(FRESH_MAX) {
        if !name_valid(name) {
            continue;
        }
        if current(name).as_deref() != Some(value.as_str()) {
            plan.push((name.clone(), Some(value.clone())));
        }
    }
    for name in removed.iter().take(FRESH_MAX) {
        let kept = fresh.iter().any(|(n, _)| n.eq_ignore_ascii_case(name));
        if !kept && name_valid(name) && current(name).is_some() {
            plan.push((name.clone(), None));
        }
    }
    plan
}
/// The names in `before` that are not in `after`, ignoring case.
#[must_use]
pub fn removed_names(before: &[String], after: &[String]) -> Vec<String> {
    before
        .iter()
        .filter(|name| !after.iter().any(|a| a.eq_ignore_ascii_case(name)))
        .cloned()
        .collect()
}
/// At most this many variables are read from one refreshed environment.
pub const FRESH_MAX: usize = 4096;
/// A name Windows accepts: not empty, no `=` and no NUL.
fn name_valid(name: &str) -> bool {
    !name.is_empty() && !name.contains(['=', '\0']) && name.len() <= 255
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(values: &[&str]) -> Env {
        let mut env = Env::default();
        for value in values {
            assert!(env.set(value), "{value}");
        }
        env
    }

    #[test]
    fn ghostty_s_examples() {
        assert_eq!(
            env(&["foo=bar", "bar=baz"]).entries,
            [("foo".into(), "bar".into()), ("bar".into(), "baz".into())]
        );
        assert!(env(&["foo=bar", "bar=baz", ""]).entries.is_empty());
        assert!(env(&["foo=bar", "foo="]).entries.is_empty());
        assert_eq!(env(&["foo=bar", "foo=baz"]).get("foo"), Some("baz"));
    }

    #[test]
    fn values_keep_their_equals_signs() {
        assert_eq!(env(&["OPTS=a=b"]).get("OPTS"), Some("a=b"));
    }

    #[test]
    fn names_match_without_case_as_windows_does() {
        let env = env(&["Path=C:\\a", "PATH=C:\\b"]);
        assert_eq!(env.entries, [("Path".into(), "C:\\b".into())]);
        assert_eq!(env.get("path"), Some("C:\\b"));
    }

    #[test]
    fn removing_an_unset_name_is_fine() {
        assert!(env(&["nothing="]).entries.is_empty());
    }

    #[test]
    fn malformed_values_are_rejected() {
        let mut env = Env::default();
        for bad in ["foo", "=bar", "a\0b=c", "a=b\0"] {
            assert!(!env.set(bad), "{bad:?}");
        }
        assert!(env.entries.is_empty());
    }

    #[test]
    fn a_refresh_sets_what_changed_and_drops_what_left() {
        let fresh = [
            ("Path".into(), "C:\\Windows;C:\\New".into()),
            ("SAME".into(), "1".into()),
            ("NEWVAR".into(), "x".into()),
        ];
        let current = |name: &str| match name.to_ascii_uppercase().as_str() {
            "PATH" => Some(String::from("C:\\Windows")),
            "SAME" => Some(String::from("1")),
            "GONE" => Some(String::from("old")),
            "TERM_PROGRAM" => Some(String::from("Voyager7")),
            _ => None,
        };
        let removed = removed_names(
            &[
                "Path".into(),
                "GONE".into(),
                "SAME".into(),
                "NEVERSET".into(),
            ],
            &["PATH".into(), "SAME".into(), "NEWVAR".into()],
        );
        assert_eq!(removed, ["GONE", "NEVERSET"]);
        let plan = refresh_plan(&fresh, current, &removed);
        assert_eq!(
            plan,
            [
                ("Path".into(), Some("C:\\Windows;C:\\New".into())),
                ("NEWVAR".into(), Some("x".into())),
                ("GONE".into(), None),
            ]
        );
    }

    #[test]
    fn a_refresh_ignores_names_windows_cannot_set() {
        let fresh = [("=C:".into(), "C:\\".into()), (String::new(), "x".into())];
        assert!(refresh_plan(&fresh, |_| None, &[]).is_empty());
    }

    #[test]
    fn the_map_is_bounded() {
        let mut env = Env::default();
        for i in 0..ENTRIES_MAX {
            assert!(env.set(&alloc::format!("V{i}=1")));
        }
        assert!(!env.set("ONE_MORE=1"));
        // Changing or removing an existing name still works at the cap.
        assert!(env.set("V0=2"));
        assert!(env.set("V1="));
        assert!(env.set("ONE_MORE=1"));
    }
}
