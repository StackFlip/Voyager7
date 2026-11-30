//! Strings read from the registry into reused storage.
use alloc::string::String;

/// The string a registry call stored in the first `bytes` bytes of a reused
/// buffer, as a freshly zeroed buffer would read: registry strings need not
/// end in NUL, so the text stops at the returned length (and an odd length's
/// last unit keeps only its stored low byte), never in an earlier value's
/// tail. It also stops at the first NUL.
pub fn registry_string(value: &mut [u16], bytes: u32) -> String {
    let bytes = (bytes as usize).min(value.len() * 2);
    let units = bytes.div_ceil(2);
    if bytes % 2 == 1
        && let Some(last) = value.get_mut(units - 1)
    {
        *last &= 0x00ff;
    }
    let stored = value.get(..units).unwrap_or_default();
    String::from_utf16_lossy(stored.split(|c| *c == 0).next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::registry_string;
    use alloc::{string::String, vec::Vec};

    /// How the code read a value before the buffer was reused: a fresh zeroed
    /// buffer holding only this value's bytes, up to the first NUL.
    fn fresh(data: &[u8]) -> String {
        let mut value = alloc::vec![0_u16; 64];
        for (i, byte) in data.iter().enumerate() {
            let unit = &mut value[i / 2];
            *unit |= u16::from(*byte) << (8 * (i % 2));
        }
        String::from_utf16_lossy(value.split(|c| *c == 0).next().unwrap_or_default())
    }

    fn bytes(text: &str, terminated: bool) -> Vec<u8> {
        text.encode_utf16()
            .chain(terminated.then_some(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    #[test]
    fn a_reused_buffer_reads_like_a_fresh_one() {
        let values = [
            bytes(r"C:\Windows\Fonts\a-long-font-file-name.ttf", true),
            bytes("arial.ttf", false),
            bytes("seguiemj.ttf", true),
            bytes("x", false),
            bytes("", true),
            bytes("", false),
            bytes("cour\u{e9}.ttf", false),
            bytes("embedded\0nul.ttf", true),
            alloc::vec![b'a', 0, b'b'],
            alloc::vec![b'z'],
        ];
        let mut value = alloc::vec![0_u16; 64];
        // Start with a full buffer of stale text.
        value.fill(u16::from(b'Q'));
        for data in &values {
            for (i, byte) in data.iter().enumerate() {
                let unit = &mut value[i / 2];
                *unit = if i % 2 == 0 {
                    (*unit & 0xff00) | u16::from(*byte)
                } else {
                    (*unit & 0x00ff) | u16::from(*byte) << 8
                };
            }
            let size = u32::try_from(data.len()).unwrap();
            assert_eq!(registry_string(&mut value, size), fresh(data), "{data:?}");
        }
        assert_eq!(registry_string(&mut value, 0), "");
        // A length past the buffer reads the whole buffer, no further.
        value.fill(u16::from(b'R'));
        assert_eq!(registry_string(&mut value, u32::MAX).len(), 64);
    }
}
