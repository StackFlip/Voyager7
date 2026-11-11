//! Adaptive polling policy. Input wakes retain the display-frame read deadline.
#[allow(clippy::struct_field_names)] // Explicit time units follow docs/STYLE.md.
#[derive(Debug)]
pub struct Clock {
    deadline_ms: u64,
    interval_ms: u64,
    last_ms: u64,
}
impl Default for Clock {
    fn default() -> Self {
        Self {
            deadline_ms: 0,
            interval_ms: 16,
            last_ms: 0,
        }
    }
}
impl Clock {
    #[must_use]
    pub fn wait_ms(&self, now_ms: u64) -> u32 {
        u32::try_from(self.deadline_ms.saturating_sub(now_ms))
            .unwrap_or(256)
            .min(256)
    }
    pub fn input(&mut self, now_ms: u64) {
        self.interval_ms = 16;
        self.deadline_ms = self.deadline_ms.min((now_ms + 1).max(self.last_ms + 16));
    }
    #[must_use]
    pub fn due(&self, now_ms: u64) -> bool {
        now_ms >= self.deadline_ms
    }
    pub fn sampled(&mut self, now_ms: u64, changed: bool) {
        self.last_ms = now_ms;
        self.interval_ms = if changed {
            16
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
