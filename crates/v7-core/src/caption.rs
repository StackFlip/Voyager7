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
/// Windows 7 title-bar ☰ (Basic, Classic): rectangles as `[left, top, right,
/// bottom]` in window coordinates. The native title bar rectangle starts after
/// the system-menu icon; the ☰ takes the title's old place and the title moves
/// right of it, ending before the caption buttons.
///
/// The ☰ is a Quick Access Toolbar cell, as `WordPad` puts beside its icon: a
/// 16 px glyph in a 22 px cell, as tall as the native caption buttons. The
/// glyph starts as far from the caption icon as the native title would, and
/// the title keeps the same distance from the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleMenu {
    pub button: [i32; 4],
    pub text: [i32; 4],
    /// The span repainted after each native caption paint.
    pub area: [i32; 4],
}
#[must_use]
pub fn title_menu(bar: [i32; 4], buttons: i32, dpi: u16) -> TitleMenu {
    let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
    let [left, top, right, bottom] = bar;
    let height = bottom - top;
    let tall = (height - px(4)).max(px(12));
    let y = top + (height - tall) / 2;
    let x = left + px(3);
    let button = [x, y, x + px(22), y + tall];
    let text_left = button[2] + px(4);
    let text = [
        text_left,
        top,
        (buttons.min(right) - px(4)).max(text_left),
        bottom,
    ];
    TitleMenu {
        button,
        text,
        area: [left, top, text[2].max(button[2]), bottom],
    }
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
            let menu = title_menu(bar, 160 * scale, dpi);
            let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
            let [left, top, right, bottom] = menu.button;
            assert!(left >= bar[0] && top >= bar[1] && bottom <= bar[3] && right > left);
            // A cell for a 16 px glyph with 3 px each side, clear of the icon,
            // and the title clear of the cell.
            assert_eq!(right - left, px(22));
            assert!(left - bar[0] >= px(3));
            assert!(menu.text[0] - right >= px(4));
            assert!(menu.text[2] < 160 * scale);
            assert_eq!(menu.area[0], bar[0]);
            assert_eq!(menu.area[2], menu.text[2]);
        }
        // A narrow window keeps an empty, ordered title span.
        let tiny = title_menu([30, 8, 60, 30], 40, 96);
        assert!(tiny.text[2] >= tiny.text[0]);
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
}
