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
fn read_u16(image: &[u8], at: usize) -> Result<usize, u32> {
    let bytes = image
        .get(at..at.checked_add(2).ok_or(13_u32)?)
        .ok_or(13_u32)?;
    Ok(usize::from(u16::from_le_bytes(
        bytes.try_into().map_err(|_| 13_u32)?,
    )))
}
fn read_u32(image: &[u8], at: usize) -> Result<u32, u32> {
    let bytes = image
        .get(at..at.checked_add(4).ok_or(13_u32)?)
        .ok_or(13_u32)?;
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| 13_u32)?))
}
/// File offset of the PE resource directory: the section holding data directory 2.
fn resource_root(image: &[u8]) -> Result<usize, u32> {
    let header = read_u32(image, 0x3c)? as usize;
    if image.get(header..header + 4) != Some(b"PE\0\0") {
        return Err(13);
    }
    let sections = read_u16(image, header + 6)?;
    let optional = header + 24;
    let directories = match read_u16(image, optional)? {
        0x10b => optional + 96,
        0x20b => optional + 112,
        _ => return Err(13),
    };
    let rva = read_u32(image, directories + 2 * 8)?;
    let table = optional + read_u16(image, header + 20)?;
    for index in 0..sections {
        let section = table + index * 40;
        let size = read_u32(image, section + 8)?.max(read_u32(image, section + 16)?);
        let start = read_u32(image, section + 12)?;
        if rva >= start && rva - start < size {
            let raw = read_u32(image, section + 20)? as usize;
            return Ok(raw + (rva - start) as usize);
        }
    }
    Err(13)
}
/// The file offsets of the `OffsetToData` fields of a resource directory's ID entries.
fn id_entry(image: &[u8], directory: usize, id: u32) -> Result<usize, u32> {
    let named = read_u16(image, directory + 12)?;
    let ids = read_u16(image, directory + 14)?;
    (named..named + ids)
        .map(|index| directory + 16 + index * 8)
        .find(|&entry| read_u32(image, entry) == Ok(id))
        .map(|entry| entry + 4)
        .ok_or(13)
}
/// Swap resource icon groups 1 and 2 of a PE image in place.
///
/// The setup stub carries the install icon as group 1 (Explorer shows a file's
/// first icon group) and the remove icon as group 2. The `uninstall.exe` that
/// setup writes is the same stub with these two directory entries swapped, so its
/// file icon, Start Menu shortcut and window all show the remove badge. Entries
/// stay sorted by ID and the image keeps its size; nothing changes on error.
/// # Errors
/// Returns `ERROR_INVALID_DATA` if the image has no icon groups 1 and 2.
pub fn swap_icon_groups(image: &mut [u8]) -> Result<(), u32> {
    const RT_GROUP_ICON: u32 = 14;
    const SUBDIRECTORY: u32 = 0x8000_0000;
    let root = resource_root(image)?;
    let group = read_u32(image, id_entry(image, root, RT_GROUP_ICON)?)?;
    if group & SUBDIRECTORY == 0 {
        return Err(13);
    }
    let groups = root + (group & !SUBDIRECTORY) as usize;
    let (first, second) = (id_entry(image, groups, 1)?, id_entry(image, groups, 2)?);
    let (a, b) = (read_u32(image, first)?, read_u32(image, second)?);
    image
        .get_mut(first..first + 4)
        .ok_or(13_u32)?
        .copy_from_slice(&b.to_le_bytes());
    image
        .get_mut(second..second + 4)
        .ok_or(13_u32)?
        .copy_from_slice(&a.to_le_bytes());
    Ok(())
}
/// The names one setup build owns: its uninstall registration, Start menu
/// folder and default install folder under Program Files or
/// `%LOCALAPPDATA%\\Programs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Product {
    pub folder: &'static str,
    pub key: &'static str,
}
/// A test build (`VOYAGER7_SETUP_TEST_ID` set at build time) owns separate
/// names, so running one by hand can never install into the real product's
/// folder or register over it.
#[must_use]
pub const fn product(test_build: bool) -> Product {
    if test_build {
        Product {
            folder: "Voyager7-Acceptance",
            key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7-Acceptance",
        }
    } else {
        Product {
            folder: "Voyager7",
            key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7",
        }
    }
}
/// Install choices, in the order the registry `Choices` value stores them:
/// terminal font, emoji font, Start menu shortcut, PATH, modern console host,
/// the Nerd Font symbols font and the nostalgia pixel font.
pub const CHOICES: usize = 7;
/// The choice slot of the optional Nerd Font symbols font (Symbols Nerd Font,
/// which replaced Cascadia Mono NF). It starts checked
/// like the others; `/nonerdfont` opts out.
pub const NERD_FONT: usize = 5;
/// The choice slot of the optional ANAKRON pixel font (`v7-nostalgia`). It
/// starts checked; `/noanakron` opts out and `/anakron` opts back in.
pub const NOSTALGIA_FONT: usize = 6;
/// Payload categories: 0 core, 1 terminal font, 2 emoji font, 3 modern
/// console host, 4 Nerd Font symbols, 5 nostalgia pixel font (ANAKRON).
pub const CATEGORIES: usize = 6;
const DEFAULT_CHOICES: [bool; CHOICES] = [true; CHOICES];
/// Per-choice command-line opt-outs, in choice order.
const OPT_OUTS: [&str; CHOICES] = [
    "/nofonts",
    "/noemoji",
    "/noshortcut",
    "/nopath",
    "/noconpty",
    "/nonerdfont",
    "/noanakron",
];
/// Command-line opt-ins for the optional font components, and their slots.
const OPT_INS: [(&str, usize); 2] = [("/nerdfont", NERD_FONT), ("/anakron", NOSTALGIA_FONT)];
/// Whether `argument` is one of setup's plain switches (not `/D=`,
/// `/choices=` or `/waitpid=`, which carry values).
#[must_use]
pub fn known_flag(argument: &str) -> bool {
    matches!(argument, "/ALLUSERS" | "/CURRENTUSER" | "/S" | "/settings")
        || OPT_OUTS.contains(&argument)
        || OPT_INS.iter().any(|(name, _)| *name == argument)
}
/// The choice that selects an optional payload category; the core has none.
#[must_use]
pub const fn category_choice(category: u8) -> Option<usize> {
    match category {
        1 => Some(0),
        2 => Some(1),
        3 => Some(4),
        4 => Some(NERD_FONT),
        5 => Some(NOSTALGIA_FONT),
        _ => None,
    }
}
/// Whether a record of this category is installed under these choices.
#[must_use]
pub fn installs(category: u8, choices: &[bool; CHOICES]) -> bool {
    category_choice(category).is_none_or(|choice| choices.get(choice).copied().unwrap_or(false))
}
/// Choices from the saved registry value, then opt-out and opt-in flags, then
/// an explicit `/choices=` digit string. A slot missing from an older, shorter
/// saved value keeps its default, so upgrading a five- or six-choice install
/// adds the newer optional fonts; a saved `0` in a slot keeps it off.
#[must_use]
pub fn choices<S: AsRef<str>>(saved: &str, args: &[S]) -> [bool; CHOICES] {
    let flag = |name: &str| args.iter().any(|a| a.as_ref() == name);
    let mut result = DEFAULT_CHOICES;
    for (index, choice) in result.iter_mut().enumerate() {
        if let Some(byte) = saved.as_bytes().get(index) {
            *choice = *byte != b'0';
        }
        if OPT_OUTS.get(index).is_some_and(|name| flag(name)) {
            *choice = false;
        }
    }
    for (name, slot) in OPT_INS {
        if flag(name)
            && let Some(choice) = result.get_mut(slot)
        {
            *choice = true;
        }
    }
    if let Some(digits) = args
        .iter()
        .find_map(|a| a.as_ref().strip_prefix("/choices="))
    {
        for (choice, digit) in result.iter_mut().zip(digits.bytes()) {
            *choice = digit == b'1';
        }
    }
    result
}
/// Installed bytes per payload category: the core files plus `stub` (the
/// uninstaller), then each optional category.
/// # Errors
/// Returns `ERROR_INVALID_DATA` for a malformed payload.
pub fn component_sizes(stub: usize, data: &[u8]) -> Result<[usize; CATEGORIES], u32> {
    let mut sizes = [0; CATEGORIES];
    if let Some(core) = sizes.first_mut() {
        *core = stub;
    }
    records(data, |_, category, content| {
        if let Some(size) = sizes.get_mut(usize::from(category)) {
            *size += content.len();
        }
        Ok(())
    })?;
    Ok(sizes)
}
/// Space an install with these choices needs.
#[must_use]
pub fn required(sizes: &[usize; CATEGORIES], choices: &[bool; CHOICES]) -> usize {
    (0_u8..)
        .zip(sizes)
        .filter(|(category, _)| installs(*category, choices))
        .map(|(_, size)| size)
        .sum()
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
            || usize::from(category) >= CATEGORIES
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
    use super::{
        CATEGORIES, CHOICES, NERD_FONT, NOSTALGIA_FONT, category_choice, choices, component_sizes,
        payload, product, records, required, swap_icon_groups,
    };
    use std::vec::Vec;
    /// A minimal PE32+ image: one section holding a resource tree with icon
    /// groups 1 and 2 (and one named entry, which must be skipped).
    fn image() -> Vec<u8> {
        let mut image = std::vec![0_u8; 0x400];
        image[0x3c] = 0x80;
        image[0x80..0x84].copy_from_slice(b"PE\0\0");
        image[0x86] = 1; // one section
        image[0x94] = 240; // SizeOfOptionalHeader
        image[0x98..0x9a].copy_from_slice(&0x20b_u16.to_le_bytes());
        // Data directory 2 (resources): RVA 0x1000.
        let directory = 0x98 + 112 + 16;
        image[directory..directory + 4].copy_from_slice(&0x1000_u32.to_le_bytes());
        let section = 0x98 + 240;
        image[section + 8..section + 12].copy_from_slice(&0x100_u32.to_le_bytes());
        image[section + 12..section + 16].copy_from_slice(&0x1000_u32.to_le_bytes());
        image[section + 16..section + 20].copy_from_slice(&0x100_u32.to_le_bytes());
        image[section + 20..section + 24].copy_from_slice(&0x200_u32.to_le_bytes());
        let put = |image: &mut Vec<u8>, at: usize, value: u32| {
            image[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        // Root (file 0x200): one named entry, then type IDs 3 and 14.
        image[0x20c] = 1;
        image[0x20e] = 2;
        put(&mut image, 0x210, 0x8000_0000 | 0x80);
        put(&mut image, 0x214, 0x8000_0000 | 0x40);
        put(&mut image, 0x218, 3);
        put(&mut image, 0x21c, 0x8000_0000 | 0x40);
        put(&mut image, 0x220, 14);
        put(&mut image, 0x224, 0x8000_0000 | 0x30);
        // RT_GROUP_ICON directory (file 0x230): IDs 1 and 2.
        image[0x23e] = 2;
        put(&mut image, 0x240, 1);
        put(&mut image, 0x244, 0x8000_0000 | 0x60);
        put(&mut image, 0x248, 2);
        put(&mut image, 0x24c, 0x8000_0000 | 0x70);
        image
    }
    #[test]
    fn icon_groups_swap_in_place() {
        let mut swapped = image();
        assert_eq!(swap_icon_groups(&mut swapped), Ok(()));
        assert_eq!(swapped[0x244..0x248], (0x8000_0070_u32).to_le_bytes());
        assert_eq!(swapped[0x24c..0x250], (0x8000_0060_u32).to_le_bytes());
        assert_eq!(swap_icon_groups(&mut swapped), Ok(()));
        assert_eq!(swapped, image());
    }
    #[test]
    fn icon_swap_rejects_images_without_both_groups() {
        let mut missing = image();
        missing[0x248] = 7;
        let before = missing.clone();
        assert_eq!(swap_icon_groups(&mut missing), Err(13));
        assert_eq!(missing, before);
        let mut truncated = image();
        truncated.truncate(0x240);
        assert_eq!(swap_icon_groups(&mut truncated), Err(13));
        assert_eq!(swap_icon_groups(&mut [0_u8; 64]), Err(13));
    }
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

    fn sized(category: u8, size: usize) -> Vec<u8> {
        let name = std::format!("f{category}");
        let mut result = Vec::from(u16::try_from(name.len()).unwrap_or(0).to_le_bytes());
        result.extend(u32::try_from(size).unwrap_or(0).to_le_bytes());
        result.push(category);
        result.extend(name.as_bytes());
        result.extend(std::vec![0_u8; size]);
        result
    }
    #[test]
    fn nostalgia_font_is_category_five_and_six_is_rejected() {
        for category in [4, 5] {
            assert!(
                records(&sized(category, 3), |_, seen, _| {
                    assert_eq!(seen, category);
                    Ok(())
                })
                .is_ok()
            );
        }
        assert_eq!(CATEGORIES, 6);
        assert!(records(&sized(6, 3), |_, _, _| Ok(())).is_err());
    }
    #[test]
    fn categories_map_to_their_choices() {
        assert_eq!(category_choice(0), None);
        assert_eq!(category_choice(1), Some(0));
        assert_eq!(category_choice(2), Some(1));
        assert_eq!(category_choice(3), Some(4));
        assert_eq!(category_choice(4), Some(NERD_FONT));
        assert_eq!(category_choice(5), Some(NOSTALGIA_FONT));
        assert_eq!(category_choice(6), None);
        assert_eq!((NERD_FONT, NOSTALGIA_FONT), (5, 6));
        assert_eq!(NOSTALGIA_FONT, CHOICES - 1);
    }
    #[test]
    fn every_choice_including_both_optional_fonts_is_checked_by_default() {
        let none: [&str; 0] = [];
        assert_eq!(choices("", &none), [true; CHOICES]);
        // A 0.x install saved five choices: both new slots take their default.
        assert_eq!(choices("11111", &none), [true; CHOICES]);
        assert_eq!(
            choices("01010", &none),
            [false, true, false, true, false, true, true]
        );
        // A six-choice install (before ANAKRON became a file) gains it, and
        // keeps its saved Nerd Font opt-out.
        assert_eq!(
            choices("111110", &none),
            [true, true, true, true, true, false, true]
        );
        assert_eq!(
            choices("010101", &none),
            [false, true, false, true, false, true, true]
        );
        // A saved ANAKRON opt-out is retained on upgrade.
        assert_eq!(
            choices("1111110", &none),
            [true, true, true, true, true, true, false]
        );
    }
    #[test]
    fn flags_and_explicit_choices_override_saved() {
        assert_eq!(
            choices("", &["setup.exe", "/nonerdfont", "/noemoji"]),
            [true, false, true, true, true, false, true]
        );
        assert_eq!(
            choices("111110", &["setup.exe", "/nerdfont"]),
            [true; CHOICES]
        );
        assert_eq!(
            choices("111111", &["setup.exe", "/nonerdfont"]),
            [true, true, true, true, true, false, true]
        );
        assert_eq!(
            choices("111111", &["setup.exe", "/choices=10101"]),
            [true, false, true, false, true, true, true]
        );
        assert_eq!(
            choices("", &["setup.exe", "/choices=000001"]),
            [false, false, false, false, false, true, true]
        );
        assert_eq!(
            choices("", &["setup.exe", "/choices=0000000"]),
            [false; CHOICES]
        );
    }
    #[test]
    fn anakron_switches_opt_out_and_back_in() {
        assert_eq!(
            choices("", &["setup.exe", "/noanakron"]),
            [true, true, true, true, true, true, false]
        );
        assert_eq!(
            choices("1111110", &["setup.exe", "/anakron"]),
            [true; CHOICES]
        );
        assert_eq!(
            choices("1111111", &["setup.exe", "/noanakron", "/nonerdfont"]),
            [true, true, true, true, true, false, false]
        );
        // Opting out of the terminal font leaves the nostalgia font alone.
        assert_eq!(
            choices("", &["setup.exe", "/nofonts"]),
            [false, true, true, true, true, true, true]
        );
    }
    #[test]
    fn flags_are_recognised_by_the_argument_check() {
        for flag in [
            "/nerdfont",
            "/nonerdfont",
            "/anakron",
            "/noanakron",
            "/nofonts",
        ] {
            assert!(super::known_flag(flag), "{flag}");
        }
        assert!(!super::known_flag("/nonostalgia"));
    }
    #[test]
    fn sizes_sum_per_category_and_total_follows_choices() {
        let mut data = sized(0, 10);
        for (category, size) in [(1, 20), (2, 30), (3, 40), (4, 50), (5, 60), (1, 5)] {
            data.extend(sized(category, size));
        }
        let sizes = component_sizes(100, &data).unwrap_or([0; CATEGORIES]);
        assert_eq!(sizes, [110, 25, 30, 40, 50, 60]);
        assert_eq!(required(&sizes, &[false; CHOICES]), 110);
        assert_eq!(
            required(&sizes, &[true, true, true, true, true, false, false]),
            110 + 25 + 30 + 40
        );
        assert_eq!(
            required(&sizes, &[false, false, true, true, false, true, false]),
            110 + 50
        );
        assert_eq!(
            required(&sizes, &[false, false, false, false, false, false, true]),
            110 + 60
        );
        assert_eq!(
            required(&sizes, &[true; CHOICES]),
            110 + 25 + 30 + 40 + 50 + 60
        );
        assert!(component_sizes(0, &sized(6, 1)).is_err());
    }
    #[test]
    fn test_builds_never_share_the_product_folder_or_registration() {
        let (real, test) = (product(false), product(true));
        assert_eq!(real.folder, "Voyager7");
        assert_ne!(test.folder, real.folder);
        assert_ne!(test.key, real.key);
        for names in [real, test] {
            assert_eq!(names.key.rsplit('\\').next(), Some(names.folder));
        }
    }
}
