//! The job a Windows 7 tab's console agent and everything it starts run in.
//!
//! Closing the tab ends the job, so the shell and the programs it started end
//! with it. A Voyager7 started from that shell is in the job too, and Windows
//! 7 has no nested jobs: its own first tab's agent could not join a job of its
//! own, so the agent was ended and that Voyager7 exited without a window. The
//! tab's job therefore lets a process leave it when asked, and an agent is
//! started outside its creator's job (it joins its own one right after).

/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK`: not
/// `SILENT_BREAKAWAY_OK`, which would let the shell's programs leave the job
/// without asking for it.
pub const LIMITS: u32 = 0x2000 | 0x0800;

/// `CREATE_BREAKAWAY_FROM_JOB`.
const BREAKAWAY: u32 = 0x0100_0000;

/// The creation flags to try, in order, for a tab's agent: outside the
/// creator's job, then (refused by a job Voyager7 did not create, which does
/// not allow it) inside it as before. Outside any job the first one is the
/// same as `flags`.
#[must_use]
pub const fn agent_attempts(flags: u32) -> [u32; 2] {
    [flags | BREAKAWAY, flags]
}
