//! Presentation restrictions for the font-query CLI; discovery owns the order.
pub fn matches(data: &[u8], index: u32, presentation: Option<&str>) -> bool {
    let Some(presentation) = presentation else {
        return true;
    };
    let Some(color) = v7_text::discovery::has_color_table(data, index) else {
        return false;
    };
    color == (presentation == "emoji")
}
