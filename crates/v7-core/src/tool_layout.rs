//! Pure layout geometry, in the caller's pixel or dialog-unit coordinate space.
#[derive(Debug, PartialEq, Eq)]
pub struct Panes {
    pub list: [i32; 4],
    pub detail: [i32; 4],
    pub footer: i32,
}
#[must_use]
pub fn settings(
    width: i32,
    height: i32,
    margin: (i32, i32),
    gap: i32,
    footer_height: i32,
    detail_min: i32,
) -> Panes {
    let footer = (height - footer_height).max(0);
    let content = (width - 2 * margin.0 - gap).max(2);
    let detail = (content * 42 / 100).max(detail_min).min(content - 1);
    let list = content - detail;
    let height = (footer - 2 * margin.1).max(1);
    Panes {
        list: [margin.0, margin.1, list, height],
        detail: [margin.0 + list + gap, margin.1, detail, height],
        footer,
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn resizing_fills_width_and_height_without_overlap() {
        for (w, h) in [(470, 300), (640, 480), (1920, 1080)] {
            let p = super::settings(w, h, (8, 8), 14, 28, 170);
            assert_eq!(p.detail[0] + p.detail[2], w - 8);
            assert_eq!(p.list[1] + p.list[3], h - 28 - 8);
            assert!(p.list[0] + p.list[2] < p.detail[0]);
            assert!(p.detail[2] >= 170);
        }
    }
}
