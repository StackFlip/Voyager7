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
/// The title prompt, a task-dialog layout: the main instruction, one line
/// of explanation and the text field on white, then OK and Cancel at the
/// right of a gray command bar. Rectangles are `[left, top, width, height]`.
#[derive(Debug, PartialEq, Eq)]
pub struct TitlePrompt {
    pub instruction: [i32; 4],
    pub body: [i32; 4],
    pub field: [i32; 4],
    /// Top of the command bar.
    pub footer: i32,
    pub ok: [i32; 4],
    pub cancel: [i32; 4],
    /// Client size that holds it all.
    pub size: (i32, i32),
}
/// Measurements in pixels for [`title_prompt`].
#[derive(Debug, Clone, Copy)]
pub struct TitleMetrics {
    pub width: i32,
    pub margin: (i32, i32),
    pub instruction: i32,
    pub line: i32,
    pub field: i32,
    /// Space between the instruction, the explanation and the field.
    pub gap: i32,
    pub button: (i32, i32),
    pub button_gap: i32,
    /// Command bar padding above and below the buttons.
    pub bar: i32,
}
#[must_use]
pub fn title_prompt(m: TitleMetrics) -> TitlePrompt {
    let content = (m.width - 2 * m.margin.0).max(1);
    let left = m.margin.0;
    let mut y = m.margin.1;
    let instruction = [left, y, content, m.instruction];
    y += m.instruction + m.gap;
    let body = [left, y, content, m.line];
    y += m.line + m.gap;
    let field = [left, y, content, m.field];
    y += m.field + m.margin.1;
    let footer = y;
    let top = footer + m.bar;
    let right = left + content;
    let cancel = [right - m.button.0, top, m.button.0, m.button.1];
    let ok = [
        cancel[0] - m.button_gap - m.button.0,
        top,
        m.button.0,
        m.button.1,
    ];
    TitlePrompt {
        instruction,
        body,
        field,
        footer,
        ok,
        cancel,
        size: (m.width, top + m.button.1 + m.bar),
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn title_prompt_stacks_and_right_aligns_ok_then_cancel() {
        // Segoe UI 9 at 96 and 144 DPI: 7-unit margins, 14-unit fields.
        for (scale, width) in [(1, 330), (2, 495)] {
            let m = super::TitleMetrics {
                width,
                margin: (11 * scale, 11 * scale),
                instruction: 21 * scale,
                line: 13 * scale,
                field: 23 * scale,
                gap: 6 * scale,
                button: (75 * scale, 23 * scale),
                button_gap: 6 * scale,
                bar: 11 * scale,
            };
            let p = super::title_prompt(m);
            assert_eq!(p.instruction[1], m.margin.1);
            assert!(p.instruction[1] + p.instruction[3] < p.body[1]);
            assert!(p.body[1] + p.body[3] < p.field[1]);
            assert!(p.field[1] + p.field[3] < p.footer);
            assert_eq!(p.field[0], m.margin.0);
            assert_eq!(p.field[0] + p.field[2], width - m.margin.0);
            // OK, then Cancel, flush with the field's right edge.
            assert_eq!(p.cancel[0] + p.cancel[2], width - m.margin.0);
            assert_eq!(p.ok[0] + p.ok[2] + m.button_gap, p.cancel[0]);
            assert_eq!(p.ok[1], p.footer + m.bar);
            assert_eq!(p.size, (width, p.ok[1] + p.ok[3] + m.bar));
        }
    }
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
