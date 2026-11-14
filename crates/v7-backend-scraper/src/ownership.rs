//! Conservative viewport ownership: any streamed VT may address any visible row.
#[derive(Debug, Default)]
pub struct Ownership {
    vt: bool,
}
impl Ownership {
    pub fn streamed(&mut self) {
        self.vt = true;
    }
    /// A synchronized model-to-native transfer has completed before legacy output resumes.
    pub fn native_synchronized(&mut self) {
        self.vt = false;
    }
    #[must_use]
    pub fn vt(&self) -> bool {
        self.vt
    }
    /// Handoff requires the queue to be empty and every VT writer to have left
    /// virtual VT mode or exited. The caller then repaints the complete viewport.
    pub fn reconcile(&mut self, queue_empty: bool, live_vt_writer: bool) -> bool {
        if self.vt && queue_empty && !live_vt_writer {
            self.vt = false;
            return true;
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::Ownership;
    #[test]
    fn pending_vt_and_other_writers_hold_ownership() {
        let mut owner = Ownership::default();
        owner.streamed();
        assert!(!owner.reconcile(false, false));
        assert!(owner.vt());
        assert!(!owner.reconcile(true, true));
        assert!(owner.vt());
        assert!(owner.reconcile(true, false));
        assert!(!owner.vt());
        assert!(!owner.reconcile(true, false));
    }
}
