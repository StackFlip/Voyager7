//! Query exports without loading any test executable.
const imports = @import("imports");
extern "kernel32" fn LoadLibraryA([*:0]const u8) callconv(.winapi) ?*anyopaque;
extern "kernel32" fn GetProcAddress(*anyopaque, [*:0]const u8) callconv(.winapi) ?*anyopaque;
extern "kernel32" fn GetStdHandle(u32) callconv(.winapi) *anyopaque;
extern "kernel32" fn WriteFile(*anyopaque, [*]const u8, u32, *u32, ?*anyopaque) callconv(.winapi) i32;
extern "kernel32" fn ExitProcess(u32) callconv(.winapi) noreturn;
extern "kernel32" fn SetErrorMode(u32) callconv(.winapi) u32;
fn put(s: []const u8) void {
    var written: u32 = 0;
    _ = WriteFile(GetStdHandle(0xfffffff5), s.ptr, @intCast(s.len), &written, null);
}
pub fn main() void {
    _ = SetErrorMode(1);
    var failed = false;
    for (imports.entries) |entry| {
        const module = LoadLibraryA(entry.dll.ptr);
        if (module == null or GetProcAddress(module.?, entry.name.ptr) == null) {
            put("MISSING ");
            put(entry.dll);
            put("!");
            put(entry.name);
            put("\n");
            failed = true;
        }
    }
    if (!failed) put("PASS all test imports resolve on this Win7 guest\n");
    ExitProcess(if (failed) 1 else 0);
}
