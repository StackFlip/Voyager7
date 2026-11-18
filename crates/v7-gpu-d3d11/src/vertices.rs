//! Flat WARP triangle batches. Preserve the original strip's corner order and
//! shader lerp operations; only the input classification and topology change.
use crate::Instance;
use alloc::vec::Vec;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Vertex {
    instance: Instance,
    corner: [f32; 2],
}
const _: () = assert!(size_of::<Vertex>() == 56);
const _: () = assert!(core::mem::offset_of!(Vertex, corner) == 48);

pub(crate) fn expand(output: &mut Vec<Vertex>, instances: &[Instance]) -> Result<(), i32> {
    if instances.len() > crate::INSTANCE_CAP {
        return Err(-1);
    }
    output.clear();
    output.reserve(instances.len() * 6);
    for instance in instances {
        for corner in [
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [0.0, 1.0],
            [1.0, 0.0],
            [1.0, 1.0],
        ] {
            output.push(Vertex {
                instance: *instance,
                corner,
            });
        }
    }
    Ok(())
}
