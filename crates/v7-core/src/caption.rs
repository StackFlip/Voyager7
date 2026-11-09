//! Caption hit regions, in physical client pixels. Native frame hits win outside.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub button: i32,
    pub top: i32,
    pub corner: i32,
    pub maximized: bool,
    /// Left edge of the ☰ cell: 0, or the width of the administrator shield's
    /// cell left of it (a glyph only, so it drags the window like the caption).
    pub menu: i32,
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
        if interactive || (x >= self.menu && x < self.menu + self.button) {
            1
        } else {
            2
        }
    }
}
/// Windows 7 title-bar ☰ (Basic, Classic): rectangles as `[left, top, right,
/// bottom]` in window coordinates. The native title bar rectangle starts after
/// the system-menu icon; the ☰ takes the title's old place and the title moves
/// right of it, ending before the caption buttons.
///
/// The ☰ is the strip's glossy application button at caption size: as tall as
/// the native caption buttons and at least 30 px wide, 3 px clear of the icon,
/// with the title 7 px after it. When the process runs elevated, the
/// administrator shield follows the plate by 6 px and the title the shield by
/// 5 px, as Windows 7 sets its shield before a label.
///
/// `area` is the span we own and paint: from just after the icon (its shadow
/// can reach 2 px into the title bar rectangle) to the leftmost caption button,
/// and down to `caption_bottom`, the last row of the caption background. That
/// is the client top under a visual style (its caption part runs one row below
/// the title bar rectangle) and the title bar bottom less the separator row in
/// Classic. Every native title pixel falls inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleMenu {
    pub button: [i32; 4],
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
    elevated: bool,
) -> TitleMenu {
    let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
    let [left, top, right, bottom] = bar;
    let height = bottom - top;
    let tall = (height - px(4)).max(px(12));
    let y = top + (height - tall) / 2;
    let x = left + px(3);
    let button = [x, y, x + px(30).max(tall * 3 / 2), y + tall];
    let shield = elevated.then(|| {
        let (width, height, _) = crate::shield::size(SHIELD_W7, dpi);
        let left = button[2] + px(6);
        // On the plate's vertical centre, rounded up as the plate's bars are.
        let top = y + (tall - height + 1) / 2;
        [left, top, left + width, top + height]
    });
    let text_left = shield.map_or(button[2] + px(7), |s| s[2] + px(5));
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
            buttons.min(right).max(button[2]),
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
/// Width of the shield's cell left of the Windows 10/11 ☰ (28 px at 96 DPI).
#[must_use]
pub fn shield_cell(dpi: u16) -> i32 {
    (28 * i32::from(dpi) + 48) / 96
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
            let menu = title_menu(bar, 160 * scale, 7 * scale + 1, dpi, false);
            assert_eq!(menu.shield, None);
            let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
            let [left, top, right, bottom] = menu.button;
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
        let tiny = title_menu([30, 8, 60, 30], 40, 30, 96, true);
        assert!(tiny.text[2] >= tiny.text[0]);
    }
    #[test]
    fn elevated_title_menu_puts_the_shield_before_the_title() {
        use super::title_menu;
        // Windows 7 Basic at 96 DPI: title bar 26..47 x 12..34 (window
        // coordinates), caption buttons from 700, caption bottom 35.
        let plain = title_menu([26, 12, 760, 34], 700, 35, 96, false);
        let menu = title_menu([26, 12, 760, 34], 700, 35, 96, true);
        assert_eq!(menu.button, plain.button);
        assert_eq!(menu.area, plain.area);
        let shield = menu.shield.expect("elevated");
        assert_eq!(shield[0] - menu.button[2], 6);
        assert_eq!((shield[2] - shield[0], shield[3] - shield[1]), (13, 15));
        assert_eq!(menu.text[0] - shield[2], 5);
        // Vertically centred on the plate, inside the owned span.
        let (top, bottom) = (menu.button[1], menu.button[3]);
        assert!(((shield[1] - top) - (bottom - shield[3])).abs() <= 1);
        assert!(shield[1] >= menu.area[1] && shield[3] <= menu.area[3]);
        for dpi in [120, 144, 192] {
            let m = title_menu(
                [26, 12, 1500, 12 + 22 * i32::from(dpi) / 96],
                1400,
                40,
                dpi,
                true,
            );
            let s = m.shield.expect("elevated");
            assert!(s[0] > m.button[2] && m.text[0] > s[2]);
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
                menu: 0,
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
    fn shield_cell_drags_and_the_menu_cell_moves_right() {
        let row = Layout {
            width: 800,
            height: 32,
            button: 41,
            top: 4,
            corner: 8,
            maximized: false,
            menu: super::shield_cell(96),
        };
        assert_eq!(row.menu, 28);
        assert_eq!(row.hit(10, 16, false), 2);
        assert_eq!(row.hit(28, 16, false), 1);
        assert_eq!(row.hit(68, 16, false), 1);
        assert_eq!(row.hit(69, 16, false), 2);
        assert_eq!(super::shield_cell(192), 56);
    }
}
