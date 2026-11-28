//! Small colour icons for the app menu, drawn by our own code at any size.
//!
//! Each glyph is a short list of shapes on a 16-unit grid. Straight edges and
//! one-unit strokes sit on whole units, and [`sample`] snaps them to whole
//! physical pixels, so the 16 px icon at 96 DPI has no half-covered rows or
//! columns and larger sizes (125 %, 150 %, 200 %) stay crisp. Circles, arcs,
//! diagonals and the gear are anti-aliased from their exact distance.
//!
//! A disabled item uses the monochrome form: every coloured shape takes the
//! given ink, paper fills drop out, and white details become holes.
// Bounded pixel geometry and colour channels.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
use crate::bindings::Action;
use crate::split_tree::Direction;

/// One glyph per app-menu command, plus the context menu's "Application Menu".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Copy,
    Paste,
    Find,
    NewWindow,
    CloseWindow,
    NewTab,
    CloseTab,
    WindowTitle,
    TabTitle,
    Clear,
    Reset,
    Palette,
    Inspector,
    Settings,
    Open,
    Reload,
    About,
    Quit,
    Menu,
    /// The Split submenu and its items: a pane with its new half shaded.
    Split,
    SplitTitle,
    SplitUp,
    SplitDown,
    SplitLeft,
    SplitRight,
    /// A check item that is on ("Notify on Next Command Finish").
    Check,
}
impl Glyph {
    #[must_use]
    pub fn for_action(action: Action) -> Option<Self> {
        Some(match action {
            Action::Copy => Self::Copy,
            Action::Paste => Self::Paste,
            Action::StartSearch => Self::Find,
            Action::NewWindow => Self::NewWindow,
            Action::CloseWindow => Self::CloseWindow,
            Action::NewTab => Self::NewTab,
            Action::CloseTab | Action::CloseSurface => Self::CloseTab,
            Action::PromptTitle(crate::manual_title::TitleTarget::Window) => Self::WindowTitle,
            Action::PromptTitle(crate::manual_title::TitleTarget::Tab) => Self::TabTitle,
            Action::ClearScreen => Self::Clear,
            Action::Reset => Self::Reset,
            Action::Palette => Self::Palette,
            Action::Inspector => Self::Inspector,
            Action::Settings => Self::Settings,
            Action::Open => Self::Open,
            Action::Reload => Self::Reload,
            Action::About => Self::About,
            Action::Quit => Self::Quit,
            Action::AppMenu => Self::Menu,
            Action::NewSplit(None) => Self::Split,
            Action::PromptTitle(crate::manual_title::TitleTarget::Surface) => Self::SplitTitle,
            Action::NewSplit(Some(direction)) => match direction {
                Direction::Up => Self::SplitUp,
                Direction::Down => Self::SplitDown,
                Direction::Left => Self::SplitLeft,
                Direction::Right => Self::SplitRight,
            },
            _ => return None,
        })
    }
    pub const ALL: [Self; 26] = [
        Self::Copy,
        Self::Paste,
        Self::Find,
        Self::NewWindow,
        Self::CloseWindow,
        Self::NewTab,
        Self::CloseTab,
        Self::WindowTitle,
        Self::TabTitle,
        Self::Clear,
        Self::Reset,
        Self::Palette,
        Self::Inspector,
        Self::Settings,
        Self::Open,
        Self::Reload,
        Self::About,
        Self::Quit,
        Self::Menu,
        Self::Split,
        Self::SplitTitle,
        Self::SplitUp,
        Self::SplitDown,
        Self::SplitLeft,
        Self::SplitRight,
        Self::Check,
    ];
}

type Rgb = [u8; 3];
#[derive(Clone, Copy)]
enum Paint {
    /// Coloured ink; the monochrome ink when disabled.
    Ink(Rgb),
    /// A sheet of paper or a light body: a hole when disabled, so only the
    /// outlines on and above it remain.
    Paper(Rgb),
    /// A white detail on a coloured shape: a hole when disabled.
    Detail,
    /// Always a hole: the menu surface shows through (badge rings, cut corners).
    Hole,
}
#[derive(Clone, Copy)]
enum Shape {
    /// Rectangle with whole-unit edges and a corner radius in units.
    Rect([f32; 4], f32),
    /// The one-unit inner border of a rectangle.
    Frame([f32; 4], f32),
    /// Disc: centre and radius.
    Disc((f32, f32), f32),
    /// Circle line: centre, radius, width.
    Ring((f32, f32), f32, f32),
    /// Round-capped line: from, to, width.
    Line((f32, f32), (f32, f32), f32),
    /// Circle arc, clockwise on screen from the first angle to the second, in
    /// degrees from 3 o'clock; centre, radius, width.
    Arc((f32, f32), f32, f32, f32, f32),
    /// Filled triangle.
    Triangle([(f32, f32); 3]),
    /// Filled quadrilateral.
    Quad([(f32, f32); 4]),
    /// The quadrilateral's one-unit outline.
    QuadLine([(f32, f32); 4]),
    /// Gear with 8 teeth: centre, outer and inner radius.
    Gear((f32, f32), f32, f32),
}
use Paint::{Detail, Hole, Ink, Paper};
use Shape::{Arc, Disc, Frame, Gear, Line, Quad, QuadLine, Rect, Ring, Triangle};

const WHITE: Rgb = [255, 255, 255];
const EDGE: Rgb = [110, 120, 135];
const BLUE: Rgb = [40, 110, 200];
const NAVY: Rgb = [60, 90, 140];
const GREEN: Rgb = [60, 150, 50];
const RED: Rgb = [200, 60, 50];

const COPY: &[(Shape, Paint)] = &[
    (Rect([2.0, 1.0, 10.0, 11.0], 1.0), Paper(WHITE)),
    (Frame([2.0, 1.0, 10.0, 11.0], 1.0), Ink(EDGE)),
    (Rect([6.0, 5.0, 14.0, 15.0], 1.0), Paper(WHITE)),
    (Frame([6.0, 5.0, 14.0, 15.0], 1.0), Ink(EDGE)),
    (Rect([8.0, 8.0, 12.0, 9.0], 0.0), Ink(BLUE)),
    (Rect([8.0, 10.0, 12.0, 11.0], 0.0), Ink(BLUE)),
    (Rect([8.0, 12.0, 11.0, 13.0], 0.0), Ink(BLUE)),
];
const PASTE: &[(Shape, Paint)] = &[
    (Rect([2.0, 2.0, 12.0, 15.0], 1.0), Paper([220, 160, 40])),
    (Frame([2.0, 2.0, 12.0, 15.0], 1.0), Ink([150, 100, 20])),
    (Rect([4.0, 1.0, 10.0, 4.0], 1.0), Ink([120, 120, 120])),
    (Rect([7.0, 6.0, 15.0, 16.0], 1.0), Paper(WHITE)),
    (Frame([7.0, 6.0, 15.0, 16.0], 1.0), Ink(EDGE)),
    (Rect([9.0, 9.0, 13.0, 10.0], 0.0), Ink(BLUE)),
    (Rect([9.0, 11.0, 13.0, 12.0], 0.0), Ink(BLUE)),
];
/// Find: lines of text and a magnifier whose lens has the search highlight.
const FIND: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 13.0, 3.0], 0.0), Ink([110, 110, 110])),
    (Rect([1.0, 5.0, 8.0, 6.0], 0.0), Ink([110, 110, 110])),
    (Rect([1.0, 8.0, 5.0, 9.0], 0.0), Ink([110, 110, 110])),
    (Disc((10.0, 9.5), 4.6), Hole),
    (Disc((10.0, 9.5), 3.0), Paper([255, 224, 130])),
    (Ring((10.0, 9.5), 3.0, 1.4), Ink(NAVY)),
    (Line((12.4, 11.9), (14.8, 14.3), 2.0), Ink(NAVY)),
];
/// The window: body, blue title bar, outline and a `>_` prompt.
const WINDOW: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 14.0], 1.0), Paper([240, 244, 250])),
    (Rect([1.0, 2.0, 15.0, 5.0], 1.0), Ink(BLUE)),
    (Rect([1.0, 4.0, 15.0, 5.0], 0.0), Ink(BLUE)),
    (Frame([1.0, 2.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Line((3.5, 7.0), (5.5, 8.5), 1.1), Ink([40, 40, 40])),
    (Line((5.5, 8.5), (3.5, 10.0), 1.1), Ink([40, 40, 40])),
    (Rect([6.0, 10.0, 9.0, 11.0], 0.0), Ink([40, 40, 40])),
];
/// The tab: a body and a darker tab on its top left.
const TAB: &[(Shape, Paint)] = &[
    (Rect([1.0, 5.0, 15.0, 14.0], 1.0), Paper([236, 240, 246])),
    (Frame([1.0, 5.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Rect([2.0, 2.0, 8.0, 6.0], 1.0), Ink(NAVY)),
];
/// A badge in the bottom-right corner, ringed in the surface colour.
const PLUS: &[(Shape, Paint)] = &[
    (Disc((12.0, 12.0), 4.5), Hole),
    (Disc((12.0, 12.0), 3.5), Ink(GREEN)),
    (Rect([11.0, 10.0, 13.0, 14.0], 0.0), Detail),
    (Rect([10.0, 11.0, 14.0, 13.0], 0.0), Detail),
];
const CROSS: &[(Shape, Paint)] = &[
    (Disc((12.0, 12.0), 4.5), Hole),
    (Disc((12.0, 12.0), 3.5), Ink(RED)),
    (Line((10.6, 10.6), (13.4, 13.4), 1.3), Detail),
    (Line((13.4, 10.6), (10.6, 13.4), 1.3), Detail),
];
/// A pencil badge for renaming, writing down to the bottom left and ringed
/// in the surface colour like the other badges.
const PENCIL: &[(Shape, Paint)] = &[
    (Line((14.0, 9.0), (9.0, 14.0), 5.0), Hole),
    (Line((14.0, 9.0), (10.5, 12.5), 2.6), Ink([215, 150, 30])),
    (Line((14.0, 9.0), (13.2, 9.8), 2.6), Ink([200, 90, 90])),
    (
        Triangle([(9.2, 11.6), (11.4, 13.8), (8.0, 15.0)]),
        Ink([90, 70, 50]),
    ),
];
const CLEAR: &[(Shape, Paint)] = &[
    (
        Quad([(2.5, 10.0), (8.5, 4.0), (14.0, 9.5), (8.0, 15.5)]),
        Paper([236, 120, 150]),
    ),
    (
        Quad([(2.5, 10.0), (5.5, 7.0), (11.0, 12.5), (8.0, 15.5)]),
        Paper(WHITE),
    ),
    (
        QuadLine([(2.5, 10.0), (8.5, 4.0), (14.0, 9.5), (8.0, 15.5)]),
        Ink([150, 60, 80]),
    ),
    (Line((5.5, 7.0), (11.0, 12.5), 1.0), Ink([150, 60, 80])),
];
const PALETTE: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 7.0], 1.0), Paper(WHITE)),
    (Frame([1.0, 2.0, 15.0, 7.0], 1.0), Ink([90, 120, 170])),
    (Rect([3.0, 4.0, 4.0, 5.0], 0.0), Ink(BLUE)),
    (Rect([5.0, 4.0, 9.0, 5.0], 0.0), Ink([110, 110, 110])),
    (Rect([2.0, 9.0, 14.0, 10.0], 0.0), Ink([110, 110, 110])),
    (Rect([2.0, 11.0, 12.0, 12.0], 0.0), Ink([110, 110, 110])),
    (Rect([2.0, 13.0, 13.0, 14.0], 0.0), Ink([110, 110, 110])),
];
const INSPECTOR: &[(Shape, Paint)] = &[
    (Ring((6.5, 6.5), 4.3, 1.5), Ink(BLUE)),
    (Line((10.0, 10.0), (14.3, 14.3), 2.3), Ink([140, 110, 70])),
];
const SETTINGS: &[(Shape, Paint)] = &[
    (Gear((8.0, 8.0), 7.5, 5.5), Ink([120, 130, 145])),
    (Disc((8.0, 8.0), 2.5), Hole),
];
const OPEN: &[(Shape, Paint)] = &[
    (
        Quad([(3.0, 1.0), (10.0, 1.0), (13.0, 4.0), (13.0, 15.0)]),
        Paper(WHITE),
    ),
    (Rect([3.0, 1.0, 13.0, 15.0], 0.0), Paper(WHITE)),
    (Rect([3.0, 1.0, 4.0, 15.0], 0.0), Ink(EDGE)),
    (Rect([3.0, 14.0, 13.0, 15.0], 0.0), Ink(EDGE)),
    (Rect([3.0, 1.0, 10.0, 2.0], 0.0), Ink(EDGE)),
    (Rect([12.0, 4.0, 13.0, 15.0], 0.0), Ink(EDGE)),
    (Triangle([(9.5, 0.5), (13.5, 4.5), (13.5, 0.5)]), Hole),
    (Line((10.0, 1.0), (13.0, 4.0), 1.0), Ink(EDGE)),
    (Rect([10.0, 1.0, 11.0, 4.0], 0.0), Ink(EDGE)),
    (Rect([10.0, 4.0, 13.0, 5.0], 0.0), Ink(EDGE)),
    (Rect([5.0, 7.0, 11.0, 8.0], 0.0), Ink(BLUE)),
    (Rect([5.0, 9.0, 11.0, 10.0], 0.0), Ink(BLUE)),
    (Rect([5.0, 11.0, 9.0, 12.0], 0.0), Ink(BLUE)),
];
const RESET: &[(Shape, Paint)] = &[
    (Arc((8.0, 8.5), 5.5, 2.0, 330.0, 270.0), Ink(BLUE)),
    (Triangle([(3.5, 0.5), (3.5, 6.5), (9.5, 3.0)]), Ink(BLUE)),
];
const RELOAD: &[(Shape, Paint)] = &[
    (Arc((8.0, 8.5), 5.5, 2.0, 270.0, 210.0), Ink(GREEN)),
    (Triangle([(12.5, 0.5), (12.5, 6.5), (6.5, 3.0)]), Ink(GREEN)),
];
const ABOUT: &[(Shape, Paint)] = &[
    (Disc((8.0, 8.0), 7.0), Ink(BLUE)),
    (Rect([7.0, 7.0, 9.0, 12.0], 0.0), Detail),
    (Rect([7.0, 4.0, 9.0, 6.0], 0.5), Detail),
];
const QUIT: &[(Shape, Paint)] = &[
    (Arc((8.0, 8.5), 5.5, 2.0, 300.0, 240.0), Ink(RED)),
    (Rect([7.0, 1.0, 9.0, 9.0], 1.0), Ink(RED)),
];
const MENU: &[(Shape, Paint)] = &[
    (Rect([2.0, 3.0, 14.0, 5.0], 1.0), Ink(BLUE)),
    (Rect([2.0, 7.0, 14.0, 9.0], 1.0), Ink(BLUE)),
    (Rect([2.0, 11.0, 14.0, 13.0], 1.0), Ink(BLUE)),
];
/// A pane split side by side or stacked, with one half shaded: the body,
/// the new half, the outline and the divider.
const PANE: Rgb = [240, 244, 250];
const NEW: Rgb = [190, 214, 244];
/// A check mark in the system's text colour family, as native menus show it.
const CHECK: &[(Shape, Paint)] = &[
    (Line((2.5, 8.0), (6.5, 12.0), 2.6), Ink(NAVY)),
    (Line((6.5, 12.0), (13.5, 3.5), 2.6), Ink(NAVY)),
];
const SPLIT: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 14.0], 1.0), Paper(PANE)),
    (Frame([1.0, 2.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Rect([7.0, 2.0, 9.0, 14.0], 0.0), Ink(NAVY)),
];
const SPLIT_LEFT: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 14.0], 1.0), Paper(PANE)),
    (Rect([1.0, 2.0, 8.0, 14.0], 1.0), Paper(NEW)),
    (Frame([1.0, 2.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Rect([7.0, 2.0, 9.0, 14.0], 0.0), Ink(NAVY)),
];
const SPLIT_RIGHT: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 14.0], 1.0), Paper(PANE)),
    (Rect([8.0, 2.0, 15.0, 14.0], 1.0), Paper(NEW)),
    (Frame([1.0, 2.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Rect([7.0, 2.0, 9.0, 14.0], 0.0), Ink(NAVY)),
];
const SPLIT_UP: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 14.0], 1.0), Paper(PANE)),
    (Rect([1.0, 2.0, 15.0, 8.0], 1.0), Paper(NEW)),
    (Frame([1.0, 2.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Rect([1.0, 7.0, 15.0, 9.0], 0.0), Ink(NAVY)),
];
const SPLIT_DOWN: &[(Shape, Paint)] = &[
    (Rect([1.0, 2.0, 15.0, 14.0], 1.0), Paper(PANE)),
    (Rect([1.0, 8.0, 15.0, 14.0], 1.0), Paper(NEW)),
    (Frame([1.0, 2.0, 15.0, 14.0], 1.0), Ink(NAVY)),
    (Rect([1.0, 7.0, 15.0, 9.0], 0.0), Ink(NAVY)),
];

/// A glyph's shapes, painted in order.
type Layers = &'static [(Shape, Paint)];
fn layers(glyph: Glyph) -> (Layers, Layers) {
    const NONE: Layers = &[];
    match glyph {
        Glyph::Copy => (COPY, NONE),
        Glyph::Paste => (PASTE, NONE),
        Glyph::Find => (FIND, NONE),
        Glyph::NewWindow => (WINDOW, NONE),
        Glyph::CloseWindow => (WINDOW, CROSS),
        Glyph::NewTab => (TAB, PLUS),
        Glyph::CloseTab => (TAB, CROSS),
        Glyph::WindowTitle => (WINDOW, PENCIL),
        Glyph::TabTitle => (TAB, PENCIL),
        Glyph::Clear => (CLEAR, NONE),
        Glyph::Reset => (RESET, NONE),
        Glyph::Palette => (PALETTE, NONE),
        Glyph::Inspector => (INSPECTOR, NONE),
        Glyph::Settings => (SETTINGS, NONE),
        Glyph::Open => (OPEN, NONE),
        Glyph::Reload => (RELOAD, NONE),
        Glyph::About => (ABOUT, NONE),
        Glyph::Quit => (QUIT, NONE),
        Glyph::Menu => (MENU, NONE),
        Glyph::Split => (SPLIT, NONE),
        Glyph::SplitTitle => (SPLIT, PENCIL),
        Glyph::SplitUp => (SPLIT_UP, NONE),
        Glyph::SplitDown => (SPLIT_DOWN, NONE),
        Glyph::SplitLeft => (SPLIT_LEFT, NONE),
        Glyph::SplitRight => (SPLIT_RIGHT, NONE),
        Glyph::Check => (CHECK, NONE),
    }
}

/// An angle in degrees, wrapped into `[0, 360)`.
fn turn(degrees: f32) -> f32 {
    degrees - 360.0 * libm::floorf(degrees / 360.0)
}
/// Coverage of a signed distance (pixels, negative inside) at a pixel centre.
fn cover(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}
fn length(x: f32, y: f32) -> f32 {
    libm::sqrtf(x * x + y * y)
}
/// Signed distance to the rounded rectangle `[0, w] x [0, h]`.
fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let radius = radius.min(w / 2.0).min(h / 2.0);
    let qx = (x - w / 2.0).abs() - (w / 2.0 - radius);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - radius);
    length(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}
fn segment(x: f32, y: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
    let (px, py, sx, sy) = (x - from.0, y - from.1, to.0 - from.0, to.1 - from.1);
    let along = ((px * sx + py * sy) / (sx * sx + sy * sy).max(1e-6)).clamp(0.0, 1.0);
    length(px - sx * along, py - sy * along)
}
/// Signed distance to a simple polygon (negative inside).
fn polygon(x: f32, y: f32, points: &[(f32, f32)]) -> f32 {
    let Some(&first) = points.first() else {
        return f32::MAX;
    };
    let mut best = (x - first.0) * (x - first.0) + (y - first.1) * (y - first.1);
    let mut sign = 1.0;
    let mut j = points.len() - 1;
    for (i, &(vx, vy)) in points.iter().enumerate() {
        let (ux, uy) = points.get(j).copied().unwrap_or(first);
        let (ex, ey, wx, wy) = (ux - vx, uy - vy, x - vx, y - vy);
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
        let (bx, by) = (wx - ex * t, wy - ey * t);
        best = best.min(bx * bx + by * by);
        let above = y >= vy;
        let below = y < uy;
        let left = ex * wy > ey * wx;
        if (above && below && left) || (!above && !below && !left) {
            sign = -sign;
        }
        j = i;
    }
    sign * libm::sqrtf(best)
}

/// Pixel geometry for one size: units to pixels, with straight edges snapped.
struct Grid(f32);
impl Grid {
    fn at(&self, unit: f32) -> f32 {
        unit * self.0
    }
    fn edge(&self, unit: f32) -> f32 {
        libm::roundf(unit * self.0)
    }
    fn stroke(&self) -> f32 {
        libm::roundf(self.0).max(1.0)
    }
    fn point(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x * self.0, y * self.0)
    }
    /// Coverage of `shape` at the pixel centre `(x, y)`.
    #[allow(clippy::many_single_char_names)] // Geometry: point, centre, radius.
    fn coverage(&self, shape: Shape, x: f32, y: f32) -> f32 {
        match shape {
            Rect(r, radius) | Frame(r, radius) => {
                let [left, top, right, bottom] = r.map(|e| self.edge(e));
                let distance = rounded(
                    x - left,
                    y - top,
                    right - left,
                    bottom - top,
                    self.at(radius),
                );
                let outer = cover(distance);
                if matches!(shape, Frame(..)) {
                    outer - cover(distance + self.stroke())
                } else {
                    outer
                }
            }
            Disc(c, radius) => {
                let (cx, cy) = self.point(c);
                cover(length(x - cx, y - cy) - self.at(radius))
            }
            Ring(c, radius, width) => {
                let (cx, cy) = self.point(c);
                cover((length(x - cx, y - cy) - self.at(radius)).abs() - self.at(width) / 2.0)
            }
            Line(a, b, width) => {
                cover(segment(x, y, self.point(a), self.point(b)) - self.at(width).max(1.0) / 2.0)
            }
            Arc(c, radius, width, from, to) => {
                let (cx, cy) = self.point(c);
                let r = self.at(radius);
                let mut angle = libm::atan2f(y - cy, x - cx).to_degrees();
                if angle < 0.0 {
                    angle += 360.0;
                }
                let span = turn(to - from);
                let distance = if turn(angle - from) <= span {
                    (length(x - cx, y - cy) - r).abs()
                } else {
                    let end = |deg: f32| {
                        let a = deg.to_radians();
                        (cx + r * libm::cosf(a), cy + r * libm::sinf(a))
                    };
                    let (ax, ay) = end(from);
                    let (bx, by) = end(to);
                    length(x - ax, y - ay).min(length(x - bx, y - by))
                };
                cover(distance - self.at(width) / 2.0)
            }
            Triangle(p) => cover(polygon(x, y, &p.map(|q| self.point(q)))),
            Quad(p) => cover(polygon(x, y, &p.map(|q| self.point(q)))),
            QuadLine(p) => {
                let d = polygon(x, y, &p.map(|q| self.point(q)));
                cover(d) - cover(d + self.stroke())
            }
            Gear(c, outer, inner) => {
                let (cx, cy) = c;
                let mut points = [(0.0, 0.0); 32];
                for (i, point) in points.iter_mut().enumerate() {
                    // Each tooth: two outer and two inner corners.
                    let step = (i / 2) as f32 * 22.5 + if i % 2 == 0 { -5.0 } else { 5.0 };
                    let radius = if (i / 2) % 2 == 0 { outer } else { inner };
                    let a = step.to_radians();
                    *point = self.point((cx + radius * libm::cosf(a), cy + radius * libm::sinf(a)));
                }
                cover(polygon(x, y, &points))
            }
        }
    }
}

/// The icon pixel at `(x, y)` of a `size` x `size` icon: straight alpha and
/// colour. `mono` draws the disabled form in that ink.
#[must_use]
pub fn sample(glyph: Glyph, size: i32, mono: Option<Rgb>, x: i32, y: i32) -> (f32, Rgb) {
    let grid = Grid(size as f32 / 16.0);
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let (mut alpha, mut color) = (0.0_f32, [0.0_f32; 3]);
    let (body, badge) = layers(glyph);
    for &(shape, paint) in body.iter().chain(badge) {
        let ink = match (paint, mono) {
            (Hole, _) | (Paper(_) | Detail, Some(_)) => {
                // A hole through everything below.
                alpha *= 1.0 - grid.coverage(shape, px, py);
                continue;
            }
            (Ink(_), Some(m)) => m,
            (Ink(c) | Paper(c), None) => c,
            (Detail, None) => WHITE,
        };
        let a = grid.coverage(shape, px, py);
        if a <= 0.0 {
            continue;
        }
        let out = a + alpha * (1.0 - a);
        for (channel, value) in color.iter_mut().zip(ink) {
            *channel = (f32::from(value) * a + *channel * alpha * (1.0 - a)) / out;
        }
        alpha = out;
    }
    (
        alpha,
        color.map(|c| libm::roundf(c).clamp(0.0, 255.0) as u8),
    )
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // Crisp edges are exactly 0 or 1.
mod tests {
    use super::*;
    extern crate alloc;
    use alloc::vec::Vec;
    fn alphas(glyph: Glyph, size: i32, mono: Option<Rgb>) -> Vec<f32> {
        (0..size * size)
            .map(|i| sample(glyph, size, mono, i % size, i / size).0)
            .collect()
    }
    #[test]
    fn every_glyph_draws_inside_its_square_at_every_scale() {
        for glyph in Glyph::ALL {
            for size in [16, 20, 24, 32, 48] {
                let a = alphas(glyph, size, None);
                let ink = a.iter().filter(|v| **v > 0.5).count();
                assert!(ink * 8 > a.len(), "{glyph:?} at {size} is nearly empty");
                assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
            }
        }
    }
    #[test]
    fn straight_edges_are_crisp_at_96_and_192_dpi() {
        // The Copy sheets and the window's outline are whole pixels: every
        // pixel on those rows and columns is fully on or fully off.
        for (size, scale) in [(16, 1), (32, 2)] {
            let a = alphas(Glyph::Copy, size, None);
            let px = |x: i32, y: i32| a[(y * size + x) as usize];
            // Front sheet's left border column, away from its rounded corners.
            for y in 7 * scale..13 * scale {
                assert_eq!(px(6 * scale, y), 1.0);
                assert_eq!(px(6 * scale - 1, y), if y < 11 * scale { 1.0 } else { 0.0 });
            }
            // A text line is one exact row at 96 DPI and two at 192.
            for x in 8 * scale..12 * scale {
                assert_eq!(sample(Glyph::Copy, size, None, x, 8 * scale).1, BLUE);
            }
        }
        let a = alphas(Glyph::NewWindow, 16, None);
        for x in 3..13 {
            assert_eq!(a[(13 * 16 + x) as usize], 1.0, "bottom border");
            assert_eq!(a[(14 * 16 + x) as usize], 0.0, "below the window");
        }
    }
    #[test]
    fn colours_and_the_disabled_form() {
        // About: a blue disc with a white "i".
        assert_eq!(sample(Glyph::About, 16, None, 3, 8), (1.0, BLUE));
        assert_eq!(sample(Glyph::About, 16, None, 8, 9), (1.0, WHITE));
        let gray = [160, 160, 160];
        // Disabled: the disc takes the ink and the "i" becomes a hole.
        assert_eq!(sample(Glyph::About, 16, Some(gray), 3, 8), (1.0, gray));
        assert_eq!(sample(Glyph::About, 16, Some(gray), 8, 9).0, 0.0);
        // Disabled Copy: no paper, only the gray outlines and lines; the front
        // sheet hides the back sheet's outline.
        for (alpha, color) in (0..256).map(|i| sample(Glyph::Copy, 16, Some(gray), i % 16, i / 16))
        {
            assert!(alpha == 0.0 || color == gray);
        }
        assert_eq!(sample(Glyph::Copy, 16, Some(gray), 9, 13).0, 0.0);
        assert_eq!(sample(Glyph::Copy, 16, Some(gray), 7, 10).0, 0.0);
        assert_eq!(sample(Glyph::Copy, 16, None, 7, 10), (1.0, WHITE));
        // Badge rings and the gear's centre are holes in both forms.
        assert_eq!(sample(Glyph::Settings, 16, None, 8, 8).0, 0.0);
        assert!(sample(Glyph::NewTab, 16, None, 7, 11).0 < 0.6);
        assert_eq!(sample(Glyph::Copy, 16, None, 9, 13), (1.0, WHITE));
    }
    #[test]
    fn badges_and_actions() {
        assert_eq!(sample(Glyph::NewTab, 16, None, 9, 12).1, GREEN);
        assert_eq!(sample(Glyph::CloseTab, 16, None, 9, 12).1, RED);
        assert_eq!(sample(Glyph::CloseWindow, 16, None, 9, 12).1, RED);
        assert_eq!(Glyph::for_action(Action::ClearScreen), Some(Glyph::Clear));
        assert_eq!(Glyph::for_action(Action::NextTab), None);
        // Every app-menu command has a glyph of its own.
        let mut seen: Vec<Glyph> = crate::app_menu::ITEMS
            .iter()
            .flatten()
            .map(|(a, _)| Glyph::for_action(*a).unwrap())
            .collect();
        let count = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), count);
    }
}
