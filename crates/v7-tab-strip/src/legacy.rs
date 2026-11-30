//! Windows 7 renderings of the shared widget: Aero glass, Basic and Classic.
//!
//! Everything here is drawn from geometry: anti-aliased spans for rounded
//! plates, distance fields for the small glyphs, and integer bevels for
//! Classic. No bitmaps, theme parts or third-party assets are involved. The
//! output is premultiplied, so translucent pixels compose over DWM glass.
use crate::{Hit, Widget, intersect};
use alloc::vec::Vec;
use v7_core::tab_strip::{Rect, pixels};
use v7_gpu_d3d11::Instance;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chrome {
    /// Windows 8/10/11 strip, drawn by the widget's original path.
    #[default]
    Flat,
    /// Windows 7 with desktop composition: the strip is extended frame glass.
    Aero,
    /// Windows 7 Basic: an opaque light blue-gray row, as in `WordPad`.
    Basic,
    /// Windows Classic: system face colour and crisp `3D` edges.
    Classic,
}

/// System colours, refreshed by the host on theme and colour changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub face: [u8; 3],
    pub highlight: [u8; 3],
    pub light: [u8; 3],
    pub shadow: [u8; 3],
    pub dark: [u8; 3],
    pub text: [u8; 3],
    pub window: [u8; 3],
    /// Active or inactive caption colour, matching the window state.
    pub caption: [u8; 3],
    pub caption_text: [u8; 3],
    /// Gradient caption colour, matching the window state.
    pub gradient: [u8; 3],
}
impl Default for Palette {
    /// Windows 7 default system colours.
    fn default() -> Self {
        Self {
            face: [240; 3],
            highlight: [255; 3],
            light: [227; 3],
            shadow: [160; 3],
            dark: [105; 3],
            text: [0; 3],
            window: [255; 3],
            caption: [153, 180, 209],
            caption_text: [0; 3],
            gradient: [185, 209, 234],
        }
    }
}

/// The application (☰) button left of the tabs. Its input stays with the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct App {
    pub rect: Rect,
    pub hot: bool,
    pub pressed: bool,
    /// Keyboard focus (Alt or F10): the hot look plus a focus ring.
    pub focused: bool,
}

/// The administrator shield right of the application button (elevated only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shield {
    /// The glyph box, whole pixels (`v7_core::shield::size`).
    pub rect: Rect,
    /// Outline width in pixels, from the same `size` call.
    pub stroke: i32,
    /// High Contrast: one system colour instead of the blue and gold quarters.
    pub contrast: bool,
}

type Rgba = [f32; 4];
const WHITE: [u8; 3] = [255; 3];
const SOLID: [f32; 4] = [0.5 / 2048.0; 4];
const SUBROWS: [f32; 4] = [0.125, 0.375, 0.625, 0.875];

#[inline(never)]
fn pm(color: [u8; 3], alpha: f32) -> Rgba {
    let alpha = alpha.clamp(0.0, 1.0);
    [
        f32::from(color[0]) / 255.0 * alpha,
        f32::from(color[1]) / 255.0 * alpha,
        f32::from(color[2]) / 255.0 * alpha,
        alpha,
    ]
}
#[inline(never)]
fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    core::array::from_fn(|i| {
        libm::roundf(f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t.clamp(0.0, 1.0))
            as u8
    })
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}
/// Two-band Aero gloss: a bright upper half and a darker lower half that
/// brightens again toward the bottom edge.
fn gloss(v: f32, stops: [f32; 4]) -> f32 {
    if v < 0.5 {
        lerp(stops[0], stops[1], v * 2.0)
    } else {
        lerp(stops[2], stops[3], (v - 0.5) * 2.0)
    }
}
#[inline(never)]
fn gloss_rgb(v: f32, stops: [[u8; 3]; 4]) -> [u8; 3] {
    if v < 0.5 {
        mix(stops[0], stops[1], v * 2.0)
    } else {
        let t = (v - 0.5) * 2.0;
        mix(stops[2], stops[3], t * t)
    }
}

#[inline(never)]
fn push(out: &mut Vec<Instance>, rect: [f32; 4], uv: [f32; 4], color: Rgba) {
    if color[3] > 0.0 && rect[2] > rect[0] && rect[3] > rect[1] {
        out.push(Instance { rect, uv, color });
    }
}
#[inline(never)]
fn fill(out: &mut Vec<Instance>, clip: Rect, rect: Rect, color: Rgba) {
    let r = intersect(clip, rect);
    push(out, [r.x, r.y, r.right(), r.y + r.height], SOLID, color);
}

/// Rounded-top box; `open` leaves the bottom edge unbordered so the shape
/// joins whatever lies below it.
#[derive(Clone, Copy)]
struct Shape {
    rect: Rect,
    top: f32,
    bottom: f32,
    open: bool,
}
impl Shape {
    /// Horizontal extent at height `y` of the shape inset by `t`. Corners use
    /// concentric arcs, so every ring stays one pixel wide around curves.
    fn span(self, y: f32, t: f32) -> Option<(f32, f32)> {
        let r = self.rect;
        let floor = r.y + r.height - if self.open { 0.0 } else { t };
        if y < r.y + t || y >= floor {
            return None;
        }
        let (mut left, mut right) = (r.x + t, r.right() - t);
        let bottom = if self.open { 0.0 } else { self.bottom };
        for (radius, distance) in [
            (self.top, r.y + self.top - y),
            (bottom, y - (r.y + r.height - bottom)),
        ] {
            let reach = radius - t;
            if radius <= 0.0 || distance <= 0.0 || reach <= 0.0 {
                continue;
            }
            if distance >= reach {
                return None;
            }
            let dx = libm::sqrtf(reach * reach - distance * distance);
            left = left.max(r.x + radius - dx);
            right = right.min(r.right() - radius + dx);
        }
        (right > left).then_some((left, right))
    }
}

/// Paint nested rings: layer `i` covers the shape inset by `layers[i].0`
/// minus the next layer's inset. Coverage is averaged over four subrows and
/// exact horizontal overlap, and equal neighbouring pixels share one quad.
#[inline(never)] // One shared body; inlining every call site costs size.
fn shape(out: &mut Vec<Instance>, clip: Rect, s: Shape, layers: &[(f32, &dyn Fn(f32) -> Rgba)]) {
    let top = libm::floorf(s.rect.y.max(clip.y));
    let bottom = libm::ceilf((s.rect.y + s.rect.height).min(clip.y + clip.height));
    let count = layers.len().min(4);
    let mut y = top;
    while y < bottom {
        let v = ((y + 0.5 - s.rect.y) / s.rect.height.max(1.0)).clamp(0.0, 1.0);
        let mut spans = [[None; 4]; 4];
        let mut colors = [[0.0; 4]; 4];
        for (layer, (inset, color)) in layers.iter().take(count).enumerate() {
            colors[layer] = color(v);
            for (n, sub) in SUBROWS.iter().enumerate() {
                spans[layer][n] = s.span(y + sub, *inset);
            }
        }
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for (l, r) in spans[0].iter().flatten() {
            lo = lo.min(*l);
            hi = hi.max(*r);
        }
        let mut x = libm::floorf(lo.max(clip.x));
        let end = libm::ceilf(hi.min(clip.right()));
        let mut run: Option<(f32, Rgba)> = None;
        while x < end {
            let mut coverage = [0.0_f32; 5];
            for (layer, rows) in spans.iter().take(count).enumerate() {
                coverage[layer] = rows
                    .iter()
                    .flatten()
                    .map(|(l, r)| (r.min(x + 1.0) - l.max(x)).clamp(0.0, 1.0))
                    .sum::<f32>()
                    / 4.0;
            }
            let mut color = [0.0; 4];
            for layer in 0..count {
                let weight = (coverage[layer] - coverage[layer + 1]).max(0.0);
                for (out, channel) in color.iter_mut().zip(colors[layer]) {
                    *out += channel * weight;
                }
            }
            // Exact equality is intended: only identical pixels share a quad.
            #[allow(clippy::float_cmp)]
            let same = run.is_some_and(|(_, previous)| previous == color);
            match run {
                Some(_) if same => {}
                _ => {
                    if let Some((start, previous)) = run {
                        push(out, [start, y, x, y + 1.0], SOLID, previous);
                    }
                    run = Some((x, color));
                }
            }
            x += 1.0;
        }
        if let Some((start, previous)) = run {
            push(out, [start, y, end, y + 1.0], SOLID, previous);
        }
        y += 1.0;
    }
}

/// Distance-field glyph. With `halo` zero the edge is anti-aliased; with a
/// positive `halo` the field becomes a soft glow of that radius.
#[inline(never)] // One shared body; inlining every call site costs size.
fn ink(
    out: &mut Vec<Instance>,
    clip: Rect,
    bounds: Rect,
    color: Rgba,
    halo: f32,
    distance: &dyn Fn(f32, f32) -> f32,
) {
    let area = intersect(clip, bounds);
    let mut y = libm::floorf(area.y);
    while y < area.y + area.height {
        let mut x = libm::floorf(area.x);
        let mut run: Option<(f32, f32)> = None;
        while x <= area.right() {
            let d = distance(x + 0.5, y + 0.5);
            let alpha = if x >= area.right() {
                0.0
            } else if halo > 0.0 {
                let t = (d / halo).clamp(0.0, 1.0);
                1.0 - t * t * (3.0 - 2.0 * t)
            } else {
                (0.5 - d).clamp(0.0, 1.0)
            };
            let alpha = libm::roundf(alpha * 64.0) / 64.0;
            // Alpha is quantised above, so equal runs compare exactly.
            #[allow(clippy::float_cmp)]
            let same = run.is_some_and(|(_, previous)| previous == alpha);
            match run {
                Some(_) if same => {}
                _ => {
                    if let Some((start, previous)) = run {
                        push(
                            out,
                            [start, y, x, y + 1.0],
                            SOLID,
                            color.map(|c| c * previous),
                        );
                    }
                    run = Some((x, alpha));
                }
            }
            x += 1.0;
        }
        y += 1.0;
    }
}
fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    libm::hypotf(p.0 - a.0 - dx * t, p.1 - a.1 - dy * t)
}
fn rectangle(p: (f32, f32), r: Rect) -> f32 {
    let dx = (r.x - p.0).max(p.0 - r.right());
    let dy = (r.y - p.1).max(p.1 - (r.y + r.height));
    dx.max(dy)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Close,
    Left,
    Right,
    /// The ▾ profile dropdown's chevron.
    Down,
}
fn glyph_distance(glyph: Glyph, c: (f32, f32), size: f32, stroke: f32, p: (f32, f32)) -> f32 {
    let h = size * 0.5;
    let line = |a, b| segment(p, a, b) - stroke * 0.5;
    match glyph {
        Glyph::Close => line((c.0 - h, c.1 - h), (c.0 + h, c.1 + h))
            .min(line((c.0 - h, c.1 + h), (c.0 + h, c.1 - h))),
        Glyph::Left | Glyph::Right => {
            let w = if glyph == Glyph::Left {
                -h * 0.5
            } else {
                h * 0.5
            };
            line((c.0 - w, c.1 - h), (c.0 + w, c.1)).min(line((c.0 + w, c.1), (c.0 - w, c.1 + h)))
        }
        Glyph::Down => {
            let v = h * 0.5;
            line((c.0 - h, c.1 - v), (c.0, c.1 + v)).min(line((c.0, c.1 + v), (c.0 + h, c.1 - v)))
        }
    }
}
/// The ▾ chevron for both strips: as wide as the scroll arrows are tall,
/// anti-aliased, at scale `s` (one at 96 DPI).
pub(crate) fn chevron(out: &mut Vec<Instance>, clip: Rect, c: (f32, f32), s: f32, color: [u8; 3]) {
    glyph_ink(out, clip, Glyph::Down, c, s, pm(color, 1.0), None);
}
/// A glyph's centre on the pixel grid: a pixel centre for a glyph an odd
/// number of pixels across, a pixel edge for an even one. A centre that falls
/// between the two goes right or down: on a plate with an even inside, the
/// ▾ (whose open top reads high) and the "+" beside it go half a pixel low.
pub(crate) fn on_grid(c: f32, odd: bool) -> f32 {
    if odd {
        libm::floorf(c) + 0.5
    } else {
        libm::roundf(c)
    }
}
/// Where a button glyph centres: the middle of its plate's inside, between
/// the plate's borders. The plates (`Look::plate`) stand open on the row's
/// bottom line, which closes them, so the inside runs from one border pixel
/// below the top to that line; Classic's bevelled buttons are closed, with
/// equal borders all round.
fn plate_centre(look: Look, button: Rect) -> (f32, f32) {
    let one = pixels(look.s).max(1.0);
    let x = button.x + button.width * 0.5;
    if look.classic() {
        (x, button.y + button.height * 0.5)
    } else {
        (x, button.y + (one + button.height) * 0.5)
    }
}
/// A glyph's ink centred on `c`, after an optional glow.
#[inline(never)] // One shared body; inlining every call site costs size.
fn glyph_ink(
    out: &mut Vec<Instance>,
    clip: Rect,
    glyph: Glyph,
    c: (f32, f32),
    s: f32,
    color: Rgba,
    glow: Option<Rgba>,
) {
    let (size, stroke) = match glyph {
        Glyph::Close => (pixels(7.0 * s), 1.3 * s),
        Glyph::Left | Glyph::Right | Glyph::Down => (pixels(8.0 * s), 1.4 * s),
    };
    // Odd strokes sit on pixel centres, even strokes on pixel edges.
    let odd = (stroke as i32) % 2 == 1;
    let c = (on_grid(c.0, odd), on_grid(c.1, odd));
    let reach = size * 0.5 + stroke + 4.0 * s;
    let bounds = Rect::new(c.0 - reach, c.1 - reach, reach * 2.0, reach * 2.0);
    let distance = |x, y| glyph_distance(glyph, c, size, stroke, (x, y));
    if let Some(glow) = glow {
        ink(out, clip, bounds, glow, 3.0 * s, &distance);
    }
    ink(out, clip, bounds, color, 0.0, &distance);
}

/// Colours and metrics resolved once per frame.
#[derive(Clone, Copy)]
struct Look {
    chrome: crate::Chrome,
    s: f32,
    floor: f32,
    radius: f32,
    focused: bool,
    palette: Palette,
    terminal: [u8; 3],
    terminal_text: [u8; 3],
    /// Basic row colours, top and bottom.
    row: [[u8; 3]; 2],
    /// Line under the row that the active tab opens into.
    edge: Rgba,
    text: [u8; 3],
}
impl Look {
    fn new(w: &Widget) -> Self {
        let p = w.palette;
        let s = w.layout.unit / 12.0;
        let row = [
            mix(p.window, p.gradient, 0.40),
            mix(p.window, p.gradient, 0.52),
        ];
        let edge = match w.chrome {
            crate::Chrome::Aero => pm([196, 212, 232], if w.focused { 0.92 } else { 0.62 }),
            crate::Chrome::Basic => pm(mix(p.gradient, p.shadow, 0.3), 1.0),
            _ => pm(p.highlight, 1.0),
        };
        let text = match w.chrome {
            crate::Chrome::Aero if w.focused => [0; 3],
            crate::Chrome::Aero => [48; 3],
            _ => p.text,
        };
        Self {
            chrome: w.chrome,
            s,
            floor: w.layout.row.y + w.layout.row.height,
            radius: pixels(4.0 * s),
            focused: w.focused,
            palette: p,
            terminal: w.theme.active,
            terminal_text: w.theme.active_foreground,
            row,
            edge,
            text,
        }
    }
    fn glass(self) -> bool {
        self.chrome == crate::Chrome::Aero
    }
    fn classic(self) -> bool {
        self.chrome == crate::Chrome::Classic
    }
    /// Translucent plate under an inactive tab, a hovered control or a drop slot.
    #[allow(clippy::too_many_lines)] // Three chromes' plate colours in one place.
    #[inline(never)] // One shared body; inlining every call site costs size.
    fn plate(self, out: &mut Vec<Instance>, clip: Rect, rect: Rect, hot: bool, pressed: bool) {
        let s = Shape {
            rect,
            top: self.radius,
            bottom: 0.0,
            open: true,
        };
        let k = if self.focused { 1.0 } else { 0.7 };
        let one = pixels(self.s).max(1.0);
        if self.glass() {
            let (edge, inner, body): (Rgba, [f32; 2], [f32; 4]) = if pressed {
                (pm([0, 20, 40], 0.6), [0.30, 0.10], [0.10, 0.06, 0.02, 0.10])
            } else if hot {
                (
                    pm([0, 28, 60], 0.55),
                    [0.90, 0.40],
                    [0.70, 0.52, 0.30, 0.46],
                )
            } else {
                (
                    pm([10, 24, 40], 0.40 * k),
                    [0.50 * k, 0.20 * k],
                    [0.46, 0.38, 0.30, 0.34].map(|a| a * k),
                )
            };
            shape(
                out,
                clip,
                s,
                &[
                    (0.0, &|_| edge),
                    (one, &|v| pm(WHITE, lerp(inner[0], inner[1], v))),
                    (one * 2.0, &|v| {
                        let tint = if hot && v >= 0.5 {
                            [214, 238, 255]
                        } else if hot || pressed {
                            WHITE
                        } else {
                            [226, 230, 236]
                        };
                        pm(tint, gloss(v, body))
                    }),
                ],
            );
        } else if hot || pressed {
            // Windows 7 push-button hot tracking.
            let (border, stops) = if pressed {
                (
                    [44, 98, 139],
                    [
                        [229, 244, 252],
                        [196, 229, 246],
                        [152, 209, 239],
                        [104, 179, 219],
                    ],
                )
            } else {
                (
                    [60, 127, 177],
                    [
                        [234, 246, 253],
                        [217, 240, 252],
                        [190, 230, 253],
                        [167, 217, 245],
                    ],
                )
            };
            shape(
                out,
                clip,
                s,
                &[
                    (0.0, &|_| pm(border, 1.0)),
                    (one, &|v| pm(WHITE, lerp(0.9, 0.5, v))),
                    (one * 2.0, &|v| pm(gloss_rgb(v, stops), 1.0)),
                ],
            );
        } else {
            let border = mix(self.edge_rgb(), self.row[0], 0.15);
            shape(
                out,
                clip,
                s,
                &[
                    (0.0, &|_| pm(border, 1.0)),
                    (one, &|v| pm(WHITE, lerp(0.85, 0.35, v))),
                    (one * 2.0, &|v| {
                        pm(WHITE, gloss(v, [0.62, 0.42, 0.22, 0.32]))
                    }),
                ],
            );
        }
    }
    fn edge_rgb(self) -> [u8; 3] {
        let a = self.edge[3].max(1e-3);
        [self.edge[0], self.edge[1], self.edge[2]].map(|c| libm::roundf(c / a * 255.0) as u8)
    }
    /// An inactive tab filled with its colour's shade: the plate's shape
    /// and inner highlight, opaque, so it reads the same on glass.
    #[inline(never)] // One shared body; inlining every call site costs size.
    fn tinted(self, out: &mut Vec<Instance>, clip: Rect, rect: Rect, fill: [u8; 3]) {
        let s = Shape {
            rect,
            top: self.radius,
            bottom: 0.0,
            open: true,
        };
        let one = pixels(self.s).max(1.0);
        let border = mix(fill, [0; 3], 0.45);
        shape(
            out,
            clip,
            s,
            &[
                (0.0, &|_| pm(border, 1.0)),
                (one, &|v| pm(mix(fill, WHITE, lerp(0.35, 0.10, v)), 1.0)),
                (one * 2.0, &|v| {
                    pm(mix(fill, WHITE, 0.14 * (1.0 - v * 1.6).max(0.0)), 1.0)
                }),
            ],
        );
    }
    /// Selected tab: terminal-coloured (or its tab colour), opening into the
    /// terminal below.
    #[inline(never)] // One shared body; inlining every call site costs size.
    fn selected(self, out: &mut Vec<Instance>, clip: Rect, rect: Rect, base: [u8; 3]) {
        let s = Shape {
            rect,
            top: self.radius,
            bottom: 0.0,
            open: true,
        };
        let one = pixels(self.s).max(1.0);
        let edge = self.edge;
        shape(
            out,
            clip,
            s,
            &[
                (0.0, &|_| edge),
                (one, &|v| {
                    let t = (1.0 - v * 1.6).max(0.0);
                    pm(mix(base, WHITE, 0.24 * t * t), 1.0)
                }),
                (one * 2.0, &|v| {
                    pm(mix(base, WHITE, 0.07 * (1.0 - v * 2.0).max(0.0)), 1.0)
                }),
            ],
        );
    }
    /// Classic chamfered tab or push button. Integer-snapped for crisp edges.
    #[allow(clippy::many_single_char_names)] // x/y/w/h geometry and palette p.
    #[inline(never)] // One shared body; inlining every call site costs size.
    fn bevel(
        self,
        out: &mut Vec<Instance>,
        clip: Rect,
        rect: Rect,
        tab: bool,
        sunken: bool,
        face: [u8; 3],
    ) {
        let p = self.palette;
        let one = pixels(self.s).max(1.0);
        let (x, y) = (pixels(rect.x), pixels(rect.y));
        let (w, h) = (pixels(rect.right()) - x, pixels(rect.y + rect.height) - y);
        let mut px = |rx: f32, ry: f32, rw: f32, rh: f32, color: [u8; 3]| {
            fill(
                out,
                clip,
                Rect::new(rx, ry, rw.max(0.0), rh.max(0.0)),
                pm(color, 1.0),
            );
        };
        if tab {
            px(
                x + one * 2.0,
                y + one * 2.0,
                w - one * 4.0,
                h - one * 2.0,
                face,
            );
            px(x + one * 2.0, y + one, w - one * 4.0, one, face);
            px(x + one * 2.0, y, w - one * 4.0, one, p.highlight);
            px(x + one, y + one, one, one, p.highlight);
            px(x, y + one * 2.0, one, h - one * 2.0, p.highlight);
            px(x + one, y + one * 2.0, one, h - one * 2.0, face);
            px(x + w - one * 2.0, y + one, one, one, p.dark);
            px(x + w - one, y + one * 2.0, one, h - one * 2.0, p.dark);
            px(
                x + w - one * 2.0,
                y + one * 2.0,
                one,
                h - one * 2.0,
                p.shadow,
            );
            return;
        }
        let (outer, inner) = if sunken {
            ([p.shadow, p.highlight], [p.dark, p.light])
        } else {
            ([p.highlight, p.dark], [p.light, p.shadow])
        };
        px(x, y, w, h, face);
        for (inset, [top_left, bottom_right]) in [(0.0, outer), (one, inner)] {
            let (x, y, w, h) = (x + inset, y + inset, w - inset * 2.0, h - inset * 2.0);
            px(x, y + h - one, w, one, bottom_right);
            px(x + w - one, y, one, h, bottom_right);
            px(x, y, w - one, one, top_left);
            px(x, y, one, h - one, top_left);
        }
    }
    /// Close and scroll glyphs, with a glass glow on Aero.
    #[allow(clippy::too_many_arguments)] // One draw call per control state.
    fn glyph(
        self,
        out: &mut Vec<Instance>,
        clip: Rect,
        glyph: Glyph,
        c: (f32, f32),
        color: [u8; 3],
        alpha: f32,
        glow: bool,
    ) {
        let glow = (glow && self.glass()).then(|| pm(WHITE, 0.7 * alpha));
        glyph_ink(out, clip, glyph, c, self.s, pm(color, alpha), glow);
    }
    #[inline(never)] // One shared body; inlining every call site costs size.
    fn close_button(self, out: &mut Vec<Instance>, clip: Rect, c: (f32, f32), pressed: bool) {
        let size = pixels(16.0 * self.s);
        let rect = Rect::new(
            pixels(c.0 - size * 0.5),
            pixels(c.1 - size * 0.5),
            size,
            size,
        );
        if self.classic() {
            self.bevel(out, clip, rect, false, pressed, self.palette.face);
            return;
        }
        let stops = if pressed {
            [[196, 82, 66], [172, 48, 32], [146, 26, 14], [168, 52, 34]]
        } else {
            [[238, 136, 120], [224, 94, 76], [199, 43, 28], [222, 92, 66]]
        };
        let one = pixels(self.s).max(1.0);
        shape(
            out,
            clip,
            Shape {
                rect,
                top: pixels(3.0 * self.s),
                bottom: pixels(3.0 * self.s),
                open: false,
            },
            &[
                (0.0, &|_| pm([104, 28, 20], 0.92)),
                (one, &|v| {
                    pm(mix(gloss_rgb(v, stops), WHITE, 0.35 * (1.0 - v)), 1.0)
                }),
                (one * 2.0, &|v| pm(gloss_rgb(v, stops), 1.0)),
            ],
        );
    }
}

#[allow(clippy::too_many_lines)] // Button body, then glyph geometry.
/// WordPad-style application button: a saturated blue gloss with a white
/// menu glyph. Classic uses the caption colour with bevels.
#[inline(never)] // One shared body; inlining every call site costs size.
fn app_button(look: Look, out: &mut Vec<Instance>, app: App) {
    let s = look.s;
    let rect = Rect::new(
        pixels(app.rect.x),
        pixels(app.rect.y),
        pixels(app.rect.width),
        pixels(app.rect.height),
    );
    let clip = rect;
    let mut shift = 0.0;
    let mut ink_color = WHITE;
    if look.classic() {
        let p = look.palette;
        let face = if app.pressed {
            mix(p.caption, p.dark, 0.2)
        } else if app.hot || app.focused {
            mix(p.caption, p.gradient, 0.3)
        } else {
            p.caption
        };
        look.bevel(out, clip, rect, false, app.pressed, face);
        shift = if app.pressed { pixels(s).max(1.0) } else { 0.0 };
        ink_color = p.caption_text;
    } else {
        let adjust = |c: [u8; 3]| {
            if app.pressed {
                c.map(|v| libm::roundf(f32::from(v) * 0.78) as u8)
            } else if app.hot || app.focused {
                // Brighter but still saturated, like the WordPad button's hot state.
                c.map(|v| (f32::from(v) * 1.22 + 14.0).min(255.0) as u8)
            } else {
                c
            }
        };
        let border = [[52, 94, 172], [30, 66, 134], [26, 60, 126], [52, 100, 182]].map(adjust);
        let inner = [
            [158, 198, 236],
            [86, 146, 204],
            [34, 76, 148],
            [96, 178, 226],
        ]
        .map(adjust);
        let body = [
            [108, 166, 220],
            [56, 116, 188],
            [22, 60, 130],
            [68, 158, 212],
        ]
        .map(adjust);
        let one = pixels(s).max(1.0);
        shape(
            out,
            clip,
            Shape {
                rect,
                top: pixels(3.0 * s),
                bottom: pixels(3.0 * s),
                open: false,
            },
            &[
                (0.0, &|v| pm(gloss_rgb(v, border), 1.0)),
                (one, &|v| pm(gloss_rgb(v, inner), 1.0)),
                (one * 2.0, &|v| pm(gloss_rgb(v, body), 1.0)),
            ],
        );
    }
    // Glyph: three white bars centred in the button, with a soft shadow
    // below on the glossy button.
    let bar = pixels(10.0 * s);
    let thick = pixels(2.0 * s).max(1.0);
    let step = thick * 2.0;
    let left = pixels(rect.x + (rect.width - bar) * 0.5) + shift;
    let top = pixels(rect.y + (rect.height - (step * 2.0 + thick)) * 0.5) + shift;
    let bars = move |dy: f32| {
        move |x: f32, y: f32| {
            (0..3)
                .map(|n| {
                    rectangle(
                        (x, y),
                        Rect::new(left, top + dy + step * n as f32, bar, thick),
                    )
                })
                .fold(f32::MAX, f32::min)
        }
    };
    let area = Rect::new(
        rect.x + 1.0,
        rect.y + 1.0,
        rect.width - 2.0,
        rect.height - 2.0,
    );
    if !look.classic() {
        let shadow = pm([0, 16, 48], 0.38);
        ink(out, clip, area, shadow, 0.0, &bars(pixels(s).max(1.0)));
    }
    ink(out, clip, area, pm(ink_color, 1.0), 0.0, &bars(0.0));
    if app.focused {
        // A one-pixel focus ring inside the button, in the glyph colour.
        let one = pixels(s).max(1.0);
        let inset = pixels(3.0 * s).max(2.0);
        let r = Rect::new(
            rect.x + inset,
            rect.y + inset,
            rect.width - inset * 2.0,
            rect.height - inset * 2.0,
        );
        let color = pm(ink_color, if look.classic() { 1.0 } else { 0.85 });
        for edge in [
            Rect::new(r.x, r.y, r.width, one),
            Rect::new(r.x, r.y + r.height - one, r.width, one),
            Rect::new(r.x, r.y, one, r.height),
            Rect::new(r.x + r.width - one, r.y, one, r.height),
        ] {
            fill(out, clip, edge, color);
        }
    }
}

#[allow(clippy::too_many_lines)] // One ordered Windows 7 frame: row, tabs, controls.
pub(crate) fn draw(w: &mut Widget) {
    let look = Look::new(w);
    let s = look.s;
    let row = w.layout.row;
    let floor = look.floor;
    let one = pixels(s).max(1.0);
    let full = Rect::new(0.0, row.y, row.right(), row.height);
    let active = w.model.iter().position(|t| t.2);
    let viewport = w.layout.viewport;
    // The edge the selected tab opens into; it breaks under that tab only.
    let gap = active
        .and_then(|i| w.tabs.get(i))
        .map(|tab| w.tab_rect(tab))
        .map(|r| intersect(viewport, r))
        .filter(|r| r.width > 0.0);
    let open = w.gap();
    let out = &mut w.instances;
    match look.chrome {
        crate::Chrome::Basic => {
            let mut y = libm::floorf(row.y);
            while y < floor {
                let v = (y - row.y) / row.height.max(1.0);
                fill(
                    out,
                    full,
                    Rect::new(0.0, y, full.width, 1.0),
                    pm(mix(look.row[0], look.row[1], v), 1.0),
                );
                y += 1.0;
            }
        }
        crate::Chrome::Classic => fill(out, full, full, pm(look.palette.face, 1.0)),
        _ => {}
    }
    let line = Rect::new(0.0, floor - one, full.width, one);
    match gap {
        Some(g) => {
            fill(out, full, Rect::new(0.0, line.y, g.x, one), look.edge);
            fill(
                out,
                full,
                Rect::new(g.right(), line.y, full.width - g.right(), one),
                look.edge,
            );
        }
        None => fill(out, full, line, look.edge),
    }
    if let Some(open) = open {
        let mut slot = w.layout.tab(open as u16, w.scroll.value);
        slot.y += pixels(2.0 * s);
        slot.height = floor - one - slot.y;
        if look.classic() {
            let shadow = pm(look.palette.shadow, 1.0);
            fill(
                out,
                viewport,
                Rect::new(slot.x, slot.y, slot.width, one),
                shadow,
            );
            fill(
                out,
                viewport,
                Rect::new(slot.x, slot.y, one, slot.height),
                shadow,
            );
            fill(
                out,
                viewport,
                Rect::new(slot.right() - one, slot.y, one, slot.height),
                shadow,
            );
        } else {
            look.plate(out, viewport, slot, false, true);
        }
    }
    for i in 0..w.tabs.len() {
        if Some(i) != active && w.moving_source() != Some(i) {
            tab(w, look, i);
        }
    }
    if let Some(i) = active {
        tab(w, look, i);
    }
    if let Some(source) = w.moving_source()
        && Some(source) != active
    {
        tab(w, look, source);
    }
    if let Some(ghost) = w.ghost() {
        w.with_ghost(|w| tab(w, look, ghost));
    }
    let clip = viewport;
    let tab_top = w.layout.tab(0, 0.0).y;
    let centre = libm::floorf((tab_top + pixels(2.0 * s) + floor - one) * 0.5);
    let control =
        |look: Look, out: &mut Vec<Instance>, clip: Rect, rect: Rect, hot: bool, pressed: bool| {
            if !hot {
                return;
            }
            let plate = Rect::new(
                rect.x + pixels(2.0 * s),
                tab_top + pixels(2.0 * s),
                rect.width - pixels(4.0 * s),
                floor - one - tab_top - pixels(2.0 * s),
            );
            if look.classic() {
                let size = pixels(18.0 * s);
                let button = Rect::new(
                    pixels(rect.x + (rect.width - size) * 0.5),
                    centre - size * 0.5 + 0.5,
                    size,
                    size,
                );
                look.bevel(out, clip, button, false, pressed, look.palette.face);
            } else {
                look.plate(out, clip, plate, true, pressed);
            }
        };
    let slot = w.new_tab_bounds();
    let hot = w.hover == Hit::New;
    let drop = w.dropdown_bounds();
    let drop_hot = w.hover == Hit::Profiles;
    let out = &mut w.instances;
    // Same top and baseline as the inactive plates, so it reads as part of the row.
    let top = tab_top + pixels(2.0 * s);
    let button = Rect::new(slot.x, top, slot.width - pixels(2.0 * s), floor - one - top);
    new_tab_button(look, out, clip, button, hot, hot && w.down);
    if drop.width > 0.0 {
        // The ▾ profile dropdown (ADR 0013): the "+" button's twin.
        let button = Rect::new(drop.x, top, drop.width - pixels(2.0 * s), floor - one - top);
        // Outside the scrolling viewport: clipped to the row only.
        dropdown_button(look, out, row, button, drop_hot, drop_hot && w.down);
    }
    if w.layout.maximum_scroll > 0.0 {
        for (n, enabled) in [
            (0, w.scroll_target > 0.0),
            (1, w.scroll_target < w.layout.maximum_scroll),
        ] {
            let rect = Rect::new(
                row.x + n as f32 * w.layout.unit * 1.8,
                row.y,
                w.layout.unit * 1.8,
                row.height,
            );
            let hot = enabled && w.hover == if n == 0 { Hit::Left } else { Hit::Right };
            control(look, out, row, rect, hot, hot && w.down);
            look.glyph(
                out,
                row,
                if n == 0 { Glyph::Left } else { Glyph::Right },
                (rect.x + rect.width * 0.5, centre + 0.5),
                if enabled || !look.classic() {
                    look.text
                } else {
                    look.palette.shadow
                },
                if enabled || look.classic() { 1.0 } else { 0.35 },
                true,
            );
        }
    }
    if let Some(app) = w.app {
        app_button(look, out, app);
    }
    if let Some(shield) = w.shield {
        shield_glyph(out, shield, look.palette.text);
    }
}

/// The Windows 7 shield (`v7_core::shield`), one premultiplied pixel quad per
/// covered pixel. It keeps its colours when the window is inactive, as the
/// application button and the caption icon do.
#[inline(never)]
fn shield_glyph(out: &mut Vec<Instance>, shield: Shield, text: [u8; 3]) {
    let r = shield.rect;
    let (width, height) = (r.width as i32, r.height as i32);
    let stroke = shield.stroke.max(1);
    for y in 0..height {
        for x in 0..width {
            let p = v7_core::shield::pixel(x, y, width, height, stroke);
            let color = if shield.contrast {
                v7_core::shield::contrast(p, text)
            } else {
                v7_core::shield::colour(p, y, height)
            };
            let (px, py) = (r.x + x as f32, r.y + y as f32);
            push(out, [px, py, px + 1.0, py + 1.0], SOLID, color);
        }
    }
}

/// New-tab button, standing on the tab baseline with the same height, radius
/// and hover/pressed states as the inactive plates.
///
/// It is drawn per segment: the plate shape spans the whole button and each
/// segment paints it clipped to its own span, in its own state. Today there is
/// one segment, "+". A profile dropdown attaches as a second segment on the
/// right, [ + | ▾ ], with a 1 px separator, without changing this shape.
#[inline(never)] // One shared body; inlining every call site costs size.
fn new_tab_button(
    look: Look,
    out: &mut Vec<Instance>,
    clip: Rect,
    button: Rect,
    hot: bool,
    pressed: bool,
) {
    let s = look.s;
    let segment = button;
    let area = intersect(clip, segment);
    if area.width <= 0.0 {
        return;
    }
    let centre = plate_centre(look, segment);
    if look.classic() {
        // Classic idiom: a black cross on a push button, sunken while pressed.
        // Classic also carries high contrast, so only system colours are used.
        look.bevel(out, area, button, false, pressed, look.palette.face);
        let shift = if pressed { pixels(s).max(1.0) } else { 0.0 };
        cross(
            look,
            out,
            area,
            (centre.0 + shift, centre.1 + shift),
            look.text,
        );
        return;
    }
    // A mini inactive plate carrying the Windows 7 green "add" glyph.
    look.plate(out, area, button, hot, pressed);
    green_plus(look, out, area, centre);
}

/// The ▾ profile dropdown: the "+" button's plate (Classic: its push
/// button, sunken while pressed) with a chevron for the glyph.
#[inline(never)] // One shared body; inlining every call site costs size.
fn dropdown_button(
    look: Look,
    out: &mut Vec<Instance>,
    clip: Rect,
    button: Rect,
    hot: bool,
    pressed: bool,
) {
    let area = intersect(clip, button);
    if area.width <= 0.0 {
        return;
    }
    let shift = if look.classic() {
        look.bevel(out, area, button, false, pressed, look.palette.face);
        if pressed {
            pixels(look.s).max(1.0)
        } else {
            0.0
        }
    } else {
        look.plate(out, area, button, hot, pressed);
        0.0
    };
    let centre = plate_centre(look, button);
    let centre = (centre.0 + shift, centre.1 + shift);
    chevron(out, area, centre, look.s, look.text);
}

/// Classic two-pixel cross (at 96 DPI) on pixel edges, crisp and button-weight.
fn cross(look: Look, out: &mut Vec<Instance>, area: Rect, centre: (f32, f32), color: [u8; 3]) {
    let s = look.s;
    let arm = pixels(5.0 * s);
    let stroke = pixels(2.0 * s).max(1.0);
    let odd = (stroke as i32) % 2 == 1;
    let (cx, cy) = (on_grid(centre.0, odd), on_grid(centre.1, odd));
    let field = move |x: f32, y: f32| {
        rectangle(
            (x, y),
            Rect::new(cx - arm, cy - stroke * 0.5, arm * 2.0, stroke),
        )
        .min(rectangle(
            (x, y),
            Rect::new(cx - stroke * 0.5, cy - arm, stroke, arm * 2.0),
        ))
    };
    let reach = arm + 2.0 * s;
    let bounds = Rect::new(cx - reach, cy - reach, reach * 2.0, reach * 2.0);
    ink(out, area, bounds, pm(color, 1.0), 0.0, &field);
}

/// Windows 7 style "add" glyph: a chunky green plus with a dark green
/// outline, a green body shading downward and a white gloss on its upper half.
/// About the × button's visual size (11 px at 96 DPI).
#[inline(never)] // One shared body; inlining every call site costs size.
fn green_plus(look: Look, out: &mut Vec<Instance>, area: Rect, centre: (f32, f32)) {
    let s = look.s;
    let size = pixels(11.0 * s);
    let thick = pixels(5.0 * s);
    let line = pixels(s).max(1.0);
    let round = s;
    // Odd sizes centre on a pixel, even sizes on a pixel edge.
    let odd = (size as i32) % 2 == 1;
    let (cx, cy) = (on_grid(centre.0, odd), on_grid(centre.1, odd));
    let top = cy - size * 0.5;
    let rounded = move |x: f32, y: f32, hx: f32, hy: f32| {
        let qx = (x - cx).abs() - hx + round;
        let qy = (y - cy).abs() - hy + round;
        libm::hypotf(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - round
    };
    let field = move |x: f32, y: f32| {
        rounded(x, y, size * 0.5, thick * 0.5).min(rounded(x, y, thick * 0.5, size * 0.5))
    };
    let reach = size * 0.5 + 2.0 * s;
    let bounds = Rect::new(cx - reach, cy - reach, reach * 2.0, reach * 2.0);
    let outline = pm([30, 110, 30], 1.0);
    paint(out, area, bounds, &|x, y| {
        let d = field(x, y);
        let outer = (0.5 - d).clamp(0.0, 1.0);
        let inner = (0.5 - (d + line)).clamp(0.0, 1.0);
        let v = ((y - top) / size).clamp(0.0, 1.0);
        let body = mix([80, 180, 60], [50, 150, 40], v);
        let gloss = if v < 0.5 {
            lerp(0.50, 0.18, v * 2.0)
        } else {
            0.0
        };
        let fill = pm(mix(body, WHITE, gloss), 1.0);
        let ring = (outer - inner).max(0.0);
        core::array::from_fn(|i| outline[i] * ring + fill[i] * inner)
    });
}

/// Per-pixel painter for multi-colour glyphs; equal neighbours share a quad.
#[inline(never)] // One shared body; inlining every call site costs size.
fn paint(out: &mut Vec<Instance>, clip: Rect, bounds: Rect, color: &dyn Fn(f32, f32) -> Rgba) {
    let area = intersect(clip, bounds);
    let mut y = libm::floorf(area.y);
    while y < area.y + area.height {
        let mut x = libm::floorf(area.x);
        let mut run: Option<(f32, Rgba)> = None;
        while x <= area.right() {
            let value = if x >= area.right() {
                [0.0; 4]
            } else {
                color(x + 0.5, y + 0.5).map(|c| libm::roundf(c * 255.0) / 255.0)
            };
            // Quantised above, so equal runs compare exactly.
            #[allow(clippy::float_cmp)]
            let same = run.is_some_and(|(_, previous)| previous == value);
            match run {
                Some(_) if same => {}
                _ => {
                    if let Some((start, previous)) = run {
                        push(out, [start, y, x, y + 1.0], SOLID, previous);
                    }
                    run = Some((x, value));
                }
            }
            x += 1.0;
        }
        y += 1.0;
    }
}

#[inline(never)] // One shared body; inlining every call site costs size.
#[allow(clippy::too_many_lines)] // Ordered plate, cloud, label and close overlays.
fn tab(w: &mut Widget, look: Look, i: usize) {
    let Some(entry) = w.tabs.get(i) else {
        return;
    };
    let s = look.s;
    let one = pixels(s).max(1.0);
    let rect = w.tab_rect(entry);
    let clip = w.layout.viewport;
    let active = w.model.get(i).is_some_and(|model| model.2);
    let hot = w.hover == Hit::Tab(i) || w.hover == Hit::Close(i);
    let floor = look.floor;
    let plate = Rect::new(
        rect.x,
        rect.y + pixels(2.0 * s),
        rect.width,
        floor - one - rect.y - pixels(2.0 * s),
    );
    // A coloured tab is filled in every state (ADR 0013, as WT).
    let tint = w.tab_fill(i, active, hot);
    let out = &mut w.instances;
    let body = Rect::new(rect.x, rect.y, rect.width, floor - rect.y);
    match (look.classic(), active, tint) {
        (true, true, _) => look.bevel(out, clip, body, true, false, tint.unwrap_or(look.terminal)),
        (true, false, _) => look.bevel(
            out,
            clip,
            Rect::new(plate.x, plate.y, plate.width, plate.height),
            true,
            false,
            tint.unwrap_or(look.palette.face),
        ),
        (false, true, _) => look.selected(out, clip, body, tint.unwrap_or(look.terminal)),
        (false, false, Some(fill)) => look.tinted(out, clip, plate, fill),
        (false, false, None) => look.plate(out, clip, plate, hot, false),
    }
    if let Some((mark, line)) = w.mark(i, rect, plate.y + plate.height) {
        let out = &mut w.instances;
        let ((x, width), (fill_x, fill_width)) = crate::mark_spans(line.x, line.width, mark);
        fill(
            out,
            clip,
            Rect::new(x, line.y, width, line.height),
            pm(mark.color, 0.3),
        );
        let filled = Rect::new(fill_x, line.y, fill_width, line.height);
        fill(out, clip, filled, pm(mark.color, 1.0));
    }
    let space = w.icon_space(i);
    let middle = libm::floorf((plate.y + floor - one) * 0.5);
    w.draw_profile(i, plate, middle, clip);
    let Some(entry) = w.tabs.get(i) else {
        return;
    };
    let out = &mut w.instances;
    let foreground = tint.map_or(
        if active {
            look.terminal_text
        } else {
            look.text
        },
        v7_core::tab_strip::readable_on,
    );
    let text_clip = intersect(
        clip,
        Rect::new(
            rect.x + 6.0 + space,
            rect.y,
            (rect.width - w.layout.button - 8.0 - space).max(0.0),
            rect.height,
        ),
    );
    let halo = look.glass() && !active && tint.is_none();
    for glyph in &entry.glyphs {
        let mask = glyph.rect;
        // Colour artwork (emoji) is drawn as it is: no glass halo, no tint.
        let artwork = glyph.color[3] < 0.0;
        let at = Rect::new(
            rect.x + w.layout.unit * 0.5 + space + mask[0],
            rect.y + mask[1],
            mask[2],
            mask[3],
        );
        if halo && !artwork {
            label_glow(out, text_clip, at, glyph.uv, s, look.focused);
        }
        let area = intersect(text_clip, at);
        if area.width > 0.0 && area.height > 0.0 {
            let uv = glyph.uv;
            let rect = [area.x, area.y, area.right(), area.y + area.height];
            let uv = [
                uv[0] + (uv[2] - uv[0]) * (area.x - at.x) / at.width,
                uv[1] + (uv[3] - uv[1]) * (area.y - at.y) / at.height,
                uv[0] + (uv[2] - uv[0]) * (area.right() - at.x) / at.width,
                uv[1] + (uv[3] - uv[1]) * (area.y + area.height - at.y) / at.height,
            ];
            if artwork {
                // `push` drops non-positive alpha; this marker selects artwork.
                out.push(Instance {
                    rect,
                    uv,
                    color: glyph.color,
                });
            } else {
                push(out, rect, uv, pm(foreground, 1.0));
            }
        }
    }
    if active || hot {
        let centre = (
            rect.right() - w.layout.button * 0.5,
            libm::floorf((rect.y + pixels(2.0 * s) + floor - one) * 0.5) + 0.5,
        );
        let over = w.hover == Hit::Close(i);
        if over {
            look.close_button(out, clip, centre, w.down);
        }
        let (color, alpha) = if over && !look.classic() {
            (WHITE, 1.0)
        } else if tint.is_some() {
            (foreground, 0.9)
        } else if active && !look.classic() {
            (foreground, 0.8)
        } else if active {
            (look.palette.text, 1.0)
        } else {
            (foreground, 1.0)
        };
        let shift = if over && w.down && look.classic() {
            one
        } else {
            0.0
        };
        look.glyph(
            out,
            clip,
            Glyph::Close,
            (centre.0 + shift, centre.1 + shift),
            if active && look.classic() && !over && tint.is_none() {
                look.terminal_text
            } else {
                color
            },
            alpha,
            !active && !over && tint.is_none(),
        );
    }
}

/// White halo from the label's own grayscale glyph masks, the treatment
/// Windows 7 gives dark text on glass. The foreground mask is drawn after it.
#[inline(never)] // One shared body; inlining every call site costs size.
fn label_glow(
    out: &mut Vec<Instance>,
    clip: Rect,
    rect: Rect,
    uv: [f32; 4],
    scale: f32,
    focused: bool,
) {
    let strength = if focused { 1.0 } else { 0.7 };
    for (radius, weight) in [(1.0_f32, 0.14_f32)] {
        // Reserve half the fixed instance budget for foregrounds and controls,
        // including pathological titles with hundreds of overlapping marks.
        if out.len() >= v7_gpu_d3d11::INSTANCE_CAP / 2 {
            return;
        }
        for (x, y) in [
            (-1.0, -1.0),
            (0.0, -1.0),
            (1.0, -1.0),
            (-1.0, 0.0),
            (1.0, 0.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
        ] {
            let diagonal = if x != 0.0 && y != 0.0 {
                core::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            let at = Rect::new(
                rect.x + x * radius * scale * diagonal,
                rect.y + y * radius * scale * diagonal,
                rect.width,
                rect.height,
            );
            let area = intersect(clip, at);
            if area.width <= 0.0 || area.height <= 0.0 {
                continue;
            }
            push(
                out,
                [area.x, area.y, area.right(), area.y + area.height],
                [
                    uv[0] + (uv[2] - uv[0]) * (area.x - at.x) / at.width,
                    uv[1] + (uv[3] - uv[1]) * (area.y - at.y) / at.height,
                    uv[0] + (uv[2] - uv[0]) * (area.right() - at.x) / at.width,
                    uv[1] + (uv[3] - uv[1]) * (area.y + area.height - at.y) / at.height,
                ],
                pm(WHITE, weight * strength),
            );
        }
    }
}
