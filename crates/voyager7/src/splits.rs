//! The drawings of a tab's visible splits (build/fixes/splits/DESIGN.md §3).
//!
//! The Presentation always holds the focused split's drawing, so input,
//! the Inspector, the caret and selection keep working on it unchanged.
//! Every other visible split keeps its own `View` (frame, screen, render
//! state, geometry, font size) on its own renderer layer. Presenting such a
//! split swaps its View in, runs the ordinary presentation, and swaps it
//! back; moving focus swaps two Views without rebuilding either.
use super::{Frame, Presentation, Screen, geometry_size, pixels, platform};
use v7_core::font_size::FontSize;
use v7_core::split_tree::Rect;

/// A visible, unfocused split's drawing.
#[derive(Debug)]
pub(super) struct View {
    frame: Frame,
    screen: Screen,
    state: v7_vt::render::RenderState,
    geometry: v7_core::Geometry,
    font_size: FontSize,
    /// Its surface's font (`surface_fonts`).
    font: super::surface_fonts::SurfaceFont,
    layer: usize,
}
impl Presentation {
    /// Exchange the shown drawing with `view`; later uploads go to the
    /// layer of the drawing now shown.
    pub(super) fn swap_view(&mut self, view: &mut View) -> Result<(), ()> {
        core::mem::swap(&mut self.frame, &mut view.frame);
        core::mem::swap(&mut self.screen, &mut view.screen);
        core::mem::swap(&mut self.state, &mut view.state);
        core::mem::swap(&mut self.geometry, &mut view.geometry);
        core::mem::swap(&mut self.font_size, &mut view.font_size);
        core::mem::swap(&mut self.shown_font, &mut view.font);
        core::mem::swap(&mut self.layer, &mut view.layer);
        self.use_shown_font()?;
        self.renderer.select(self.layer).map_err(|_| ())
    }
    /// A fresh drawing of `terminal` at `size` with an unfocused (hollow)
    /// cursor, uploaded to `layer`.
    pub(super) fn build_view(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        selection: crate::selection::Selection,
        font: (FontSize, super::surface_fonts::SurfaceFont),
        place: ((u32, u32), usize),
        sprites: bool,
        dim: Option<[f32; 4]>,
    ) -> Result<View, ()> {
        let (font_size, font) = font;
        self.use_font(font.as_ref())?;
        let view = self.build_view_now(terminal, selection, font_size, place, sprites, dim);
        self.use_shown_font()?;
        let mut view = view?;
        view.font = font;
        Ok(view)
    }
    /// `build_view` with the view's font already active.
    fn build_view_now(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        selection: crate::selection::Selection,
        font_size: FontSize,
        place: ((u32, u32), usize),
        sprites: bool,
        dim: Option<[f32; 4]>,
    ) -> Result<View, ()> {
        let (size, layer) = place;
        let mut state = v7_vt::render::RenderState::new().map_err(|_| ())?;
        state.update(terminal).map_err(|_| ())?;
        let mut screen = Screen::capture(&mut state)?;
        screen.cursor.shape = super::cursor_shape(false, state.cursor.shape);
        self.fallback.refresh(&screen, &mut self.engine)?;
        let geometry = geometry_size(
            &screen,
            &mut self.engine,
            &self.attrs,
            pixels(font_size),
            super::Place::new(&self.settings, size, self.dpi),
        )?;
        if super::cell_pixels(terminal, geometry)? {
            state.update(terminal).map_err(|_| ())?;
            screen = Screen::capture(&mut state)?;
            screen.cursor.shape = super::cursor_shape(false, state.cursor.shape);
        }
        let mut frame = Frame::new(size.0, size.1, self.settings.implicit, &screen);
        frame.base_setting = self.settings.base;
        frame.cursor_opacity = self.settings.terminal.cursor_opacity;
        frame.selection = selection;
        frame.dim = dim;
        frame.build(&screen, geometry, &mut self.engine, &self.attrs, sprites)?;
        state.clean().map_err(|_| ())?;
        self.renderer.select(layer).map_err(|_| ())?;
        self.renderer
            .configure(&frame.atlas, &frame.color_atlas, &frame.instances)
            .map_err(|_| ())?;
        super::sync_images(&mut self.renderer, &screen, terminal);
        self.renderer.select(self.layer).map_err(|_| ())?;
        Ok(View {
            frame,
            screen,
            state,
            geometry,
            font_size,
            font: None,
            layer,
        })
    }
    /// Dim or undim the shown drawing.
    pub(super) fn dim_shown(&mut self, dim: Option<[f32; 4]>) -> Result<(), ()> {
        if self.frame.dim == dim {
            return Ok(());
        }
        self.frame.dim = dim;
        self.frame.assemble(&self.screen, self.geometry)?;
        self.renderer
            .update_instances(&self.frame.instances)
            .map_err(|_| ())
    }
    /// The unfocused-split rectangle: `unfocused-split-fill` (else the
    /// background) at `1 - unfocused-split-opacity`, premultiplied.
    pub(super) fn dim_color(&self) -> Option<[f32; 4]> {
        let (fill, alpha) = self.settings.splits.dim(self.settings.colors.background);
        if alpha <= 0.0 {
            return None;
        }
        let [r, g, b] = fill.map(|c| f32::from(c) / 255.0 * alpha);
        Some([r, g, b, alpha])
    }
    /// Resize the renderer target to the terminal area.
    pub(super) fn target(&mut self, size: (u32, u32)) -> Result<bool, ()> {
        if size == self.target || size.0 == 0 || size.1 == 0 {
            return Ok(false);
        }
        self.renderer.resize(size.0, size.1).map_err(|_| ())?;
        self.target = size;
        Ok(true)
    }
    /// Place one layer per visible pane over the divider colour.
    pub(super) fn place(&mut self, panes: &[Rect]) -> Result<(), ()> {
        let mut rects = [[0_u32; 4]; v7_gpu_d3d11::LAYERS_MAX];
        let count = panes.len().min(rects.len());
        for (slot, pane) in rects.iter_mut().zip(panes) {
            *slot = [
                u32::try_from(pane.left).map_err(|_| ())?,
                u32::try_from(pane.top).map_err(|_| ())?,
                u32::try_from(pane.width()).map_err(|_| ())?,
                u32::try_from(pane.height()).map_err(|_| ())?,
            ];
        }
        let [r, g, b] = self
            .settings
            .splits
            .divider_color(
                self.settings.colors.background,
                self.settings.colors.foreground,
            )
            .map(|c| f32::from(c) / 255.0);
        if let Err(code) = self.renderer.set_layers(
            rects.get(..count).ok_or(())?,
            super::layers_backdrop([r, g, b]),
        ) {
            platform::debug(&alloc::format!(
                "Voyager7: split layers could not be placed: {code}\n"
            ));
            return Ok(());
        }
        self.layer = self.layer.min(count.saturating_sub(1));
        self.renderer.select(self.layer).map_err(|_| ())
    }
    /// Draw every layer once after several splits presented.
    pub(super) fn paint_deferred(&mut self) -> Result<(), ()> {
        if core::mem::take(&mut self.paint_pending) {
            self.paint()?;
        }
        Ok(())
    }
    /// A background split's drawing for a thumbnail: fresh, at `size`, its
    /// cursor hollow (typing does not reach it), dimmed when unfocused; and
    /// its default background.
    pub(super) fn thumbnail_frame(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        font: (FontSize, super::surface_fonts::SurfaceFont),
        selection: crate::selection::Selection,
        drawing: ((u32, u32), bool),
        dim: Option<[f32; 4]>,
    ) -> Option<(Frame, [u8; 3])> {
        let (font_size, font) = font;
        self.use_font(font.as_ref()).ok()?;
        let frame = self.thumbnail_frame_now(terminal, font_size, selection, drawing, dim);
        self.use_shown_font().ok()?;
        frame
    }
    /// `thumbnail_frame` with that surface's font active.
    fn thumbnail_frame_now(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        font_size: FontSize,
        selection: crate::selection::Selection,
        drawing: ((u32, u32), bool),
        dim: Option<[f32; 4]>,
    ) -> Option<(Frame, [u8; 3])> {
        let (size, sprites) = drawing;
        let mut state = v7_vt::render::RenderState::new().ok()?;
        state.update(terminal).ok()?;
        let mut screen = Screen::capture(&mut state).ok()?;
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
        frame.dim = dim;
        frame
            .build(&screen, geometry, &mut self.engine, &self.attrs, sprites)
            .ok()?;
        Some((frame, screen.background))
    }
    /// Draw a whole tab for its thumbnail: each visible pane's frame on its
    /// own layer of `renderer`, over the divider colour.
    pub(super) fn draw_tab(
        &self,
        renderer: &mut v7_gpu_d3d11::Renderer,
        panes: &[(Rect, &Frame)],
    ) -> Option<alloc::vec::Vec<u8>> {
        let mut rects = alloc::vec::Vec::with_capacity(panes.len());
        for (pane, _) in panes {
            rects.push([
                u32::try_from(pane.left).ok()?,
                u32::try_from(pane.top).ok()?,
                u32::try_from(pane.width()).ok()?,
                u32::try_from(pane.height()).ok()?,
            ]);
        }
        let [r, g, b] = self
            .settings
            .splits
            .divider_color(
                self.settings.colors.background,
                self.settings.colors.foreground,
            )
            .map(|c| f32::from(c) / 255.0);
        renderer
            .set_layers(&rects, super::layers_backdrop([r, g, b]))
            .ok()?;
        for (index, (_, frame)) in panes.iter().enumerate() {
            renderer.select(index).ok()?;
            renderer
                .configure(&frame.atlas, &frame.color_atlas, &frame.instances)
                .ok()?;
        }
        renderer.paint().ok()?;
        let mut bitmap = renderer.bitmap().ok()?;
        bitmap.drain(..54.min(bitmap.len()));
        Some(bitmap)
    }
}
impl View {
    pub(super) fn frame(&self) -> &Frame {
        &self.frame
    }
}
