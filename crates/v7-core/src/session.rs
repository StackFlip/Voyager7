//! Saved window state (`window-save-state`): the windows, where they were,
//! their tabs, each tab's split layout, and each terminal's working
//! directory, profile, title and font size, with an optional file of its
//! recent output. Ghostty saves this on macOS only; on Windows Voyager7
//! keeps it in `%LOCALAPPDATA%\Voyager7\session\CLASS\`.
//!
//! The file is UTF-8 text, one record per line, fields separated by tabs,
//! with `\\`, `\t` and `\n` escaped. Anything that does not parse is
//! dropped whole: a broken file never restores half a window.
//!
//! ```text
//! voyager7-session 1
//! window LEFT TOP RIGHT BOTTOM MAXIMIZED ACTIVE-TAB
//! tab FOCUSED-LEAF ZOOMED-LEAF TITLE
//! split h|v RATIO
//! leaf POINTS PROFILE CWD TITLE OUTPUT-FILE
//! ```
extern crate alloc;
use crate::split_tree::{Layout, Shape, SplitTree};
use alloc::{string::String, vec::Vec};

/// The first line.
pub const MAGIC: &str = "voyager7-session 1";
/// Windows a saved state brings back.
pub const WINDOWS_MAX: usize = 16;
/// Tabs per window (the tab strip's own cap).
pub const TABS_MAX: usize = 64;
/// The file's size cap: far above 16 windows of 64 tabs of 16 splits'
/// paths and titles.
pub const FILE_BYTES_MAX: usize = 4 * 1024 * 1024;
/// A field longer than this is not a path or title (32 Ki UTF-16 units).
const FIELD_MAX: usize = 32 * 1024 * 3;
/// Saved output per terminal and for the whole state (`v7-window-save-scrollback`).
pub const OUTPUT_BYTES_MAX: usize = 512 * 1024;
pub const OUTPUT_TOTAL_MAX: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub windows: Vec<SavedWindow>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedWindow {
    /// The restored (not maximized) rectangle, screen pixels.
    pub rect: [i32; 4],
    pub maximized: bool,
    pub active: usize,
    pub tabs: Vec<SavedTab>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    /// The split layout in pre-order; one `Leaf` per surface.
    pub shape: Vec<Shape>,
    /// Indexes into `surfaces`.
    pub focused: usize,
    pub zoomed: Option<usize>,
    /// A title set with `prompt_tab_title` or `set_tab_title`.
    pub title: Option<String>,
    pub surfaces: Vec<SavedSurface>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedSurface {
    /// Font size in hundredths of a point.
    pub centipoints: u32,
    pub profile: Option<String>,
    pub cwd: Option<String>,
    /// A title set for this terminal (`prompt_surface_title`, `--title`).
    pub title: Option<String>,
    /// The file name of its saved output, beside the state file.
    pub output: Option<String>,
}

fn escape(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
}
fn unescape(field: &str) -> Option<String> {
    if field.len() > FIELD_MAX {
        return None;
    }
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}
fn optional(out: &mut String, value: Option<&str>) {
    out.push('\t');
    escape(out, value.unwrap_or(""));
}
/// An optional field: Err for a bad escape, Ok(None) when empty.
fn field(value: &str) -> Result<Option<String>, ()> {
    let text = unescape(value).ok_or(())?;
    Ok((!text.is_empty()).then_some(text))
}

impl Session {
    /// The state as file text.
    #[must_use]
    pub fn serialize(&self) -> String {
        use core::fmt::Write;
        let mut out = String::from(MAGIC);
        out.push('\n');
        for window in self.windows.iter().take(WINDOWS_MAX) {
            let [left, top, right, bottom] = window.rect;
            let _ = writeln!(
                out,
                "window\t{left}\t{top}\t{right}\t{bottom}\t{}\t{}",
                u8::from(window.maximized),
                window.active
            );
            for tab in window.tabs.iter().take(TABS_MAX) {
                let _ = write!(out, "tab\t{}\t", tab.focused);
                match tab.zoomed {
                    Some(zoomed) => {
                        let _ = write!(out, "{zoomed}");
                    }
                    None => out.push('-'),
                }
                optional(&mut out, tab.title.as_deref());
                out.push('\n');
                let mut surfaces = tab.surfaces.iter();
                for node in &tab.shape {
                    match node {
                        Shape::Split { layout, ratio } => {
                            let name = if *layout == Layout::Horizontal {
                                'h'
                            } else {
                                'v'
                            };
                            let _ = writeln!(out, "split\t{name}\t{ratio}");
                        }
                        Shape::Leaf => {
                            let surface = surfaces.next().cloned().unwrap_or_default();
                            let _ = write!(out, "leaf\t{}", surface.centipoints);
                            optional(&mut out, surface.profile.as_deref());
                            optional(&mut out, surface.cwd.as_deref());
                            optional(&mut out, surface.title.as_deref());
                            optional(&mut out, surface.output.as_deref());
                            out.push('\n');
                        }
                    }
                }
            }
        }
        out.push_str("end\n");
        out
    }
    /// Parse file text; None for anything but a whole, valid state.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > FILE_BYTES_MAX {
            return None;
        }
        let mut lines = text.lines();
        if lines.next()? != MAGIC {
            return None;
        }
        let mut session = Self::default();
        let mut ended = false;
        for line in lines {
            if ended {
                return None;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.as_slice() == ["end"] {
                ended = true;
            } else {
                session.record(&fields)?;
            }
        }
        if !ended {
            return None;
        }
        session.validate().then_some(session)
    }
    /// Apply one record line.
    fn record(&mut self, fields: &[&str]) -> Option<()> {
        match fields {
            ["window", left, top, right, bottom, maximized, active] => {
                if self.windows.len() >= WINDOWS_MAX {
                    return None;
                }
                self.windows.push(SavedWindow {
                    rect: [
                        left.parse().ok()?,
                        top.parse().ok()?,
                        right.parse().ok()?,
                        bottom.parse().ok()?,
                    ],
                    maximized: match *maximized {
                        "0" => false,
                        "1" => true,
                        _ => return None,
                    },
                    active: active.parse().ok()?,
                    tabs: Vec::new(),
                });
            }
            ["tab", focused, zoomed, title] => {
                let window = self.windows.last_mut()?;
                if window.tabs.len() >= TABS_MAX {
                    return None;
                }
                window.tabs.push(SavedTab {
                    shape: Vec::new(),
                    focused: focused.parse().ok()?,
                    zoomed: if *zoomed == "-" {
                        None
                    } else {
                        Some(zoomed.parse().ok()?)
                    },
                    title: field(title).ok()?,
                    surfaces: Vec::new(),
                });
            }
            ["split", layout, ratio] => {
                let tab = self.windows.last_mut()?.tabs.last_mut()?;
                tab.shape.push(Shape::Split {
                    layout: match *layout {
                        "h" => Layout::Horizontal,
                        "v" => Layout::Vertical,
                        _ => return None,
                    },
                    ratio: crate::number::float32(ratio).filter(|r| r.is_finite())?,
                });
            }
            ["leaf", points, profile, cwd, title, output] => {
                let tab = self.windows.last_mut()?.tabs.last_mut()?;
                tab.shape.push(Shape::Leaf);
                tab.surfaces.push(SavedSurface {
                    centipoints: points.parse().ok()?,
                    profile: field(profile).ok()?,
                    cwd: field(cwd).ok()?,
                    title: field(title).ok()?,
                    output: field(output).ok()?.filter(|name| output_name(name)),
                });
            }
            _ => return None,
        }
        Some(())
    }
    /// Every tab is one tree whose leaves are its surfaces, with valid
    /// indexes; every window has a tab.
    fn validate(&self) -> bool {
        self.windows.iter().all(|window| {
            !window.tabs.is_empty()
                && window.active < window.tabs.len()
                && window.tabs.iter().all(|tab| {
                    let ids: Vec<u64> = (0..tab.surfaces.len() as u64).collect();
                    SplitTree::from_shape(&tab.shape, &ids).is_some()
                        && tab.focused < tab.surfaces.len()
                        && tab.zoomed.is_none_or(|z| z < tab.surfaces.len())
                })
        })
    }
}

/// A saved-output file name this state may name: `N.vt` only, so a state
/// file can never point outside its own folder.
#[must_use]
pub fn output_name(name: &str) -> bool {
    name.strip_suffix(".vt").is_some_and(|stem| {
        !stem.is_empty() && stem.len() <= 6 && stem.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The tail of `output` that fits `budget` bytes, cut after a line end so
/// it starts on a line of its own, with attributes reset first.
/// # Panics
/// Never: the tail is cut to fit.
#[must_use]
pub fn output_tail(output: &[u8], budget: usize) -> Vec<u8> {
    const RESET: &[u8] = b"\x1b[0m";
    if budget <= RESET.len() {
        return Vec::new();
    }
    let room = budget - RESET.len();
    let start = if output.len() <= room {
        0
    } else {
        let from = output.len() - room;
        match output
            .get(from..)
            .and_then(|t| t.iter().position(|b| *b == b'\n'))
        {
            Some(newline) => from + newline + 1,
            None => output.len(),
        }
    };
    let mut tail = Vec::with_capacity(RESET.len() + output.len() - start);
    tail.extend_from_slice(RESET);
    tail.extend_from_slice(output.get(start..).unwrap_or_default());
    assert!(tail.len() <= budget);
    tail
}
