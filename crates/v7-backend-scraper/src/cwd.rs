//! Bounded cwd assembly. The most recent console reader owns the tab's cwd.
use crate::notices::CwdNotice;
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
const PATH_BYTES_MAX: usize = 65534;
#[derive(Debug)]
pub struct Cwd {
    process: u32,
    claims: u64,
    shell: bool,
    sequence: u64,
    assembling: bool,
    bytes: Vec<u8>,
    text: String,
    output: String,
}
impl Cwd {
    #[must_use]
    pub fn new(process: u32) -> Self {
        Self {
            process,
            claims: 0,
            shell: false,
            sequence: 0,
            assembling: false,
            bytes: Vec::with_capacity(PATH_BYTES_MAX),
            text: String::with_capacity(PATH_BYTES_MAX * 2),
            output: String::with_capacity(PATH_BYTES_MAX * 2 + 16),
        }
    }
    /// How many times a console reader took the foreground, and whether the
    /// latest one said it is an interactive shell.
    #[must_use]
    pub fn foreground(&self) -> (u64, bool) {
        (self.claims, self.shell)
    }
    /// Feed every ring record so sequence gaps cannot join unrelated path fragments.
    /// Returns a complete, validated OSC, borrowing startup-allocated scratch.
    pub fn observe(
        &mut self,
        sequence: u64,
        process: u32,
        kind: u32,
        boundaries: u32,
        payload: &[u8],
    ) -> Option<&[u8]> {
        if self.sequence.checked_add(1) != Some(sequence) {
            self.assembling = false;
        }
        self.sequence = sequence;
        if kind != crate::notices::CWD_RECORD_KIND {
            return None;
        }
        // Bit 2 marks a console reader taking foreground ownership. A nested
        // shell publishes this before reading, and its parent does so again
        // when it resumes. Background directory changes cannot steal the tab.
        // Bit 3 beside it marks that reader as an interactive shell.
        if boundaries & 5 == 5 {
            self.claims += 1;
            self.shell = boundaries & 8 != 0;
            self.process = process;
            self.assembling = false;
        }
        if process != self.process {
            return None;
        }
        if boundaries & 1 != 0 {
            self.bytes.clear();
            self.assembling = true;
        }
        if !self.assembling {
            return None;
        }
        if boundaries & !15 != 0
            || (boundaries & 8 != 0 && boundaries & 5 != 5)
            || !payload.len().is_multiple_of(2)
            || payload.len() > 4096
            || payload.len() > PATH_BYTES_MAX - self.bytes.len()
        {
            self.assembling = false;
            return None;
        }
        self.bytes.extend_from_slice(payload);
        if boundaries & 2 == 0 {
            return None;
        }
        self.assembling = false;
        self.text.clear();
        let units = self
            .bytes
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([*p.first().unwrap_or(&0), *p.get(1).unwrap_or(&0)]));
        for point in char::decode_utf16(units) {
            self.text.push(point.ok()?);
        }
        let notice = CwdNotice::parse(self.text.as_bytes())?;
        self.output.clear();
        write!(self.output, "{notice}").ok()?;
        Some(self.output.as_bytes())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn bytes(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }
    #[test]
    fn only_complete_root_paths_change_the_tab() {
        let mut cwd = Cwd::new(7);
        assert!(cwd.observe(1, 9, 4, 3, &bytes("C:\\child")).is_none());
        assert!(cwd.observe(2, 7, 4, 1, &bytes("C:\\")).is_none());
        assert!(cwd.observe(3, 9, 2, 3, &[]).is_none());
        assert_eq!(
            cwd.observe(4, 7, 4, 2, &bytes("Windows")),
            Some(b"\x1b]9;9;C:\\Windows\x1b\\".as_slice())
        );
        assert!(cwd.observe(5, 7, 4, 1, &bytes("C:\\")).is_none());
        assert!(cwd.observe(7, 7, 4, 2, &bytes("lost")).is_none());
        assert!(cwd.observe(8, 7, 4, 3, &bytes("C:\\x\x1b")).is_none());
        assert!(cwd.observe(9, 7, 4, 3, &[0, 0xd8]).is_none());
    }
    #[test]
    fn claims_count_foreground_readers_and_remember_shells() {
        let mut cwd = Cwd::new(7);
        assert_eq!(cwd.foreground(), (0, false));
        assert!(cwd.observe(1, 9, 4, 15, &bytes("C:\\a")).is_some());
        assert_eq!(cwd.foreground(), (1, true));
        // A directory change by the same shell is not a new claim.
        assert!(cwd.observe(2, 9, 4, 3, &bytes("C:\\b")).is_some());
        assert_eq!(cwd.foreground(), (1, true));
        assert!(cwd.observe(3, 11, 4, 7, &bytes("C:\\c")).is_some());
        assert_eq!(cwd.foreground(), (2, false));
        // The shell bit without a claim is rejected.
        assert!(cwd.observe(4, 11, 4, 11, &bytes("C:\\d")).is_none());
        assert_eq!(cwd.foreground(), (2, false));
    }
    #[test]
    fn oversize_assembly_is_discarded_until_a_new_start() {
        let mut cwd = Cwd::new(7);
        for sequence in 1..=17 {
            assert!(
                cwd.observe(sequence, 7, 4, u32::from(sequence == 1), &[65; 4096])
                    .is_none()
            );
        }
        assert!(cwd.observe(18, 7, 4, 2, &bytes("tail")).is_none());
        assert!(cwd.observe(19, 7, 4, 3, &bytes("C:\\ok")).is_some());
    }
    #[test]
    fn nested_reader_takes_directory_and_parent_restores_it() {
        let mut cwd = Cwd::new(7);
        assert!(cwd.observe(1, 9, 4, 3, &bytes("C:\\background")).is_none());
        assert_eq!(
            cwd.observe(2, 9, 4, 7, &bytes("C:\\nested")),
            Some(b"\x1b]9;9;C:\\nested\x1b\\".as_slice())
        );
        assert!(cwd.observe(3, 7, 4, 3, &bytes("C:\\background")).is_none());
        assert!(cwd.observe(4, 9, 4, 3, &bytes("C:\\changed")).is_some());
        assert_eq!(
            cwd.observe(5, 7, 4, 7, &bytes("C:\\parent")),
            Some(b"\x1b]9;9;C:\\parent\x1b\\".as_slice())
        );
        assert!(cwd.observe(6, 9, 4, 3, &bytes("C:\\background")).is_none());
    }
}
