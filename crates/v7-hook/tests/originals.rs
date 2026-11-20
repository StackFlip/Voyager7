//! The patcher compares IAT slots against originals resolved once, before any patch.
use std::{cell::RefCell, collections::BTreeSet, vec::Vec};
use v7_hook::originals::{LIBRARIES, Originals, REPLACED};

fn fake(library: usize, name: &[u8]) -> usize {
    // Distinct and non-zero per (library, replaced name); 1 for anything else.
    REPLACED
        .iter()
        .position(|replaced| name.strip_suffix(&[0]) == Some(*replaced))
        .map_or(1, |index| 0x1000 * (index + 1) + library * 8)
}

#[test]
fn every_replaced_api_is_resolved_up_front_in_each_library() {
    let originals = Originals::new();
    assert_eq!(
        originals.get(b"WriteConsoleW"),
        None,
        "nothing before filling"
    );
    let calls = RefCell::new(Vec::new());
    originals.fill(|library, name| {
        assert_eq!(
            name.last(),
            Some(&0),
            "names reach the loader NUL-terminated"
        );
        calls.borrow_mut().push((library, name.to_vec()));
        fake(library, name)
    });
    let calls = calls.into_inner();
    assert_eq!(calls.len(), REPLACED.len() * LIBRARIES);
    for name in REPLACED {
        for library in 0..LIBRARIES {
            let mut terminated = name.to_vec();
            terminated.push(0);
            assert!(calls.contains(&(library, terminated)));
        }
        let addresses = originals.get(name).unwrap();
        assert_eq!(
            addresses,
            [
                fake(0, &[name, &[0][..]].concat()),
                fake(1, &[name, &[0][..]].concat())
            ]
        );
    }
}

#[test]
fn a_slot_is_recognized_only_by_its_own_original() {
    let originals = Originals::new();
    originals.fill(|library, name| {
        // kernelbase lacks LoadLibraryA on some guests: a zero is not an original.
        if library == 1 && name == b"LoadLibraryA\0" {
            0
        } else {
            fake(library, name)
        }
    });
    let wide = originals.get(b"ReadConsoleW").unwrap();
    let input = originals.get(b"ReadConsoleInputW").unwrap();
    assert!(originals.is_original(b"ReadConsoleW", wide[0]));
    assert!(originals.is_original(b"ReadConsoleW", wide[1]));
    assert!(
        !originals.is_original(b"ReadConsoleW", input[0]),
        "same prefix, other API"
    );
    assert!(
        !originals.is_original(b"LoadLibraryA", 0),
        "unresolved is never an original"
    );
    assert!(!originals.is_original(b"PeekConsoleInputW", 0x1000));
    assert_eq!(
        originals.get(b"PeekConsoleInputW"),
        None,
        "an API the hook leaves alone"
    );
}

#[test]
fn the_replaced_list_names_each_api_once_including_native_cell_writers() {
    let unique: BTreeSet<&[u8]> = REPLACED.iter().copied().collect();
    assert_eq!(unique.len(), REPLACED.len());
    for api in [
        &b"WriteConsoleOutputW"[..],
        b"WriteConsoleOutputA",
        b"WriteConsoleOutputCharacterW",
        b"WriteConsoleOutputCharacterA",
        b"WriteConsoleOutputAttribute",
    ] {
        assert!(v7_hook::device::writes_native_cells(api));
        assert!(unique.contains(api), "{}", String::from_utf8_lossy(api));
    }
    for api in [
        &b"ReadConsoleOutputW"[..],
        b"ReadConsoleOutputA",
        b"ReadConsoleOutputCharacterW",
        b"ReadConsoleOutputCharacterA",
        b"ReadConsoleOutputAttribute",
    ] {
        assert!(v7_hook::device::reads_native_cells(api));
        assert!(unique.contains(api), "{}", String::from_utf8_lossy(api));
    }
    // The loader entry points the patcher re-patches from: their slots must be recognized too.
    for api in [
        &b"LoadLibraryW"[..],
        b"LoadLibraryExW",
        b"GetProcAddress",
        b"WriteConsoleW",
    ] {
        assert!(unique.contains(api));
    }
}
