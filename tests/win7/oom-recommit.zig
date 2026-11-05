//! Executable, not a Zig test: calls the real patched production memory code.
const std = @import("std");
const ghost = @import("ghost");
pub const std_options: std.Options = .{ .allow_stack_tracing = false };
pub const std_options_debug_threaded_io: ?*std.Io.Threaded = null;
pub const std_options_debug_io = ghost.debug_io;
const win = std.os.windows;
extern "kernel32" fn VirtualAlloc(?*anyopaque, usize, u32, u32) callconv(.winapi) ?*anyopaque;
extern "kernel32" fn VirtualFree(*anyopaque, usize, u32) callconv(.winapi) win.BOOL;
extern "kernel32" fn GetLastError() callconv(.winapi) u32;
extern "kernel32" fn Sleep(u32) callconv(.winapi) void;
extern "kernel32" fn ExitProcess(u32) callconv(.winapi) noreturn;
const page = 4096;
const capacity = 64 * 1024 * 1024;
var ready = std.atomic.Value(bool).init(false);
var go = std.atomic.Value(bool).init(false);
var stolen = std.atomic.Value(usize).init(0);
fn check(ok: bool, msg: []const u8) void {
    if (!ok) {
        std.debug.print("FAIL {s}\n", .{msg});
        ExitProcess(2);
    }
}
fn reserve() [*]align(page) u8 {
    return @ptrCast(@alignCast(VirtualAlloc(null, capacity, 0x2000, 4) orelse {
        check(false, "reserve");
        unreachable;
    }));
}
fn thief(p: [*]align(page) u8) void {
    // Start and warm the thread before exhausting its process commit quota.
    ready.store(true, .release);
    while (!go.load(.acquire)) Sleep(1);
    var n: usize = 0;
    while (n < capacity) {
        if (VirtualAlloc(p + n, page, 0x1000, 4) != null) {
            n += page;
            stolen.store(n, .release);
        }
    }
}
pub fn main() void {
    const target = reserve();
    const filler = reserve();
    const competitor = reserve();
    const size = 4 * 1024 * 1024;
    check(VirtualAlloc(target, size, 0x1000, 4) != null, "target commit");
    @memset(target[0..size], 0xa5);
    const thread = std.Thread.spawn(.{}, thief, .{competitor}) catch {
        check(false, "spawn");
        unreachable;
    };
    thread.detach();
    while (!ready.load(.acquire)) Sleep(1);
    var n: usize = 0;
    // No allocation is attempted outside this process; cap is supplied by parent.
    while (n + 1024 * 1024 <= capacity and VirtualAlloc(filler + n, 1024 * 1024, 0x1000, 4) != null) n += 1024 * 1024;
    while (n + page <= capacity and VirtualAlloc(filler + n, page, 0x1000, 4) != null) n += page;
    const quota_error = GetLastError();
    check(n >= page and n < capacity, "reach quota");
    check(VirtualAlloc(competitor, page, 0x1000, 4) == null, "reserved commit must fail at quota");
    check(VirtualFree(filler + n - page, page, 0x4000).toBool(), "release one page");
    check(VirtualAlloc(competitor, page, 0x1000, 4) != null, "reserved commit succeeds after one page released");
    check(VirtualFree(competitor, page, 0x4000).toBool(), "undo preflight");
    check(VirtualAlloc(filler + n - page, page, 0x1000, 4) != null, "restore quota");
    std.debug.print("PASS reserved MEM_COMMIT quota preflight error={d} filler_bytes={d}\n", .{ quota_error, n });
    go.store(true, .release);
    // The helper now spins on commits for the whole loop. Zero mode must keep
    // the range committed, so no commit charge is ever released for it to take.
    const iterations = 256;
    for (1..iterations + 1) |iteration| {
        @memset(target[0..size], 0xa5);
        check(ghost.mem.decommit(.zero, target[0..size], size), "decommit returned false");
        for (target[0..size]) |b| check(b == 0, "zero after decommit");
        ghost.mem.recommit(target[0..size]);
        if (iteration % 64 == 0) std.debug.print("ATTEMPT iteration={d} helper_committed_bytes={d}\n", .{ iteration, stolen.load(.acquire) });
    }
    check(stolen.load(.acquire) == 0, "zero mode released commit charge");
    check(VirtualAlloc(competitor, page, 0x1000, 4) == null, "quota still exhausted after loop");
    std.debug.print("PASS zero decommit kept commit charge iterations={d} helper_committed_bytes=0\n", .{iterations});
    ExitProcess(0);
}
