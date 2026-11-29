//! Fixed-cap D3D11 Renderer. Frame construction and uploads happen at configuration.
//! Painting submits immutable instances without any CPU allocation.
#![no_std]
extern crate alloc;
#[cfg(windows)]
mod abi;
pub mod backgrounds;
pub mod damage;
pub mod images;
pub mod loss_policy;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
pub use probe::{Probe, probe};
#[cfg(windows)]
mod recovery;
#[cfg(windows)]
mod renderer;
pub mod row_cache;
#[cfg(windows)]
mod vertices;
#[cfg(windows)]
pub use recovery::Renderer;

/// One instanced quad: NDC edges, normalized atlas edges, premultiplied color.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
}
/// The alpha that marks an image quad (ADR 0017). The pixel shader samples
/// any negative alpha from its colour texture, which is the image's own
/// texture for that one draw.
pub const IMAGE_ALPHA: f32 = -2.0;
/// Most image textures kept at once; more images on screen than this are
/// drawn until the cap and the rest skipped.
pub const IMAGES_MAX: usize = 256;
impl Instance {
    /// A kitty image quad. Its colour carries the image's generation, which
    /// is never reused and so names the texture.
    #[must_use]
    pub fn image(rect: [f32; 4], uv: [f32; 4], generation: u64) -> Self {
        let low = u32::try_from(generation & 0xFFFF_FFFF).unwrap_or(0);
        let high = u32::try_from(generation >> 32).unwrap_or(0);
        Self {
            rect,
            uv,
            color: [f32::from_bits(low), f32::from_bits(high), 0.0, IMAGE_ALPHA],
        }
    }
    /// The texture an image quad draws, or None for text and backgrounds.
    #[must_use]
    #[allow(clippy::float_cmp, reason = "The marker is an exact constant.")]
    pub fn image_key(&self) -> Option<u64> {
        let [low, high, _, alpha] = self.color;
        (alpha == IMAGE_ALPHA).then(|| u64::from(low.to_bits()) | u64::from(high.to_bits()) << 32)
    }
}
/// Maximum background plus glyph quads for the bounded grid, including decorations and cursor overlays.
pub const INSTANCE_CAP: usize = 69632;
/// Most layers one target draws: one per visible split (`v7_core::split_tree::SPLITS_MAX`).
pub const LAYERS_MAX: usize = 16;
/// R8 mask atlas; texel (0,0) is solid white for backgrounds.
pub const ATLAS_SIZE: u32 = 2048;
