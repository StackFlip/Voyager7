//! The Win32 command ids of the ☰ menu, the Command Palette, the context
//! menu and the profile rows (ADR 0013), and which of them a window routes.
//! Every source posts `WM_COMMAND` with one of these ids to the terminal
//! window, so a row the window does not route does nothing.
use crate::app_menu::{EXTRA, EXTRA_MAX, ITEMS};
use crate::bindings::Action;
use crate::profiles::PROFILES_MAX;

/// First menu command; `app_menu::ITEMS[i]` is `BASE + i`.
pub const BASE: usize = 0x4000;
/// First palette command; `app_menu::EXTRA[i]` is `EXTRA_BASE + i`.
pub const EXTRA_BASE: usize = BASE + 0x40;
/// The context menu's "Application Menu…" command, after the palette's.
pub const CONTEXT_APP_MENU: usize = EXTRA_BASE + EXTRA_MAX;
/// The context menu's "Notify on Next Command Finish" toggle.
pub const CONTEXT_NOTIFY_NEXT: usize = CONTEXT_APP_MENU + 1;
/// First profile command: `v7_new_tab_profile:N` is `PROFILE_BASE + N - 1`,
/// then the split and window ranges.
pub const PROFILE_BASE: usize = CONTEXT_NOTIFY_NEXT + 1;
const PROFILE_RANGE: usize = PROFILES_MAX;
/// One past the last command id above.
pub const END: usize = PROFILE_BASE + 3 * PROFILE_RANGE;

/// Whether the terminal window takes `WM_COMMAND` `id` as one of these
/// commands.
#[must_use]
pub const fn routed(id: usize) -> bool {
    id >= BASE && id < END
}
/// The command id of a profile action.
#[must_use]
pub fn profile_command(action: Action) -> Option<usize> {
    let (range, n) = match action {
        Action::NewTabProfile(n) => (0, n),
        Action::NewSplitProfile(n) => (1, n),
        Action::NewWindowProfile(n) => (2, n),
        _ => return None,
    };
    let n = usize::from(n);
    (1..=PROFILE_RANGE)
        .contains(&n)
        .then(|| PROFILE_BASE + range * PROFILE_RANGE + n - 1)
}
/// The profile action of a command id.
#[must_use]
pub fn profile_action(id: usize) -> Option<Action> {
    let offset = id.checked_sub(PROFILE_BASE)?;
    let n = u16::try_from(offset % PROFILE_RANGE + 1).ok()?;
    match offset / PROFILE_RANGE {
        0 => Some(Action::NewTabProfile(n)),
        1 => Some(Action::NewSplitProfile(n)),
        2 => Some(Action::NewWindowProfile(n)),
        _ => None,
    }
}
/// The ☰ or palette command id of `action`, else its profile row's.
#[must_use]
pub fn command(action: Action) -> Option<usize> {
    if let Some(id) = profile_command(action) {
        return Some(id);
    }
    ITEMS
        .iter()
        .position(|i| i.is_some_and(|(a, _)| a == action))
        .map(|i| BASE + i)
        .or_else(|| {
            EXTRA
                .iter()
                .position(|(a, _)| *a == action)
                .map(|i| EXTRA_BASE + i)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_profile_action() -> impl Iterator<Item = Action> {
        let n = u16::try_from(PROFILES_MAX).unwrap_or(u16::MAX);
        (1..=n).flat_map(|n| {
            [
                Action::NewTabProfile(n),
                Action::NewSplitProfile(n),
                Action::NewWindowProfile(n),
            ]
        })
    }

    #[test]
    fn every_profile_row_reaches_the_window() {
        // The 2026-11-29 bug: the window routed 0x4000..0x4100 only, so
        // every split and window profile row did nothing.
        for action in every_profile_action() {
            let id = profile_command(action).unwrap();
            assert!(routed(id), "{action:?} = {id:#x} is not routed");
            assert_eq!(profile_action(id), Some(action));
            assert_eq!(command(action), Some(id));
        }
    }
    #[test]
    fn every_menu_and_palette_command_reaches_the_window() {
        assert!(ITEMS.len() <= EXTRA_BASE - BASE);
        assert!(EXTRA.len() <= EXTRA_MAX);
        for action in ITEMS
            .iter()
            .flatten()
            .map(|(a, _)| *a)
            .chain(EXTRA.iter().map(|(a, _)| *a))
        {
            let id = command(action).unwrap();
            assert!(routed(id), "{action:?} = {id:#x} is not routed");
        }
        assert!(routed(CONTEXT_APP_MENU) && routed(CONTEXT_NOTIFY_NEXT));
    }
    #[test]
    fn ids_outside_the_ranges_are_not_commands() {
        assert!(!routed(BASE - 1) && !routed(END));
        assert_eq!(profile_action(PROFILE_BASE - 1), None);
        assert_eq!(profile_action(END), None);
        assert_eq!(profile_command(Action::NewTabProfile(0)), None);
        let past = u16::try_from(PROFILES_MAX + 1).unwrap_or(u16::MAX);
        assert_eq!(profile_command(Action::NewSplitProfile(past)), None);
    }
}
