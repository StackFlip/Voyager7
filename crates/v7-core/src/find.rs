//! Find bar text that does not depend on Win32, tested on any host.
extern crate alloc;
use alloc::string::String;

/// Ghostty's match count label: "0/0" without matches, else the selected
/// match's number (0 before the first navigation) over the total.
#[must_use]
pub fn count_label(total: Option<usize>, selected: Option<usize>) -> String {
    match total {
        Some(total) if total > 0 => {
            alloc::format!("{}/{total}", selected.map_or(0, |index| index + 1))
        }
        _ => String::from("0/0"),
    }
}

#[cfg(test)]
mod tests {
    use super::count_label;
    #[test]
    fn label_follows_ghostty_gtk() {
        assert_eq!(count_label(None, None), "0/0");
        assert_eq!(count_label(Some(0), Some(3)), "0/0");
        assert_eq!(count_label(Some(12), None), "0/12");
        assert_eq!(count_label(Some(12), Some(0)), "1/12");
        assert_eq!(count_label(Some(12), Some(11)), "12/12");
    }
}
