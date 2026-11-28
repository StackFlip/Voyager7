//! Per-surface command-finish notifications and the bell, as Ghostty's GTK
//! surface has them (`v7_core::command_finish`): OSC 133 commands timed and
//! judged, BEL rate-limited, and the bell's ringing state for the tab title.
use v7_core::command_finish::{BellLimit, CommandFinish, Finished, Timer};

/// The tab title mark while the bell rings (GTK `tab.zig`).
pub const RINGING: &str = "🔔 ";

#[derive(Debug, Default)]
pub struct SurfaceAlert {
    timer: Timer,
    limit: BellLimit,
    /// GTK's `bell-ringing`: a bell rang while the surface lacked the focus;
    /// cleared when it gets the focus.
    pub ringing: bool,
    /// It had the focus at the last update.
    focused: bool,
}

/// What a surface asks for this frame.
#[derive(Debug, Default)]
pub struct Alert {
    /// Ring the bell (its `system` and `attention` features).
    pub ring: bool,
    /// Send a desktop notification for this command.
    pub notify: Option<Finished>,
    /// The surface just got the focus: its notification goes.
    pub focus_gained: bool,
}

impl SurfaceAlert {
    /// Apply the terminal's OSC 133 steps and bells at `now`. `next` is the
    /// one-shot "Notify on Next Command Finish", turned off by every
    /// finished command (GTK).
    pub fn update(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        next: &mut bool,
        settings: &CommandFinish,
        focused: bool,
        now: u64,
    ) -> Alert {
        let mut alert = Alert {
            focus_gained: focused && !self.focused,
            ..Alert::default()
        };
        self.focused = focused;
        if focused {
            self.ringing = false;
        }
        let timer = &mut self.timer;
        terminal.command_marks(|mark| {
            let Some(finished) = timer.mark(mark, now) else {
                return;
            };
            let actions = settings.actions(finished, focused, core::mem::take(next));
            alert.ring |= actions.bell;
            if actions.notify {
                alert.notify = Some(finished);
            }
        });
        // Ghostty drops a BEL within 100 ms of the last one.
        if terminal.take_bell() && self.limit.ring(now) {
            alert.ring = true;
        }
        if alert.ring && !focused {
            self.ringing = true;
        }
        alert
    }
}
