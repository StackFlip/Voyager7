//! Optional measurement counters. Production builds compile recording to no-ops.
pub const COUNT: usize = 22;
pub const LEGACY_CALLS: usize = 0;
pub const NATIVE_CALLS: usize = 1;
pub const NATIVE_UNITS: usize = 2;
pub const NATIVE_TICKS: usize = 3;
pub const PLAN_TICKS: usize = 4;
pub const COMMIT_TICKS: usize = 5;
pub const CALL_LOCK_TICKS: usize = 6;
pub const CREDIT_WAIT_TICKS: usize = 7;
pub const CREDIT_WAITS: usize = 8;
pub const ACQUISITIONS: usize = 9;
pub const ACQUIRE_TICKS: usize = 10;
pub const CREDIT_EXHAUSTED: usize = 11;
pub const UNINITIALIZED: usize = 12;
pub const UNTRUSTED: usize = 13;
pub const NOTIFY_TICKS: usize = 14;
pub const CALL_ITERATIONS: usize = 15;
pub const LEGACY_TICKS: usize = 16;
pub const LOCAL_CONTENTIONS: usize = 17;
pub const CALL_CONTENTIONS: usize = 18;
pub const ACQUIRE_BUSY: usize = 19;
pub const PROPAGATE_TICKS: usize = 20;
pub const PROPAGATIONS: usize = 21;
pub const INJECTION_STAGES: usize = 5;
#[cfg(feature = "profiling")]
static INJECTION: [core::sync::atomic::AtomicU64; INJECTION_STAGES] =
    [const { core::sync::atomic::AtomicU64::new(0) }; INJECTION_STAGES];
#[inline]
pub fn injection(stage: usize, elapsed: u64) {
    #[cfg(feature = "profiling")]
    if let Some(value) = INJECTION.get(stage) {
        value.fetch_add(elapsed, core::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(not(feature = "profiling"))]
    let _ = (stage, elapsed);
}
#[cfg(feature = "profiling")]
#[must_use]
pub fn injection_snapshot() -> [u64; INJECTION_STAGES] {
    INJECTION
        .each_ref()
        .map(|value| value.load(core::sync::atomic::Ordering::Relaxed))
}
#[must_use]
#[inline]
pub fn ticks() -> u64 {
    #[cfg(all(windows, feature = "profiling"))]
    {
        let mut counter = 0;
        // SAFETY: Writable native counter storage.
        unsafe {
            windows_sys::Win32::System::Performance::QueryPerformanceCounter(&raw mut counter);
        }
        u64::try_from(counter).unwrap_or(0)
    }
    #[cfg(not(all(windows, feature = "profiling")))]
    {
        0
    }
}
