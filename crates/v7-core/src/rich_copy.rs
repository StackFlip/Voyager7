//! Formatted copies of a selection: `CF_HTML` and RTF built from Ghostty's
//! `vt` selection format (SGR styles and OSC 8 links over plain text), so
//! a paste into Word, Outlook or `WordPad` keeps colours, bold, italic,
//! underline and strikethrough in the terminal font.
//!
//! Ghostty's `copy_to_clipboard:mixed` (the default) adds HTML without the
//! terminal's default colours, so pasted text takes the document's own;
//! `copy_to_clipboard:html` keeps them, as Ghostty's `html` copy does.
extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::fmt::Write;

/// Larger selections (in `vt` format bytes) are copied as plain text only:
/// a formatted copy costs several times the text, and a document of
/// megabytes of spans is slow to paste anyway.
pub const LIMIT: usize = 1024 * 1024;

/// The terminal's colours when the selection was copied.
#[derive(Debug, Clone, Copy)]
pub struct Colors<'a> {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub palette: &'a [[u8; 3]; 256],
}
/// The look of the copy.
#[derive(Debug, Clone, Copy)]
pub struct Look<'a> {
    /// Font families, preferred first; Cascadia Mono and Consolas follow.
    pub families: &'a [String],
    /// Points.
    pub size: f32,
    /// Keep the default foreground and background (`html`) instead of
    /// leaving them to the document (`mixed`).
    pub defaults: bool,
}

// SGR attributes, each independent.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    foreground: Option<[u8; 3]>,
    background: Option<[u8; 3]>,
    bold: bool,
    faint: bool,
    italic: bool,
    underline: bool,
    inverse: bool,
    invisible: bool,
    strike: bool,
}
const SPACES: &str = "                                                                ";
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    Text(&'a str, Style, Option<&'a str>),
    Line,
}
/// Split Ghostty's `vt` output into styled text and line breaks. Unknown
/// escape sequences are dropped.
fn pieces<'a>(vt: &'a str, colors: &Colors<'_>, mut emit: impl FnMut(Piece<'a>)) {
    let mut style = Style::default();
    let mut link: Option<&'a str> = None;
    let bytes = vt.as_bytes();
    let mut i = 0;
    let mut start = 0;
    let flush = |from: usize, to: usize, style: Style, link, emit: &mut dyn FnMut(Piece<'a>)| {
        let mut text = vt.get(from..to).unwrap_or("");
        while !text.is_empty() {
            let cut = text.find(['\r', '\n']).unwrap_or(text.len());
            if cut > 0 {
                emit(Piece::Text(text.get(..cut).unwrap_or(""), style, link));
            }
            let rest = text.get(cut..).unwrap_or("");
            if rest.is_empty() {
                break;
            }
            emit(Piece::Line);
            let skip = if rest.starts_with("\r\n") { 2 } else { 1 };
            text = rest.get(skip..).unwrap_or("");
        }
    };
    while i < bytes.len() {
        if bytes.get(i) != Some(&0x1b) {
            i += 1;
            continue;
        }
        flush(start, i, style, link, &mut emit);
        match bytes.get(i + 1) {
            Some(b'[') => {
                let body = i + 2;
                let end = bytes
                    .get(body..)
                    .and_then(|b| b.iter().position(|c| (0x40..=0x7e).contains(c)))
                    .map_or(bytes.len(), |p| body + p);
                let parameters = vt.get(body..end).unwrap_or("");
                match bytes.get(end) {
                    Some(b'm') => sgr(parameters, &mut style, colors),
                    // Ghostty writes a run of empty cells as cursor forward.
                    Some(b'C') => {
                        let mut count = parameters.parse::<usize>().unwrap_or(1).clamp(1, 4096);
                        while count > 0 {
                            let run = count.min(SPACES.len());
                            emit(Piece::Text(SPACES.get(..run).unwrap_or(""), style, link));
                            count -= run;
                        }
                    }
                    _ => {}
                }
                i = end + 1;
            }
            Some(b']') => {
                let body = i + 2;
                let (end, after) = osc_end(bytes, body);
                if let Some(target) = vt
                    .get(body..end)
                    .and_then(|o| o.strip_prefix("8;"))
                    .and_then(|o| o.split_once(';'))
                    .map(|(_, uri)| uri)
                {
                    link = (!target.is_empty()).then_some(target);
                }
                i = after;
            }
            _ => i += 2,
        }
        start = i.min(bytes.len());
    }
    flush(start, bytes.len(), style, link, &mut emit);
}
/// An OSC body's end and the index after its terminator (ST or BEL).
fn osc_end(bytes: &[u8], body: usize) -> (usize, usize) {
    let mut j = body;
    while j < bytes.len() {
        match bytes.get(j) {
            Some(7) => return (j, j + 1),
            Some(0x1b) if bytes.get(j + 1) == Some(&b'\\') => return (j, j + 2),
            _ => j += 1,
        }
    }
    (bytes.len(), bytes.len())
}
fn sgr(parameters: &str, style: &mut Style, colors: &Colors<'_>) {
    let mut list = parameters.split(';');
    while let Some(item) = list.next() {
        let (code, sub) = item.split_once(':').unwrap_or((item, ""));
        match code {
            "" | "0" => *style = Style::default(),
            "1" => style.bold = true,
            "2" => style.faint = true,
            "3" => style.italic = true,
            "4" => style.underline = sub != "0",
            "7" => style.inverse = true,
            "8" => style.invisible = true,
            "9" => style.strike = true,
            "38" | "48" | "58" => {
                let color = match list.next() {
                    Some("5") => list
                        .next()
                        .and_then(|n| n.parse::<u8>().ok())
                        .and_then(|n| colors.palette.get(usize::from(n)).copied()),
                    Some("2") => {
                        let mut channel = || list.next().and_then(|n| n.parse::<u8>().ok());
                        match (channel(), channel(), channel()) {
                            (Some(r), Some(g), Some(b)) => Some([r, g, b]),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                match code {
                    "38" => style.foreground = color,
                    "48" => style.background = color,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
/// A run's foreground and background to write: None leaves it to the
/// document (`mixed`) or to the surrounding default (`html`).
fn resolved(style: Style, colors: &Colors<'_>) -> (Option<[u8; 3]>, Option<[u8; 3]>) {
    let (mut foreground, mut background) = (style.foreground, style.background);
    if style.inverse {
        (foreground, background) = (
            Some(background.unwrap_or(colors.background)),
            Some(foreground.unwrap_or(colors.foreground)),
        );
    }
    if style.invisible {
        foreground = Some(background.unwrap_or(colors.background));
    } else if style.faint {
        // Ghostty draws faint text at half opacity over its background.
        let over = background.unwrap_or(colors.background);
        let base = foreground.unwrap_or(colors.foreground);
        let mix =
            |a: u8, b: u8| u8::try_from(u16::midpoint(u16::from(a), u16::from(b))).unwrap_or(a);
        foreground = Some([
            mix(base[0], over[0]),
            mix(base[1], over[1]),
            mix(base[2], over[2]),
        ]);
    }
    (foreground, background)
}

/// The selection's HTML fragment: one block in the terminal font with a
/// `<br>` per line, a `<span>` per styled run, `<a>` for OSC 8 links.
/// Repeated and leading spaces are `&nbsp;` so word processors keep
/// columns. Non-ASCII is written as character references, so the fragment
/// is ASCII.
#[must_use]
pub fn html(vt: &str, colors: &Colors<'_>, look: &Look<'_>) -> String {
    let mut out = String::with_capacity(vt.len() * 2 + 256);
    out.push_str("<div style=\"font-family:");
    for family in families(look) {
        let _ = write!(
            out,
            "'{}',",
            family.replace(['\'', '"', '<', '>', '&', ';'], "")
        );
    }
    let _ = write!(
        out,
        "monospace;font-size:{}pt;white-space:pre;",
        points(look.size)
    );
    if look.defaults {
        let _ = write!(
            out,
            "color:{};background-color:{};",
            hex(colors.foreground),
            hex(colors.background)
        );
    }
    out.push_str("\">");
    let mut space = true;
    pieces(vt, colors, |piece| match piece {
        Piece::Line => {
            out.push_str("<br>");
            space = true;
        }
        Piece::Text(text, style, link) => {
            if let Some(link) = link {
                out.push_str("<a href=\"");
                escape_html(&mut out, link, &mut false);
                out.push_str("\">");
            }
            let styled = span(&mut out, style, colors);
            escape_html(&mut out, text, &mut space);
            if styled {
                out.push_str("</span>");
            }
            if link.is_some() {
                out.push_str("</a>");
            }
        }
    });
    out.push_str("</div>");
    out
}
/// Open a run's `<span>`; false for a run with nothing to style.
fn span(out: &mut String, style: Style, colors: &Colors<'_>) -> bool {
    let (foreground, background) = resolved(style, colors);
    let styled = foreground.is_some()
        || background.is_some()
        || style.bold
        || style.italic
        || style.underline
        || style.strike;
    if !styled {
        return false;
    }
    out.push_str("<span style=\"");
    if let Some(c) = foreground {
        let _ = write!(out, "color:{};", hex(c));
    }
    if let Some(c) = background {
        let _ = write!(out, "background-color:{};", hex(c));
    }
    if style.bold {
        out.push_str("font-weight:bold;");
    }
    if style.italic {
        out.push_str("font-style:italic;");
    }
    match (style.underline, style.strike) {
        (true, true) => out.push_str("text-decoration:underline line-through;"),
        (true, false) => out.push_str("text-decoration:underline;"),
        (false, true) => out.push_str("text-decoration:line-through;"),
        (false, false) => {}
    }
    out.push_str("\">");
    true
}
fn escape_html(out: &mut String, text: &str, space: &mut bool) {
    for c in text.chars() {
        match c {
            ' ' if *space => out.push_str("&nbsp;"),
            ' ' => out.push(' '),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\t' => out.push_str("&nbsp;&nbsp;&nbsp;&nbsp;"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c if c.is_ascii_control() => {}
            c => {
                let _ = write!(out, "&#{};", u32::from(c));
            }
        }
        *space = c == ' ' || c == '\t';
    }
}
/// Wrap an HTML fragment in the `CF_HTML` clipboard envelope, whose header
/// gives the byte offsets of the document and the fragment.
#[must_use]
pub fn cf_html(fragment: &str) -> String {
    const HEADER: usize = 105; // The header below with ten-digit offsets.
    let prefix = "<html><body>\r\n<!--StartFragment-->";
    let suffix = "<!--EndFragment-->\r\n</body></html>";
    let start_fragment = HEADER + prefix.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + suffix.len();
    let mut out = String::with_capacity(end_html);
    let _ = write!(
        out,
        "Version:0.9\r\nStartHTML:{HEADER:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    );
    debug_assert_eq!(out.len(), HEADER);
    out.push_str(prefix);
    out.push_str(fragment);
    out.push_str(suffix);
    out
}

/// The selection as an RTF document in the terminal font, a colour table
/// of the colours used, a group per styled run and `\line` per line.
#[must_use]
pub fn rtf(vt: &str, colors: &Colors<'_>, look: &Look<'_>) -> String {
    let mut table: Vec<[u8; 3]> = Vec::new();
    let index = |table: &mut Vec<[u8; 3]>, color: [u8; 3]| -> usize {
        if let Some(i) = table.iter().position(|c| *c == color) {
            return i + 1;
        }
        table.push(color);
        table.len()
    };
    let mut body = String::with_capacity(vt.len() * 2 + 64);
    if look.defaults {
        let (f, b) = (
            index(&mut table, colors.foreground),
            index(&mut table, colors.background),
        );
        let _ = write!(body, "\\cf{f}\\chcbpat{b}\\cb{b}\\highlight{b} ");
    }
    pieces(vt, colors, |piece| match piece {
        Piece::Line => body.push_str("\\line\r\n"),
        Piece::Text(text, style, _) => {
            body.push('{');
            let (foreground, background) = resolved(style, colors);
            if let Some(c) = foreground {
                let _ = write!(body, "\\cf{}", index(&mut table, c));
            }
            if let Some(c) = background {
                let i = index(&mut table, c);
                let _ = write!(body, "\\chcbpat{i}\\cb{i}\\highlight{i}");
            }
            for (on, word) in [
                (style.bold, "\\b"),
                (style.italic, "\\i"),
                (style.underline, "\\ul"),
                (style.strike, "\\strike"),
            ] {
                if on {
                    body.push_str(word);
                }
            }
            // A control word ends at a space.
            if body.ends_with(|c: char| c.is_ascii_alphanumeric()) {
                body.push(' ');
            }
            escape_rtf(&mut body, text);
            body.push('}');
        }
    });
    let mut out = String::with_capacity(body.len() + 256);
    out.push_str("{\\rtf1\\ansi\\deff0\\uc1{\\fonttbl{\\f0\\fmodern\\fprq1 ");
    let mut names = families(look);
    let first = names.next().unwrap_or("Consolas");
    escape_rtf(&mut out, &first.replace([';', '{', '}', '\\'], ""));
    out.push_str("{\\*\\falt Consolas};}}{\\colortbl ;");
    for [r, g, b] in &table {
        let _ = write!(out, "\\red{r}\\green{g}\\blue{b};");
    }
    // Half points.
    let half = points(look.size * 2.0);
    let _ = write!(out, "}}\\f0\\fs{half} ");
    out.push_str(&body);
    out.push('}');
    out
}
fn escape_rtf(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\tab "),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c if c.is_ascii_control() => {}
            c => {
                let mut units = [0_u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    // RTF \u takes a signed 16-bit value.
                    let _ = write!(out, "\\u{}?", i32::from(unit.cast_signed()));
                }
            }
        }
    }
}
fn families<'a>(look: &'a Look<'_>) -> impl Iterator<Item = &'a str> {
    let configured = look
        .families
        .iter()
        .map(String::as_str)
        .filter(|f| !f.is_empty());
    let defaults = ["Cascadia Mono", "Consolas"]
        .into_iter()
        .filter(|d| !look.families.iter().any(|f| f.eq_ignore_ascii_case(d)));
    configured.chain(defaults)
}
/// A whole number of points (or half points) from 1 to 1638.
fn points(size: f32) -> u16 {
    let size = if size.is_finite() {
        size.clamp(1.0, 1638.0)
    } else {
        12.0
    };
    // Clamped above, so the cast keeps the value.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let points = (size + 0.5) as u16;
    points
}
fn hex([r, g, b]: [u8; 3]) -> String {
    let mut out = String::with_capacity(7);
    let _ = write!(out, "#{r:02x}{g:02x}{b:02x}");
    out
}
