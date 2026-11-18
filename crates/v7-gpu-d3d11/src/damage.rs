//! Exact ordered instance keys for conservative 32-pixel horizontal bands.
//! No hashes: a changed quad invalidates every band its old or new bounds touch.
//! Equal keys mean the same ordered shader inputs affect that band's pixels.
//! Repaints include unchanged overlapping quads too, preserving alpha blending.
use crate::Instance;
use alloc::{vec, vec::Vec};

const BAND: u32 = 32;

#[derive(Debug, Default)]
pub struct Damage {
    size: (u32, u32),
    previous: Vec<Vec<Instance>>,
    pending: Vec<Vec<Instance>>,
    rectangles: Vec<[i32; 4]>,
    draws: Vec<Vec<[u32; 2]>>,
    valid: bool,
    eligible: bool,
}
impl Damage {
    pub fn invalidate(&mut self) {
        self.valid = false;
        self.rectangles.clear();
    }
    /// Prepare against the last successfully painted frame, even if several
    /// uploads occur before painting. Two pixels of padding cover raster bounds.
    /// # Panics
    /// Dimensions must be within the renderer's 8192-pixel limit.
    pub fn prepare(&mut self, instances: &[Instance], width: u32, height: u32, eligible: bool) {
        assert!(width <= 8192 && height <= 8192);
        if self.size != (width, height) {
            self.size = (width, height);
            self.previous = vec![Vec::new(); height.div_ceil(BAND) as usize];
            self.pending = self.previous.clone();
            self.invalidate();
        }
        // Bound both CPU work and retained per-band capacities, including
        // adversarial quads spanning the entire surface. Dense scenes redraw.
        self.eligible = eligible
            && self.pending.len().saturating_mul(instances.len()) <= crate::INSTANCE_CAP
            // Bound lerp/viewport rounding well inside the two-pixel guard.
            // Exotic or nonfinite coordinates retain the original full redraw.
            && instances.iter().all(|instance| instance.rect.iter().all(|edge| (-16.0..=16.0).contains(edge)));
        self.rectangles.clear();
        for band in &mut self.pending {
            band.clear();
        }
        if !self.eligible {
            self.invalidate();
            self.rectangles.push(self.rectangle(0, self.pending.len()));
            self.prepare_draws(instances, u16::try_from(height).unwrap_or(8192));
            return;
        }
        let height = u16::try_from(height).unwrap_or(8192);
        for instance in instances {
            let (top, bottom) = vertical(instance, height);
            let start = top / BAND;
            let end = bottom.div_ceil(BAND);
            for band in self
                .pending
                .get_mut(start as usize..end as usize)
                .unwrap_or(&mut [])
            {
                band.push(*instance);
            }
        }
        let mut first = None;
        for (index, (old, new)) in self.previous.iter().zip(&self.pending).enumerate() {
            let changed = !self.valid || old != new;
            if changed {
                first.get_or_insert(index);
            } else if let Some(start) = first.take() {
                self.rectangles.push(self.rectangle(start, index));
            }
        }
        if let Some(start) = first {
            self.rectangles
                .push(self.rectangle(start, self.pending.len()));
        }
        self.prepare_draws(instances, height);
    }
    fn prepare_draws(&mut self, instances: &[Instance], height: u16) {
        self.draws.resize_with(self.rectangles.len(), Vec::new);
        for (rectangle, draws) in self.rectangles.iter().zip(&mut self.draws) {
            draws.clear();
            if rectangle[1] == 0 && rectangle[3] == i32::from(height) {
                draws.push([0, u32::try_from(instances.len()).unwrap_or(0)]);
                continue;
            }
            let mut first = None;
            for (index, instance) in instances.iter().enumerate() {
                let (top, bottom) = vertical(instance, height);
                if top < rectangle[3].cast_unsigned() && bottom > rectangle[1].cast_unsigned() {
                    first.get_or_insert(index);
                } else if let Some(start) = first.take() {
                    draws.push([
                        u32::try_from(start).unwrap_or(0),
                        u32::try_from(index - start).unwrap_or(0),
                    ]);
                }
            }
            if let Some(start) = first {
                draws.push([
                    u32::try_from(start).unwrap_or(0),
                    u32::try_from(instances.len() - start).unwrap_or(0),
                ]);
            }
        }
    }
    fn rectangle(&self, first: usize, end: usize) -> [i32; 4] {
        [
            0,
            (u32::try_from(first).unwrap_or(256) * BAND).cast_signed(),
            self.size.0.cast_signed(),
            (u32::try_from(end).unwrap_or(256) * BAND)
                .min(self.size.1)
                .cast_signed(),
        ]
    }
    #[must_use]
    pub fn rectangles(&self) -> &[[i32; 4]] {
        &self.rectangles
    }
    #[must_use]
    pub fn initialized(&self) -> bool {
        self.valid || !self.rectangles.is_empty()
    }
    pub fn batches(&self) -> impl Iterator<Item = (&[i32; 4], &[[u32; 2]])> {
        self.rectangles
            .iter()
            .zip(&self.draws)
            .map(|(rectangle, draws)| (rectangle, draws.as_slice()))
    }
    pub fn commit(&mut self) {
        // Present may repeat without an upload. Only a prepared repaint can
        // replace the retained keys; an identical upload also needs no swap.
        if self.rectangles.is_empty() {
            return;
        }
        core::mem::swap(&mut self.previous, &mut self.pending);
        self.valid = self.eligible;
        self.rectangles.clear();
    }
}

#[allow(clippy::cast_possible_truncation)] // Saturating float-to-pixel conversion, padded before clamping.
fn vertical(instance: &Instance, height: u16) -> (u32, u32) {
    if instance.rect.iter().any(|edge| !edge.is_finite()) {
        return (0, u32::from(height));
    }
    let scale = f32::from(height) * 0.5;
    let top = ((1.0 - instance.rect[1]) * scale) as i32;
    let bottom = ((1.0 - instance.rect[3]) * scale) as i32;
    (
        top.min(bottom)
            .saturating_sub(2)
            .clamp(0, i32::from(height))
            .cast_unsigned(),
        top.max(bottom)
            .saturating_add(2)
            .clamp(0, i32::from(height))
            .cast_unsigned(),
    )
}
