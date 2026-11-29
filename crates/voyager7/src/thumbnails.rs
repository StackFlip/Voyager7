//! Tab bitmaps for the taskbar's per-tab thumbnails (`v7-taskbar-tabs`),
//! drawn only when Windows asks for one.
//!
//! A thumbnail is exactly the box Windows asked for: the terminal fitted and
//! centred, with bars in the tab's own default background (the colour every
//! frame of it is cleared with, OSC 11 included), since Windows 10 stretches
//! a smaller bitmap across the box on the first look
//! (`v7_core::taskbar_tabs::letterbox`).
//!
//! The active tab's last frame is replayed into an offscreen target: its
//! atlas and instances are already built, so this is one upload and one
//! draw. A background tab is drawn the way a tab switch would draw it (a
//! fresh render state, screen and frame) but with the hollow cursor of an
//! unfocused window, into the same offscreen target, without touching the
//! window's own frame. The offscreen target is a WARP
//! device created on the first request and freed once Windows has not asked
//! for a while (`Events::iconic_idle`).
use super::{Frame, Presentation, Renderer, Screen, Vec, geometry_size, pixels};

/// The offscreen target and its size.
#[derive(Debug, Default)]
pub(super) struct Offscreen(Option<(Renderer, (u32, u32))>);
impl Offscreen {
    /// A target of `size`, created or resized as needed.
    pub(super) fn target(&mut self, size: (u32, u32)) -> Option<&mut Renderer> {
        if let Some((renderer, current)) = &mut self.0
            && *current != size
        {
            if renderer.resize(size.0, size.1).is_ok() {
                *current = size;
            } else {
                self.0 = None;
            }
        }
        if self.0.is_none() {
            self.0 = Renderer::new(None, size.0, size.1, true)
                .ok()
                .map(|renderer| (renderer, size));
        }
        self.0.as_mut().map(|(renderer, _)| renderer)
    }
    /// Nobody looked for a while.
    pub(super) fn free(&mut self) {
        self.0 = None;
    }
}

/// Draw one frame over the whole `size` target and read back packed
/// top-down BGRA. A split tab's drawing (`draw_tab`) leaves the shared
/// target's layers placed; one full layer draws as an unplaced one.
fn draw(renderer: &mut Renderer, frame: &Frame, size: (u32, u32)) -> Option<Vec<u8>> {
    renderer
        .set_layers(&[[0, 0, size.0, size.1]], [0.0, 0.0, 0.0, 1.0])
        .ok()?;
    renderer.select(0).ok()?;
    renderer
        .configure(&frame.atlas, &frame.color_atlas, &frame.instances)
        .ok()?;
    renderer.paint().ok()?;
    let mut bitmap = renderer.bitmap().ok()?;
    // Drop the 54-byte BMP header in place.
    bitmap.drain(..54.min(bitmap.len()));
    Some(bitmap)
}

impl Presentation {
    /// The terminal area's size: every tab fills it.
    pub(super) fn terminal_size(&self) -> (u32, u32) {
        self.target
    }
    /// The active tab as shown now, and its default background.
    pub(super) fn active_bitmap(&self, offscreen: &mut Offscreen) -> Option<(Vec<u8>, [u8; 3])> {
        let size = self.terminal_size();
        let renderer = offscreen.target(size)?;
        Some((draw(renderer, &self.frame, size)?, self.screen.background))
    }
    /// A background tab as a switch to it would show it, its cursor hollow,
    /// and its default background.
    pub(super) fn tab_bitmap(
        &mut self,
        offscreen: &mut Offscreen,
        terminal: &mut v7_vt::Terminal,
        font: (
            v7_core::font_size::FontSize,
            Option<&alloc::rc::Rc<v7_core::font_config::FontConfig>>,
        ),
        selection: crate::selection::Selection,
        sprites: bool,
    ) -> Option<(Vec<u8>, [u8; 3])> {
        self.use_font(font.1).ok()?;
        let bitmap = self.tab_bitmap_now(offscreen, terminal, font.0, selection, sprites);
        self.use_shown_font().ok()?;
        bitmap
    }
    /// `tab_bitmap` with that tab's font active.
    fn tab_bitmap_now(
        &mut self,
        offscreen: &mut Offscreen,
        terminal: &mut v7_vt::Terminal,
        font_size: v7_core::font_size::FontSize,
        selection: crate::selection::Selection,
        sprites: bool,
    ) -> Option<(Vec<u8>, [u8; 3])> {
        let size = self.terminal_size();
        let mut state = v7_vt::render::RenderState::new().ok()?;
        state.update(terminal).ok()?;
        let mut screen = Screen::capture(&mut state).ok()?;
        // Typing does not reach a background tab: hollow, as unfocused.
        screen.cursor.shape = v7_core::taskbar_tabs::cursor(false, screen.cursor.shape);
        let geometry = geometry_size(
            &screen,
            &mut self.engine,
            &self.attrs,
            pixels(font_size),
            super::Place::new(&self.settings, size, self.dpi),
        )
        .ok()?;
        let mut frame = Frame::new(size.0, size.1, self.settings.implicit, &screen);
        frame.base_setting = self.settings.base;
        frame.cursor_opacity = self.settings.terminal.cursor_opacity;
        frame.selection = selection;
        frame
            .build(&screen, geometry, &mut self.engine, &self.attrs, sprites)
            .ok()?;
        let renderer = offscreen.target(size)?;
        Some((draw(renderer, &frame, size)?, screen.background))
    }
}

/// A thumbnail of exactly the size Windows `requested`: `pixels` (`size`)
/// fitted and centred, bars in `background`. Its buffer is the only
/// allocation, as before.
pub(super) fn thumbnail(
    pixels: &[u8],
    size: (u32, u32),
    background: [u8; 3],
    requested: (u32, u32),
) -> Vec<u8> {
    let mut out = alloc::vec![0; requested.0 as usize * requested.1 as usize * 4];
    v7_core::taskbar_tabs::letterbox(
        pixels,
        size,
        size.0 as usize * 4,
        &mut out,
        requested,
        background,
    );
    out
}

/// A top-down 32-bit BMP file of packed BGRA (`--diag-taskbar-thumbs`).
pub(super) fn bmp(pixels: &[u8], size: (u32, u32)) -> Vec<u8> {
    let bytes = u32::try_from(pixels.len()).unwrap_or(0);
    let mut out = alloc::vec![0_u8; 54];
    for (offset, value) in [
        (2, 54 + bytes),
        (10, 54),
        (14, 40),
        (18, size.0),
        (22, 0_u32.wrapping_sub(size.1)),
        (26, 1 | (32 << 16)),
        (34, bytes),
    ] {
        if let Some(field) = out.get_mut(offset..offset + 4) {
            field.copy_from_slice(&u32::to_le_bytes(value));
        }
    }
    if let Some(magic) = out.get_mut(..2) {
        magic.copy_from_slice(b"BM");
    }
    out.extend_from_slice(pixels);
    out
}
