#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_backend_conpty::legacy_colors::LegacyColors;
fn rewrite(chunks: &[&[u8]]) -> Vec<u8> {
    let mut filter = LegacyColors::default();
    let mut result = Vec::new();
    let mut output = [0; 10];
    for chunk in chunks {
        for &byte in *chunk {
            let count = filter.push(byte, &mut output);
            result.extend_from_slice(&output[..count]);
        }
    }
    let count = filter.finish(&mut output);
    result.extend_from_slice(&output[..count]);
    result
}
#[test]
fn exact_pair_at_every_split_and_single_bytes() {
    let input = b"before\x1b[37m\x1b[40mafter";
    for split in 0..=input.len() {
        assert_eq!(
            rewrite(&[&input[..split], &input[split..]]),
            b"before\x1b[39;49mafter"
        );
    }
    let chunks: Vec<_> = input.chunks(1).collect();
    assert_eq!(rewrite(&chunks), b"before\x1b[39;49mafter");
}
#[test]
fn other_sgr_and_incomplete_prefixes_are_exact() {
    for input in [
        b"\x1b[37;40m".as_slice(),
        b"\x1b[40m",
        b"\x1b[37m",
        b"\x1b[37m \x1b[40m",
        b"\x1b[31m\x1b[40m",
        b"\x1b[37m\x1b[37m\x1b[40m",
    ] {
        let expected = if input == b"\x1b[37m\x1b[37m\x1b[40m" {
            b"\x1b[37m\x1b[39;49m".as_slice()
        } else {
            input
        };
        assert_eq!(rewrite(&[input]), expected);
    }
}
