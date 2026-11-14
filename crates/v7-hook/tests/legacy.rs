#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
use v7_hook::legacy::Layout;
fn source(case: u32) -> Vec<u16> {
    match case {
        0 => vec![10],
        1 => vec![13],
        2 => vec![9],
        3 => vec![8],
        4 => vec![7],
        5 => vec![12],
        6 => vec![11],
        7 => vec![120],
        8 => vec![120; 80],
        9 => vec![120; 81],
        10 => vec![13, 10],
        11 => "abc\tdef\nxyz".encode_utf16().collect(),
        12 => vec![0],
        13 => vec![27],
        _ => unreachable!(),
    }
}
#[test]
fn wrapped_modes_match_native_windows_7_and_unsupported_modes_reject_prediction() {
    for line in include_str!("fixtures/win7-native-layout.csv").lines() {
        let row: Vec<u32> = line
            .trim_end_matches(',')
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(row[7], 0, "native API failure {line}");
        let layout = Layout::new(80, 2048, row[2] as u16, row[3] as u16)
            .unwrap()
            .advanced_wide(&source(row[1]), row[0]);
        if row[0] & 2 == 0 {
            assert!(layout.is_none());
            continue;
        }
        let layout = layout.unwrap();
        assert_eq!(layout.cursor(), (row[4] as u16, row[5] as u16), "{line}");
        assert_eq!(layout.scrolled(), row[9] - u32::from(b'A'), "{line}");
    }
}
#[test]
fn lf_count_is_never_a_scroll_count() {
    let layout = Layout::new(80, 2048, 79, 2047).unwrap();
    assert_eq!(layout.advanced(b"x", 3).unwrap().scrolled(), 1);
    let layout = Layout::new(80, 2048, 0, 0).unwrap();
    assert_eq!(layout.advanced(b"\n\n", 3).unwrap().scrolled(), 0);
    assert_eq!(layout.advanced(b"\n\n", 3).unwrap().advanced_rows(), 2);
}
#[test]
fn unknown_widths_and_invalid_geometry_reject_trusted_prediction() {
    assert!(Layout::new(0, 24, 0, 0).is_none());
    assert!(Layout::new(80, 24, 80, 0).is_none());
    let layout = Layout::new(80, 24, 0, 0).unwrap();
    assert!(layout.advanced(&[0xff], 3).is_none());
    assert!(layout.advanced_wide(&[0x4e2d], 3).is_none());
}

#[test]
fn wrapped_ascii_layout_matches_native_at_eight_buffer_widths() {
    let mut checked = 0;
    for line in [
        include_str!("fixtures/win7-native-layout-widths.csv"),
        include_str!("fixtures/win10-native-layout-widths.csv"),
    ]
    .into_iter()
    .flat_map(str::lines)
    {
        let row: Vec<u32> = line
            .trim_end_matches(',')
            .split(',')
            .map(|value| value.parse().unwrap())
            .collect();
        if row[0] == 99 {
            continue;
        } // Native buffer-size rejection, preserved in raw evidence.
        let columns = row[10] as u16;
        let text = match row[1] {
            8 => vec![u16::from(b'x'); usize::from(columns)],
            9 => vec![u16::from(b'x'); usize::from(columns) + 1],
            case => source(case),
        };
        assert_eq!(row[7], 0, "native API error {line}");
        assert_eq!(row[6] as usize, text.len());
        let layout = Layout::new(columns, row[11] as u16, row[2] as u16, row[3] as u16)
            .unwrap()
            .advanced_wide(&text, row[0]);
        if row[0] & 2 == 0 {
            // Win7's no-wrap cursor behavior depends on the native call's batch
            // length. It must remain untrusted rather than use per-unit guesses.
            assert!(layout.is_none());
            continue;
        }
        let layout = layout.unwrap();
        assert_eq!(layout.cursor(), (row[4] as u16, row[5] as u16), "{line}");
        assert_eq!(layout.scrolled(), row[9] - u32::from(b'A'), "{line}");
        checked += 1;
    }
    assert_eq!(checked, 3584);
}
