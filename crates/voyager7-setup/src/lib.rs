#![no_std]
#![forbid(unsafe_code)]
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
