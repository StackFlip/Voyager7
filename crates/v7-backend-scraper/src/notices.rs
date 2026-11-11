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
