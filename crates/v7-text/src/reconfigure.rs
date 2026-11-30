use crate::{Engine, FontError, fontdb};
use alloc::sync::Arc;
impl Engine {
    /// Whether reconfiguration already resolved this whole grapheme.
    #[must_use]
    pub fn has_cluster_family(&self, cluster: &str) -> bool {
        self.cluster_families.iter().any(|(c, _)| c == cluster)
    }

    /// Bind generic monospace requests to the configured primary family.
    pub fn set_monospace_family(&mut self, family: &str) {
        self.simple = None;
        self.fonts.db_mut().set_monospace_family(family);
    }

    /// Construct from shared, potentially memory-mapped bytes without a copy.
    /// Shared bytes are the caller's (a read-only file mapping in the
    /// application), so they do not count toward `Limits::font_bytes`.
    /// # Errors
    /// Returns the same font and face-count errors as `Engine::new`.
    /// # Panics
    /// Panics if a resource cap is zero.
    pub fn from_shared(
        data: Arc<dyn AsRef<[u8]> + Send + Sync>,
        limits: crate::Limits,
    ) -> Result<Self, FontError> {
        assert!(limits.font_count > 0);
        assert!(limits.font_bytes > 0);
        assert!(limits.text_bytes > 0);
        assert!(limits.raster_entries > 0);
        assert!(limits.size_px > 0);
        let bytes = data.as_ref().as_ref().len();
        let mut db = fontdb::Database::new();
        db.load_font_source(fontdb::Source::Binary(data));
        if db.is_empty() {
            return Err(FontError::InvalidFont);
        }
        if db.len() > limits.font_count as usize {
            return Err(FontError::FontLimit);
        }
        let mut fonts = cosmic_text::FontSystem::new_with_locale_and_db("en-US".into(), db);
        let mut buffer =
            cosmic_text::Buffer::new(&mut fonts, cosmic_text::Metrics::new(16.0, 20.0));
        buffer.set_wrap(cosmic_text::Wrap::None);
        buffer.set_hinting(cosmic_text::Hinting::Disabled);
        let engine = Self {
            fonts,
            buffer,
            cache: cosmic_text::SwashCache::new(),
            limits,
            font_bytes: bytes,
            cluster_families: alloc::vec::Vec::new(),
            raster_hinting: crate::RasterHinting::default(),
            bitmap_font: None,
            grid_scratch: alloc::vec::Vec::new(),
            simple: None,
            scale: crate::nerd_font::Scale::new(),
            varied: None,
            styles_off: [false; 4],
        };
        Ok(engine)
    }

    /// Add mapped font data at reconfiguration. Existing glyph IDs remain valid.
    /// Like `from_shared`, the bytes are not copied and only the face count
    /// bounds them: counting mapped files against the byte cap let a large
    /// emoji and CJK pair lock out every later fallback.
    /// # Errors
    /// Invalid data and the face-count cap leave the existing database intact.
    pub fn add_font(&mut self, data: Arc<dyn AsRef<[u8]> + Send + Sync>) -> Result<(), FontError> {
        let bytes = data.as_ref().as_ref().len();
        let mut pending = fontdb::Database::new();
        pending.load_font_source(fontdb::Source::Binary(data));
        if pending.is_empty() {
            return Err(FontError::InvalidFont);
        }
        if pending.len() + self.fonts.db().len() > self.limits.font_count as usize {
            return Err(FontError::FontLimit);
        }
        for face in pending.faces() {
            self.fonts.db_mut().push_face_info(face.clone());
        }
        // Rebuild script and match caches, which cosmic-text computes at construction.
        let old = core::mem::replace(
            &mut self.fonts,
            cosmic_text::FontSystem::new_with_locale_and_db(
                "en-US".into(),
                fontdb::Database::new(),
            ),
        );
        let (locale, db) = old.into_locale_and_db();
        self.fonts = cosmic_text::FontSystem::new_with_locale_and_db(locale, db);
        self.simple = None;
        self.font_bytes += bytes;
        Ok(())
    }
    /// Select a family for a complete grapheme at reconfiguration.
    /// # Errors
    /// Returns a cap error when more than 4096 distinct clusters are configured.
    pub fn set_cluster_family(&mut self, cluster: &str, family: &str) -> Result<(), FontError> {
        self.simple = None;
        if cluster.len() > self.limits.text_bytes as usize || family.len() > 1024 {
            return Err(FontError::ByteLimit);
        }
        if let Some((_, existing)) = self.cluster_families.iter_mut().find(|(c, _)| c == cluster) {
            *existing = family.into();
            return Ok(());
        }
        if self.cluster_families.len() == 4096 {
            return Err(FontError::FontLimit);
        }
        self.cluster_families.push((cluster.into(), family.into()));
        Ok(())
    }
}

impl Engine {
    /// Set the raster policy. Existing glyph handles use this policy too.
    pub const fn set_raster_hinting(&mut self, hinting: crate::RasterHinting) {
        self.raster_hinting = hinting;
    }
    #[must_use]
    pub const fn raster_hinting(&self) -> crate::RasterHinting {
        self.raster_hinting
    }
}

impl Engine {
    /// Source bytes shared with fontdb/cosmic-text, plus retained Swash bitmap payload.
    /// Shared source bytes are mapped by the application; they are not heap copies.
    #[must_use]
    pub fn memory_bytes(&self) -> (usize, usize) {
        let images = self
            .cache
            .image_cache
            .values()
            .filter_map(Option::as_ref)
            .map(|image| image.data.capacity())
            .sum();
        (self.font_bytes, images)
    }
}
