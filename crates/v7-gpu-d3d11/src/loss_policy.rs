//! Per-window device loss escalation, independent of terminal state.
#[must_use]
pub const fn device_lost(code: i32) -> bool {
    matches!(
        code.cast_unsigned(),
        0x887a_0005 | 0x887a_0006 | 0x887a_0007 | 0x887a_0020
    )
}
#[derive(Debug, Default)]
pub struct LossPolicy {
    recent: (u64, u64, u64),
    count: u32,
    recreated: bool,
}
impl LossPolicy {
    pub fn presented(&mut self) {
        self.recreated = false;
    }
    pub fn lost(&mut self, now_ms: u64) -> bool {
        self.recent = (self.recent.1, self.recent.2, now_ms);
        self.count = (self.count + 1).min(3);
        let warp =
            self.recreated || (self.count == 3 && now_ms.saturating_sub(self.recent.0) <= 30_000);
        self.recreated = true;
        warp
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escalation() {
        let mut p = LossPolicy::default();
        assert!(!p.lost(0));
        assert!(p.lost(1));
        let mut p = LossPolicy::default();
        assert!(!p.lost(0));
        p.presented();
        assert!(!p.lost(100));
        p.presented();
        assert!(p.lost(200));
        p.presented();
        assert!(!p.lost(31_000));
    }
    #[test]
    fn rolling_window() {
        let mut p = LossPolicy::default();
        for now in [0, 30_000, 31_000] {
            assert!(!p.lost(now));
            p.presented();
        }
        assert!(p.lost(32_000));
    }
    #[test]
    fn hresults() {
        for code in [0x887a_0005_u32, 0x887a_0006, 0x887a_0007, 0x887a_0020] {
            assert!(device_lost(code.cast_signed()));
        }
        assert!(!device_lost(-1));
        assert!(!device_lost(0));
    }
}
