//! Ghostty's `undo` for closed tabs and windows (`undo-timeout`): what a
//! close action takes away stays alive, its programs running, for the
//! timeout, and `undo` puts the latest back where it was. Ghostty does this
//! on macOS only; closing a split, and `redo`, are not undone here.
use super::{LiveWindow, Session, Tab, adopt_window, platform, rehome};
use alloc::vec::Vec;

/// Closed tabs and windows kept at once; the oldest goes first.
const UNDO_MAX: usize = 16;

struct Closed {
    /// The tabs and where each was.
    tabs: Vec<(Tab, usize)>,
    /// The window they were in (its handle), and where it was.
    home: usize,
    placement: Option<platform::placement::Placement>,
    /// A whole window was closed: it comes back as a window, with this tab
    /// active.
    window: bool,
    active: usize,
    until: u64,
}
#[derive(Default)]
pub(super) struct Undo {
    entries: Vec<Closed>,
}
fn home(w: &LiveWindow) -> usize {
    w.window.handle() as usize
}
impl Undo {
    fn push(&mut self, closed: Closed, windows: &[LiveWindow]) {
        if self.entries.len() == UNDO_MAX {
            // Its programs end now.
            drop(self.entries.remove(0));
        }
        assert!(self.entries.len() < UNDO_MAX);
        let wait = closed.until.saturating_sub(platform::fonts::milliseconds());
        if let Some(w) = windows.first() {
            w.window
                .wake(u32::try_from(wait).unwrap_or(u32::MAX).saturating_add(20));
        }
        self.entries.push(closed);
    }
    /// Keep the tabs close actions took out of `windows` since the last
    /// call; with a zero timeout they end at once.
    pub(super) fn collect(&mut self, windows: &mut [LiveWindow], timeout_ms: u64) {
        let until = platform::fonts::milliseconds().saturating_add(timeout_ms);
        let mut taken = Vec::new();
        for w in windows.iter_mut() {
            if w.tabs.closed.is_empty() {
                continue;
            }
            let tabs = core::mem::take(&mut w.tabs.closed);
            if timeout_ms == 0 {
                continue;
            }
            taken.push(Closed {
                tabs,
                home: home(w),
                placement: w.window.placement(),
                window: false,
                active: 0,
                until,
            });
        }
        for closed in taken {
            self.push(closed, windows);
        }
    }
    /// Keep a closed window's tabs; the window itself goes.
    pub(super) fn window(&mut self, mut w: LiveWindow, windows: &[LiveWindow], timeout_ms: u64) {
        if timeout_ms == 0 {
            return;
        }
        let mut tabs = Vec::with_capacity(w.tabs.items.len());
        let active = w.tabs.active;
        while let Some(tab) = w.tabs.take(0) {
            let index = tabs.len();
            tabs.push((tab, index));
        }
        if tabs.is_empty() {
            return;
        }
        let closed = Closed {
            tabs,
            home: home(&w),
            placement: w.window.placement(),
            window: true,
            active,
            until: platform::fonts::milliseconds().saturating_add(timeout_ms),
        };
        drop(w);
        self.push(closed, windows);
    }
    /// End what has waited past its timeout.
    pub(super) fn expire(&mut self) {
        let now = platform::fonts::milliseconds();
        self.entries.retain(|e| e.until > now);
    }
    /// `undo`: put the latest closed tabs back in their window, or a closed
    /// window back on the screen. False when there is nothing to undo.
    pub(super) fn undo(&mut self, windows: &mut Vec<LiveWindow>, session: Session<'_>) -> bool {
        self.expire();
        let Some(closed) = self.entries.pop() else {
            return false;
        };
        let target = (!closed.window)
            .then(|| windows.iter().position(|w| home(w) == closed.home))
            .flatten();
        if let Some(index) = target
            && let Some(w) = windows.get_mut(index)
        {
            // Back in reverse order of closing, each at its old place.
            for (mut tab, at) in closed.tabs.into_iter().rev() {
                rehome(&mut tab, &w.window, &w.scene, session);
                let at = at.min(w.tabs.items.len());
                w.tabs.items.insert(at, tab);
                w.tabs.active = at;
            }
            w.tabs.capture = true;
            w.changed = true;
            return true;
        }
        let Some(settings) = windows.first().map(|w| w.scene.settings.clone()) else {
            return false;
        };
        let mut tabs = closed.tabs.into_iter();
        let Some((first, _)) = tabs.next() else {
            return false;
        };
        let Ok(mut w) = adopt_window(first, session, settings, None) else {
            platform::debug("Voyager7: the closed window could not be opened again\n");
            return false;
        };
        if let Some(placement) = closed.placement {
            w.window.restore_placement(placement);
        }
        for (mut tab, _) in tabs {
            rehome(&mut tab, &w.window, &w.scene, session);
            w.tabs.items.push(tab);
        }
        w.tabs.active = closed.active.min(w.tabs.items.len() - 1);
        w.tabs.capture = true;
        w.changed = true;
        windows.push(w);
        true
    }
}
