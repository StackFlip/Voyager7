//! Fixed-cap D3D11 Renderer. Frame construction and uploads happen at configuration.
//! Painting submits immutable instances without any CPU allocation.
#![no_std]
extern crate alloc;
#[cfg(windows)]
mod abi;
pub mod backgrounds;
pub mod damage;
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
/// Maximum background plus glyph quads for the bounded grid, including decorations and cursor overlays.
pub const INSTANCE_CAP: usize = 69632;
/// Most layers one target draws: one per visible split (`v7_core::split_tree::SPLITS_MAX`).
pub const LAYERS_MAX: usize = 16;
/// R8 mask atlas; texel (0,0) is solid white for backgrounds.
pub const ATLAS_SIZE: u32 = 2048;
