//! Surgical UTF-8 config edits; unrelated lines retain their exact bytes.
extern crate alloc;
use alloc::string::String;
/// Replace all occurrences of a scalar key at its last position, or remove it.
/// Repeatable keys must be edited as a complete ordered list by the caller.
#[must_use]
pub fn edit(source: &str, key: &str, value: Option<&str>) -> Option<String> {
    edit_matching(source, key, None, value)
}
/// Edit one palette index or keybind trigger while retaining other entries.
#[must_use]
pub fn edit_matching(
    source: &str,
    key: &str,
    identity: Option<&str>,
    value: Option<&str>,
) -> Option<String> {
    edit_values(
        source,
        key,
        identity,
        value.map(|v| alloc::vec![v]).as_deref(),
    )
}
/// Replace a repeatable key as an ordered list at its final existing position.
#[must_use]
pub fn edit_list(source: &str, key: &str, values: &[&str]) -> Option<String> {
    edit_values(source, key, None, Some(values))
}
fn edit_values(
    source: &str,
    key: &str,
    identity: Option<&str>,
    values: Option<&[&str]>,
) -> Option<String> {
    if source.len() > crate::config::FILE_BYTES_MAX
        || key.is_empty()
        || key.contains(['=', '\r', '\n', '#'])
        || values.is_some_and(|values| values.iter().any(|v| v.contains(['\r', '\n', '\0'])))
    {
        return None;
    }
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let (bom, source) = source
        .strip_prefix('\u{feff}')
        .map_or(("", source), |s| ("\u{feff}", s));
    let matches = |line: &str| {
        let line = line.trim();
        let (name, value) = line.split_once('=').unwrap_or((line, "true"));
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        name.trim() == key
            && identity.is_none_or(|id| value.split_once('=').is_some_and(|(i, _)| i.trim() == id))
    };
    let last = source
        .split_inclusive('\n')
        .enumerate()
        .filter(|(_, l)| matches(l))
        .map(|(i, _)| i)
        .last();
    let mut result = String::from(bom);
    for (index, line) in source.split_inclusive('\n').enumerate() {
        if !matches(line) {
            result.push_str(line);
        } else if Some(index) == last
            && let Some(values) = values
        {
            for (i, value) in values.iter().enumerate() {
                result.push_str(key);
                result.push_str(" = ");
                result.push_str(value);
                if i + 1 < values.len() || line.ends_with('\n') {
                    result.push_str(newline);
                }
            }
        }
    }
    if last.is_none()
        && let Some(values) = values
    {
        if !source.is_empty() && !source.ends_with('\n') {
            result.push_str(newline);
        }
        for value in values {
            result.push_str(key);
            result.push_str(" = ");
            result.push_str(value);
            result.push_str(newline);
        }
    }
    (result.len() <= crate::config::FILE_BYTES_MAX).then_some(result)
}
