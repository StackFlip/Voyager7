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
/// the native caption buttons and at least 30 px wide, with the title 7 px
/// after it.
///
/// The caption's pictograms (icon, ☰ plate, administrator shield) are set
/// `GAP` apart (docs/history/w71-2026-11-09.txt): the plate `GAP` after `icon`, the
/// right edge of the caption icon's artwork (the platform measures it per
/// chrome), and when the process runs elevated the shield `GAP` after the
/// plate (strip hidden) or the icon (strip visible). The shield leads the title, 5 px before it as Windows 7 sets its
/// shield before a label. Toggling the strip only inserts or removes the plate
/// and its gap.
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
    icon: i32,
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
    let x = icon + px(GAP);
    let button = menu.then(|| [x, y, x + px(30).max(tall * 3 / 2), y + tall]);
    // The right edge of the pictograms left of the title: the plate, or the
    // caption icon's box.
    let lead = button.map_or(icon, |b| b[2]);
    let shield = elevated.then(|| {
        let (width, height, _) = crate::shield::size(SHIELD_W7, dpi);
        let left = lead + px(GAP);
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
/// Windows 7 Basic and Classic: the span cut out of a `WM_NCPAINT` update
/// region, so the native title never reaches the screen there; None paints
/// the native region whole (the overlay follows at once).
///
/// `painted` is the span measured after the last native frame paint, None
/// when there was none since the last size or theme change. `buttons` is the
/// leftmost caption button's left edge measured now, inside `WM_NCPAINT`
/// before the native paint. There the title bar information is not to be
/// trusted: on Windows 7 Basic it reports the caption buttons one caption
/// button width (`SM_CXSIZE`) right of where they are painted, so a span
/// measured then covers the minimize button and the first columns of
/// maximize, and they kept whatever the screen showed there before (owner
/// feedback 2026-11-29, build/fixes/caption-artifacts). The hole is the
/// painted span, never reaching past `buttons` either.
#[must_use]
pub fn title_paint_hole(painted: Option<[i32; 4]>, buttons: i32) -> Option<[i32; 4]> {
    let [left, top, right, bottom] = painted?;
    Some([left, top, right.min(buttons).max(left), bottom.max(top)])
}
/// The Windows 7 shield at 96 DPI (title bar and strip): the size of the
/// caption icon's artwork, 13 x 15.
pub const SHIELD_W7: (i32, i32) = (13, 15);
/// The Windows 10/11 outline shield at 96 DPI, matched to the ☰ (10 x 9) and
/// the "+" (9 x 9) of the tab row: 11 x 12.
pub const SHIELD_FLAT: (i32, i32) = (11, 12);
/// Windows 7 title bar: the space at 96 DPI between the caption's pictograms,
/// icon to ☰ plate and ☰ plate (or icon) to shield (docs/history/w71-2026-11-09.txt).
/// W66 to W70 set the plate 1 empty column after the icon's artwork, so the two
/// read as one blob. 6 px gives the row one even beat; 4 px (Basic's native
/// icon-to-title space) left the icon and plate a tighter pair than plate and
/// shield, and 8 px detached the icon from the controls it belongs with.
/// Drawn side by side in build/w71/mockups.png.
pub const GAP: i32 = 6;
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
/// Windows 10/11: where the elevated tab row shows its status, in client x.
///
/// `shield` is the outline shield's left edge, and `label` the left edge of
/// the "Administrator" label after it, when there is room for it
/// (docs/history/w71-2026-11-09.txt). Nothing here ever moves the ☰, the tabs or the
/// "+": the status only takes what the tabs leave over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub shield: i32,
    pub label: Option<i32>,
}
/// Lay out the status: (c) the shield and the label, right-aligned where the
/// shield alone ends; else (a) the shield alone, centred in `shield_slot`.
///
/// - The pair's right edge is the glyph-only shield's right edge, so the
///   status ends on the same line in both states.
/// - The label follows the shield by half a unit (6 px at 96 DPI): the tab
///   titles' own text inset, so icon and word read as one item.
/// - `plus` is the right end of the "+" button's hover plate, or None when the
///   tabs overflow and scroll. The label shows only when at least three units
///   (36 px) stay empty between that plate and the shield: the same drag
///   margin the row has always kept before the caption buttons, and six times
///   the gap inside the pair, so the label never reads as the "+"'s caption.
///   Otherwise it collapses to the shield alone.
///
/// None when the window is too narrow for the slot.
#[must_use]
pub fn status(width: i32, button: i32, dpi: u16, label: i32, plus: Option<i32>) -> Option<Status> {
    let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
    let (left, right) = shield_slot(width, button, dpi)?;
    let (glyph, _, _) = crate::shield::size(SHIELD_FLAT, dpi);
    let alone = left + (right - left - glyph) / 2;
    let paired = alone + glyph - label - px(LABEL_GAP) - glyph;
    let room = plus.is_some_and(|plus| plus + px(LABEL_ROOM) <= paired) && paired >= button;
    Some(if room && label > 0 {
        Status {
            shield: paired,
            label: Some(paired + glyph + px(LABEL_GAP)),
        }
    } else {
        Status {
            shield: alone,
            label: None,
        }
    })
}
/// Windows 10/11: shield to "Administrator" label, at 96 DPI (half a unit).
pub const LABEL_GAP: i32 = 6;
/// Windows 10/11: the least empty caption between the "+" plate and the
/// shield-and-label pair, at 96 DPI (three units, the row's drag margin).
pub const LABEL_ROOM: i32 = 36;
/// Windows 10/11: the rows of the status in a caption `height` tall.
///
/// Returns `(shield_top, baseline)`. The caption buttons centre their glyphs
/// on `height / 2`; the shield's box is centred there and then dropped by its
/// optical correction (`shield::optical_drop`), and the label's baseline sits
/// 0.3 em below it. Segoe UI's cap height is 0.7 em and its x-height 0.5 em, so
/// that puts the middle of the cap-height and x-height centres, where a
/// mixed-case word reads as centred, on the same line as the buttons.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // Caption rows.
pub fn status_rows(height: i32, dpi: u16) -> (i32, i32) {
    let (wide, tall, stroke) = crate::shield::size(SHIELD_FLAT, dpi);
    let top = (height - tall) / 2 + crate::shield::optical_drop(wide, tall, stroke);
    let size = f32::from(dpi) / 8.0;
    #[allow(clippy::cast_precision_loss)]
    let baseline = libm::roundf(height as f32 * 0.5 + size * 0.3) as i32;
    (top, baseline)
}
/// Nonclient hit code of the Windows 7 title-bar ☰ (`HTOBJECT`, otherwise
/// unused: the default window procedure neither sizes, moves nor opens a menu
/// for it).
pub const HIT_MENU: i32 = 19;
/// What the Windows 7 Aero custom frame's caption band measures, in client
/// pixels (docs/history/w72-2026-11-10.txt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassMetrics {
    /// The band's height: the native frame's top rows (caption and top
    /// border) less what a maximized window hides off-screen.
    pub band: i32,
    pub width: i32,
    /// The small icon (`SM_CXSMICON`, `SM_CYSMICON`).
    pub icon: (i32, i32),
    /// `SM_CYCAPTION`.
    pub caption: i32,
    /// The caption buttons' left edge.
    pub buttons: i32,
    /// The top resize border's rows (0 when maximized).
    pub border: i32,
    /// How far the top border's ends resize diagonally.
    pub corner: i32,
    pub dpi: u16,
}
/// The glass caption band: the parts and where the title starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassCaption {
    pub metrics: GlassMetrics,
    pub icon: [i32; 4],
    /// The ☰ plate, the shield and the title's room: Basic's order and spacing.
    pub menu: TitleMenu,
    /// The title's left edge.
    pub text: i32,
}
/// Lay out the Aero glass caption as the native one is (measured on Windows 7
/// against Notepad at 96 DPI): the small icon at the client's left edge and
/// the title 5 px after it, both centred in the whole band (icon at y 7 of 30
/// restored, 3 of 22 maximized), the title's glyphs one pixel into DWM's title
/// rectangle. With the ☰ or the shield the layout is Basic's (`title_menu`):
/// the plate as tall as the caption rows less 4 px, on the band's centre.
#[must_use]
pub fn glass_caption(m: GlassMetrics, menu: bool, elevated: bool) -> GlassCaption {
    let px = |v: i32| (v * i32::from(m.dpi) + 48) / 96;
    let top = (m.band - m.icon.1) / 2;
    let icon = [0, top, m.icon.0, top + m.icon.1];
    let caption = m.caption.min(m.band);
    let bar = (m.band - caption) / 2;
    let layout = title_menu(
        [icon[2] + px(5), bar, m.width, bar + caption],
        icon[2],
        m.buttons,
        m.band,
        m.dpi,
        menu,
        elevated,
    );
    let text = if layout.button.is_none() && layout.shield.is_none() {
        icon[2] + px(5) + 1
    } else {
        layout.text[0]
    };
    GlassCaption {
        metrics: m,
        icon,
        menu: layout,
        text,
    }
}
impl GlassCaption {
    /// `WM_NCHITTEST` at client `(x, y)` inside the band; None below it. The
    /// top border resizes (its ends diagonally), the icon opens the system
    /// menu, the ☰ is `HIT_MENU`, and the rest drags (caption).
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Option<i32> {
        let m = self.metrics;
        if y < 0 || y >= m.band {
            return None;
        }
        Some(if y < m.border {
            if x < m.corner {
                13 // HTTOPLEFT
            } else if x >= m.width - m.corner {
                14 // HTTOPRIGHT
            } else {
                12 // HTTOP
            }
        } else if x < self.icon[2] + (2 * i32::from(m.dpi) + 48) / 96 {
            3 // HTSYSMENU
        } else if self.menu.button.is_some_and(|b| x >= b[0] && x < b[2]) {
            HIT_MENU
        } else {
            2 // HTCAPTION
        })
    }
}
/// Whether the tab row is shown. A Windows 10+ caption always is (it is the
/// title bar; `title_bar` decides whether it shows the tabs). `auto` shows
/// it from two tabs, and also with one tab under Windows 7 Aero composition
/// without the custom frame (Vista and Windows 7 have it; `aero` is then false).
#[must_use]
pub fn strip_visible(mode: &str, tabs: usize, caption: bool, aero: bool) -> bool {
    caption || mode == "always" || (mode == "auto" && (tabs >= 2 || aero))
}
/// Windows 10+ caption (always shown, as it is the title bar): whether it
/// shows the active tab's title alone, centred, instead of the tabs. `auto`
/// does with fewer than two tabs (a tab carried over the window counts, so
/// its slot can open), as the Windows 7 caption does when its strip hides;
/// `never` always does, since that caption has no other place for the title.
#[must_use]
pub fn title_bar(mode: &str, tabs: usize) -> bool {
    mode == "never" || (mode == "auto" && tabs < 2)
}
#[cfg(test)]
mod tests {
    use super::Layout;
    fn glass(band: i32, border: i32) -> super::GlassMetrics {
        super::GlassMetrics {
            band,
            width: 624,
            icon: (16, 16),
            caption: 22,
            buttons: 519,
            border,
            corner: 35,
            dpi: 96,
        }
    }
    #[test]
    fn glass_caption_matches_the_native_aero_caption() {
        use super::glass_caption;
        // Restored, 96 DPI (Notepad: icon at 0..16 x 7..23, title from 21).
        let plain = glass_caption(glass(30, 8), false, false);
        assert_eq!(plain.icon, [0, 7, 16, 23]);
        assert_eq!(plain.text, 22);
        assert_eq!(plain.menu.button, None);
        // The ☰: 6 px after the icon, as tall as the caption less 4 px, on
        // the band's centre; the title 7 px after it.
        let menu = glass_caption(glass(30, 8), true, false);
        assert_eq!(menu.menu.button, Some([22, 6, 52, 24]));
        assert_eq!(menu.text, 59);
        // Elevated: the shield 6 px after the ☰, the title 5 px after it; with
        // the strip shown the shield takes the plate's place.
        let admin = glass_caption(glass(30, 8), true, true);
        assert_eq!(admin.menu.shield, Some([58, 8, 71, 23]));
        assert_eq!(admin.text, 76);
        let strip = glass_caption(glass(30, 8), false, true);
        assert_eq!(strip.menu.shield.map(|s| s[0]), Some(22));
        assert_eq!(strip.text, 40);
        // Maximized: 22 rows, nothing hidden above, no resize border.
        let max = glass_caption(glass(22, 0), true, false);
        assert_eq!(max.icon, [0, 3, 16, 19]);
        assert_eq!(max.menu.button, Some([22, 2, 52, 20]));
        // The title never reaches the caption buttons.
        assert!(menu.menu.text[2] <= 519);
    }
    #[test]
    fn glass_caption_hit_codes() {
        use super::{HIT_MENU, glass_caption};
        let g = glass_caption(glass(30, 8), true, false);
        assert_eq!(g.hit(300, 2), Some(12));
        assert_eq!(g.hit(3, 2), Some(13));
        assert_eq!(g.hit(620, 2), Some(14));
        assert_eq!(g.hit(8, 15), Some(3));
        assert_eq!(g.hit(17, 15), Some(3));
        assert_eq!(g.hit(19, 15), Some(2));
        assert_eq!(g.hit(30, 15), Some(HIT_MENU));
        assert_eq!(g.hit(52, 15), Some(2));
        assert_eq!(g.hit(300, 29), Some(2));
        assert_eq!(g.hit(300, 30), None);
        assert_eq!(g.hit(300, -1), None);
        // Maximized: the top rows drag, never resize.
        let max = glass_caption(glass(22, 0), false, false);
        assert_eq!(max.hit(300, 0), Some(2));
        assert_eq!(max.hit(30, 10), Some(2));
    }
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
    fn the_windows_10_caption_shows_a_lone_tab_as_its_title() {
        use super::title_bar;
        assert!(title_bar("auto", 1));
        assert!(title_bar("auto", 0));
        assert!(!title_bar("auto", 2));
        assert!(!title_bar("always", 1));
        assert!(title_bar("never", 1));
        assert!(title_bar("never", 5));
    }
    #[test]
    fn title_paint_hole_never_reaches_the_caption_buttons() {
        use super::{title_menu, title_paint_hole};
        // Windows 7 Basic at 96 DPI, a 744 px Voyager7 window: minimize
        // 637..668, maximize 670..701 (window x). After a paint the title bar
        // information gives the minimize button at 637; inside WM_NCPAINT,
        // before the native paint, at 672 (SM_CXSIZE, 35 px, to the right).
        let painted = title_menu([24, 8, 736, 29], 26, 637, 30, 96, true, false).area;
        let measured = title_menu([24, 8, 736, 29], 26, 672, 30, 96, true, false).area;
        assert_eq!(painted, [26, 8, 637, 30]);
        assert_eq!(measured[2], 672);
        // Before the fix the hole was `measured`: all of minimize and two
        // columns of maximize were cut out of every native frame paint.
        let hole = title_paint_hole(Some(painted), measured[2]).expect("painted before");
        assert_eq!(hole, painted);
        for button in [[637, 10, 668, 27], [670, 10, 701, 27]] {
            assert!(hole[2] <= button[0], "{hole:?} reaches {button:?}");
        }
        // Nothing painted since the last size or theme change: the native
        // region whole, never a hole from the pre-paint measurement.
        assert_eq!(title_paint_hole(None, measured[2]), None);
        // Buttons measured further left bound the hole too, and it stays
        // ordered.
        assert_eq!(title_paint_hole(Some(painted), 400), Some([26, 8, 400, 30]));
        assert_eq!(title_paint_hole(Some(painted), 10), Some([26, 8, 26, 30]));
    }
    #[test]
    fn title_menu_follows_icon_and_text_stops_at_buttons() {
        use super::title_menu;
        for dpi in [96, 120, 144, 192] {
            let scale = i32::from(dpi) / 24; // 4 at 96 DPI
            let bar = [8 * scale, 2 * scale, 190 * scale, 7 * scale];
            let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
            let menu = title_menu(
                bar,
                bar[0] + px(2),
                160 * scale,
                7 * scale + 1,
                dpi,
                true,
                false,
            );
            assert_eq!(menu.shield, None);
            let [left, top, right, bottom] = menu.button.expect("menu");
            assert!(left >= bar[0] && top >= bar[1] && bottom <= bar[3] && right > left);
            // The glossy plate, clear of the icon, and the title clear of it.
            assert!(right - left >= (bottom - top) * 3 / 2);
            assert!(right - left >= px(30));
            assert_eq!(left - bar[0], px(2) + px(6));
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
            let tiny = title_menu([30, 8, 60, 30], 32, 40, 30, 96, menu, true);
            assert!(tiny.text[2] >= tiny.text[0]);
            assert!(tiny.area[2] >= tiny.area[0]);
        }
    }
    #[test]
    fn elevated_title_bar_leads_the_title_with_the_shield() {
        use super::{GAP, title_menu};
        // Windows 7 Basic at 96 DPI: title bar 26..47 x 12..34 (window
        // coordinates), caption buttons from 700, caption bottom 35.
        let bar = [26, 12, 760, 34];
        let plain = title_menu(bar, bar[0] + 2, 700, 35, 96, true, false);
        let menu = title_menu(bar, bar[0] + 2, 700, 35, 96, true, true);
        assert_eq!(menu.button, plain.button);
        assert_eq!(menu.area, plain.area);
        let plate = menu.button.expect("menu");
        let shield = menu.shield.expect("elevated");
        // Strip hidden: icon, 6 px, ☰ plate, 6 px, shield, 5 px, title.
        assert_eq!(GAP, 6);
        assert_eq!(plate[0] - (bar[0] + 2), 6);
        assert_eq!(shield[0] - plate[2], 6);
        assert_eq!((shield[2] - shield[0], shield[3] - shield[1]), (13, 15));
        assert_eq!(menu.text[0] - shield[2], 5);
        // Vertically centred on the plate, inside the owned span.
        assert!(((shield[1] - plate[1]) - (plate[3] - shield[3])).abs() <= 1);
        assert!(shield[1] >= menu.area[1] && shield[3] <= menu.area[3]);
        // Strip visible: no plate; icon (its box ends 2 px into the bar), the
        // same 6 px, shield, title. Same rows, same owned span.
        let bare = title_menu(bar, bar[0] + 2, 700, 35, 96, false, true);
        assert_eq!(bare.button, None);
        assert_eq!(bare.area, plain.area);
        let alone = bare.shield.expect("elevated");
        assert_eq!(alone[0] - (bar[0] + 2), 6);
        assert_eq!((alone[1], alone[3]), (shield[1], shield[3]));
        assert_eq!(bare.text[0] - alone[2], 5);
        // Toggling the strip moves the shield and title together by the plate
        // and one gap; the shield then sits where the plate began.
        assert_eq!(shield[0] - alone[0], menu.text[0] - bare.text[0]);
        assert_eq!(alone[0], plate[0]);
        // Classic: the icon's artwork ends at the title bar's left edge (High
        // Contrast: 1 px before it). The gaps follow the icon, the owned span
        // does not move.
        let classic = title_menu(bar, bar[0], 700, 35, 96, true, true);
        let plate = classic.button.expect("menu");
        assert_eq!(plate[0] - bar[0], 6);
        assert_eq!(classic.shield.expect("elevated")[0] - plate[2], 6);
        assert_eq!(classic.area, plain.area);
        for dpi in [120, 144, 192] {
            let bar = [26, 12, 1500, 12 + 22 * i32::from(dpi) / 96];
            for with in [true, false] {
                let m = title_menu(bar, bar[0] + 2, 1400, 40, dpi, with, true);
                let s = m.shield.expect("elevated");
                let lead = m.button.map_or(bar[0], |b| b[2]);
                assert!(s[0] - lead >= (6 * i32::from(dpi)) / 96);
                assert!(
                    m.button
                        .is_none_or(|b| b[0] - (bar[0] + 2) >= (6 * i32::from(dpi)) / 96)
                );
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
    #[test]
    fn status_shows_the_label_until_the_tabs_need_the_room() {
        use super::{Status, shield_slot, status};
        // 96 DPI, client 784 wide: slot 625..661, glyph-only shield 637..648.
        let label = 70;
        let alone = Status {
            shield: 637,
            label: None,
        };
        // One tab: the "+" plate ends at 265; two tabs at 462. (c): the pair
        // ends where the shield alone ends (648), label 6 px after the shield.
        let one = status(784, 41, 96, label, Some(265)).expect("wide");
        assert_eq!(one.label, Some(648 - label));
        assert_eq!(one.shield, 648 - label - 6 - 11);
        assert_eq!(status(784, 41, 96, label, Some(462)), Some(one));
        // The label gives way below 36 px of room, and when the tabs scroll.
        let edge = one.shield - 36;
        assert_eq!(status(784, 41, 96, label, Some(edge)), Some(one));
        assert_eq!(status(784, 41, 96, label, Some(edge + 1)), Some(alone));
        assert_eq!(status(784, 41, 96, label, Some(623)), Some(alone));
        assert_eq!(status(784, 41, 96, label, None), Some(alone));
        // No label raster: the shield alone.
        assert_eq!(status(784, 41, 96, 0, Some(265)), Some(alone));
        // Too narrow for the slot: nothing.
        assert_eq!(status(41 * 4 + 20, 41, 96, label, Some(60)), None);
        // Every DPI: the pair never reaches the slot's right edge, the shield
        // alone sits inside the slot, and the paired shield clears the ☰.
        for dpi in [96_u16, 120, 144, 168, 192, 288] {
            let button = (i32::from(dpi) * 408 + 480) / 960;
            let width = 1000 * i32::from(dpi) / 96;
            let text = 70 * i32::from(dpi) / 96;
            let (left, right) = shield_slot(width, button, dpi).expect("wide");
            let a = status(width, button, dpi, text, None).expect("slot");
            let glyph = crate::shield::size(super::SHIELD_FLAT, dpi).0;
            assert!(a.shield >= left && a.shield + glyph <= right, "{dpi}");
            let c = status(width, button, dpi, text, Some(button * 2)).expect("slot");
            let at = c.label.expect("room");
            assert_eq!(at + text, a.shield + glyph, "{dpi}");
            assert!(c.shield > button * 2, "{dpi}");
        }
    }
    #[test]
    #[allow(clippy::cast_precision_loss)] // Caption rows.
    fn status_rows_sit_on_the_caption_buttons_centre() {
        use super::status_rows;
        // 96 DPI, 32 px caption: glyph boxes 11..21 (centre 16). The 12 px
        // shield's box would be 10..22; one row of optical drop puts it at
        // 11..23. Baseline 20: cap height 11..20, x-height 14..20.
        assert_eq!(status_rows(32, 96), (11, 20));
        for dpi in [120_u16, 144, 168, 192, 288] {
            let height = (i32::from(dpi) * 324 + 480) / 960;
            let (top, baseline) = status_rows(height, dpi);
            let (_, tall, _) = crate::shield::size(super::SHIELD_FLAT, dpi);
            let size = f32::from(dpi) / 8.0;
            // Shield box within 1/8 of its height (plus rounding) of centre.
            let off = (top as f32 + tall as f32 * 0.5) - height as f32 * 0.5;
            assert!(off > 0.0 && off <= tall as f32 / 8.0 + 1.0, "{dpi}: {off}");
            let centre = baseline as f32 - size * 0.3;
            let miss = (centre - height as f32 * 0.5).abs();
            assert!(miss <= 0.5, "{dpi}");
        }
    }
}
