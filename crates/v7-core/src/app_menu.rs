//! Shared app menu and command inventory. Built from the live bindings at use time.
extern crate alloc;
use crate::bindings::{Action, Bindings};
use crate::manual_title::TitleTarget;
use crate::split_tree::{Direction, Goto};
use alloc::{string::String, vec::Vec};

/// Menu titles carry their access keys (`&`); each letter is unique in the
/// menu. The palette shows and searches the plain title (see [`plain`]).
pub const ITEMS: &[Option<(Action, &str)>] = &[
    Some((Action::Copy, "&Copy")),
    Some((Action::Paste, "&Paste")),
    // Ghostty's macOS Edit menu "Find…" (`start_search`); GTK has only the bar.
    Some((Action::StartSearch, "&Find…")),
    None,
    // Ghostty's GTK menu puts each title prompt first in its section.
    Some((
        Action::PromptTitle(TitleTarget::Window),
        "C&hange Window Title…",
    )),
    Some((Action::NewWindow, "&New Window")),
    Some((Action::CloseWindow, "Close &Window")),
    None,
    Some((Action::PromptTitle(TitleTarget::Tab), "Chan&ge Tab Title…")),
    Some((Action::NewTab, "New &Tab")),
    Some((Action::CloseTab, "Close Ta&b")),
    None,
    // Ghostty's "Split" submenu ([`SPLIT`]); every letter of "Split" is
    // taken, so Clear moved to E.
    Some((Action::NewSplit(None), "Sp&lit")),
    None,
    Some((Action::ClearScreen, "Cl&ear")),
    Some((Action::Reset, "&Reset")),
    None,
    Some((Action::Palette, "Co&mmand Palette")),
    Some((Action::Inspector, "Terminal &Inspector")),
    None,
    Some((Action::Settings, "&Settings…")),
    Some((Action::Open, "&Open Configuration")),
    Some((Action::Reload, "Reloa&d Configuration")),
    None,
    Some((Action::About, "&About Voyager7")),
    Some((Action::Quit, "&Quit")),
];
/// The ☰ menu's Split submenu, as Ghostty's GTK main menu has it
/// (`window.blp`): the surface title prompt, then the four directions.
pub const SPLIT: &[(Action, &str)] = &[
    (Action::PromptTitle(TitleTarget::Surface), "Change &Title…"),
    (Action::NewSplit(Some(Direction::Up)), "Split &Up"),
    (Action::NewSplit(Some(Direction::Down)), "Split &Down"),
    (Action::NewSplit(Some(Direction::Left)), "Split &Left"),
    (Action::NewSplit(Some(Direction::Right)), "Split &Right"),
];
/// The ☰ item that opens [`SPLIT`].
pub const SPLIT_MENU: Action = Action::NewSplit(None);
/// A submenu's rows: actions and titles with their access keys.
type Rows = &'static [(Action, &'static str)];
/// The terminal context menu: Ghostty's GTK `context_menu_model`
/// (`surface.blp`), then Voyager7's Command Palette and ☰ menu. A row with
/// rows of its own opens them as a submenu; its action only picks its icon.
/// "Notify on Next Command Finish" is a check item: Ghostty's stateful
/// `surface.notify-on-next-command-finish`.
pub const CONTEXT: &[Option<(Action, &str, Rows)>] = &[
    Some((Action::Copy, "&Copy", &[])),
    Some((Action::Paste, "&Paste", &[])),
    Some((
        Action::NotifyOnNextCommandFinish,
        "Notify on Next Command &Finish",
        &[],
    )),
    None,
    Some((Action::ClearScreen, "C&lear", &[])),
    Some((Action::Reset, "&Reset", &[])),
    None,
    Some((
        SPLIT_MENU,
        "&Split",
        &[
            (Action::PromptTitle(TitleTarget::Surface), "Change &Title…"),
            (Action::NewSplit(Some(Direction::Up)), "Split &Up"),
            (Action::NewSplit(Some(Direction::Down)), "Split &Down"),
            (Action::NewSplit(Some(Direction::Left)), "Split &Left"),
            (Action::NewSplit(Some(Direction::Right)), "Split &Right"),
            (Action::CloseSurface, "&Close Split"),
        ],
    )),
    Some((
        Action::NewTab,
        "&Tab",
        &[
            (Action::PromptTitle(TitleTarget::Tab), "Chan&ge Tab Title…"),
            (Action::NewTab, "New &Tab"),
            (Action::CloseTab, "Close Ta&b"),
        ],
    )),
    Some((
        Action::NewWindow,
        "&Window",
        &[
            (
                Action::PromptTitle(TitleTarget::Window),
                "C&hange Window Title…",
            ),
            (Action::NewWindow, "&New Window"),
            (Action::CloseWindow, "Close &Window"),
        ],
    )),
    None,
    // Ghostty opens the file in the OS editor or in a new window running
    // $EDITOR; Voyager7's own editor window is Settings.
    Some((
        Action::Settings,
        "Co&nfig",
        &[
            (Action::Open, "&Open Configuration"),
            (Action::Settings, "&Settings…"),
            (Action::Reload, "Reloa&d Configuration"),
        ],
    )),
    None,
    Some((Action::Palette, "Co&mmand Palette", &[])),
    Some((Action::AppMenu, "Application M&enu…", &[])),
];
/// A popup's rows and the submenus some of them open: (row, its rows).
#[derive(Debug)]
pub struct Menu {
    pub items: Vec<Item>,
    pub submenus: Vec<(usize, Vec<Item>)>,
}
fn rows(bindings: &Bindings, rows: Rows) -> Vec<Item> {
    rows.iter()
        .map(|(action, title)| Item {
            action: Some(*action),
            label: bindings.menu_label(title, *action),
            enabled: true,
            checked: false,
        })
        .collect()
}
/// The Split submenu with live shortcuts.
#[must_use]
pub fn split_items(bindings: &Bindings) -> Vec<Item> {
    rows(bindings, SPLIT)
}
/// The ☰ menu with its Split submenu.
#[must_use]
pub fn app(bindings: &Bindings, selection: bool) -> Menu {
    let items = build(bindings, selection);
    let split = items.iter().position(|i| i.action == Some(SPLIT_MENU));
    Menu {
        submenus: split
            .map(|at| (at, split_items(bindings)))
            .into_iter()
            .collect(),
        items,
    }
}
/// The terminal context menu ([`CONTEXT`]); Copy needs a selection, and
/// `notify_next` checks "Notify on Next Command Finish".
#[must_use]
pub fn context(bindings: &Bindings, selection: bool, notify_next: bool) -> Menu {
    let mut menu = Menu {
        items: Vec::with_capacity(CONTEXT.len()),
        submenus: Vec::with_capacity(4),
    };
    for row in CONTEXT {
        menu.items.push(match row {
            Some((action, title, sub)) => {
                if !sub.is_empty() {
                    menu.submenus.push((menu.items.len(), rows(bindings, sub)));
                }
                Item {
                    action: Some(*action),
                    label: if sub.is_empty() {
                        bindings.menu_label(title, *action)
                    } else {
                        String::from(*title)
                    },
                    enabled: *action != Action::Copy || selection,
                    checked: *action == Action::NotifyOnNextCommandFinish && notify_next,
                }
            }
            None => Item {
                action: None,
                label: String::new(),
                enabled: false,
                checked: false,
            },
        });
    }
    menu
}
/// A menu title without its access-key marker.
#[must_use]
pub fn plain(title: &str) -> String {
    title.replacen('&', "", 1)
}
#[derive(Debug)]
pub struct Item {
    pub action: Option<Action>,
    pub label: String,
    pub enabled: bool,
    /// A check item that is on.
    pub checked: bool,
}
#[must_use]
pub fn build(bindings: &Bindings, selection: bool) -> Vec<Item> {
    ITEMS
        .iter()
        .map(|item| match item {
            Some((action, title)) => Item {
                action: Some(*action),
                label: bindings.menu_label(title, *action),
                enabled: *action != Action::Copy || selection,
                checked: false,
            },
            None => Item {
                action: None,
                label: String::new(),
                enabled: false,
                checked: false,
            },
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_menu_and_live_shortcuts() {
        let mut b = Bindings::default();
        let menu = build(&b, false);
        assert_eq!(menu.len(), 26);
        // Eight groups: windows, tabs and splits are separate.
        let groups: Vec<Vec<Action>> = menu
            .split(|i| i.action.is_none())
            .map(|g| g.iter().filter_map(|i| i.action).collect())
            .collect();
        assert_eq!(
            groups,
            [
                &[Action::Copy, Action::Paste, Action::StartSearch][..],
                &[
                    Action::PromptTitle(TitleTarget::Window),
                    Action::NewWindow,
                    Action::CloseWindow
                ],
                &[
                    Action::PromptTitle(TitleTarget::Tab),
                    Action::NewTab,
                    Action::CloseTab
                ],
                &[SPLIT_MENU],
                &[Action::ClearScreen, Action::Reset],
                &[Action::Palette, Action::Inspector],
                &[Action::Settings, Action::Open, Action::Reload],
                &[Action::About, Action::Quit],
            ]
        );
        assert_eq!(menu[0].action, Some(Action::Copy));
        assert!(!menu[0].enabled);
        assert!(menu[1].enabled);
        // Ghostty's GTK menu titles, unbound by default.
        assert_eq!(menu[2].label, "&Find…\tCtrl+Shift+F");
        assert_eq!(menu[4].label, "C&hange Window Title…");
        assert_eq!(menu[8].label, "Chan&ge Tab Title…");
        b.set("ctrl+shift+e=prompt_tab_title");
        assert_eq!(build(&b, true)[8].label, "Chan&ge Tab Title…\tCtrl+Shift+E");
        assert_eq!(menu[20].label, "&Settings…\tCtrl+,");
        b.set("ctrl+comma=unbind");
        assert_eq!(build(&b, true)[20].label, "&Settings…");
        b.set("alt+s=v7_open_settings");
        assert_eq!(build(&b, true)[20].label, "&Settings…\tAlt+S");
        assert!(build(&b, true)[0].enabled);
        assert_eq!(menu[21].label, "&Open Configuration\tCtrl+Alt+,");
        assert_eq!(menu[22].label, "Reloa&d Configuration\tCtrl+Shift+,");
        assert_eq!(menu.last().unwrap().action, Some(Action::Quit));
    }
    /// Every title in `titles` has one access key, unique among them.
    fn unique_keys<'a>(titles: impl Iterator<Item = &'a str>) {
        let mut keys: Vec<char> = titles
            .map(|t| {
                t.split_once('&')
                    .and_then(|(_, r)| r.chars().next())
                    .unwrap()
            })
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
    #[test]
    fn access_keys_are_unique_and_hidden_from_the_palette() {
        unique_keys(ITEMS.iter().flatten().map(|(_, t)| *t));
        unique_keys(CONTEXT.iter().flatten().map(|(_, t, _)| *t));
        for (_, _, rows) in CONTEXT.iter().flatten() {
            unique_keys(rows.iter().map(|(_, t)| *t));
        }
        let b = Bindings::default();
        assert!(filter(&b, true, "").iter().all(|i| !i.label.contains('&')));
        assert_eq!(filter(&b, true, "about")[0].label, "About Voyager7");
    }
    #[test]
    fn split_submenu_is_ghosttys_with_live_shortcuts() {
        let b = Bindings::default();
        let menu = build(&b, true);
        assert_eq!(menu[12].label, "Sp&lit");
        assert_eq!(menu[12].action, Some(SPLIT_MENU));
        let split = split_items(&b);
        let labels: Vec<_> = split.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Change &Title…",
                "Split &Up",
                "Split &Down\tCtrl+Shift+E",
                "Split &Left",
                "Split &Right\tCtrl+Shift+O",
            ]
        );
        // Every submenu command also has a palette command id.
        for (action, _) in SPLIT {
            assert!(EXTRA.iter().any(|(a, _)| a == action), "{action:?}");
        }
        // The palette lists Ghostty's split commands but not the submenu.
        assert!(
            filter(&b, false, "")
                .iter()
                .all(|i| i.action != Some(SPLIT_MENU))
        );
        let focus = filter(&b, false, "focus split");
        assert_eq!(focus.len(), 6);
        assert_eq!(focus[0].label, "Focus Split: Previous\tCtrl+Super+[");
        assert_eq!(
            filter(&b, false, "close terminal")[0].action,
            Some(Action::CloseSurface)
        );
        // Every command id fits the range the window routes.
        assert!(EXTRA.len() <= EXTRA_MAX);
    }
    #[test]
    fn context_menu_is_ghosttys_with_palette_and_app_menu() {
        let b = Bindings::default();
        let menu = context(&b, false, false);
        let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "&Copy\tCtrl+Shift+C",
                "&Paste\tCtrl+Shift+V",
                "Notify on Next Command &Finish",
                "",
                "C&lear",
                "&Reset",
                "",
                "&Split",
                "&Tab",
                "&Window",
                "",
                "Co&nfig",
                "",
                "Co&mmand Palette\tCtrl+Shift+P",
                "Application M&enu…\tShift+F10",
            ]
        );
        // Copy needs a selection; everything else is always enabled.
        assert!(!menu.items[0].enabled);
        assert!(context(&b, true, false).items[0].enabled);
        // The one-shot toggle is the only check item.
        assert!(menu.items.iter().all(|i| !i.checked));
        let on = context(&b, false, true);
        let checked: Vec<_> = on.items.iter().filter(|i| i.checked).collect();
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].action, Some(Action::NotifyOnNextCommandFinish));
        assert!(
            menu.items
                .iter()
                .skip(1)
                .all(|i| i.enabled || i.action.is_none())
        );
        // The Inspector stays in the ☰ menu and the palette only.
        assert!(
            menu.items
                .iter()
                .all(|i| i.action != Some(Action::Inspector))
        );
    }
    #[test]
    fn context_submenus_are_ghosttys() {
        let b = Bindings::default();
        let menu = context(&b, false, false);
        let sub = |at: usize| -> Vec<&str> {
            let (_, rows) = menu.submenus.iter().find(|(row, _)| *row == at).unwrap();
            rows.iter().map(|i| i.label.as_str()).collect()
        };
        assert_eq!(menu.submenus.len(), 4);
        assert_eq!(
            sub(7),
            [
                "Change &Title…",
                "Split &Up",
                "Split &Down\tCtrl+Shift+E",
                "Split &Left",
                "Split &Right\tCtrl+Shift+O",
                "&Close Split",
            ]
        );
        assert_eq!(
            sub(8),
            [
                "Chan&ge Tab Title…",
                "New &Tab\tCtrl+Shift+T",
                "Close Ta&b\tCtrl+Shift+W"
            ]
        );
        assert_eq!(
            sub(9),
            [
                "C&hange Window Title…",
                "&New Window\tCtrl+Shift+N",
                "Close &Window\tAlt+F4"
            ]
        );
        assert_eq!(
            sub(11),
            [
                "&Open Configuration\tCtrl+Alt+,",
                "&Settings…\tCtrl+,",
                "Reloa&d Configuration\tCtrl+Shift+,",
            ]
        );
        // The ☰ menu opens its Split submenu from the Split row.
        let app = app(&b, true);
        assert_eq!(app.submenus.len(), 1);
        assert_eq!(app.items[app.submenus[0].0].action, Some(SPLIT_MENU));
    }
    #[test]
    fn preferred_and_native_shortcut_labels() {
        let mut b = Bindings::default();
        let menu = build(&b, true);
        assert_eq!(menu[0].label, "&Copy\tCtrl+Shift+C");
        assert_eq!(menu[1].label, "&Paste\tCtrl+Shift+V");
        assert_eq!(menu[6].label, "Close &Window\tAlt+F4");
        // A rebinding is still reflected.
        b.set("ctrl+shift+c=unbind");
        assert_eq!(build(&b, true)[0].label, "&Copy\tCtrl+Insert");
        b.set("ctrl+alt+c=copy_to_clipboard");
        assert_eq!(build(&b, true)[0].label, "&Copy\tCtrl+Alt+C");
        b.set("ctrl+shift+f4=close_window");
        assert_eq!(build(&b, true)[6].label, "Close &Window\tCtrl+Shift+F4");
        // Alt+F4 taken by another action: no false label.
        let mut c = Bindings::default();
        c.set("alt+f4=new_tab");
        assert_eq!(build(&c, true)[6].label, "Close &Window");
        // Palette labels use the same table.
        assert_eq!(filter(&b, true, "paste")[0].label, "Paste\tCtrl+Shift+V");
    }
}

const fn write(source: WriteSource, then: WriteThen, format: WriteFormat) -> Action {
    Action::WriteFile(WriteFile {
        source,
        then,
        format,
    })
}
use crate::bindings::{WriteFile, WriteFormat, WriteSource, WriteThen};
/// Palette command ids the window routes for [`EXTRA`]; the context menu's
/// and the ☰ button's own commands follow them.
pub const EXTRA_MAX: usize = 0x80;
/// Only implemented, user-facing commands; parameterized commands use Ghostty's
/// palette parameters. Titles after the tab commands are Ghostty's
/// (`src/input/command.zig`).
pub const EXTRA: &[(Action, &str)] = &[
    (Action::NextTab, "Next Tab"),
    (Action::PreviousTab, "Previous Tab"),
    (Action::LastTab, "Last Tab"),
    (Action::MoveTab(-1), "Move Tab Left"),
    (Action::MoveTab(1), "Move Tab Right"),
    (Action::MoveTabToNewWindow, "Move Tab to New Window"),
    (Action::AppMenu, "Application Menu"),
    (Action::IncreaseFontSize(100), "Increase Font Size"),
    (Action::DecreaseFontSize(100), "Decrease Font Size"),
    (Action::ResetFontSize, "Reset Font Size"),
    (Action::SelectAll, "Select All"),
    (Action::ScrollToTop, "Scroll to Top"),
    (Action::ScrollToBottom, "Scroll to Bottom"),
    (Action::ScrollToSelection, "Scroll to Selection"),
    (Action::ScrollPageUp, "Scroll Page Up"),
    (Action::ScrollPageDown, "Scroll Page Down"),
    (
        Action::CopyAs(crate::bindings::CopyFormat::Plain),
        "Copy Selection as Plain Text to Clipboard",
    ),
    (
        Action::CopyAs(crate::bindings::CopyFormat::Vt),
        "Copy Selection as ANSI Sequences to Clipboard",
    ),
    (
        Action::CopyAs(crate::bindings::CopyFormat::Html),
        "Copy Selection as HTML to Clipboard",
    ),
    (Action::MarkMode, "Toggle Mark Mode"),
    (Action::CopyUrl, "Copy URL to Clipboard"),
    (Action::CopyTitle, "Copy Terminal Title to Clipboard"),
    (Action::CopyVersionInfo, "Copy Version Info to Clipboard"),
    (Action::Undo, "Undo"),
    (
        Action::PromptTitle(TitleTarget::Surface),
        "Change Terminal Title…",
    ),
    (
        write(WriteSource::Screen, WriteThen::Copy, WriteFormat::Plain),
        "Copy Screen to Temporary File and Copy Path",
    ),
    (
        write(WriteSource::Screen, WriteThen::Paste, WriteFormat::Plain),
        "Copy Screen to Temporary File and Paste Path",
    ),
    (
        write(WriteSource::Screen, WriteThen::Open, WriteFormat::Plain),
        "Copy Screen to Temporary File and Open",
    ),
    (
        write(WriteSource::Screen, WriteThen::Copy, WriteFormat::Html),
        "Copy Screen as HTML to Temporary File and Copy Path",
    ),
    (
        write(WriteSource::Screen, WriteThen::Paste, WriteFormat::Html),
        "Copy Screen as HTML to Temporary File and Paste Path",
    ),
    (
        write(WriteSource::Screen, WriteThen::Open, WriteFormat::Html),
        "Copy Screen as HTML to Temporary File and Open",
    ),
    (
        write(WriteSource::Screen, WriteThen::Copy, WriteFormat::Vt),
        "Copy Screen as ANSI Sequences to Temporary File and Copy Path",
    ),
    (
        write(WriteSource::Screen, WriteThen::Paste, WriteFormat::Vt),
        "Copy Screen as ANSI Sequences to Temporary File and Paste Path",
    ),
    (
        write(WriteSource::Screen, WriteThen::Open, WriteFormat::Vt),
        "Copy Screen as ANSI Sequences to Temporary File and Open",
    ),
    (
        write(WriteSource::Selection, WriteThen::Copy, WriteFormat::Plain),
        "Copy Selection to Temporary File and Copy Path",
    ),
    (
        write(WriteSource::Selection, WriteThen::Paste, WriteFormat::Plain),
        "Copy Selection to Temporary File and Paste Path",
    ),
    (
        write(WriteSource::Selection, WriteThen::Open, WriteFormat::Plain),
        "Copy Selection to Temporary File and Open",
    ),
    (
        write(WriteSource::Selection, WriteThen::Copy, WriteFormat::Html),
        "Copy Selection as HTML to Temporary File and Copy Path",
    ),
    (
        write(WriteSource::Selection, WriteThen::Paste, WriteFormat::Html),
        "Copy Selection as HTML to Temporary File and Paste Path",
    ),
    (
        write(WriteSource::Selection, WriteThen::Open, WriteFormat::Html),
        "Copy Selection as HTML to Temporary File and Open",
    ),
    (
        write(WriteSource::Selection, WriteThen::Copy, WriteFormat::Vt),
        "Copy Selection as ANSI Sequences to Temporary File and Copy Path",
    ),
    (
        write(WriteSource::Selection, WriteThen::Paste, WriteFormat::Vt),
        "Copy Selection as ANSI Sequences to Temporary File and Paste Path",
    ),
    (
        write(WriteSource::Selection, WriteThen::Open, WriteFormat::Vt),
        "Copy Selection as ANSI Sequences to Temporary File and Open",
    ),
    (Action::CloseOtherTabs, "Close Other Tabs"),
    (Action::CloseTabsRight, "Close Tabs to the Right"),
    (Action::CloseAllWindows, "Close All Windows"),
    (Action::GotoWindow(false), "Focus Window: Previous"),
    (Action::GotoWindow(true), "Focus Window: Next"),
    (Action::ToggleMaximize, "Toggle Maximize"),
    (Action::ToggleFullscreen, "Toggle Fullscreen"),
    (Action::ToggleFloatOnTop, "Toggle Float on Top"),
    (Action::ToggleMouseReporting, "Toggle Mouse Reporting"),
    (Action::SearchSelection, "Search Selection"),
    (Action::NavigateSearch(true), "Next Search Result"),
    (Action::NavigateSearch(false), "Previous Search Result"),
    (Action::EndSearch, "End Search"),
    // Ghostty's split commands (`src/input/command.zig`).
    (Action::NewSplit(Some(Direction::Left)), "Split Left"),
    (Action::NewSplit(Some(Direction::Right)), "Split Right"),
    (Action::NewSplit(Some(Direction::Up)), "Split Up"),
    (Action::NewSplit(Some(Direction::Down)), "Split Down"),
    (Action::GotoSplit(Goto::Previous), "Focus Split: Previous"),
    (Action::GotoSplit(Goto::Next), "Focus Split: Next"),
    (
        Action::GotoSplit(Goto::Direction(Direction::Left)),
        "Focus Split: Left",
    ),
    (
        Action::GotoSplit(Goto::Direction(Direction::Right)),
        "Focus Split: Right",
    ),
    (
        Action::GotoSplit(Goto::Direction(Direction::Up)),
        "Focus Split: Up",
    ),
    (
        Action::GotoSplit(Goto::Direction(Direction::Down)),
        "Focus Split: Down",
    ),
    (Action::ToggleSplitZoom, "Toggle Split Zoom"),
    (Action::EqualizeSplits, "Equalize Splits"),
    (Action::CloseSurface, "Close Terminal"),
];
/// Commands that act on the selection; the palette lists them only while
/// there is one, as it does Copy.
#[must_use]
pub fn needs_selection(action: Action) -> bool {
    match action {
        Action::Copy | Action::CopyAs(_) | Action::ScrollToSelection | Action::SearchSelection => {
            true
        }
        Action::WriteFile(w) => w.source == WriteSource::Selection,
        _ => false,
    }
}
/// One accurate line per command, shown under its title in the palette and
/// searched by the filter. Every palette command has its own text.
#[must_use]
#[allow(clippy::too_many_lines)] // One line per command.
pub fn description(action: Action) -> &'static str {
    match action {
        Action::Copy => "Copy the selected text to the clipboard in both plain and styled formats.",
        Action::CopyAs(crate::bindings::CopyFormat::Plain) => {
            "Copy the selected text as plain text to the clipboard."
        }
        Action::CopyAs(crate::bindings::CopyFormat::Vt) => {
            "Copy the selected text as ANSI escape sequences to the clipboard."
        }
        Action::CopyAs(crate::bindings::CopyFormat::Html) => {
            "Copy the selected text as HTML to the clipboard."
        }
        Action::MarkMode => {
            "Select text with the keyboard, starting at the cursor; Enter copies, Esc cancels."
        }
        Action::Paste => "Paste the clipboard text into the terminal.",
        Action::NewWindow => "Open a new Voyager7 window.",
        Action::CloseWindow => "Close this window and every tab in it.",
        Action::NewTab => "Open a new tab in this window.",
        Action::CloseTab => "Close the current tab.",
        Action::ClearScreen => "Erase the screen and scrollback (not in full-screen apps).",
        Action::Reset => "Reset the terminal's modes, colors and screen.",
        Action::Palette => "Search for a command and run it.",
        Action::Inspector => "Show or hide the Terminal Inspector.",
        Action::Settings => "View and change settings in the Settings window.",
        Action::Open => "Open the configuration file in your text editor.",
        Action::Reload => "Reload the configuration file in every window.",
        Action::About => "Show the version, credits and project links.",
        Action::Quit => "Close every window and quit Voyager7.",
        Action::NextTab => "Switch to the tab on the right, wrapping to the first.",
        Action::PreviousTab => "Switch to the tab on the left, wrapping to the last.",
        Action::LastTab => "Switch to the rightmost tab.",
        Action::MoveTab(offset) if offset < 0 => "Move the current tab one place to the left.",
        Action::MoveTab(_) => "Move the current tab one place to the right.",
        Action::MoveTabToNewWindow => "Move the current tab to a new window.",
        Action::CopyUrl => "Copy the URL under the cursor to the clipboard.",
        Action::AppMenu => "Open the application menu.",
        Action::GotoTab(_) => "Switch to the tab with this number.",
        Action::IncreaseFontSize(_) => "Increase the font size by 1 point.",
        Action::DecreaseFontSize(_) => "Decrease the font size by 1 point.",
        Action::ResetFontSize => "Reset the font size to the default.",
        Action::SelectAll => "Select all text on the screen.",
        Action::ScrollToTop => "Scroll to the top of the screen.",
        Action::ScrollToBottom => "Scroll to the bottom of the screen.",
        Action::ScrollToSelection => "Scroll to the selected text.",
        Action::ScrollPageUp => "Scroll the screen up by a page.",
        Action::ScrollPageDown => "Scroll the screen down by a page.",
        Action::CopyTitle => {
            "Copy the terminal title to the clipboard. If the terminal title is not set this has no effect."
        }
        Action::CopyVersionInfo => "Copy the version and system details for a bug report.",
        Action::Undo => "Undo the last close, within undo-timeout.",
        Action::WriteFile(w) => write_description(w),
        Action::PromptTitle(TitleTarget::Surface) => {
            "Prompt for a new title for the current terminal."
        }
        Action::PromptTitle(TitleTarget::Tab) => "Prompt for a new title for the current tab.",
        Action::PromptTitle(TitleTarget::Window) => {
            "Prompt for a new title for the current window."
        }
        Action::CloseOtherTabs => "Close all tabs in this window except the current one.",
        Action::CloseTabsRight => "Close all tabs to the right of the current one.",
        Action::CloseAllWindows => "Close all windows.",
        Action::GotoWindow(false) => "Focus the previous window, if any.",
        Action::GotoWindow(true) => "Focus the next window, if any.",
        Action::ToggleMaximize => "Toggle the maximized state of the current window.",
        Action::ToggleFullscreen => "Toggle the fullscreen state of the current window.",
        Action::ToggleFloatOnTop => "Toggle the float on top state of the current window.",
        Action::ToggleMouseReporting => {
            "Toggle whether mouse events are reported to terminal applications."
        }
        Action::StartSearch => "Start a search if one isn't already active.",
        Action::SearchSelection => "Start a search for the current text selection.",
        Action::EndSearch => "End the current search if any and hide any GUI elements.",
        Action::NavigateSearch(true) => "Navigate to the next search result, if any.",
        Action::NavigateSearch(false) => "Navigate to the previous search result, if any.",
        Action::NewSplit(_)
        | Action::GotoSplit(_)
        | Action::ToggleSplitZoom
        | Action::EqualizeSplits
        | Action::CloseSurface => split_description(action),
        // The profile commands, else the generic line.
        _ => crate::profile_menu::description(action),
    }
}
/// Ghostty's split command descriptions (`src/input/command.zig`).
fn split_description(action: Action) -> &'static str {
    match action {
        Action::NewSplit(Some(Direction::Left)) => "Split the terminal to the left.",
        Action::NewSplit(Some(Direction::Right)) => "Split the terminal to the right.",
        Action::NewSplit(Some(Direction::Up)) => "Split the terminal up.",
        Action::NewSplit(Some(Direction::Down)) => "Split the terminal down.",
        Action::GotoSplit(Goto::Previous) => "Focus the previous split, if any.",
        Action::GotoSplit(Goto::Next) => "Focus the next split, if any.",
        Action::GotoSplit(Goto::Direction(Direction::Left)) => {
            "Focus the split to the left, if it exists."
        }
        Action::GotoSplit(Goto::Direction(Direction::Right)) => {
            "Focus the split to the right, if it exists."
        }
        Action::GotoSplit(Goto::Direction(Direction::Up)) => "Focus the split above, if it exists.",
        Action::GotoSplit(Goto::Direction(Direction::Down)) => {
            "Focus the split below, if it exists."
        }
        Action::ToggleSplitZoom => "Toggle the zoom state of the current split.",
        Action::EqualizeSplits => "Equalize the size of all splits.",
        Action::CloseSurface => "Close the current terminal.",
        _ => "Run this command.",
    }
}
fn write_description(w: WriteFile) -> &'static str {
    use WriteFormat::{Html, Plain, Vt};
    use WriteSource::{Screen, Scrollback, Selection};
    use WriteThen::{Copy, Open, Paste};
    match (w.source, w.format, w.then) {
        (Screen | Scrollback, Plain, Copy) => {
            "Copy the screen contents to a temporary file and copy the path to the clipboard."
        }
        (Screen | Scrollback, Plain, Paste) => {
            "Copy the screen contents to a temporary file and paste the path to the file."
        }
        (Screen | Scrollback, Plain, Open) => {
            "Copy the screen contents to a temporary file and open it."
        }
        (Screen | Scrollback, Html, Copy) => {
            "Copy the screen contents as HTML to a temporary file and copy the path to the clipboard."
        }
        (Screen | Scrollback, Html, Paste) => {
            "Copy the screen contents as HTML to a temporary file and paste the path to the file."
        }
        (Screen | Scrollback, Html, Open) => {
            "Copy the screen contents as HTML to a temporary file and open it."
        }
        (Screen | Scrollback, Vt, Copy) => {
            "Copy the screen contents as ANSI escape sequences to a temporary file and copy the path to the clipboard."
        }
        (Screen | Scrollback, Vt, Paste) => {
            "Copy the screen contents as ANSI escape sequences to a temporary file and paste the path to the file."
        }
        (Screen | Scrollback, Vt, Open) => {
            "Copy the screen contents as ANSI escape sequences to a temporary file and open it."
        }
        (Selection, Plain, Copy) => {
            "Copy the selection contents to a temporary file and copy the path to the clipboard."
        }
        (Selection, Plain, Paste) => {
            "Copy the selection contents to a temporary file and paste the path to the file."
        }
        (Selection, Plain, Open) => "Copy the selection contents to a temporary file and open it.",
        (Selection, Html, Copy) => {
            "Copy the selection contents as HTML to a temporary file and copy the path to the clipboard."
        }
        (Selection, Html, Paste) => {
            "Copy the selection contents as HTML to a temporary file and paste the path to the file."
        }
        (Selection, Html, Open) => {
            "Copy the selection contents as HTML to a temporary file and open it."
        }
        (Selection, Vt, Copy) => {
            "Copy the selection contents as ANSI escape sequences to a temporary file and copy the path to the clipboard."
        }
        (Selection, Vt, Paste) => {
            "Copy the selection contents as ANSI escape sequences to a temporary file and paste the path to the file."
        }
        (Selection, Vt, Open) => {
            "Copy the selection contents as ANSI escape sequences to a temporary file and open it."
        }
    }
}
/// How well a palette search names a command, best first: the whole phrase
/// in the title (3), every word of it in the title, in any order (2), the
/// phrase in the description or action name (1), or no match (0). Words let
/// "change title", the tab menu's "Change Title…", find "Change Tab
/// Title…". `query` is trimmed and lowercase.
fn rank(title: &str, description: &str, name: &str, query: &str) -> u8 {
    let title = title.to_lowercase();
    if title.contains(query) {
        3
    } else if query.split_whitespace().all(|word| title.contains(word)) {
        2
    } else {
        u8::from(description.to_lowercase().contains(query) || name.contains(query))
    }
}
#[must_use]
pub fn filter(bindings: &Bindings, selection: bool, query: &str) -> Vec<Item> {
    let query = query.trim().to_lowercase();
    let items = ITEMS
        .iter()
        .flatten()
        .chain(EXTRA.iter())
        .filter(|(a, _)| *a != SPLIT_MENU)
        .filter(|(a, _)| !needs_selection(*a) || selection)
        .map(|(a, title)| {
            (
                rank(&plain(title), description(*a), a.name(), &query),
                a,
                title,
            )
        })
        .collect::<Vec<_>>();
    // Best rank first, in menu order within a rank: one pass per rank, as a
    // sort would pull a general sort routine into the executable.
    (1..=3)
        .rev()
        .flat_map(|best| items.iter().filter(move |(rank, _, _)| *rank == best))
        .map(|&(_, &action, title)| Item {
            action: Some(action),
            label: bindings.menu_label(&plain(title), action),
            enabled: true,
            checked: false,
        })
        .collect()
}
#[cfg(test)]
mod filter_tests {
    use super::*;
    #[test]
    fn substring_case_description_and_applicability() {
        let b = Bindings::default();
        // The phrase first, then "Move Tab to New Window" by its words.
        let new_tab = filter(&b, false, "  nEw tAb  ");
        assert_eq!(new_tab.len(), 2);
        assert_eq!(new_tab[0].action, Some(Action::NewTab));
        assert_eq!(new_tab[1].action, Some(Action::MoveTabToNewWindow));
        assert_eq!(
            filter(&b, false, "scrollback")[0].action,
            Some(Action::ClearScreen)
        );
        // Selection commands wait for a selection; the screen ones do not.
        let copies = filter(&b, false, "copy");
        assert!(copies.iter().all(|i| !needs_selection(i.action.unwrap())));
        // Ghostty's order: the URL, then the title.
        assert_eq!(copies[0].action, Some(Action::CopyUrl));
        assert_eq!(copies[1].action, Some(Action::CopyTitle));
        assert_eq!(filter(&b, true, "copy")[0].action, Some(Action::Copy));
        assert_eq!(
            filter(&b, false, "open configuration")[0].label,
            "Open Configuration\tCtrl+Alt+,"
        );
        assert_eq!(filter(&b, true, "copy selection").len(), 12);
        assert!(filter(&b, false, "copy selection").is_empty());
        assert!(filter(&b, true, "no such command").is_empty());
        assert!(filter(&b, true, "").len() > 16);
        // "Close Window" matches "tab" only through its description.
        let tabs = filter(&b, false, "tab");
        assert_eq!(tabs[0].action, Some(Action::PromptTitle(TitleTarget::Tab)));
        assert_eq!(tabs[1].action, Some(Action::NewTab));
        assert_eq!(tabs.last().unwrap().action, Some(Action::CloseWindow));
        assert!(tabs.iter().any(|i| i.label == "Next Tab\tCtrl+PgDn"));
        // Every palette command has its own description.
        let all = filter(&b, true, "");
        let mut seen: Vec<&str> = all
            .iter()
            .filter_map(|i| i.action)
            .map(description)
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), all.len());
        assert!(!seen.contains(&"Run this command."));
    }
    #[test]
    fn title_commands_match_ghostty() {
        let b = Bindings::default();
        // Title matches first; Settings matches "change" in its description.
        let titles: Vec<(Option<Action>, String)> = filter(&b, false, "change")
            .into_iter()
            .take(3)
            .map(|i| (i.action, i.label))
            .collect();
        assert_eq!(
            titles,
            [
                (
                    Some(Action::PromptTitle(TitleTarget::Window)),
                    "Change Window Title…".into()
                ),
                (
                    Some(Action::PromptTitle(TitleTarget::Tab)),
                    "Change Tab Title…".into()
                ),
                (
                    Some(Action::PromptTitle(TitleTarget::Surface)),
                    "Change Terminal Title…".into()
                ),
            ]
        );
        assert_eq!(
            description(Action::PromptTitle(TitleTarget::Surface)),
            "Prompt for a new title for the current terminal."
        );
        assert_eq!(
            description(Action::PromptTitle(TitleTarget::Tab)),
            "Prompt for a new title for the current tab."
        );
        assert_eq!(
            description(Action::PromptTitle(TitleTarget::Window)),
            "Prompt for a new title for the current window."
        );
    }
    #[test]
    fn words_match_in_any_order() {
        // The tab menu says "Change Title…": that search finds all three
        // prompts, as typed or reordered, after any whole-phrase match.
        let b = Bindings::default();
        let actions = |query| -> Vec<Option<Action>> {
            filter(&b, false, query)
                .into_iter()
                .map(|i| i.action)
                .collect()
        };
        let prompts = [
            Some(Action::PromptTitle(TitleTarget::Window)),
            Some(Action::PromptTitle(TitleTarget::Tab)),
            Some(Action::PromptTitle(TitleTarget::Surface)),
        ];
        assert_eq!(actions("change title"), prompts);
        assert_eq!(actions("  Title   CHANGE "), prompts);
        // Every word must match the same field.
        assert!(actions("change clipboard").is_empty());
        // A whole-phrase title match still comes before a words match.
        let tab = actions("tab title");
        assert_eq!(tab[0], Some(Action::PromptTitle(TitleTarget::Tab)));
        assert_eq!(actions("title tab")[0], tab[0]);
        // Descriptions and action names still need the whole phrase.
        assert_eq!(actions("terminal clipboard"), [Some(Action::CopyTitle)]);
        assert_eq!(actions("has no effect"), [Some(Action::CopyTitle)]);
        assert!(actions("effect has").is_empty());
        assert_eq!(
            actions("prompt_window"),
            [Some(Action::PromptTitle(TitleTarget::Window))]
        );
    }
    #[test]
    fn font_commands_match_ghostty() {
        let b = Bindings::default();
        let font: Vec<String> = filter(&b, false, "font")
            .into_iter()
            .map(|i| i.label)
            .collect();
        assert_eq!(
            font,
            [
                "Increase Font Size\tCtrl++",
                "Decrease Font Size\tCtrl+-",
                "Reset Font Size\tCtrl+0",
            ]
        );
        assert_eq!(
            description(Action::ResetFontSize),
            "Reset the font size to the default."
        );
        let scroll = filter(&b, false, "scroll page");
        assert_eq!(scroll[0].label, "Scroll Page Up\tShift+PgUp");
        assert_eq!(scroll[1].label, "Scroll Page Down\tShift+PgDn");
        assert_eq!(
            filter(&b, false, "fullscreen")[0].label,
            "Toggle Fullscreen\tCtrl+Enter"
        );
        assert_eq!(
            filter(&b, false, "select all")[0].label,
            "Select All\tCtrl+Shift+A"
        );
        // Every palette action is one a keybind can name.
        for (action, _) in EXTRA {
            assert_eq!(Action::parse(&action.label()), Some(*action));
        }
    }
}
