//! Bounded PE32+ import discovery over a mapped image, independent of Win32.
//! The caller owns image lifetime and synchronization while applying each patch.

/// Invalid/truncated images must be reported in the initialization coverage report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidImage,
    MissingNames,
}

/// Copying access to an image. The walker never holds a reference into the image,
/// so a live module can be read while its import slots are being replaced, and a
/// source can fetch only the pages the import tables actually occupy.
pub trait Image {
    /// Copy `output.len()` bytes starting at the image-relative `offset`.
    /// # Errors
    /// Fails if the range is outside the image or cannot be read.
    fn copy(&mut self, offset: usize, output: &mut [u8]) -> Result<(), Error>;
    /// Bytes available from offset zero.
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
impl Image for &[u8] {
    fn copy(&mut self, offset: usize, output: &mut [u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(output.len())
            .ok_or(Error::InvalidImage)?;
        output.copy_from_slice(self.get(offset..end).ok_or(Error::InvalidImage)?);
        Ok(())
    }
    fn len(&self) -> usize {
        <[u8]>::len(self)
    }
}

/// Limits every access to the image's own declared size.
struct Bounded<'a, I: Image> {
    image: &'a mut I,
    size: usize,
}
impl<I: Image> Bounded<'_, I> {
    fn copy(&mut self, offset: usize, output: &mut [u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(output.len())
            .ok_or(Error::InvalidImage)?;
        if end > self.size {
            return Err(Error::InvalidImage);
        }
        self.image.copy(offset, output)
    }
    fn word(&mut self, offset: usize) -> Result<u16, Error> {
        let mut bytes = [0; 2];
        self.copy(offset, &mut bytes)?;
        Ok(u16::from_le_bytes(bytes))
    }
    fn number(&mut self, offset: usize) -> Result<u32, Error> {
        let mut bytes = [0; 4];
        self.copy(offset, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }
}

/// Visit named imports and their aligned, image-relative IAT slots.
/// # Errors
/// Rejects malformed images, missing original thunks, and unterminated tables.
pub fn visit<I: Image>(image: &mut I, mut import: impl FnMut(&[u8], usize)) -> Result<(), Error> {
    let size = image.len();
    let mut image = Bounded { image, size };
    if image.word(0)? != 0x5a4d {
        return Err(Error::InvalidImage);
    }
    let pe = image.number(0x3c)? as usize;
    if image.number(pe)? != 0x4550 || image.word(pe + 4)? != 0x8664 {
        return Err(Error::InvalidImage);
    }
    let optional = pe + 24;
    if image.word(pe + 20)? < 128 || image.word(optional)? != 0x20b {
        return Err(Error::InvalidImage);
    }
    let declared = image.number(optional + 56)? as usize;
    if declared > image.size {
        return Err(Error::InvalidImage);
    }
    image.size = declared;
    if image.number(optional + 108)? < 2 {
        return Ok(());
    }
    let start = image.number(optional + 120)? as usize;
    let bytes = image.number(optional + 124)? as usize;
    if start == 0 && bytes == 0 {
        return Ok(());
    }
    if start.checked_add(bytes).is_none_or(|end| end > image.size) {
        return Err(Error::InvalidImage);
    }
    for index in 0..(bytes / 20).min(4096) {
        let mut descriptor = [0; 20];
        image.copy(start + index * 20, &mut descriptor)?;
        if descriptor.iter().all(|byte| *byte == 0) {
            return Ok(());
        }
        let field = |offset: usize| {
            descriptor
                .get(offset..offset + 4)
                .and_then(|bytes| bytes.try_into().ok())
                .map_or(0, u32::from_le_bytes) as usize
        };
        let names = field(0);
        let slots = field(16);
        if names == 0 {
            return Err(Error::MissingNames);
        }
        thunks(&mut image, names, slots, &mut import)?;
    }
    Err(Error::InvalidImage)
}

fn thunks<I: Image>(
    image: &mut Bounded<'_, I>,
    names: usize,
    slots: usize,
    import: &mut impl FnMut(&[u8], usize),
) -> Result<(), Error> {
    if !names.is_multiple_of(8) || !slots.is_multiple_of(8) || slots == 0 {
        return Err(Error::InvalidImage);
    }
    for index in 0..65536 {
        let offset = index * 8;
        let mut entry = [0; 8];
        image.copy(names + offset, &mut entry)?;
        let entry = u64::from_le_bytes(entry);
        if entry == 0 {
            return Ok(());
        }
        if (slots + offset)
            .checked_add(8)
            .is_none_or(|end| end > image.size)
        {
            return Err(Error::InvalidImage);
        }
        if entry >> 63 == 0 {
            let rva = usize::try_from(entry).map_err(|_| Error::InvalidImage)?;
            let start = rva.checked_add(2).ok_or(Error::InvalidImage)?;
            if start > image.size {
                return Err(Error::InvalidImage);
            }
            let mut name = [0; 256];
            let available = (image.size - start).min(name.len());
            let name = name.get_mut(..available).ok_or(Error::InvalidImage)?;
            image.copy(start, name)?;
            let length = name
                .iter()
                .position(|byte| *byte == 0)
                .ok_or(Error::InvalidImage)?;
            import(
                name.get(..length).ok_or(Error::InvalidImage)?,
                slots + offset,
            );
        }
    }
    Err(Error::InvalidImage)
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
            visit(&mut image.as_slice(), |name, slot| found
                .push((name.to_vec(), slot))),
            Ok(())
        );
        assert_eq!(found, [(b"WriteFile".to_vec(), 448)]);
    }
    #[test]
    fn rejects_truncation_and_missing_original_thunks() {
        let mut image = fixture();
        for length in 0..image.len() {
            assert!(visit(&mut image.get(..length).unwrap(), |_, _| {}).is_err());
        }
        put(&mut image, 320, 0);
        assert_eq!(
            visit(&mut image.as_slice(), |_, _| {}),
            Err(Error::MissingNames)
        );
    }
    #[test]
    fn ordinal_is_skipped_and_unaligned_slots_are_rejected() {
        let mut image = fixture();
        put(&mut image, 404, 0x8000_0000);
        assert_eq!(
            visit(&mut image.as_slice(), |_, _| panic!("ordinal")),
            Ok(())
        );
        put(&mut image, 336, 449);
        assert_eq!(
            visit(&mut image.as_slice(), |_, _| {}),
            Err(Error::InvalidImage)
        );
    }
}
