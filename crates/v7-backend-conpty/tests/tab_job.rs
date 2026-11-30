//! A Voyager7 started from a Windows 7 tab is in that tab's job; its own first
//! tab's agent must be able to leave it (Windows 7 has no nested jobs).
#[path = "../src/scraper_job.rs"]
mod scraper_job;
use scraper_job::{LIMITS, agent_attempts};

const KILL_ON_JOB_CLOSE: u32 = 0x2000;
const BREAKAWAY_OK: u32 = 0x0800;
const SILENT_BREAKAWAY_OK: u32 = 0x1000;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
const AGENT: u32 = 0x10 | 0x4 | 0x0008_0000;

#[test]
fn a_tab_job_ends_its_programs_and_lets_a_nested_agent_leave() {
    assert_eq!(LIMITS & KILL_ON_JOB_CLOSE, KILL_ON_JOB_CLOSE);
    assert_eq!(LIMITS & BREAKAWAY_OK, BREAKAWAY_OK);
    // The shell's programs stay in the job unless they ask to leave it.
    assert_eq!(LIMITS & SILENT_BREAKAWAY_OK, 0);
}

#[test]
fn an_agent_starts_outside_its_creators_job_then_inside_it() {
    let [first, second] = agent_attempts(AGENT);
    assert_eq!(first, AGENT | CREATE_BREAKAWAY_FROM_JOB);
    assert_eq!(second, AGENT);
}
