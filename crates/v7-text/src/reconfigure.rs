use crate::{Engine, FontError};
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
        self.fonts.set_monospace_family(family);
    }

    /// Construct from shared, potentially memory-mapped bytes without a copy.
    /// # Errors
    /// Returns the same font and resource errors as `Engine::new`.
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
        if bytes > limits.font_bytes as usize {
            return Err(FontError::ByteLimit);
        }
        let mut fonts = crate::fonts::FontStore::new();
        fonts.load_source(data, limits.font_count as usize)?;
        Ok(Self::from_store(fonts, limits, bytes))
    }

    /// Add mapped font data at reconfiguration. Existing glyph IDs remain valid.
    /// # Errors
    /// Invalid data and count/byte caps leave the existing database intact.
    pub fn add_font(&mut self, data: Arc<dyn AsRef<[u8]> + Send + Sync>) -> Result<(), FontError> {
        let bytes = data.as_ref().as_ref().len();
        if bytes > (self.limits.font_bytes as usize).saturating_sub(self.font_bytes) {
            return Err(FontError::ByteLimit);
        }
        self.fonts
            .load_source(data, self.limits.font_count as usize)?;
        self.shape.clear_plans();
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
    /// Source bytes shared with the font store, plus retained Swash bitmap payload.
    /// Shared source bytes are mapped by the application; they are not heap copies.
    #[must_use]
    pub fn memory_bytes(&self) -> (usize, usize) {
        (self.font_bytes, self.raster.payload_bytes())
    }
}
