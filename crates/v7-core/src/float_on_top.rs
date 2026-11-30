//! `toggle_window_float_on_top`: the state a toggle asks for, and the state
//! left to apply when Windows refuses it.
//!
//! Windows 7 does not raise a window above another program's foreground
//! window: `SetWindowPos(HWND_TOPMOST)` leaves a background window as it is.
//! A toggle that did not take is kept and applied once the window has the
//! foreground again, and a second toggle before then cancels it, so toggling
//! twice always ends where it began.

/// One window's float-on-top request that Windows has not applied yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FloatOnTop {
    pending: Option<bool>,
    /// The window had the foreground when last asked (`applied`, `tick`).
    foreground: bool,
}

impl FloatOnTop {
    /// The state a toggle asks for; `topmost`: whether the window is topmost
    /// now. A request still pending counts as the current state.
    pub fn toggle(&mut self, topmost: bool) -> bool {
        !self.pending.take().unwrap_or(topmost)
    }
    /// After asking Windows for `wanted`: keep it when the window is not
    /// `topmost` as asked. `foreground`: the window has the foreground now.
    pub fn applied(&mut self, wanted: bool, topmost: bool, foreground: bool) {
        self.pending = (topmost != wanted).then_some(wanted);
        self.foreground = foreground;
    }
    /// While a request is pending, each tick: whether the window has the
    /// foreground. Returns the state to ask for again when it just gained it
    /// (once per gain, so a refusal in the foreground does not repeat).
    pub fn tick(&mut self, foreground: bool) -> Option<bool> {
        let gained = foreground && !self.foreground;
        self.foreground = foreground;
        self.pending.filter(|_| gained)
    }
    /// The state a toggle did not apply yet.
    #[must_use]
    pub fn pending(self) -> Option<bool> {
        self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::FloatOnTop;

    /// Windows that applies every request (Windows 10, or the foreground
    /// window on Windows 7).
    #[test]
    fn applied_toggles_flip_the_window() {
        let mut float = FloatOnTop::default();
        let on = float.toggle(false);
        assert!(on);
        float.applied(on, true, true);
        assert_eq!(float.pending(), None);
        let off = float.toggle(true);
        assert!(!off);
        float.applied(off, false, true);
        assert_eq!(float.pending(), None);
        assert_eq!(float.tick(true), None);
    }

    /// Windows 7 refuses topmost for a background window: the request waits
    /// until the window has the foreground, then applies once.
    #[test]
    fn refused_request_applies_when_the_window_gains_the_foreground() {
        let mut float = FloatOnTop::default();
        let on = float.toggle(false);
        float.applied(on, false, false);
        assert_eq!(float.pending(), Some(true));
        assert_eq!(float.tick(false), None);
        assert_eq!(float.tick(true), Some(true));
        float.applied(true, true, true);
        assert_eq!(float.pending(), None);
        assert_eq!(float.tick(true), None);
    }

    /// A request refused even in the foreground is asked again only after
    /// the window loses and regains the foreground, never every tick.
    #[test]
    fn refusal_in_the_foreground_does_not_repeat() {
        let mut float = FloatOnTop::default();
        let on = float.toggle(false);
        float.applied(on, false, true);
        assert_eq!(float.tick(true), None);
        assert_eq!(float.tick(false), None);
        assert_eq!(float.tick(true), Some(true));
        float.applied(true, false, true);
        assert_eq!(float.tick(true), None);
    }

    /// Toggling twice in the background restores the normal z-order: the
    /// second toggle cancels the first instead of asking for topmost again.
    #[test]
    fn second_toggle_cancels_a_refused_one() {
        let mut float = FloatOnTop::default();
        let on = float.toggle(false);
        float.applied(on, false, false);
        let off = float.toggle(false);
        assert!(!off);
        float.applied(off, false, false);
        assert_eq!(float.pending(), None);
        assert_eq!(float.tick(true), None);
    }

    /// A topmost window (the quick terminal, or one already floated) turns
    /// float off on the first toggle.
    #[test]
    fn starts_from_the_window_state() {
        let mut float = FloatOnTop::default();
        assert!(!float.toggle(true));
    }
}
