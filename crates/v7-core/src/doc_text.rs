//! Ghostty's configuration documentation (Markdown in Zig doc comments) as
//! blocks the Settings description pane can draw: paragraphs with their hard
//! line breaks joined, list items with their nesting, and code blocks (four
//! spaces in, or fenced) kept line by line. Inline code loses its backticks
//! and `*emphasis*` its stars; the words themselves are never changed.
extern crate alloc;
use alloc::{string::String, vec::Vec};

/// How a run of text is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub code: bool,
    pub emphasis: bool,
    pub strong: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A paragraph, or a list item's text when `bullet` (the item's first
    /// paragraph) or `depth > 0` (a later paragraph of the item).
    Text {
        depth: u8,
        bullet: bool,
        spans: Vec<Span>,
    },
    /// Preformatted lines, inside `depth` list levels.
    Code { depth: u8, text: String },
}

/// One list level: where its markers start and where their text starts.
#[derive(Clone, Copy)]
struct Level {
    marker: usize,
    content: usize,
}
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}
/// `* `, `- ` or `+ ` at the start of `rest`: the text's offset after it.
fn bullet(rest: &str) -> Option<usize> {
    let mut chars = rest.chars();
    let marker = chars.next()?;
    if !matches!(marker, '*' | '-' | '+') {
        return None;
    }
    let spaces = rest.get(1..)?.chars().take_while(|c| *c == ' ').count();
    (spaces > 0 && rest.len() > 1 + spaces).then_some(1 + spaces)
}
fn depth(levels: &[Level]) -> u8 {
    u8::try_from(levels.len()).unwrap_or(u8::MAX)
}

/// Split documentation into blocks.
#[must_use]
#[allow(clippy::too_many_lines)] // One pass over the lines with its block states.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut levels: Vec<Level> = Vec::new();
    // The paragraph being joined: depth, bullet, raw text.
    let mut open: Option<(u8, bool, String)> = None;
    // The code block being collected: depth, base indent, lines (blank
    // lines held until more code follows).
    let mut code: Option<(u8, usize, Vec<String>)> = None;
    let mut fence: Option<(u8, usize, Vec<String>)> = None;
    let mut blank = true;
    let flush = |open: &mut Option<(u8, bool, String)>, out: &mut Vec<Block>| {
        if let Some((depth, bullet, raw)) = open.take() {
            out.push(Block::Text {
                depth,
                bullet,
                spans: spans(&raw),
            });
        }
    };
    let finish = |code: &mut Option<(u8, usize, Vec<String>)>, out: &mut Vec<Block>| {
        if let Some((depth, _, mut lines)) = code.take() {
            while lines.last().is_some_and(String::is_empty) {
                lines.pop();
            }
            if !lines.is_empty() {
                out.push(Block::Code {
                    depth,
                    text: lines.join("\n"),
                });
            }
        }
    };
    for line in text.lines() {
        let line = line.trim_end();
        let at = indent(line);
        let rest = line.trim_start();
        // A fenced block keeps every line as written until its closing fence.
        if let Some((depth, base, lines)) = &mut fence {
            if rest.starts_with("```") {
                let (depth, lines) = (*depth, core::mem::take(lines));
                fence = None;
                out.push(Block::Code {
                    depth,
                    text: lines.join("\n"),
                });
                blank = false;
            } else {
                let cut = at.min(*base);
                lines.push(String::from(line.get(cut..).unwrap_or(rest)));
            }
            continue;
        }
        if rest.is_empty() {
            flush(&mut open, &mut out);
            if let Some((_, _, lines)) = &mut code {
                lines.push(String::new());
            }
            blank = true;
            continue;
        }
        if rest.starts_with("```") {
            flush(&mut open, &mut out);
            finish(&mut code, &mut out);
            fence = Some((depth(&levels), at, Vec::new()));
            continue;
        }
        let content = levels.last().map_or(0, |l| l.content);
        // An indented code block: four spaces past the text it belongs to,
        // after a blank line (or continuing one).
        if at >= content + 4 && (blank || code.is_some()) && open.is_none() {
            let base = code.as_ref().map_or(content + 4, |(_, base, _)| *base);
            let lines = &mut code
                .get_or_insert_with(|| (depth(&levels), base, Vec::new()))
                .2;
            lines.push(String::from(line.get(base.min(at)..).unwrap_or(rest)));
            blank = false;
            continue;
        }
        finish(&mut code, &mut out);
        if let Some(offset) = bullet(rest) {
            // Close deeper levels. A marker right of the current item's
            // text nests; one left of it is that item's sibling.
            while levels.last().is_some_and(|l| at < l.marker) {
                levels.pop();
            }
            if levels.last().is_some_and(|l| at < l.content) {
                levels.pop();
            }
            levels.push(Level {
                marker: at,
                content: at + offset,
            });
            flush(&mut open, &mut out);
            open = Some((
                depth(&levels),
                true,
                String::from(rest.get(offset..).unwrap_or("")),
            ));
            blank = false;
            continue;
        }
        // Text at or right of the current item's text continues the item;
        // further left after a blank line, the list has ended.
        if blank {
            while levels.last().is_some_and(|l| at < l.content) {
                levels.pop();
            }
        }
        match &mut open {
            Some((_, _, raw)) if !blank => {
                raw.push(' ');
                raw.push_str(rest);
            }
            _ => {
                flush(&mut open, &mut out);
                open = Some((depth(&levels), false, String::from(rest)));
            }
        }
        blank = false;
    }
    flush(&mut open, &mut out);
    finish(&mut code, &mut out);
    if let Some((depth, _, lines)) = fence {
        out.push(Block::Code {
            depth,
            text: lines.join("\n"),
        });
    }
    out
}

/// Inline runs: `code` without its backticks, `*emphasis*` and
/// `**strong**` without their stars, `[text](link)` as its text.
#[must_use]
#[allow(clippy::too_many_lines)] // One pass over the characters.
pub fn spans(raw: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut style = Style::default();
    let mut text = String::new();
    let push = |out: &mut Vec<Span>, text: &mut String, style: Style| {
        if text.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(last) if last.style == style => last.text.push_str(text),
            _ => out.push(Span {
                text: core::mem::take(text),
                style,
            }),
        }
        text.clear();
    };
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let after = rest.get(c.len_utf8()..).unwrap_or("");
        if c == '`' {
            // A code span runs to the same number of backticks.
            let ticks = rest.chars().take_while(|c| *c == '`').count();
            let fence = &rest[..ticks];
            if let Some(end) = rest.get(ticks..).and_then(|r| r.find(fence)) {
                push(&mut out, &mut text, style);
                let inner = &rest[ticks..ticks + end];
                let inner = inner
                    .strip_prefix(' ')
                    .and_then(|i| i.strip_suffix(' '))
                    .unwrap_or(inner);
                let mut code = String::from(inner);
                push(
                    &mut out,
                    &mut code,
                    Style {
                        code: true,
                        ..style
                    },
                );
                rest = &rest[ticks + end + ticks..];
                continue;
            }
        }
        if c == '*' {
            let strong = after.starts_with('*');
            let width = if strong { 2 } else { 1 };
            let next = rest.get(width..).and_then(|r| r.chars().next());
            let previous = text
                .chars()
                .last()
                .or_else(|| out.last().and_then(|s| s.text.chars().last()));
            let on = if strong { style.strong } else { style.emphasis };
            let opens = !on
                && next.is_some_and(|n| !n.is_whitespace())
                && rest
                    .get(width..)
                    .is_some_and(|r| r.contains(if strong { "**" } else { "*" }));
            let closes = on && previous.is_some_and(|p| !p.is_whitespace());
            if opens || closes {
                push(&mut out, &mut text, style);
                if strong {
                    style.strong = !style.strong;
                } else {
                    style.emphasis = !style.emphasis;
                }
                rest = &rest[width..];
                continue;
            }
        }
        if c == '['
            && let Some(close) = rest.find("](")
            && let Some(end) = rest[close..].find(')')
            && !rest[1..close].contains('[')
        {
            text.push_str(&rest[1..close]);
            rest = &rest[close + end + 1..];
            continue;
        }
        text.push(c);
        rest = after;
    }
    push(&mut out, &mut text, style);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(block: &Block) -> String {
        match block {
            Block::Text { spans, .. } => spans.iter().map(|s| s.text.as_str()).collect(),
            Block::Code { text, .. } => text.clone(),
        }
    }
    #[test]
    fn paragraphs_join_and_code_blocks_stay() {
        let doc = "The font families to use.\n\nYou can generate the list of valid values using the CLI:\n\n    ghostty +list-fonts\n\nThis configuration can be repeated multiple times to specify preferred\nfallback fonts.\n";
        let b = blocks(doc);
        assert_eq!(b.len(), 4);
        assert_eq!(plain(&b[0]), "The font families to use.");
        assert_eq!(
            b[2],
            Block::Code {
                depth: 0,
                text: "ghostty +list-fonts".into()
            }
        );
        assert_eq!(
            plain(&b[3]),
            "This configuration can be repeated multiple times to specify preferred fallback fonts."
        );
    }
    #[test]
    fn code_block_keeps_lines_and_inner_blank() {
        let b = blocks(
            "For example:\n\n    font-family = \"\"\n    font-family = \"My Favorite Font\"\n\nAfter.",
        );
        assert_eq!(
            b[1],
            Block::Code {
                depth: 0,
                text: "font-family = \"\"\nfont-family = \"My Favorite Font\"".into()
            }
        );
        assert_eq!(plain(&b[2]), "After.");
    }
    #[test]
    fn lists_nest_and_continue() {
        let doc = "Valid values are:\n\n * `system`\n\n   Instruct the system to notify the user.\n   On macOS, this plays a sound.\n\n * `attention` *(enabled by default)*\n\n   Request the user's attention:\n\n   - On KDE, the icon\n     is highlighted;\n\n   - On GNOME, a notification.\n\nExample: `audio`, `no-audio`\n";
        let b = blocks(doc);
        let shape: Vec<(u8, bool, String)> = b
            .iter()
            .map(|block| match block {
                Block::Text { depth, bullet, .. } => (*depth, *bullet, plain(block)),
                Block::Code { depth, .. } => (*depth, false, plain(block)),
            })
            .collect();
        assert_eq!(
            shape,
            [
                (0, false, "Valid values are:".into()),
                (1, true, "system".into()),
                (
                    1,
                    false,
                    "Instruct the system to notify the user. On macOS, this plays a sound.".into()
                ),
                (1, true, "attention (enabled by default)".into()),
                (1, false, "Request the user's attention:".into()),
                (2, true, "On KDE, the icon is highlighted;".into()),
                (2, true, "On GNOME, a notification.".into()),
                (0, false, "Example: audio, no-audio".into()),
            ]
        );
    }
    #[test]
    fn dash_items_with_hanging_lines() {
        let doc = "Possible notifications are:\n\n  - `clipboard-copy` (default: true) - Show a notification when text is copied\n    to the clipboard.\n  - `config-reload` (default: true) - Show a notification when\n    the configuration is reloaded.\n\nTo specify a notification";
        let b = blocks(doc);
        assert_eq!(b.len(), 4);
        assert_eq!(
            plain(&b[1]),
            "clipboard-copy (default: true) - Show a notification when text is copied to the clipboard."
        );
        assert!(matches!(
            b[2],
            Block::Text {
                depth: 1,
                bullet: true,
                ..
            }
        ));
        assert!(matches!(
            b[3],
            Block::Text {
                depth: 0,
                bullet: false,
                ..
            }
        ));
    }
    #[test]
    fn inline_styles() {
        let s = spans(
            "The format is `trigger=action`. *(enabled by default)* and **bold** [W3C](https://w3.org) a * b",
        );
        let codes: Vec<&str> = s
            .iter()
            .filter(|s| s.style.code)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(codes, ["trigger=action"]);
        let text: String = s.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            text,
            "The format is trigger=action. (enabled by default) and bold W3C a * b"
        );
        assert!(
            s.iter()
                .any(|s| s.style.emphasis && s.text == "(enabled by default)")
        );
        assert!(s.iter().any(|s| s.style.strong && s.text == "bold"));
        // Unclosed marks stay as written.
        let t: String = spans("ctrl+* and `open")
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(t, "ctrl+* and `open");
    }
    #[test]
    fn fenced_blocks() {
        let b = blocks("Example:\n\n```ini\nkeybind = a=b\n  indented\n```\nDone.");
        assert_eq!(
            b[1],
            Block::Code {
                depth: 0,
                text: "keybind = a=b\n  indented".into()
            }
        );
        assert_eq!(plain(&b[2]), "Done.");
    }
}
