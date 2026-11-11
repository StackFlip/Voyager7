//! Bounded PE32+ import discovery over a mapped image, independent of Win32.
//! The caller owns image lifetime and synchronization while applying each patch.

/// Invalid/truncated images must be reported in the initialization coverage report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidImage,
    MissingNames,
}

/// Visit named imports and their aligned, image-relative IAT slots.
/// # Errors
/// Rejects malformed images, missing original thunks, and unterminated tables.
pub fn visit(image: &[u8], mut import: impl FnMut(&[u8], usize)) -> Result<(), Error> {
    if word(image, 0)? != 0x5a4d {
        return Err(Error::InvalidImage);
    }
    let pe = number(image, 0x3c)? as usize;
    if number(image, pe)? != 0x4550 || word(image, pe + 4)? != 0x8664 {
        return Err(Error::InvalidImage);
    }
    let optional = pe + 24;
    if word(image, pe + 20)? < 128 || word(image, optional)? != 0x20b {
        return Err(Error::InvalidImage);
    }
    let size = number(image, optional + 56)? as usize;
    let image = image.get(..size).ok_or(Error::InvalidImage)?;
    if number(image, optional + 108)? < 2 {
        return Ok(());
    }
    let start = number(image, optional + 120)? as usize;
    let bytes = number(image, optional + 124)? as usize;
    if start == 0 && bytes == 0 {
        return Ok(());
    }
    let descriptors = image.get(start..start + bytes).ok_or(Error::InvalidImage)?;
    for descriptor in descriptors.chunks_exact(20).take(4096) {
        if descriptor.iter().all(|byte| *byte == 0) {
            return Ok(());
        }
        let names = number(descriptor, 0)? as usize;
        let slots = number(descriptor, 16)? as usize;
        if names == 0 {
            return Err(Error::MissingNames);
        }
        thunks(image, names, slots, &mut import)?;
    }
    Err(Error::InvalidImage)
}

fn thunks(
    image: &[u8],
    names: usize,
    slots: usize,
    import: &mut impl FnMut(&[u8], usize),
) -> Result<(), Error> {
    if !names.is_multiple_of(8) || !slots.is_multiple_of(8) || slots == 0 {
        return Err(Error::InvalidImage);
    }
    for index in 0..65536 {
        let offset = index * 8;
        let entry = image
            .get(names + offset..names + offset + 8)
            .ok_or(Error::InvalidImage)?;
        let entry = u64::from_le_bytes(entry.try_into().map_err(|_| Error::InvalidImage)?);
        if entry == 0 {
            return Ok(());
        }
        image
            .get(slots + offset..slots + offset + 8)
            .ok_or(Error::InvalidImage)?;
        if entry >> 63 == 0 {
            let rva = usize::try_from(entry).map_err(|_| Error::InvalidImage)?;
            let tail = image.get(rva + 2..).ok_or(Error::InvalidImage)?;
            let length = tail
                .iter()
                .take(256)
                .position(|byte| *byte == 0)
                .ok_or(Error::InvalidImage)?;
            import(
                tail.get(..length).ok_or(Error::InvalidImage)?,
                slots + offset,
            );
        }
    }
    Err(Error::InvalidImage)
}

fn word(image: &[u8], offset: usize) -> Result<u16, Error> {
    let bytes = image.get(offset..offset + 2).ok_or(Error::InvalidImage)?;
    Ok(u16::from_le_bytes(
        bytes.try_into().map_err(|_| Error::InvalidImage)?,
    ))
}
fn number(image: &[u8], offset: usize) -> Result<u32, Error> {
    let bytes = image.get(offset..offset + 4).ok_or(Error::InvalidImage)?;
    Ok(u32::from_le_bytes(
        bytes.try_into().map_err(|_| Error::InvalidImage)?,
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    fn put(image: &mut [u8], offset: usize, value: u32) {
        image
            .get_mut(offset..offset + 4)
            .unwrap()
            .copy_from_slice(&value.to_le_bytes());
    }
    fn fixture() -> [u8; 1024] {
        // PE layout constants follow Microsoft's PE32+ format, independent of the walker.
        let mut image = [0; 1024];
        put(&mut image, 0, 0x5a4d);
        put(&mut image, 0x3c, 64);
        put(&mut image, 64, 0x4550);
        put(&mut image, 68, 0x8664);
        put(&mut image, 84, 240);
        put(&mut image, 88, 0x20b);
        put(&mut image, 144, 1024);
        put(&mut image, 196, 16);
        put(&mut image, 208, 320);
        put(&mut image, 212, 40);
        put(&mut image, 320, 400);
        put(&mut image, 332, 600);
        put(&mut image, 336, 448);
        put(&mut image, 400, 512);
        image
            .get_mut(514..524)
            .unwrap()
            .copy_from_slice(b"WriteFile\0");
        image
    }
    #[test]
    fn named_import_has_expected_slot() {
        let image = fixture();
        let mut found = std::vec::Vec::new();
        assert_eq!(
            visit(&image, |name, slot| found.push((name.to_vec(), slot))),
            Ok(())
        );
        assert_eq!(found, [(b"WriteFile".to_vec(), 448)]);
    }
    #[test]
    fn rejects_truncation_and_missing_original_thunks() {
        let mut image = fixture();
        for length in 0..image.len() {
            assert!(visit(image.get(..length).unwrap(), |_, _| {}).is_err());
        }
        put(&mut image, 320, 0);
        assert_eq!(visit(&image, |_, _| {}), Err(Error::MissingNames));
    }
    #[test]
    fn ordinal_is_skipped_and_unaligned_slots_are_rejected() {
        let mut image = fixture();
        put(&mut image, 404, 0x8000_0000);
        assert_eq!(visit(&image, |_, _| panic!("ordinal")), Ok(()));
        put(&mut image, 336, 449);
        assert_eq!(visit(&image, |_, _| {}), Err(Error::InvalidImage));
    }
}
