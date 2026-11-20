//! Session-wide mode publication. Entries never move or recycle during a session.
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
/// Cap covers distinct output buffers; handle aliases reuse an existing identity.
pub const BUFFER_COUNT: usize = 256;
const FEATURE_IMPLICIT_VT: u32 = 16;
const FEATURE_SCRAPE_ONLY: u32 = 32;
const MODE_IMPLICIT_VT: u32 = 8;
/// The application's requested VT stays, but the buffer was lent to native cells.
const MODE_LENT: u32 = 16;
/// Session output policy chosen by the agent before any producer attaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// Producers own VT only when the application enables it (Windows 10 scraper).
    Explicit,
    /// Win7 default: an escape or UTF-8 write hands the buffer to the VT stream.
    Implicit,
    /// Win7 `v7-win7-vt = false`: never take VT ownership; the scraper reads
    /// every write from native console cells, as on a plain Win7 conhost.
    ScrapeOnly,
}
impl Output {
    /// Map the agent's command-line policy word. Only Win7 lacks native VT, so
    /// only Win7 implicit or scrape-only policies change producer ownership.
    #[must_use]
    pub fn from_agent(argument: Option<&str>, win7: bool) -> Self {
        match (win7, argument) {
            (false, _) => Self::Explicit,
            (true, Some("vt")) => Self::Implicit,
            (true, _) => Self::ScrapeOnly,
        }
    }
}
/// What a buffer's VT owner does when it starts a child the hook cannot attach to
/// (MSYS/Cygwin programs, WOW64 children): that child writes native cells, which
/// the scraper only reads while the buffer is native-owned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handoff {
    /// The buffer is native already, or VT can never own it.
    Keep,
    /// An implicit VT stream owns it: end that stream.
    Implicit,
    /// The application requested VT: lend the screen to native output while
    /// keeping the requested mode, so the owner's next mode barrier reclaims it.
    Lend,
}
/// Atomics contain integers only and are naturally aligned in the shared mapping.
#[derive(Debug)]
#[repr(C)]
pub struct Modes {
    features: AtomicU32,
    reader: AtomicU32,
    legacy: [AtomicU64; BUFFER_COUNT],
    legacy_ack: [AtomicU64; BUFFER_COUNT],
    next: AtomicU32,
    active: AtomicU32,
    entries: [AtomicU32; BUFFER_COUNT],
    positions: [AtomicU64; BUFFER_COUNT],
    acknowledged: [AtomicU64; BUFFER_COUNT],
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
            features: AtomicU32::new(1),
            reader: AtomicU32::new(0),
            legacy: [const { AtomicU64::new(0) }; BUFFER_COUNT],
            legacy_ack: [const { AtomicU64::new(0) }; BUFFER_COUNT],
            next: AtomicU32::new(0),
            active: AtomicU32::new(0),
            entries: [const { AtomicU32::new(0) }; BUFFER_COUNT],
            positions: [const { AtomicU64::new(0) }; BUFFER_COUNT],
            acknowledged: [const { AtomicU64::new(0) }; BUFFER_COUNT],
        }
    }
    /// Arm notifications only when the listener needs an immediate wake.
    pub fn claim_reader(&self, process: u32) -> bool {
        self.reader.load(Ordering::Acquire) != process
            && self.reader.swap(process, Ordering::AcqRel) != process
    }
    /// Arm notifications only when the listener needs an immediate wake.
    pub fn arm(&self, armed: bool) {
        if armed {
            self.features.fetch_or(1, Ordering::AcqRel);
        } else {
            self.features.fetch_and(!1, Ordering::AcqRel);
        }
    }
    #[must_use]
    pub fn wake(&self, empty: bool, pressure: bool) -> bool {
        pressure || (empty && self.features.fetch_and(!1, Ordering::AcqRel) & 1 != 0)
    }
    pub fn enable_integration(&self) {
        self.features.fetch_or(4, Ordering::Release);
    }
    #[must_use]
    pub fn integrated(&self) -> bool {
        self.features.load(Ordering::Acquire) & 4 != 0
    }
    /// Publish the session policy; call once before starting any producers.
    pub fn apply(&self, output: Output) {
        match output {
            Output::Explicit => {}
            Output::Implicit => self.enable_implicit_vt(),
            Output::ScrapeOnly => {
                self.features
                    .fetch_or(FEATURE_SCRAPE_ONLY, Ordering::Release);
            }
        }
    }
    #[must_use]
    pub fn scrape_only(&self) -> bool {
        self.features.load(Ordering::Acquire) & FEATURE_SCRAPE_ONLY != 0
    }
    pub fn enable_implicit_vt(&self) {
        self.features
            .fetch_or(FEATURE_IMPLICIT_VT, Ordering::Release);
    }
    #[must_use]
    pub fn implicit_vt(&self) -> bool {
        self.features.load(Ordering::Acquire) & FEATURE_IMPLICIT_VT != 0
    }
    pub fn enable_credit(&self) {
        self.features.fetch_or(8, Ordering::Release);
    }
    #[must_use]
    pub fn credit(&self) -> bool {
        self.features.load(Ordering::Acquire) & 8 != 0
    }
    /// Opt in only when the listener independently consumes coalesced activity.
    pub fn enable_legacy(&self) {
        self.features.fetch_or(2, Ordering::Release);
    }
    /// One committed atomic contains the LF total modulo 2^32 and an activity tag.
    /// Pending LF is bounded below 2^20; overflow/contention uses the ordinary queue.
    pub fn legacy_notify(&self, identity: u64, count: u32) -> bool {
        if self.features.load(Ordering::Acquire) & 2 == 0 {
            return false;
        }
        let Some(index) = identity
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
        else {
            return false;
        };
        let (Some(slot), Some(ack)) = (self.legacy.get(index), self.legacy_ack.get(index)) else {
            return false;
        };
        for _ in 0..8 {
            let value = slot.load(Ordering::Relaxed);
            let pending = low(value).wrapping_sub(low(ack.load(Ordering::Acquire)));
            if u64::from(pending) + u64::from(count) >= 1 << 20 {
                return false;
            }
            let next = value.wrapping_add((1_u64 << 32) + u64::from(count));
            if slot
                .compare_exchange(value, next, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                return true;
            }
        }
        false
    }
    /// Single listener only; atomically acknowledge exactly the committed prefix read.
    pub fn take_legacy(&self) -> (bool, u64) {
        let mut dirty = false;
        let mut line_feeds = 0_u64;
        for (slot, ack) in self.legacy.iter().zip(&self.legacy_ack) {
            let value = slot.load(Ordering::Acquire);
            let old = ack.swap(value, Ordering::AcqRel);
            dirty |= old != value;
            line_feeds += u64::from(low(value).wrapping_sub(low(old)));
        }
        (dirty, line_feeds)
    }
    #[must_use]
    pub fn legacy_pending(&self) -> bool {
        self.legacy
            .iter()
            .zip(&self.legacy_ack)
            .any(|(slot, ack)| slot.load(Ordering::Acquire) != ack.load(Ordering::Acquire))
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
        self.set_options(identity, enabled, false)
    }
    /// Publish VT and delayed-wrap together, so concurrent setters cannot tear the mode.
    pub fn set_options(&self, identity: u64, enabled: bool, no_return: bool) -> bool {
        let Some(entry) = self.entry(identity) else {
            return false;
        };
        if enabled && self.scrape_only() {
            return false;
        }
        let requested = 2 | u32::from(enabled) | (u32::from(enabled && no_return) << 2);
        entry
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |mode| {
                (mode & 2 != 0).then_some((mode & MODE_IMPLICIT_VT) | requested)
            })
            .is_ok()
    }
    /// An escape activated the VT stream independently of the requested mode.
    pub fn activate_implicit_vt(&self, identity: u64) -> bool {
        self.implicit_vt()
            && self.entry(identity).is_some_and(|entry| {
                entry
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |mode| {
                        (mode & 2 != 0).then_some(mode | MODE_IMPLICIT_VT)
                    })
                    .is_ok()
            })
    }
    pub fn clear_implicit_vt(&self, identity: u64) {
        if let Some(entry) = self.entry(identity) {
            entry.fetch_and(!MODE_IMPLICIT_VT, Ordering::AcqRel);
        }
    }
    #[must_use]
    pub fn implicit_active(&self, identity: u64) -> bool {
        self.entry(identity)
            .is_some_and(|entry| entry.load(Ordering::Acquire) & MODE_IMPLICIT_VT != 0)
    }
    #[must_use]
    pub fn unhooked_child(&self, identity: u64) -> Handoff {
        if self.implicit_vt() && self.implicit_active(identity) && self.get(identity) == Some(false)
        {
            Handoff::Implicit
        } else if !self.scrape_only() && self.get(identity) == Some(true) {
            Handoff::Lend
        } else {
            Handoff::Keep
        }
    }
    /// A native cell write (`WriteConsoleOutput*`) on this buffer: those cells
    /// never reach a VT stream, so a VT-owned buffer goes native first. Once lent,
    /// later cell writes need no barrier until the owner sets its mode again.
    #[must_use]
    pub fn native_cells(&self, identity: u64) -> Handoff {
        let lent = self
            .entry(identity)
            .is_some_and(|entry| entry.load(Ordering::Acquire) & MODE_LENT != 0);
        match self.unhooked_child(identity) {
            Handoff::Lend if lent => Handoff::Keep,
            handoff => handoff,
        }
    }
    /// Mark the buffer lent to native output; false if it already was.
    pub fn lend(&self, identity: u64) -> bool {
        self.entry(identity).is_some_and(|entry| {
            entry
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |mode| {
                    (mode & 2 != 0 && mode & MODE_LENT == 0).then_some(mode | MODE_LENT)
                })
                .is_ok()
        })
    }
    /// The listener took the buffer back for VT.
    pub fn end_lend(&self, identity: u64) {
        if let Some(entry) = self.entry(identity) {
            entry.fetch_and(!MODE_LENT, Ordering::AcqRel);
        }
    }
    #[must_use]
    pub fn output_vt(&self, identity: u64) -> Option<bool> {
        let mode = self.entry(identity)?.load(Ordering::Acquire);
        (mode & 2 != 0).then_some(mode & (1 | MODE_IMPLICIT_VT) != 0)
    }
    #[must_use]
    pub fn no_return(&self, identity: u64) -> bool {
        self.entry(identity)
            .is_some_and(|entry| entry.load(Ordering::Acquire) & 7 == 7)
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
    /// Publish the listener's terminal cursor after processing an ordered barrier.
    pub fn answer(&self, identity: u64, sequence: u64, position: u64) -> bool {
        let Some(index) = identity
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
        else {
            return false;
        };
        let (Some(position_slot), Some(ack)) =
            (self.positions.get(index), self.acknowledged.get(index))
        else {
            return false;
        };
        position_slot.store(position, Ordering::Relaxed);
        ack.store(sequence, Ordering::Release);
        true
    }
    #[must_use]
    pub fn answered(&self, identity: u64, sequence: u64) -> Option<u64> {
        let index = usize::try_from(identity.checked_sub(1)?).ok()?;
        if self.acknowledged.get(index)?.load(Ordering::Acquire) < sequence {
            return None;
        }
        Some(self.positions.get(index)?.load(Ordering::Relaxed))
    }
    fn entry(&self, identity: u64) -> Option<&AtomicU32> {
        let index = usize::try_from(identity.checked_sub(1)?).ok()?;
        self.entries.get(index)
    }
}

fn low(value: u64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_activity_and_acknowledgment_never_lose_counts() {
        extern crate std;
        use std::{sync::Arc, thread};
        let modes = Arc::new(Modes::new());
        let buffer = modes.allocate().unwrap();
        modes.enable_legacy();
        let live = Arc::new(AtomicU32::new(4));
        let fallback = Arc::new(AtomicU64::new(0));
        let mut workers = std::vec::Vec::new();
        for _ in 0..4 {
            let modes = modes.clone();
            let live = live.clone();
            let fallback = fallback.clone();
            workers.push(thread::spawn(move || {
                for _ in 0..25000 {
                    if !modes.legacy_notify(buffer, 1) {
                        fallback.fetch_add(1, Ordering::Relaxed);
                    }
                }
                live.fetch_sub(1, Ordering::Release);
            }));
        }
        let mut received = 0;
        for _ in 0..1_000_000 {
            received += modes.take_legacy().1;
            if live.load(Ordering::Acquire) == 0 {
                break;
            }
            thread::yield_now();
        }
        for worker in workers {
            worker.join().unwrap();
        }
        received += modes.take_legacy().1;
        assert_eq!(received + fallback.load(Ordering::Acquire), 100_000);
        assert!(!modes.legacy_pending());
    }
    #[test]
    fn coalesced_activity_keeps_exact_lf_and_zero_lf_final_wake() {
        let modes = Modes::new();
        let id = modes.allocate().unwrap();
        assert!(!modes.legacy_notify(id, 3));
        modes.enable_legacy();
        for _ in 0..1000 {
            assert!(modes.legacy_notify(id, 3));
        }
        assert!(modes.legacy_pending());
        assert_eq!(modes.take_legacy(), (true, 3000));
        assert!(!modes.legacy_pending());
        assert!(modes.legacy_notify(id, 0));
        assert_eq!(modes.take_legacy(), (true, 0));
        assert_eq!(modes.take_legacy(), (false, 0));
        assert!(!modes.legacy_notify(id, 1 << 20));
    }
    #[test]
    fn scrape_only_never_publishes_vt_ownership() {
        let modes = Modes::new();
        let id = modes.allocate().unwrap();
        modes.apply(Output::ScrapeOnly);
        assert!(modes.scrape_only());
        assert!(!modes.implicit_vt());
        assert!(!modes.set_options(id, true, true));
        assert!(!modes.activate_implicit_vt(id));
        assert_eq!(modes.output_vt(id), Some(false));
        assert!(!modes.no_return(id));
        assert!(modes.set(id, false));
        assert_eq!(modes.get(id), Some(false));
    }
    #[test]
    fn output_policy_keeps_vt_ownership_outside_scrape_only() {
        let implicit = Modes::new();
        let id = implicit.allocate().unwrap();
        implicit.apply(Output::Implicit);
        assert!(!implicit.scrape_only());
        assert!(implicit.activate_implicit_vt(id));
        assert_eq!(implicit.output_vt(id), Some(true));
        let explicit = Modes::new();
        let id = explicit.allocate().unwrap();
        explicit.apply(Output::Explicit);
        assert!(!explicit.scrape_only());
        assert!(!explicit.activate_implicit_vt(id));
        assert!(explicit.set_options(id, true, false));
        assert_eq!(explicit.output_vt(id), Some(true));
    }
    #[test]
    fn an_unhooked_child_gets_native_output_from_any_vt_owner() {
        // Bug 8: nu (explicit VT) starts Git's MSYS less, which the hook cannot
        // attach to. Its native writes are only visible once the buffer is native.
        let implicit = Modes::new();
        let id = implicit.allocate().unwrap();
        implicit.apply(Output::Implicit);
        assert_eq!(implicit.unhooked_child(id), Handoff::Keep);
        assert!(implicit.activate_implicit_vt(id));
        assert_eq!(implicit.unhooked_child(id), Handoff::Implicit);
        let explicit = Modes::new();
        let id = explicit.allocate().unwrap();
        explicit.apply(Output::Implicit);
        assert!(explicit.set_options(id, true, false));
        assert_eq!(explicit.unhooked_child(id), Handoff::Lend);
        // Lending keeps the owner's requested mode: its next mode barrier reclaims.
        assert_eq!(explicit.output_vt(id), Some(true));
        assert!(explicit.set_options(id, false, false));
        assert_eq!(explicit.unhooked_child(id), Handoff::Keep);
        let scraped = Modes::new();
        let id = scraped.allocate().unwrap();
        scraped.apply(Output::ScrapeOnly);
        assert!(!scraped.set_options(id, true, false));
        assert_eq!(scraped.unhooked_child(id), Handoff::Keep);
        assert_eq!(Modes::new().unhooked_child(7), Handoff::Keep);
    }
    #[test]
    fn native_cells_lend_an_explicit_vt_buffer_once_until_the_owner_sets_its_mode() {
        // Vim 9 on Win7 enables VT processing, which the hook grants virtually,
        // then draws with WriteConsoleOutputCharacterW: native cells VT never sees.
        let modes = Modes::new();
        let id = modes.allocate().unwrap();
        modes.apply(Output::Implicit);
        assert_eq!(modes.native_cells(id), Handoff::Keep);
        assert!(modes.set_options(id, true, false));
        assert_eq!(modes.native_cells(id), Handoff::Lend);
        assert!(modes.lend(id));
        assert!(!modes.lend(id));
        // Lent: later cell writes need no barrier, the requested mode stays.
        assert_eq!(modes.native_cells(id), Handoff::Keep);
        assert_eq!(modes.output_vt(id), Some(true));
        // An unhooked child still gets its own lend, for its lifetime.
        assert_eq!(modes.unhooked_child(id), Handoff::Lend);
        // The owner setting its mode again ends the lend.
        assert!(modes.set_options(id, true, false));
        assert_eq!(modes.native_cells(id), Handoff::Lend);
        assert!(modes.lend(id));
        modes.end_lend(id);
        assert_eq!(modes.native_cells(id), Handoff::Lend);
    }
    #[test]
    fn agent_argument_selects_scrape_only_only_on_win7() {
        assert_eq!(Output::from_agent(Some("vt"), true), Output::Implicit);
        assert_eq!(Output::from_agent(Some("native"), true), Output::ScrapeOnly);
        assert_eq!(Output::from_agent(None, true), Output::ScrapeOnly);
        assert_eq!(Output::from_agent(Some("vt"), false), Output::Explicit);
        assert_eq!(Output::from_agent(Some("native"), false), Output::Explicit);
    }
    #[test]
    fn delayed_wrap_is_shared_only_with_vt() {
        let modes = Modes::new();
        let id = modes.allocate().unwrap();
        assert!(modes.set_options(id, true, true));
        assert_eq!(modes.get(id), Some(true));
        assert!(modes.no_return(id));
        assert!(modes.set_options(id, true, false));
        assert!(!modes.no_return(id));
        assert!(modes.set_options(id, false, true));
        assert_eq!(modes.get(id), Some(false));
        assert!(!modes.no_return(id));
    }
    #[test]
    fn cursor_barrier_requires_matching_sequence() {
        let modes = Modes::new();
        let buffer = modes.allocate().unwrap();
        assert_eq!(modes.answered(buffer, 1), None);
        assert!(modes.answer(buffer, 10, 0x0001_0002));
        assert_eq!(modes.answered(buffer, 10), Some(0x0001_0002));
        assert_eq!(modes.answered(buffer, 11), None);
        assert!(modes.set(buffer, false));
        assert_eq!(modes.answered(buffer, 10), Some(0x0001_0002));
        assert!(!modes.answer(0, 11, 0));
    }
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
