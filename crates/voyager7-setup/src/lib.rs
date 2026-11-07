#![no_std]
#![forbid(unsafe_code)]
/// Windows installation paths stay below `MAX_PATH`, including managed filenames.
const DESTINATION_BYTES_MAX: usize = 220;
/// Accept an absolute drive path with a real folder below the drive root.
#[must_use]
pub fn destination_valid(path: &str) -> bool {
    if path.len() > DESTINATION_BYTES_MAX
        || !path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        || path.as_bytes().get(1..3) != Some(b":\\")
        || path.contains([
            '\0', '"', '%', '&', '|', '<', '>', '^', '\n', '\r', '/', '*', '?',
        ])
    {
        return false;
    }
    let Some(rest) = path.get(3..) else {
        return false;
    };
    let mut folder = false;
    for component in rest.split('\\') {
        if component.is_empty() {
            continue;
        }
        if component.ends_with([' ', '.']) || component.contains(':') {
            return false;
        }
        folder = true;
    }
    folder
}
/// Compare registry locations without treating a trailing separator or case as a move.
#[must_use]
pub fn same_directory(left: &str, right: &str) -> bool {
    !left.is_empty()
        && !right.is_empty()
        && left
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(right.trim_end_matches('\\'))
}
/// Uninstall targets the running image's folder; install and cleanup accept /D=.
#[must_use]
pub fn operation_directory<'a>(
    own: &'a str,
    previous: &'a str,
    override_path: Option<&'a str>,
) -> &'a str {
    if own
        .rsplit_once('\\')
        .is_some_and(|(_, name)| name.eq_ignore_ascii_case("uninstall.exe"))
    {
        own.rsplit_once('\\').map_or("", |(directory, _)| directory)
    } else {
        override_path.unwrap_or(previous)
    }
}
/// Split an appended setup image after checking its bounded trailer.
/// # Errors
/// Returns `ERROR_INVALID_DATA` for missing or out-of-bounds payloads.
pub fn payload(bytes: &[u8]) -> Result<(&[u8], &[u8]), u32> {
    let footer = bytes.len().checked_sub(16).ok_or(13_u32)?;
    if bytes.get(footer + 8..) != Some(b"V7PKG001") {
        return Err(13);
    }
    let length = u64::from_le_bytes(
        bytes
            .get(footer..footer + 8)
            .ok_or(13_u32)?
            .try_into()
            .map_err(|_| 13_u32)?,
    );
    let start = footer
        .checked_sub(usize::try_from(length).map_err(|_| 13_u32)?)
        .ok_or(13_u32)?;
    Ok((
        bytes.get(..start).ok_or(13_u32)?,
        bytes.get(start..footer).ok_or(13_u32)?,
    ))
}
/// Visit a maximum of 64 validated archive records.
/// # Errors
/// Rejects truncated data, unsafe paths, unknown categories and excess records.
pub fn records(
    data: &[u8],
    mut visit: impl FnMut(&str, u8, &[u8]) -> Result<(), u32>,
) -> Result<(), u32> {
    let mut remaining = data;
    for _ in 0..64 {
        if remaining.is_empty() {
            return Ok(());
        }
        let header = remaining.get(..7).ok_or(13_u32)?;
        let length = usize::from(u16::from_le_bytes(
            header
                .get(..2)
                .ok_or(13_u32)?
                .try_into()
                .map_err(|_| 13_u32)?,
        ));
        let size = u32::from_le_bytes(
            header
                .get(2..6)
                .ok_or(13_u32)?
                .try_into()
                .map_err(|_| 13_u32)?,
        ) as usize;
        let category = *header.get(6).ok_or(13_u32)?;
        let name = core::str::from_utf8(remaining.get(7..7 + length).ok_or(13_u32)?)
            .map_err(|_| 13_u32)?;
        if name.is_empty()
            || name.contains("..")
            || name.contains([':', '/', '\0'])
            || name.starts_with('\\')
            || category > 3
        {
            return Err(13);
        }
        let end = 7 + length + size;
        visit(
            name,
            category,
            remaining.get(7 + length..end).ok_or(13_u32)?,
        )?;
        remaining = remaining.get(end..).ok_or(13_u32)?;
    }
    if remaining.is_empty() {
        Ok(())
    } else {
        Err(13)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::{payload, records};
    use std::vec::Vec;
    #[test]
    fn uninstall_targets_own_folder_even_with_missing_or_other_registration() {
        for registered in ["", r"C:\default", r"D:\scratch"] {
            assert_eq!(
                super::operation_directory(
                    r"D:\scratch\UNINSTALL.EXE",
                    registered,
                    Some(r"C:\redirect")
                ),
                r"D:\scratch"
            );
        }
        assert_eq!(
            super::operation_directory(r"C:\temp\cleanup.exe", "", Some(r"D:\scratch")),
            r"D:\scratch"
        );
    }
    #[test]
    fn integration_removal_requires_matching_registration() {
        for (registered, expected) in [
            ("", false),
            (r"C:\other", false),
            (r"d:\SCRATCH\", true),
            (r"D:\scratch", true),
        ] {
            assert_eq!(super::same_directory(registered, r"D:\scratch"), expected);
        }
        assert!(!super::same_directory("", ""));
    }
    #[test]
    fn destinations_reject_roots_and_path_aliases() {
        for path in [
            r"C:\",
            r"C:\\",
            r"C:\a\..",
            r"C:\a\.",
            r"C:\a\b. ",
            r"C:\a:stream",
            r"C:\a%",
            r"\\host\share",
            r"C:relative",
        ] {
            assert!(!super::destination_valid(path));
        }
        for path in [r"C:\v", r"C:\v\", r"C:\Program Files\Voyager7", r"C:\a\\b"] {
            assert!(super::destination_valid(path));
        }
        assert!(!super::destination_valid(&std::format!(
            "C:\\{}",
            "a".repeat(220)
        )));
    }
    #[test]
    fn trailer_cannot_reference_outside_image() {
        assert!(payload(b"short").is_err());
        let mut image = Vec::from(u64::MAX.to_le_bytes());
        image.extend(b"V7PKG001");
        assert!(payload(&image).is_err());
        let mut image = Vec::from(b"stubpayload");
        image.extend(7_u64.to_le_bytes());
        image.extend(b"V7PKG001");
        assert_eq!(
            payload(&image),
            Ok((b"stub".as_slice(), b"payload".as_slice()))
        );
    }
    fn record(name: &str) -> Vec<u8> {
        let mut result = Vec::from(u16::try_from(name.len()).unwrap_or(0).to_le_bytes());
        result.extend(0_u32.to_le_bytes());
        result.push(0);
        result.extend(name.as_bytes());
        result
    }
    #[test]
    fn paths_and_record_count_are_bounded() {
        for name in [r"..\x", r"C:\x", r"\x", "x/y", ""] {
            assert!(records(&record(name), |_, _, _| Ok(())).is_err());
        }
        assert!(records(&record(r"fonts\x.ttf"), |_, _, _| Ok(())).is_ok());
        assert!(records(&record("x").repeat(65), |_, _, _| Ok(())).is_err());
    }
    #[test]
    fn every_truncation_is_rejected() {
        let record = record("voyager7.exe");
        for length in 1..record.len() {
            assert!(records(record.get(..length).unwrap_or(&[]), |_, _, _| Ok(())).is_err());
        }
    }
}
