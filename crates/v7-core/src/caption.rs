//! Caption hit regions, in physical client pixels. Native frame hits win outside.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub button: i32,
    pub top: i32,
    pub corner: i32,
    pub maximized: bool,
}
impl Layout {
    /// Win32 hit-test values, independent of the platform bindings.
    #[must_use]
    pub fn hit(self, x: i32, y: i32, interactive: bool) -> i32 {
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            return 1;
        }
        if !self.maximized && y < self.top {
            return if x < self.corner {
                13
            } else if x >= self.width - self.corner {
                14
            } else {
                12
            };
        }
        if x >= self.width - self.button * 3 {
            return match (self.width - 1 - x) / self.button {
                0 => 20,
                1 => 9,
                _ => 8,
            };
        }
        if interactive || x < self.button { 1 } else { 2 }
    }
}
/// Windows 7 title bar (Basic, Classic): rectangles as `[left, top, right,
/// bottom]` in window coordinates, for the span we paint over the native caption
/// while the ☰ is in it (strip hidden) or the process is elevated. The native title bar rectangle starts after
/// the system-menu icon; the ☰ takes the title's old place and the title moves
/// right of it, ending before the caption buttons.
///
/// The ☰ is the strip's glossy application button at caption size: as tall as
/// the native caption buttons and at least 30 px wide, 3 px clear of the icon,
/// with the title 7 px after it.
///
/// When the process runs elevated the administrator shield always lives here
/// (docs/w70-2026-11-09.txt): it leads the title, 5 px before it as Windows 7
/// sets its shield before a label, and the pair starts `SHIELD_GAP` after the
/// controls on its left: the ☰ plate (strip hidden), or the caption icon (strip
/// visible; the icon's box ends 2 px into the title bar rectangle). Toggling
/// the strip only inserts or removes the plate; the gap stays the same.
///
/// `area` is the span we own and paint: from just after the icon (its shadow
/// can reach 2 px into the title bar rectangle) to the leftmost caption button,
/// and down to `caption_bottom`, the last row of the caption background. That
/// is the client top under a visual style (its caption part runs one row below
/// the title bar rectangle) and the title bar bottom less the separator row in
/// Classic. Every native title pixel falls inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleMenu {
    /// The ☰ plate, when `menu`.
    pub button: Option<[i32; 4]>,
    pub text: [i32; 4],
    /// The administrator shield's glyph box, when elevated.
    pub shield: Option<[i32; 4]>,
    /// The span repainted after each native caption paint.
    pub area: [i32; 4],
}
#[must_use]
pub fn title_menu(
    bar: [i32; 4],
    buttons: i32,
    caption_bottom: i32,
    dpi: u16,
    menu: bool,
    elevated: bool,
) -> TitleMenu {
    let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
    let [left, top, right, bottom] = bar;
    let height = bottom - top;
    let tall = (height - px(4)).max(px(12));
    let y = top + (height - tall) / 2;
    let x = left + px(3);
    let button = menu.then(|| [x, y, x + px(30).max(tall * 3 / 2), y + tall]);
    // The right edge of the controls left of the title: the plate, or the
    // caption icon's box (its shadow reaches 2 px into the title bar).
    let lead = button.map_or(left + px(2), |b| b[2]);
    let shield = elevated.then(|| {
        let (width, height, _) = crate::shield::size(SHIELD_W7, dpi);
        let left = lead + px(SHIELD_GAP);
        // On the plate's vertical centre (the caption buttons' centre),
        // rounded up as the plate's bars are.
        let top = y + (tall - height + 1) / 2;
        [left, top, left + width, top + height]
    });
    let text_left = shield.map_or(lead + px(7), |s| s[2] + px(5));
    let text = [
        text_left,
        top,
        (buttons.min(right) - px(4)).max(text_left),
        bottom,
    ];
    TitleMenu {
        button,
        text,
        shield,
        area: [
            (left + px(2)).min(x),
            top,
            buttons.min(right).max(lead),
            caption_bottom.max(top),
        ],
    }
}
/// The Windows 7 shield at 96 DPI (title bar and strip): the size of the
/// caption icon's artwork, 13 x 15.
pub const SHIELD_W7: (i32, i32) = (13, 15);
/// The Windows 10/11 outline shield at 96 DPI, matched to the ☰ (10 x 9) and
/// the "+" (9 x 9) of the tab row: 11 x 12.
pub const SHIELD_FLAT: (i32, i32) = (11, 12);
/// Windows 7 title bar: the gap at 96 DPI between the controls (☰ plate or
/// caption icon) and the administrator shield. W68 used 6 px after the plate,
/// which read as part of the button; 10 px separates the controls from the
/// shield-and-title pair (twice the 5 px inside the pair, three times the
/// 3 px between icon and plate). Compared with 14 px in build/w70/mockups.png.
pub const SHIELD_GAP: i32 = 10;
/// Windows 10/11: the administrator shield's slot, `[left, right)` in client x.
///
/// The tab row always ends three units (`dpi` / 8 each, 36 px at 96 DPI) before
/// the caption buttons, so the window can always be dragged there. The shield
/// is centred in that margin: a status, not a control, it never moves the ☰,
/// the tabs or the "+", and the tabs never reach it. It is not interactive, so
/// the slot keeps the caption's hit code (`Layout::hit` gives 2). None when the
/// window is too narrow for the slot to clear the ☰ cell.
#[must_use]
pub fn shield_slot(width: i32, button: i32, dpi: u16) -> Option<(i32, i32)> {
    // Floor of 3 * dpi / 8: the slot never reaches into the tab row's f32 width.
    let right = width - button * 3;
    let left = right - i32::from(dpi) * 3 / 8;
    (left >= button).then_some((left, right))
}
/// Whether the tab row is shown. A Windows 10+ caption always is. `auto` shows
/// it from two tabs, and also with one tab under Windows 7 Aero composition,
/// whose title bar cannot hold the ☰ without a custom frame.
#[must_use]
pub fn strip_visible(mode: &str, tabs: usize, caption: bool, aero: bool) -> bool {
    caption || mode == "always" || (mode == "auto" && (tabs >= 2 || aero))
}
#[cfg(test)]
mod tests {
    use super::Layout;
    #[test]
    fn strip_auto_hides_with_one_tab_except_caption_and_aero() {
        use super::strip_visible;
        assert!(!strip_visible("auto", 1, false, false));
        assert!(strip_visible("auto", 2, false, false));
        assert!(strip_visible("auto", 1, false, true));
        assert!(strip_visible("auto", 1, true, false));
        assert!(strip_visible("always", 1, false, false));
        assert!(!strip_visible("never", 5, false, true));
        assert!(strip_visible("never", 1, true, false));
    }
    #[test]
    fn title_menu_follows_icon_and_text_stops_at_buttons() {
        use super::title_menu;
        for dpi in [96, 120, 144, 192] {
            let scale = i32::from(dpi) / 24; // 4 at 96 DPI
            let bar = [8 * scale, 2 * scale, 190 * scale, 7 * scale];
            let menu = title_menu(bar, 160 * scale, 7 * scale + 1, dpi, true, false);
            assert_eq!(menu.shield, None);
            let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
            let [left, top, right, bottom] = menu.button.expect("menu");
            assert!(left >= bar[0] && top >= bar[1] && bottom <= bar[3] && right > left);
            // The glossy plate, clear of the icon, and the title clear of it.
            assert!(right - left >= (bottom - top) * 3 / 2);
            assert!(right - left >= px(30));
            assert_eq!(left - bar[0], px(3));
            assert_eq!(menu.text[0] - right, px(7));
            assert!(menu.text[2] < 160 * scale);
            // The owned span covers the ☰, the whole title and the caption's
            // last row, up to the first caption button.
            assert_eq!(menu.area[0], bar[0] + px(2));
            assert_eq!(menu.area[2], 160 * scale);
            assert_eq!(menu.area[3], 7 * scale + 1);
            assert!(menu.area[0] <= left && menu.text[2] <= menu.area[2]);
        }
        // A narrow window keeps an empty, ordered title span.
        for menu in [true, false] {
            let tiny = title_menu([30, 8, 60, 30], 40, 30, 96, menu, true);
            assert!(tiny.text[2] >= tiny.text[0]);
            assert!(tiny.area[2] >= tiny.area[0]);
        }
    }
    #[test]
    fn elevated_title_bar_leads_the_title_with_the_shield() {
        use super::{SHIELD_GAP, title_menu};
        // Windows 7 Basic at 96 DPI: title bar 26..47 x 12..34 (window
        // coordinates), caption buttons from 700, caption bottom 35.
        let bar = [26, 12, 760, 34];
        let plain = title_menu(bar, 700, 35, 96, true, false);
        let menu = title_menu(bar, 700, 35, 96, true, true);
        assert_eq!(menu.button, plain.button);
        assert_eq!(menu.area, plain.area);
        let plate = menu.button.expect("menu");
        let shield = menu.shield.expect("elevated");
        // Strip hidden: icon, ☰ plate, 10 px, shield, 5 px, title.
        assert_eq!(SHIELD_GAP, 10);
        assert_eq!(shield[0] - plate[2], 10);
        assert_eq!((shield[2] - shield[0], shield[3] - shield[1]), (13, 15));
        assert_eq!(menu.text[0] - shield[2], 5);
        // Vertically centred on the plate, inside the owned span.
        assert!(((shield[1] - plate[1]) - (plate[3] - shield[3])).abs() <= 1);
        assert!(shield[1] >= menu.area[1] && shield[3] <= menu.area[3]);
        // Strip visible: no plate; icon (its box ends 2 px into the bar), the
        // same 10 px, shield, title. Same rows, same owned span.
        let bare = title_menu(bar, 700, 35, 96, false, true);
        assert_eq!(bare.button, None);
        assert_eq!(bare.area, plain.area);
        let alone = bare.shield.expect("elevated");
        assert_eq!(alone[0] - (bar[0] + 2), 10);
        assert_eq!((alone[1], alone[3]), (shield[1], shield[3]));
        assert_eq!(bare.text[0] - alone[2], 5);
        // Toggling the strip moves the shield and title together by the plate.
        assert_eq!(shield[0] - alone[0], menu.text[0] - bare.text[0]);
        for dpi in [120, 144, 192] {
            let bar = [26, 12, 1500, 12 + 22 * i32::from(dpi) / 96];
            for with in [true, false] {
                let m = title_menu(bar, 1400, 40, dpi, with, true);
                let s = m.shield.expect("elevated");
                let lead = m.button.map_or(bar[0], |b| b[2]);
                assert!(s[0] - lead >= (10 * i32::from(dpi)) / 96);
                assert!(m.text[0] > s[2] && s[0] >= m.area[0]);
            }
        }
    }
    #[test]
    fn caption_map_and_maximized_top_edge() {
        for scale in [1, 2, 3] {
            let mut row = Layout {
                width: 800 * scale,
                height: 32 * scale,
                button: 41 * scale,
                top: 4 * scale,
                corner: 8 * scale,
                maximized: false,
            };
            assert_eq!(row.hit(1, 0, true), 13);
            assert_eq!(row.hit(799 * scale, 0, false), 14);
            assert_eq!(row.hit(400 * scale, 0, true), 12);
            for (x, hit) in [(700, 8), (740, 9), (790, 20), (500, 2), (50, 1)] {
                assert_eq!(row.hit(x * scale, 16 * scale, x == 50), hit);
            }
            row.maximized = true;
            assert_eq!(row.hit(100 * scale, 0, true), 1);
            assert_eq!(row.hit(740 * scale, 0, false), 9);
            assert_eq!(row.hit(500 * scale, 0, false), 2);
            assert_eq!(row.hit(-1, 0, false), 1);
        }
    }
    #[test]
    fn shield_slot_is_the_tab_rows_drag_margin() {
        use super::shield_slot;
        // 96 DPI, client 784 wide: caption buttons from 661, the tab row ends
        // 36 px before them (width - 4 buttons - 3 units, from x = 41).
        assert_eq!(shield_slot(784, 41, 96), Some((625, 661)));
        let row = Layout {
            width: 784,
            height: 32,
            button: 41,
            top: 4,
            corner: 8,
            maximized: false,
        };
        // The ☰ stays at 0..41; the slot drags like the empty caption.
        assert_eq!(row.hit(0, 16, false), 1);
        assert_eq!(row.hit(40, 16, false), 1);
        for x in 625..661 {
            assert_eq!(row.hit(x, 16, false), 2);
        }
        assert_eq!(row.hit(661, 16, false), 8);
        for dpi in [96_u16, 100, 120, 144, 168, 192, 288] {
            let unit = f32::from(dpi) / 8.0;
            let button = (i32::from(dpi) * 408 + 480) / 960;
            let width = 1000 * i32::from(dpi) / 96;
            let (left, right) = shield_slot(width, button, dpi).expect("wide");
            // Never inside the tab row (whose right edge is an f32), never on
            // a caption button, and wide enough for the 11 px glyph.
            #[allow(clippy::cast_precision_loss)]
            let tabs_right = width as f32 - button as f32 * 3.0 - unit * 3.0;
            #[allow(clippy::cast_precision_loss)]
            let clear = left as f32 >= tabs_right;
            assert!(clear, "{dpi}");
            assert_eq!(right, width - button * 3);
            assert!(
                right - left >= crate::shield::size(super::SHIELD_FLAT, dpi).0,
                "{dpi}"
            );
        }
        // Too narrow to clear the ☰ cell: no slot.
        assert_eq!(shield_slot(41 * 4 + 20, 41, 96), None);
    }
}
