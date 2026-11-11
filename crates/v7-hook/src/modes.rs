//! Session-wide mode publication. Entries never move or recycle during a session.
use core::sync::atomic::{AtomicU32, Ordering};
/// Cap covers distinct output buffers; handle aliases reuse an existing identity.
pub const BUFFER_COUNT: usize = 256;
/// Atomics contain integers only and are naturally aligned in the shared mapping.
#[derive(Debug)]
#[repr(C)]
pub struct Modes {
    next: AtomicU32,
    active: AtomicU32,
    entries: [AtomicU32; BUFFER_COUNT],
}
impl Default for Modes {
    fn default() -> Self {
        Self::new()
    }
}
impl Modes {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next: AtomicU32::new(0),
            active: AtomicU32::new(0),
            entries: [const { AtomicU32::new(0) }; BUFFER_COUNT],
        }
    }
    /// Reserve an immutable identity. Failed writers can leave holes, never live entry reuse.
    #[must_use]
    pub fn allocate(&self) -> Option<u64> {
        for _ in 0..=BUFFER_COUNT {
            let next = self.next.load(Ordering::Relaxed);
            let entry = self.entries.get(next as usize)?;
            if self
                .next
                .compare_exchange(next, next + 1, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                entry.store(2, Ordering::Release);
                return Some(u64::from(next) + 1);
            }
        }
        None
    }
    /// Publish a mode change across processes and all registered aliases.
    pub fn set(&self, identity: u64, enabled: bool) -> bool {
        let Some(entry) = self.entry(identity) else {
            return false;
        };
        if entry.load(Ordering::Acquire) & 2 == 0 {
            return false;
        }
        entry.store(2 | u32::from(enabled), Ordering::Release);
        true
    }
    /// Read without a syscall; published entries are never reclaimed while mapped.
    #[must_use]
    pub fn get(&self, identity: u64) -> Option<bool> {
        let entry = self.entry(identity)?;
        let value = entry.load(Ordering::Acquire);
        if value & 2 == 0 {
            None
        } else {
            Some(value & 1 != 0)
        }
    }
    /// Publish the known active buffer after a successful native switch.
    #[must_use]
    pub fn set_active(&self, identity: u64) -> bool {
        if identity == 0 {
            self.active.store(0, Ordering::Release);
            return true;
        }
        if self.get(identity).is_none() {
            return false;
        }
        let Ok(identity) = u32::try_from(identity) else {
            return false;
        };
        self.active.store(identity, Ordering::Release);
        true
    }
    /// Return the active buffer identity when the listener has established ownership.
    #[must_use]
    pub fn active(&self) -> Option<u64> {
        let identity = self.active.load(Ordering::Acquire);
        if identity == 0 {
            None
        } else {
            Some(u64::from(identity))
        }
    }
    fn entry(&self, identity: u64) -> Option<&AtomicU32> {
        let index = usize::try_from(identity.checked_sub(1)?).ok()?;
        self.entries.get(index)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_observe_one_session_mode() {
        let modes = Modes::new();
        let first = modes.allocate().unwrap_or(0);
        let other = modes.allocate().unwrap_or(0);
        assert_ne!(first, 0);
        assert_ne!(first, other);
        assert_eq!(modes.get(first), Some(false));
        assert!(modes.set(first, true));
        assert_eq!(modes.get(first), Some(true));
        assert_eq!(modes.get(other), Some(false));
        assert!(modes.set(first, false));
        assert_eq!(modes.get(first), Some(false));
    }
    #[test]
    fn full_table_never_reuses_or_accepts_unknown_identity() {
        let modes = Modes::new();
        assert!(!modes.set(1, true));
        assert_eq!(modes.get(0), None);
        for _ in 0..BUFFER_COUNT {
            assert!(modes.allocate().is_some());
        }
        assert_eq!(modes.allocate(), None);
        assert_eq!(modes.get(257), None);
        assert!(!modes.set(257, true));
    }
}
