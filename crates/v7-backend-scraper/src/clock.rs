//! Adaptive polling policy. Input wakes retain the display-frame read deadline.
#[allow(clippy::struct_field_names)] // Explicit time units follow docs/guides/STYLE.md.
#[derive(Debug)]
pub struct Clock {
    deadline_ms: u64,
    interval_ms: u64,
    last_ms: u64,
    frame_ms: u64,
    bulk_ms: u64,
}
impl Default for Clock {
    fn default() -> Self {
        Self {
            deadline_ms: 0,
            interval_ms: 16,
            last_ms: 0,
            frame_ms: 16,
            bulk_ms: 64,
        }
    }
}
impl Clock {
    /// Frame interval while output arrives a screenful at a time or faster.
    pub fn set_bulk_ms(&mut self, bulk_ms: u64) {
        self.bulk_ms = bulk_ms.clamp(16, 1000);
    }
    #[must_use]
    pub fn wait_ms(&self, now_ms: u64) -> u32 {
        u32::try_from(self.deadline_ms.saturating_sub(now_ms))
            .unwrap_or(256)
            .min(256)
    }
    pub fn input(&mut self, now_ms: u64) {
        self.frame_ms = 16;
        self.interval_ms = 16;
        self.deadline_ms = self.deadline_ms.min((now_ms + 1).max(self.last_ms + 16));
    }
    /// Ordinary output is ready, but grid acquisition remains coalesced to a frame.
    /// Idle output still shortens the safety poll without delaying an already due read.
    pub fn output(&mut self, now_ms: u64) {
        self.interval_ms = 16;
        self.deadline_ms = self
            .deadline_ms
            .min(now_ms.max(self.last_ms + self.frame_ms));
    }
    /// A completed hook write makes the current console state immediately available.
    pub fn dirty(&mut self, now_ms: u64) {
        self.deadline_ms = now_ms;
    }
    #[must_use]
    pub fn due(&self, now_ms: u64) -> bool {
        now_ms >= self.deadline_ms
    }
    pub fn sampled(&mut self, now_ms: u64, changed: bool) {
        self.sampled_output(now_ms, changed, false);
    }
    /// Large legacy bursts batch acquisition; input always restores the short deadline.
    pub fn sampled_output(&mut self, now_ms: u64, changed: bool, bulk: bool) {
        self.last_ms = now_ms;
        self.frame_ms = if changed && bulk { self.bulk_ms } else { 16 };
        self.interval_ms = if changed {
            self.frame_ms
        } else {
            (self.interval_ms * 2).min(256)
        };
        self.deadline_ms = now_ms + self.interval_ms;
    }
}
#[cfg(test)]
mod tests {
    use super::Clock;
    #[test]
    fn bulk_output_coalesces_and_idle_output_wakes() {
        let mut clock = Clock::default();
        clock.sampled(100, true);
        clock.output(101);
        assert!(!clock.due(101));
        assert!(clock.due(116));
        clock.sampled(200, false);
        clock.output(300);
        assert!(clock.due(300));
    }
    #[test]
    fn hook_notice_bypasses_frame_coalescing() {
        let mut clock = Clock::default();
        clock.sampled(100, true);
        assert!(!clock.due(101));
        clock.dirty(101);
        assert!(clock.due(101));
    }
    #[test]
    fn idle_backs_off_and_input_wakes_without_extra_frame() {
        let mut clock = Clock::default();
        for now in [0, 32, 96, 224, 480, 736] {
            assert!(clock.due(now));
            clock.sampled(now, false);
        }
        assert!(!clock.due(991));
        clock.input(800);
        assert!(!clock.due(800));
        assert!(clock.due(801));
        clock.sampled(816, true);
        clock.input(817);
        assert!(!clock.due(831));
        assert!(clock.due(832));
    }
}

#[cfg(test)]
mod bulk_tests {
    use super::Clock;
    #[test]
    fn bulk_acquisition_is_bounded_and_input_keeps_its_own_deadline() {
        let mut clock = Clock::default();
        clock.sampled_output(100, true, true);
        clock.output(101);
        assert!(!clock.due(163));
        assert!(clock.due(164));
        clock.input(110);
        assert!(clock.due(116));
        clock.sampled(120, true);
        clock.output(121);
        assert!(clock.due(136));
    }
}
