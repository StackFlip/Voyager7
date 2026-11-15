//! Optional measurement counters. Production builds compile recording to no-ops.
pub const COUNT: usize = 30;
/// Diagnostic switches exist only in instrumented builds.
pub const ENABLED: bool = cfg!(feature = "profiling");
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
pub const INIT_OPEN_TICKS: usize = 22;
pub const INIT_INSTALL_TICKS: usize = 23;
pub const INIT_PATCH_TICKS: usize = 24;
pub const INIT_TOTAL_TICKS: usize = 25;
pub const INIT_SECURITY_TICKS: usize = 26;
pub const INIT_MODULES: usize = 27;
pub const ACCESS_CALLS: usize = 28;
pub const ACCESS_TICKS: usize = 29;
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
/// Process-local security-descriptor time, flushed by the initializer once a mapping exists.
#[cfg(feature = "profiling")]
static SECURITY: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
#[inline]
pub fn security(elapsed: u64) {
    #[cfg(feature = "profiling")]
    SECURITY.fetch_add(elapsed, core::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "profiling"))]
    let _ = elapsed;
}
#[must_use]
#[inline]
pub fn security_snapshot() -> u64 {
    #[cfg(feature = "profiling")]
    {
        SECURITY.load(core::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(feature = "profiling"))]
    {
        0
    }
}
/// Processor timestamp: unlike the Windows 7 guest's performance counter it
/// does not leave the virtual machine, so per-call stages stay measurable.
#[must_use]
#[inline]
pub fn ticks() -> u64 {
    #[cfg(all(target_arch = "x86_64", feature = "profiling"))]
    {
        // SAFETY: RDTSC has no memory operands and is available on every x64 processor.
        #[allow(unused_unsafe)]
        unsafe {
            core::arch::x86_64::_rdtsc()
        }
    }
    #[cfg(not(all(target_arch = "x86_64", feature = "profiling")))]
    {
        0
    }
}
