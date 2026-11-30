#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::{format, string::String};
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
    /// The `--class` the Explorer menu's command passes: a test build's
    /// windows must never join the owner's running Voyager7.
    pub class: Option<&'static str>,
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
            class: Some("voyager7-acceptance"),
        }
    } else {
        Product {
            folder: "Voyager7",
            key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7",
            class: None,
        }
    }
}
/// The Explorer classes that get the "Open in Voyager7" static verb: a
/// folder, a folder's (and the desktop's) empty background, a drive, and a
/// library's background. Classic `shell` verbs work from Windows 7 to 11
/// (on 11 under "Show more options", ADR 0018).
pub const CONTEXT_MENU_CLASSES: [&str; 4] = [
    "Directory",
    r"Directory\Background",
    "Drive",
    r"LibraryFolder\background",
];
/// The verb keys, relative to the scope's hive (HKCU or HKLM). The verb is
/// named after the product folder, so a test build never touches the real
/// product's keys.
#[must_use]
pub fn context_menu_keys(product: Product) -> [String; 4] {
    CONTEXT_MENU_CLASSES.map(|class| format!(r"Software\Classes\{class}\shell\{}", product.folder))
}
/// The keys above a verb key that setup may have created, innermost first,
/// down to (not including) `Software\Classes`: removal deletes each one
/// that is left with no values and no subkeys.
pub fn context_menu_parents(key: &str) -> impl Iterator<Item = &str> {
    let mut rest = key;
    core::iter::from_fn(move || {
        let (parent, _) = rest.rsplit_once('\\')?;
        rest = parent;
        (parent.len() > r"Software\Classes".len()).then_some(parent)
    })
}
/// The menu text: "Open in Voyager7".
#[must_use]
pub fn context_menu_text(product: Product) -> String {
    format!("Open in {}", product.folder)
}
/// The verb's `Icon` value: the exe's first icon group.
#[must_use]
pub fn context_menu_icon(directory: &str) -> String {
    format!("{}\\voyager7.exe,0", directory.trim_end_matches('\\'))
}
/// The verb's command. Explorer replaces `%V` with the folder's path and
/// starts the exe directly (no shell, so `&` and `^` are plain characters,
/// and the value is `REG_SZ`, so a `%` in a folder name is never expanded).
/// A drive gives `C:\`, whose final backslash would escape the closing
/// quote, so `\.` follows it; `--working-directory` resolves the path with
/// `GetFullPathNameW`, which drops the `.`. It is a plain launch: a new
/// window in the running instance, like any other start of `voyager7.exe`.
/// The install folder cannot hold `%` or `"` (`destination_valid`).
#[must_use]
pub fn context_menu_command(product: Product, directory: &str) -> String {
    let class = product
        .class
        .map(|class| format!(" --class={class}"))
        .unwrap_or_default();
    format!(
        "\"{}\\voyager7.exe\"{class} \"--working-directory=%V\\.\"",
        directory.trim_end_matches('\\')
    )
}
/// Install choices, in the order the registry `Choices` value stores them:
/// terminal font, emoji font, Start menu shortcut, PATH, modern console host,
/// the Nerd Font symbols font, the nostalgia pixel font and the Explorer
/// context menu.
pub const CHOICES: usize = 8;
/// The choice slot of the optional Nerd Font symbols font (Symbols Nerd Font,
/// which replaced Cascadia Mono NF). It starts checked
/// like the others; `/nonerdfont` opts out.
pub const NERD_FONT: usize = 5;
/// The choice slot of the optional ANAKRON pixel font (`v7-nostalgia`). It
/// starts checked; `/noanakron` opts out and `/anakron` opts back in.
pub const NOSTALGIA_FONT: usize = 6;
/// The choice slot of "Open in Voyager7" in Explorer's context menu. It
/// starts checked, like Windows Terminal's "Open in Terminal";
/// `/nocontextmenu` opts out.
pub const CONTEXT_MENU: usize = 7;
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
    "/nocontextmenu",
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
        CATEGORIES, CHOICES, CONTEXT_MENU, NERD_FONT, NOSTALGIA_FONT, category_choice, choices,
        component_sizes, context_menu_command, context_menu_icon, context_menu_keys,
        context_menu_text, payload, product, records, required, swap_icon_groups,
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
        assert_eq!(NOSTALGIA_FONT, CHOICES - 2);
    }
    #[test]
    fn every_choice_including_both_optional_fonts_is_checked_by_default() {
        let none: [&str; 0] = [];
        assert_eq!(choices("", &none), [true; CHOICES]);
        // A 0.x install saved five choices: the newer slots take their default.
        assert_eq!(choices("11111", &none), [true; CHOICES]);
        assert_eq!(
            choices("01010", &none),
            [false, true, false, true, false, true, true, true]
        );
        // A six-choice install (before ANAKRON became a file) gains it, and
        // keeps its saved Nerd Font opt-out.
        assert_eq!(
            choices("111110", &none),
            [true, true, true, true, true, false, true, true]
        );
        assert_eq!(
            choices("010101", &none),
            [false, true, false, true, false, true, true, true]
        );
        // A saved ANAKRON opt-out is retained on upgrade.
        assert_eq!(
            choices("1111110", &none),
            [true, true, true, true, true, true, false, true]
        );
    }
    #[test]
    fn context_menu_is_on_for_older_installs_and_a_saved_opt_out_stays() {
        let none: [&str; 0] = [];
        assert_eq!(CONTEXT_MENU, CHOICES - 1);
        // A seven-choice install (before the menu) gains it on upgrade.
        assert!(choices("1111111", &none)[CONTEXT_MENU]);
        assert!(choices("0000000", &none)[CONTEXT_MENU]);
        // Unchecked once, it stays off on every later upgrade or re-run.
        assert!(!choices("11111110", &none)[CONTEXT_MENU]);
        assert!(!choices("", &["setup.exe", "/nocontextmenu"])[CONTEXT_MENU]);
        assert!(!choices("11111111", &["setup.exe", "/S", "/nocontextmenu"])[CONTEXT_MENU]);
        assert!(choices("11111110", &["setup.exe", "/choices=11111111"])[CONTEXT_MENU]);
        assert!(super::known_flag("/nocontextmenu"));
        // The menu needs no files: no payload category selects it.
        assert!((0..=u8::MAX).all(|c| category_choice(c) != Some(CONTEXT_MENU)));
    }
    #[test]
    fn context_menu_verbs_cover_folders_backgrounds_drives_and_libraries() {
        let real = context_menu_keys(product(false));
        assert_eq!(
            real,
            [
                r"Software\Classes\Directory\shell\Voyager7",
                r"Software\Classes\Directory\Background\shell\Voyager7",
                r"Software\Classes\Drive\shell\Voyager7",
                r"Software\Classes\LibraryFolder\background\shell\Voyager7",
            ]
        );
        assert_eq!(context_menu_text(product(false)), "Open in Voyager7");
        // A test build owns separate verbs: the owner's entries stay untouched.
        for (test, real) in context_menu_keys(product(true)).iter().zip(&real) {
            assert_ne!(test, real);
            assert!(test.ends_with(r"\shell\Voyager7-Acceptance"));
        }
    }
    #[test]
    fn context_menu_removal_climbs_only_to_the_classes_root() {
        let parents: Vec<&str> = super::context_menu_parents(
            r"Software\Classes\LibraryFolder\background\shell\Voyager7",
        )
        .collect();
        assert_eq!(
            parents,
            [
                r"Software\Classes\LibraryFolder\background\shell",
                r"Software\Classes\LibraryFolder\background",
                r"Software\Classes\LibraryFolder",
            ]
        );
        assert_eq!(
            super::context_menu_parents(r"Software\Classes\Drive\shell\Voyager7").count(),
            2
        );
    }
    #[test]
    fn context_menu_command_quotes_the_exe_and_survives_a_drive_root() {
        let real = product(false);
        for directory in [r"C:\Program Files\Voyager7", r"C:\Program Files\Voyager7\"] {
            assert_eq!(
                context_menu_command(real, directory),
                r#""C:\Program Files\Voyager7\voyager7.exe" "--working-directory=%V\.""#
            );
            assert_eq!(
                context_menu_icon(directory),
                r"C:\Program Files\Voyager7\voyager7.exe,0"
            );
        }
        // A test build's windows open in their own instance class.
        assert_eq!(
            context_menu_command(product(true), r"C:\v7\context-menu\inst"),
            r#""C:\v7\context-menu\inst\voyager7.exe" --class=voyager7-acceptance "--working-directory=%V\.""#
        );
        // What Explorer's %V substitution hands CommandLineToArgvW: the drive
        // root's backslash is followed by `.`, never by the closing quote.
        let command = context_menu_command(real, r"C:\v");
        for (folder, argument) in [
            (r"C:\", r"--working-directory=C:\\."),
            (
                r"D:\a & b\100%PATH%\日本語 Ω",
                r"--working-directory=D:\a & b\100%PATH%\日本語 Ω\.",
            ),
            (r"\\server\share", r"--working-directory=\\server\share\."),
        ] {
            let line = command.replace("%V", folder);
            assert_eq!(argv(&line), [r"C:\v\voyager7.exe", argument]);
        }
    }
    /// `CommandLineToArgvW`'s quoting rules (the subset Explorer's command needs).
    fn argv(line: &str) -> Vec<std::string::String> {
        let mut result = Vec::new();
        let mut chars = line.chars().peekable();
        loop {
            while chars.peek() == Some(&' ') {
                chars.next();
            }
            if chars.peek().is_none() {
                return result;
            }
            let (mut word, mut quoted, mut slashes) = (std::string::String::new(), false, 0);
            while let Some(c) = chars.next() {
                match c {
                    '\\' => slashes += 1,
                    '"' => {
                        word.extend(core::iter::repeat_n('\\', slashes / 2));
                        if slashes % 2 == 1 {
                            word.push('"');
                        } else {
                            quoted = !quoted;
                        }
                        slashes = 0;
                    }
                    ' ' if !quoted => break,
                    c => {
                        word.extend(core::iter::repeat_n('\\', slashes));
                        slashes = 0;
                        word.push(c);
                    }
                }
                if chars.peek().is_none() {
                    word.extend(core::iter::repeat_n('\\', slashes));
                }
            }
            result.push(word);
        }
    }
    #[test]
    fn a_bare_drive_root_would_break_the_quoting() {
        // Why the command appends `\.`: without it the root's backslash
        // escapes the quote and the argument swallows the rest.
        assert_eq!(
            argv(r#"x "--working-directory=C:\""#),
            ["x", r#"--working-directory=C:""#]
        );
    }
    #[test]
    fn flags_and_explicit_choices_override_saved() {
        assert_eq!(
            choices("", &["setup.exe", "/nonerdfont", "/noemoji"]),
            [true, false, true, true, true, false, true, true]
        );
        assert_eq!(
            choices("111110", &["setup.exe", "/nerdfont"]),
            [true; CHOICES]
        );
        assert_eq!(
            choices("111111", &["setup.exe", "/nonerdfont"]),
            [true, true, true, true, true, false, true, true]
        );
        assert_eq!(
            choices("111111", &["setup.exe", "/choices=10101"]),
            [true, false, true, false, true, true, true, true]
        );
        assert_eq!(
            choices("", &["setup.exe", "/choices=000001"]),
            [false, false, false, false, false, true, true, true]
        );
        assert_eq!(
            choices("", &["setup.exe", "/choices=00000000"]),
            [false; CHOICES]
        );
    }
    #[test]
    fn anakron_switches_opt_out_and_back_in() {
        assert_eq!(
            choices("", &["setup.exe", "/noanakron"]),
            [true, true, true, true, true, true, false, true]
        );
        assert_eq!(
            choices("1111110", &["setup.exe", "/anakron"]),
            [true; CHOICES]
        );
        assert_eq!(
            choices("1111111", &["setup.exe", "/noanakron", "/nonerdfont"]),
            [true, true, true, true, true, false, false, true]
        );
        // Opting out of the terminal font leaves the nostalgia font alone.
        assert_eq!(
            choices("", &["setup.exe", "/nofonts"]),
            [false, true, true, true, true, true, true, true]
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
            required(&sizes, &[true, true, true, true, true, false, false, true]),
            110 + 25 + 30 + 40
        );
        assert_eq!(
            required(
                &sizes,
                &[false, false, true, true, false, true, false, true]
            ),
            110 + 50
        );
        assert_eq!(
            required(
                &sizes,
                &[false, false, false, false, false, false, true, false]
            ),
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
        assert_eq!(real.class, None);
        assert!(
            test.class
                .is_some_and(|class| !class.is_empty() && !class.contains(' '))
        );
        for names in [real, test] {
            assert_eq!(names.key.rsplit('\\').next(), Some(names.folder));
        }
    }
}
