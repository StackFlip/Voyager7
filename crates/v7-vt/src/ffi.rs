//! Private ABI declarations, matching the pinned public C headers.
use core::ffi::c_void;
#[repr(C)]
#[derive(Debug)]
pub struct Allocator {
    pub context: *mut c_void,
    pub vtable: *const Vtable,
}
#[repr(C)]
pub struct Vtable {
    pub alloc: unsafe extern "C" fn(*mut c_void, usize, u8, usize) -> *mut u8,
    pub resize: unsafe extern "C" fn(*mut c_void, *mut u8, usize, u8, usize, usize) -> bool,
    pub remap: unsafe extern "C" fn(*mut c_void, *mut u8, usize, u8, usize, usize) -> *mut u8,
    pub free: unsafe extern "C" fn(*mut c_void, *mut u8, usize, u8, usize),
}
#[repr(C)]
#[derive(Default)]
pub struct GridRef {
    pub size: usize,
    pub node: *mut c_void,
    pub x: u16,
    pub y: u16,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union Coordinate {
    pub coordinate: Position,
    pub padding: [u64; 2],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub x: u16,
    pub y: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point {
    pub tag: u32,
    pub value: Coordinate,
}
// The C union has u64 alignment.
#[repr(C, align(8))]
#[derive(Default)]
pub struct AlignedColor {
    pub tag: u32,
    pub padding: u32,
    pub value: [u8; 8],
}
#[repr(C)]
#[derive(Default)]
pub struct Style {
    pub size: usize,
    pub foreground: AlignedColor,
    pub background: AlignedColor,
    pub underline_color: AlignedColor,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub blink: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub strike: bool,
    pub overline: bool,
    pub underline: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct StringView {
    pub pointer: *const u8,
    pub len: usize,
}
#[repr(C)]
pub struct Mode {
    pub mode: u16,
    pub value: bool,
}
unsafe extern "C" {
    pub fn ghostty_terminal_new(
        allocator: *const Allocator,
        output: *mut *mut c_void,
        cols: u16,
        rows: u16,
    ) -> i32;
    pub fn ghostty_terminal_free(terminal: *mut c_void);
    pub fn ghostty_terminal_vt_write(terminal: *mut c_void, bytes: *const u8, len: usize);
    pub fn ghostty_terminal_resize(
        terminal: *mut c_void,
        cols: u16,
        rows: u16,
        width: u32,
        height: u32,
    ) -> i32;
    pub fn ghostty_terminal_set(terminal: *mut c_void, key: u32, value: *const c_void) -> i32;
    pub fn ghostty_terminal_get(terminal: *mut c_void, key: u32, value: *mut c_void) -> i32;
    pub fn ghostty_terminal_grid_ref(
        terminal: *mut c_void,
        point: Point,
        output: *mut GridRef,
    ) -> i32;
    pub fn ghostty_grid_ref_cell(reference: *const GridRef, output: *mut u64) -> i32;
    pub fn ghostty_grid_ref_row(reference: *const GridRef, output: *mut u64) -> i32;
    pub fn ghostty_grid_ref_style(reference: *const GridRef, output: *mut Style) -> i32;
    pub fn ghostty_grid_ref_graphemes(
        reference: *const GridRef,
        output: *mut u32,
        len: usize,
        written: *mut usize,
    ) -> i32;
    pub fn ghostty_cell_get(cell: u64, key: u32, output: *mut c_void) -> i32;
    pub fn ghostty_row_get(row: u64, key: u32, output: *mut c_void) -> i32;
}
