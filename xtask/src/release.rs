//! `cargo xtask release-notes [tag]` for `.github/workflows/release.yml`:
//! prints the `CHANGELOG.md` section of the workspace version, the body of the
//! GitHub Release. With a tag, it first checks that the tag names that version
//! (`v1.0.0` for 1.0.0), so a release never ships under the wrong number.
use crate::TaskResult;
use std::fs;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG: &str = "CHANGELOG.md";

pub fn release_notes(tag: Option<&str>) -> TaskResult {
    if let Some(tag) = tag {
        release_notes_check_tag(tag, VERSION)?;
    }
    let changelog = fs::read_to_string(CHANGELOG)?;
    let notes = release_notes_section(&changelog, VERSION)
        .ok_or_else(|| format!("{CHANGELOG} has no notes under a `## [{VERSION}]` heading"))?;
    println!("{notes}");
    Ok(())
}

fn release_notes_check_tag(tag: &str, version: &str) -> TaskResult {
    if tag.strip_prefix('v') == Some(version) {
        Ok(())
    } else {
        Err(format!(
            "tag {tag} does not match the workspace version {version}: expected v{version}"
        )
        .into())
    }
}

/// The lines after `## [version]` up to the next `## ` heading, trimmed, without
/// link reference definitions (`[1.0.0]: https://...`), which belong to the
/// whole file. `None` when the heading is missing or the section is empty.
///
/// Wrapped lines are joined: a GitHub Release body shows every line break, so
/// each paragraph and bullet becomes one line. The changelog has no code blocks.
fn release_notes_section(changelog: &str, version: &str) -> Option<String> {
    let heading = format!("## [{version}]");
    let mut inside = false;
    let mut notes = String::new();
    let mut previous_blank = true;
    for line in changelog.lines() {
        if line.starts_with("## ") {
            if inside {
                break;
            }
            inside = line.starts_with(&heading);
        } else if inside && !release_notes_is_link_definition(line) {
            let text = line.trim();
            let starts_block = text.is_empty() || text.starts_with('#') || text.starts_with("- ");
            if !starts_block && !previous_blank {
                notes.push(' ');
            } else if !notes.is_empty() {
                notes.push('\n');
            }
            notes.push_str(text);
            previous_blank = text.is_empty() || text.starts_with('#');
        }
    }
    let notes = notes.trim();
    if notes.is_empty() {
        None
    } else {
        Some(notes.to_owned())
    }
}

fn release_notes_is_link_definition(line: &str) -> bool {
    line.starts_with('[') && line.contains("]: ")
}

#[cfg(test)]
mod tests {
    use super::{VERSION, release_notes_check_tag, release_notes_section};

    const SAMPLE: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n- Next.\n\n\
        ## [1.1.0] - 2027-01-01\n\n### Added\n\n- New.\n\n\
        ## [1.0.0] - 2026-11-30\n\nFirst.\n\n- One.\n\n\
        [Unreleased]: https://example.org/compare/v1.1.0...HEAD\n\
        [1.1.0]: https://example.org/v1.1.0\n";

    #[test]
    fn section_stops_at_the_next_heading() {
        assert_eq!(
            release_notes_section(SAMPLE, "1.1.0").as_deref(),
            Some("### Added\n\n- New.")
        );
    }

    #[test]
    fn wrapped_lines_join() {
        let changelog = "## [1.0.0]\n\nOne\ntwo.\n\n- Three\n  four.\n- Five.\n";
        assert_eq!(
            release_notes_section(changelog, "1.0.0").as_deref(),
            Some("One two.\n\n- Three four.\n- Five.")
        );
    }

    #[test]
    fn last_section_drops_link_definitions() {
        assert_eq!(
            release_notes_section(SAMPLE, "1.0.0").as_deref(),
            Some("First.\n\n- One.")
        );
    }

    #[test]
    fn missing_or_prefix_versions_have_no_section() {
        assert_eq!(release_notes_section(SAMPLE, "2.0.0"), None);
        assert_eq!(release_notes_section(SAMPLE, "1.0"), None);
        assert_eq!(release_notes_section("## [1.0.0]\n\n", "1.0.0"), None);
    }

    #[test]
    fn tag_must_name_the_version() {
        assert!(release_notes_check_tag("v1.0.0", "1.0.0").is_ok());
        assert!(release_notes_check_tag("1.0.0", "1.0.0").is_err());
        assert!(release_notes_check_tag("v1.0.1", "1.0.0").is_err());
        assert!(release_notes_check_tag("v1.0.0-rc1", "1.0.0").is_err());
    }

    /// The release workflow fails on a missing section; catch it in CI first.
    #[test]
    fn changelog_has_notes_for_the_workspace_version() -> Result<(), Box<dyn std::error::Error>> {
        let changelog =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../CHANGELOG.md"))?;
        let notes = release_notes_section(&changelog, VERSION).ok_or("no section")?;
        assert!(
            !notes.contains('\u{2014}'),
            "the changelog uses no em dashes"
        );
        Ok(())
    }
}
