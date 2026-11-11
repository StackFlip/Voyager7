//! Hook transport seam. LF counts are activity hints, never inferred scroll counts.
//! VT records require an explicit ownership handoff before ingestion into the VT engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Vt,
    LineFeeds(u32),
    Dirty,
}
#[derive(Debug, Default)]
pub struct Notices {
    sequence: u64,
    pub line_feeds: u64,
    pub reconcile: bool,
    pub vt_handoff: bool,
}
impl Notices {
    /// Returns false for a sequence gap; caller must reconcile the real console.
    pub fn observe(
        &mut self,
        sequence: u64,
        notice: Notice,
        now_ms: u64,
        clock: &mut crate::clock::Clock,
    ) -> bool {
        let contiguous = self.sequence.checked_add(1) == Some(sequence);
        self.sequence = sequence;
        self.reconcile = true;
        clock.input(now_ms);
        match notice {
            Notice::LineFeeds(count) => {
                self.line_feeds = self.line_feeds.saturating_add(u64::from(count));
            }
            Notice::Dirty => {}
            Notice::Vt => self.vt_handoff = true,
        }
        contiguous
    }
}
#[cfg(test)]
mod tests {
    use super::{Notice, Notices};
    #[test]
    fn gaps_require_reconciliation_and_lf_is_only_activity() {
        let mut notices = Notices::default();
        let mut clock = crate::clock::Clock::default();
        clock.sampled(0, false);
        assert!(notices.observe(1, Notice::LineFeeds(12), 1, &mut clock));
        assert_eq!(notices.line_feeds, 12);
        assert!(!notices.observe(3, Notice::Dirty, 2, &mut clock));
        assert!(notices.reconcile);
        assert!(!notices.vt_handoff);
        assert!(notices.observe(4, Notice::Vt, 3, &mut clock));
        assert!(notices.vt_handoff);
        assert!(clock.due(17));
    }
}

/// Hook protocol record kind reserved for a successful `SetCurrentDirectoryW` call.
/// Protocol v5 carries UTF-16LE, no NUL, chunk flags in boundaries.
/// Complete records have boundaries = 3; fragmented paths need listener assembly.
/// The listener must accept only the root shell process, not transient children.
pub const CWD_RECORD_KIND: u32 = 4;

/// Validated cwd record consumer; write its display value to the agent VT pipe.
/// Invalid, fragmented or oversized reports must be dropped, never guessed from a prompt.
#[derive(Debug)]
pub struct CwdNotice<'a>(&'a str);
impl<'a> CwdNotice<'a> {
    /// Decode one complete hook record into caller-owned startup-allocated scratch.
    /// Fragmented paths are rejected until the listener supplies bounded assembly.
    #[must_use]
    pub fn from_record(
        payload: &[u8],
        boundaries: u32,
        scratch: &'a mut alloc::string::String,
    ) -> Option<Self> {
        scratch.clear();
        if boundaries != 3
            || payload.len() > 4096
            || !payload.len().is_multiple_of(2)
            || scratch.capacity() < payload.len() * 2
        {
            return None;
        }
        let units = payload.chunks_exact(2).map(|pair| {
            u16::from_le_bytes([*pair.first().unwrap_or(&0), *pair.get(1).unwrap_or(&0)])
        });
        for point in char::decode_utf16(units) {
            scratch.push(point.ok()?);
        }
        Self::parse(scratch.as_bytes())
    }
    #[must_use]
    pub fn parse(payload: &'a [u8]) -> Option<Self> {
        let path = core::str::from_utf8(payload).ok()?;
        v7_core::shell_integration::valid_windows_path(path).then_some(Self(path))
    }
}
impl core::fmt::Display for CwdNotice<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "\x1b]9;9;{}\x1b\\", self.0)
    }
}

#[cfg(test)]
mod cwd_tests {
    use super::CwdNotice;
    #[test]
    fn hook_utf16_record_is_decoded_without_accepting_fragments() {
        let bytes: alloc::vec::Vec<u8> = "C:\\Windows"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut scratch = alloc::string::String::with_capacity(8192);
        assert_eq!(
            alloc::format!(
                "{}",
                CwdNotice::from_record(&bytes, 3, &mut scratch).unwrap()
            ),
            "\x1b]9;9;C:\\Windows\x1b\\"
        );
        assert!(CwdNotice::from_record(&bytes, 1, &mut scratch).is_none());
        assert!(CwdNotice::from_record(&[0], 3, &mut scratch).is_none());
        assert!(CwdNotice::from_record(&[0, 0xd8], 3, &mut scratch).is_none());
    }
    #[test]
    fn cwd_record_rejects_escapes_and_relative_paths() {
        assert_eq!(
            alloc::format!("{}", CwdNotice::parse(b"C:\\Windows").unwrap()),
            "\x1b]9;9;C:\\Windows\x1b\\"
        );
        for invalid in [
            b"relative".as_slice(),
            b"C:\\x\x1b]2;spoof\x07",
            b"C:\\x\0",
            b"\xff",
        ] {
            assert!(CwdNotice::parse(invalid).is_none());
        }
    }
}
