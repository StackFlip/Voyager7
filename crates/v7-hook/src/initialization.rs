//! Cross-process initialization argument and explicit coverage acknowledgment.

/// Wire version is independent of queue layout version.
pub const VERSION: u32 = 3;
/// Historical observer status, rejected by production injectors.
pub const LEGACY_OBSERVER: u32 = 1;
/// Required status after installing the production interception set without failures.
pub const READY: u32 = 3;

/// Fixed-width, pointer-free argument for the DLL's exported remote thread entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Initialization {
    pub version: u32,
    pub listener_pid: u32,
    pub names: [[u16; 64]; 4],
    pub inherited_modes: [u32; 2],
    pub inherited_buffers: [u64; 2],
    /// The injector's user-only descriptor; all zero makes the target query its own token.
    pub security: [u64; 16],
    pub modules: u32,
    pub slots: u32,
    pub failures: u32,
    /// Zero is pending, 1 is legacy observer, 2 is failure, 3 is the installed production interception set.
    pub status: u32,
}

impl Initialization {
    /// Construct from the listener's four fixed-width, NUL-terminated object names.
    #[must_use]
    pub const fn new(listener_pid: u32, names: [[u16; 64]; 4]) -> Self {
        Self {
            version: VERSION,
            listener_pid,
            names,
            inherited_modes: [0; 2],
            inherited_buffers: [0; 2],
            security: [0; 16],
            modules: 0,
            slots: 0,
            failures: 0,
            status: 0,
        }
    }

    /// Bind both standard output handles to a buffer owned and validated by the listener.
    /// The caller must have created the console and configured stdout/stderr to that same buffer.
    /// Obtain the identity from `Endpoint::allocate_buffer` before injecting any children.
    pub fn bind_standard_output(&mut self, identity: u64) {
        self.inherited_modes = [1; 2];
        self.inherited_buffers = [identity; 2];
    }

    /// Only an installed interception set with at least one slot acknowledges production success.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.version == VERSION
            && self.status == READY
            && self.modules > 0
            && self.slots > 0
            && self.failures == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loading_and_partial_coverage_never_acknowledge_success() {
        let mut report = Initialization::new(1, [[0; 64]; 4]);
        assert!(!report.ready());
        report.modules = 1;
        report.slots = 3;
        report.status = LEGACY_OBSERVER;
        assert!(!report.ready());
        report.status = READY;
        assert!(report.ready());
        report.failures = 1;
        assert!(!report.ready());
    }
}
