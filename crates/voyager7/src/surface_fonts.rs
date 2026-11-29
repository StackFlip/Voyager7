//! A profile's own font (ADR 0013, "Profile files"): each surface draws
//! with its font configuration, the main one or its profile's.
//!
//! A window's Presentation holds one Engine (with its attributes and
//! fallback faces) active, the one of the drawing it shows; engines of other
//! font configurations a window uses wait in `fonts`, one per distinct
//! configuration, so tabs and splits with the same font share one engine.
//! Swapping a View in swaps its font in too (`splits.rs`); a measurement
//! or build for another surface switches for that call only. Each drawing
//! keeps its own atlas, as before (one Frame generation per drawing).
use super::{Presentation, geometry_size, pixels};
use alloc::rc::Rc;
use v7_core::font_config::FontConfig;
use v7_core::font_size::FontSize;

/// At most this many inactive engines per window; the oldest goes first.
const FONTS_MAX: usize = 8;

/// A surface's font: None is the main configuration's.
pub(super) type SurfaceFont = Option<Rc<FontConfig>>;

/// An engine not in use now, and the font it is for.
pub(super) struct FontSlot {
    font: SurfaceFont,
    engine: v7_text::Engine,
    attrs: v7_text::Attrs<'static>,
    fallback: crate::fonts::Fallback,
}

/// The same configuration: both the main one, or equal values.
pub(super) fn same(a: Option<&Rc<FontConfig>>, b: Option<&Rc<FontConfig>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b) || **a == **b,
        _ => false,
    }
}

impl Presentation {
    /// Make `font`'s engine the active one: a waiting one when the window
    /// has it, else a new one.
    pub(super) fn use_font(&mut self, font: Option<&Rc<FontConfig>>) -> Result<(), ()> {
        if same(self.font.as_ref(), font) {
            return Ok(());
        }
        let index = if let Some(index) = self
            .fonts
            .iter()
            .position(|slot| same(slot.font.as_ref(), font))
        {
            index
        } else {
            let config = font.map_or(&self.settings.font, |f| f.as_ref());
            let before = crate::platform::allocation_bytes();
            let (engine, fallback) =
                crate::fonts::configured(&self.screen, &crate::fonts::cli_font(), config)?;
            let attrs = crate::fonts::attrs(config);
            // The cost of one more font in a window, for the size report.
            crate::platform::debug(&alloc::format!(
                "Voyager7: font engine {} for {}: {} bytes\n",
                self.fonts.len() + 2,
                if config.family.is_empty() {
                    "the default font"
                } else {
                    config.family.as_str()
                },
                crate::platform::allocation_bytes().saturating_sub(before)
            ));
            if self.fonts.len() >= FONTS_MAX {
                self.fonts.remove(0);
            }
            self.fonts.push(FontSlot {
                font: font.cloned(),
                engine,
                attrs,
                fallback,
            });
            self.fonts.len() - 1
        };
        let slot = self.fonts.get_mut(index).ok_or(())?;
        core::mem::swap(&mut self.engine, &mut slot.engine);
        core::mem::swap(&mut self.attrs, &mut slot.attrs);
        core::mem::swap(&mut self.fallback, &mut slot.fallback);
        core::mem::swap(&mut self.font, &mut slot.font);
        assert!(same(self.font.as_ref(), font));
        Ok(())
    }
    /// Back to the shown drawing's font.
    pub(super) fn use_shown_font(&mut self) -> Result<(), ()> {
        let shown = self.shown_font.clone();
        self.use_font(shown.as_ref())
    }
    /// Cell geometry of `font` at `size`: the shown one when both are the
    /// shown drawing's, else measured with that font's engine.
    pub(super) fn geometry_for(
        &mut self,
        size: FontSize,
        font: Option<&Rc<FontConfig>>,
    ) -> Result<v7_core::Geometry, ()> {
        let shown = same(self.shown_font.as_ref(), font);
        if shown && size.points.to_bits() == self.font_size.points.to_bits() {
            return Ok(self.geometry);
        }
        self.use_font(font)?;
        let place = super::Place::new(&self.settings, (0, 0), self.dpi);
        let geometry = geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            pixels(size),
            place,
        );
        self.use_shown_font()?;
        geometry
    }
    /// After a reload every engine is stale: the main one is `engine`, the
    /// others are made again when a surface needs them.
    pub(super) fn main_font(
        &mut self,
        engine: v7_text::Engine,
        fallback: crate::fonts::Fallback,
        attrs: v7_text::Attrs<'static>,
    ) {
        self.fonts.clear();
        self.font = None;
        self.shown_font = None;
        self.engine = engine;
        self.fallback = fallback;
        self.attrs = attrs;
    }
}

/// A surface's own font size when it starts: its profile's `font-size`
/// when that differs from the main `main` points, else `inherited`
/// (Ghostty's `window-inherit-font-size`).
pub(super) fn start_size(font: Option<&FontConfig>, inherited: FontSize, main: f32) -> FontSize {
    match font {
        Some(font) if font.size.to_bits() != main.to_bits() => FontSize::configured(font.size),
        _ => inherited,
    }
}
