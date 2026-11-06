//! Owned, reusable public C API mouse encoder. Coordinates are logical cells.
use crate::{Error, Terminal, allocator, check, ffi::Allocator};
use alloc::boxed::Box;
use core::{ffi::c_void, ptr};
type Raw = *mut c_void;
#[repr(C)]
struct Size {
    struct_bytes: usize,
    width: u32,
    height: u32,
    cell_width: u32,
    cell_height: u32,
    padding: [u32; 4],
}
#[repr(C)]
struct Position {
    x: f32,
    y: f32,
}
unsafe extern "C" {
    fn ghostty_mouse_encoder_new(allocator: *const Allocator, out: *mut Raw) -> i32;
    fn ghostty_mouse_encoder_free(encoder: Raw);
    fn ghostty_mouse_event_new(allocator: *const Allocator, out: *mut Raw) -> i32;
    fn ghostty_mouse_event_free(event: Raw);
    fn ghostty_mouse_encoder_setopt_from_terminal(encoder: Raw, terminal: Raw);
    fn ghostty_mouse_encoder_setopt(encoder: Raw, option: u32, value: *const c_void);
    fn ghostty_mouse_event_set_action(event: Raw, action: u32);
    fn ghostty_mouse_event_set_button(event: Raw, button: u32);
    fn ghostty_mouse_event_clear_button(event: Raw);
    fn ghostty_mouse_event_set_mods(event: Raw, mods: u16);
    fn ghostty_mouse_event_set_position(event: Raw, position: Position);
    fn ghostty_mouse_encoder_encode(
        encoder: Raw,
        event: Raw,
        output: *mut u8,
        capacity: usize,
        count: *mut usize,
    ) -> i32;
    fn ghostty_focus_encode(event: u32, output: *mut u8, capacity: usize, count: *mut usize)
    -> i32;
}
/// Action: press=0, release=1, motion=2. Buttons use Ghostty's public numbering.
#[derive(Debug, Clone, Copy)]
pub struct Event {
    pub action: u32,
    pub button: u32,
    pub mods: u16,
    pub column: u16,
    pub row: u16,
    pub pressed: bool,
}
#[derive(Debug)]
pub struct Encoder {
    raw: Raw,
    event: Raw,
    allocator: Box<Allocator>,
}
impl Encoder {
    /// # Errors
    /// Returns a Ghostty allocation error.
    pub fn new() -> Result<Self, Error> {
        let mut value = Self {
            raw: ptr::null_mut(),
            event: ptr::null_mut(),
            allocator: Box::new(allocator::allocator()),
        };
        // SAFETY: Box remains stable and Drop accepts partially initialized handles.
        unsafe {
            let allocator = ptr::from_ref(value.allocator.as_ref());
            check(ghostty_mouse_encoder_new(allocator, &raw mut value.raw))?;
            check(ghostty_mouse_event_new(allocator, &raw mut value.event))?;
        }
        Ok(value)
    }
    /// Encode with a one-pixel logical cell grid after bidi hit testing.
    /// # Errors
    /// Returns an encoding error or insufficient output capacity.
    pub fn encode(
        &mut self,
        terminal: &Terminal,
        event: Event,
        grid: (u16, u16),
        output: &mut [u8],
    ) -> Result<usize, Error> {
        let size = Size {
            struct_bytes: size_of::<Size>(),
            width: u32::from(grid.0),
            height: u32::from(grid.1),
            cell_width: 1,
            cell_height: 1,
            padding: [0; 4],
        };
        let mut count = 0;
        // SAFETY: All handles are owned, option types match mouse/encoder.h, buffers live through call.
        unsafe {
            ghostty_mouse_encoder_setopt_from_terminal(self.raw, terminal.raw);
            ghostty_mouse_encoder_setopt(self.raw, 2, ptr::from_ref(&size).cast());
            ghostty_mouse_encoder_setopt(self.raw, 3, ptr::from_ref(&event.pressed).cast());
            ghostty_mouse_event_set_action(self.event, event.action);
            if event.button == 0 {
                ghostty_mouse_event_clear_button(self.event);
            } else {
                ghostty_mouse_event_set_button(self.event, event.button);
            }
            ghostty_mouse_event_set_mods(self.event, event.mods);
            ghostty_mouse_event_set_position(
                self.event,
                Position {
                    x: f32::from(event.column),
                    y: f32::from(event.row),
                },
            );
            check(ghostty_mouse_encoder_encode(
                self.raw,
                self.event,
                output.as_mut_ptr(),
                output.len(),
                &raw mut count,
            ))?;
        }
        Ok(count)
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: Sole ownership, null is valid during partial initialization.
        unsafe {
            ghostty_mouse_event_free(self.event);
            ghostty_mouse_encoder_free(self.raw);
        }
    }
}
/// Encode a focus event; caller checks DEC mode 1004.
/// # Errors
/// Returns insufficient buffer capacity.
pub fn focus(focused: bool, output: &mut [u8]) -> Result<usize, Error> {
    let mut count = 0;
    // SAFETY: Writable caller buffer and valid focus enum.
    unsafe {
        check(ghostty_focus_encode(
            u32::from(!focused),
            output.as_mut_ptr(),
            output.len(),
            &raw mut count,
        ))?;
    }
    Ok(count)
}
