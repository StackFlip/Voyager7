//! Program progress per tab: OSC 9;4 reports and `ConEmu` title percentages
//! (`v7_core::progress`), drawn as a bar along the top of the terminal, as
//! marks on background tabs and on the taskbar button.
use v7_core::{
    notifications::Notifications,
    progress::{Progress, Shown, Tone},
};

/// Bounce animation frame interval while the active tab's bar bounces.
pub const FRAME_MS: u32 = 16;

#[derive(Debug, Default)]
pub struct TabProgress {
    osc: Progress,
    /// The title's `[N%]` percentage.
    title: Option<u8>,
    /// Title generation the percentage was read at.
    title_serial: u64,
}
impl TabProgress {
    /// Apply the terminal's new reports at `now`, time out a stale one and
    /// re-read the title when it changed; returns what the tab shows.
    pub fn update(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        settings: Notifications,
        now: u64,
    ) -> Option<Shown> {
        let enabled = settings.bar();
        let mut reported = false;
        let osc = &mut self.osc;
        terminal.progress_reports(|report| {
            reported = true;
            if enabled {
                osc.report(report, now);
            }
        });
        if !enabled {
            self.osc.clear();
        }
        self.osc.expire(now);
        let serial = terminal.title_serial();
        // A reset reports removal and clears the title without a title event.
        if reported || serial != self.title_serial {
            self.title_serial = serial;
            self.title = v7_core::progress::title(&terminal.inspector_screen().title);
        }
        if !enabled {
            return None;
        }
        v7_core::progress::effective(self.osc.shown(), self.title, settings.titles())
    }
    /// When the bar started bouncing, for its animation phase.
    pub fn since(&self) -> u64 {
        self.osc.since()
    }
    /// When an OSC 9;4 report times out.
    pub fn deadline(&self) -> Option<u64> {
        self.osc.deadline()
    }
}

/// Windows' progress colours: the system accent, error red and paused amber,
/// as the taskbar shows them.
pub fn color(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Normal => crate::platform::accent(),
        Tone::Error => [232, 17, 35],
        Tone::Paused => [255, 185, 0],
    }
}

/// The bar along the top of the terminal, in surface pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub color: [u8; 3],
    pub x: u32,
    pub width: u32,
    pub thickness: u32,
}

/// The active tab's bar across `width` pixels: two pixels at 96 DPI, scaled.
pub fn bar(shown: Option<Shown>, since: u64, now: u64, width: u32, dpi: u16) -> Option<Bar> {
    let shown = shown?;
    let (x, width) = v7_core::progress::bar(shown, width, now.saturating_sub(since));
    Some(Bar {
        color: color(shown.tone),
        x,
        width,
        thickness: ((u32::from(dpi) * 2 + 48) / 96).max(2),
    })
}

/// Next wakeup: animation frames while bouncing, else the earliest timeout.
pub fn wakeup(bouncing: bool, deadline: Option<u64>, now: u64) -> Option<u32> {
    if bouncing {
        return Some(FRAME_MS);
    }
    deadline.map(|d| {
        u32::try_from(d.saturating_sub(now))
            .unwrap_or(u32::MAX)
            .max(1)
    })
}
