//! Presentation restrictions for the font-query CLI; discovery owns the order.
pub fn matches(data: &[u8], index: u32, presentation: Option<&str>) -> bool {
    let Some(presentation) = presentation else {
        return true;
    };
    let Ok(face) = ttf_parser::RawFace::parse(data, index) else {
        return false;
    };
    let color = [b"COLR", b"CBDT", b"sbix", b"SVG "]
        .iter()
        .any(|tag| face.table(ttf_parser::Tag::from_bytes(tag)).is_some());
    color == (presentation == "emoji")
}
