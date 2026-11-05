//! TinyIo plus diagnostic locking for the test runner (TinyIo omits stderr locks).
const std = @import("std");
const tiny = (@import("lib/TinyIo.zig").init).io();
const nt = std.os.windows.ntdll;
var lock: std.os.windows.SRWLOCK = .{};
var writer: std.Io.File.Writer = undefined;
threadlocal var depth: usize = 0;
pub const io: std.Io = .{ .userdata = null, .vtable = &vtable };
const vtable: std.Io.VTable = blk: {
    var v = tiny.vtable.*;
    v.operate = operate;
    v.lockStderr = lockStderr;
    v.unlockStderr = unlockStderr;
    break :blk v;
};
fn lockStderr(_: ?*anyopaque, mode: ?std.Io.Terminal.Mode) std.Io.Cancelable!std.Io.LockedStderr {
    if (depth == 0) {
        nt.RtlAcquireSRWLockExclusive(&lock);
        writer = .initStreaming(.stderr(), io, &.{});
    }
    depth += 1;
    return .{ .file_writer = &writer, .terminal_mode = mode orelse .no_color };
}
fn unlockStderr(_: ?*anyopaque) void {
    writer.interface.flush() catch {};
    writer.interface.buffer = &.{};
    depth -= 1;
    if (depth == 0) nt.RtlReleaseSRWLockExclusive(&lock);
}

pub fn panicFn(msg: []const u8, _: ?usize) noreturn {
    std.debug.print("PANIC {s}\n", .{msg});
    std.process.exit(1);
}

fn write(file: std.Io.File, bytes: []const u8) std.Io.Operation.FileWriteStreaming.Error!usize {
    var iosb: std.os.windows.IO_STATUS_BLOCK = undefined;
    const status = nt.NtWriteFile(file.handle, null, null, null, &iosb, bytes.ptr, @intCast(bytes.len), null, null);
    if (status != .SUCCESS) return error.InputOutput;
    return iosb.Information;
}
fn operate(userdata: ?*anyopaque, op: std.Io.Operation) std.Io.Cancelable!std.Io.Operation.Result {
    if (op == .file_write_streaming) {
        const o = op.file_write_streaming;
        var n: usize = write(o.file, o.header) catch |err| return .{ .file_write_streaming = err };
        for (o.data, 0..) |bytes, i| {
            const repeat = if (i + 1 == o.data.len) o.splat else 1;
            for (0..repeat) |_| n += write(o.file, bytes) catch |err| return .{ .file_write_streaming = err };
        }
        return .{ .file_write_streaming = n };
    }
    return tiny.vtable.operate(userdata, op);
}
