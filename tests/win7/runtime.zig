//! Real Windows runtime probes; build as an executable (builtin.is_test=false).
const std = @import("std");
pub const std_options: std.Options = .{ .allow_stack_tracing = false };
const ghost = @import("ghost");
pub const std_options_debug_threaded_io: ?*std.Io.Threaded = null;
pub const std_options_debug_io = ghost.debug_io;
pub const panic = std.debug.FullPanic(ghost.panicFn);
const nt = std.os.windows.ntdll;
const win = std.os.windows;
const A = std.atomic.Value;
extern "kernel32" fn Sleep(u32) callconv(.winapi) void;
extern "kernel32" fn GetTickCount() callconv(.winapi) u32;
extern "kernel32" fn GetSystemTimeAsFileTime(*u64) callconv(.winapi) void;
extern "kernel32" fn ExitProcess(u32) callconv(.winapi) noreturn;
extern "kernel32" fn VirtualAlloc(?*anyopaque, usize, u32, u32) callconv(.winapi) ?*anyopaque;
extern "kernel32" fn VirtualFree(*anyopaque, usize, u32) callconv(.winapi) win.BOOL;
fn allocate(p: ?*anyopaque, n: usize, flags: u32, protect: u32) !*anyopaque {
    return VirtualAlloc(p, n, flags, protect) orelse error.OutOfMemory;
}
fn free(p: *anyopaque, n: usize, flags: u32) void {
    check(VirtualFree(p, n, flags).toBool(), "VirtualFree");
}
fn check(ok: bool, what: []const u8) void {
    if (!ok) {
        std.debug.print("FAIL {s}\n", .{what});
        ExitProcess(1);
    }
}
fn elapsed(start: u32) u32 {
    return GetTickCount() -% start;
}
var progress = A(u32).init(0);
var done = A(bool).init(false);
fn watchdog() void {
    var old: u32 = 0;
    var stalled: u32 = 0;
    while (!done.load(.acquire)) {
        Sleep(1000);
        const p = progress.load(.monotonic);
        stalled = if (p == old) stalled + 1 else 0;
        check(stalled < 20, "watchdog: no progress for 20 seconds");
        old = p;
    }
}
fn wait(ptr: anytype, expected: anytype, ms: u32) win.NTSTATUS {
    const timeout: i64 = -@as(i64, ms) * 10000;
    const compare = expected;
    return nt.RtlWaitOnAddress(ptr, &compare, @sizeOf(@TypeOf(expected)), &timeout);
}
const Group = struct {
    value: u64 align(8) = 0,
    ready: A(u32) = .init(0),
    returned: A(u32) = .init(0),
    size: usize,
};
fn groupWait(g: *Group) void {
    const expected: u64 = 0;
    _ = g.ready.fetchAdd(1, .release);
    // No timeout: missing wakes are caught by watchdog, not silently rescued.
    check(nt.RtlWaitOnAddress(&g.value, &expected, g.size, null) == .SUCCESS, "group status");
    _ = g.returned.fetchAdd(1, .release);
    _ = progress.fetchAdd(1, .monotonic);
}
fn groups() !void {
    for ([_]usize{ 1, 2, 4, 8 }) |size| {
        for ([_]bool{ false, true }) |all| {
            var g: Group = .{ .size = size };
            var threads: [24]std.Thread = undefined;
            for (&threads) |*t| t.* = try std.Thread.spawn(.{}, groupWait, .{&g});
            while (g.ready.load(.acquire) != threads.len) Sleep(1);
            // ready precedes enqueue; allow scheduler settling before exactly N wakes.
            Sleep(500);
            // Call the actual Ghostty wrapper: a zero wake limit must do nothing.
            ghost.futex.futexWake(null, @ptrCast(&g.value), 0);
            Sleep(20);
            check(g.returned.load(.acquire) == 0, "TinyIo wake-zero");
            for (0..if (all) @as(usize, 1) else threads.len) |i| {
                const start = GetTickCount();
                if (all) nt.RtlWakeAddressAll(&g.value) else nt.RtlWakeAddressSingle(&g.value);
                while (g.returned.load(.acquire) < (if (all) threads.len else i + 1)) {
                    Sleep(10);
                    check(elapsed(start) < 5000, "group wake deadline");
                    if (!all) check(g.returned.load(.acquire) <= i + 1, "single woke multiple waiters");
                }
            }
            for (threads) |t| t.join();
            check(g.returned.load(.acquire) == threads.len, "group count");
            std.debug.print("PASS wake-{s} size={d} waiters=24\n", .{ if (all) "all" else "single", size });
        }
    }
}
fn timing() void {
    var tiny_word: u32 = 0;
    const tiny_start = GetTickCount();
    ghost.futex.futexWaitInner(&tiny_word, 0, 1);
    check(elapsed(tiny_start) < 400, "TinyIo sub-100ns timeout returns");
    std.debug.print("PASS TinyIo wake-zero and sub-100ns timeout\n", .{});
    inline for ([_]type{ u8, u16, u32, u64 }) |T| {
        var value: T align(8) = if (T == u64) 0x100000000 else 1;
        var start = GetTickCount();
        check(wait(&value, @as(T, 0), 500) == .SUCCESS, "changed value");
        check(elapsed(start) < 200, "changed value immediate");
        for ([_]u32{ 5, 250 }) |ms| {
            for ([_]bool{ false, true }) |absolute| {
                var timeout: i64 = -@as(i64, ms) * 10000;
                if (absolute) {
                    var now: u64 = undefined;
                    GetSystemTimeAsFileTime(&now);
                    timeout = @intCast(now + @as(u64, ms) * 10000);
                }
                start = GetTickCount();
                check(nt.RtlWaitOnAddress(&value, &value, @sizeOf(T), &timeout) == .TIMEOUT, "timeout status");
                const took = elapsed(start);
                check(took + 20 >= ms and took <= ms + 400, "timeout elapsed");
                std.debug.print("PASS timeout size={d} absolute={} requested_ms={d} elapsed_ms={d}\n", .{ @sizeOf(T), absolute, ms, took });
                _ = progress.fetchAdd(1, .monotonic);
            }
        }
    }
}
const Slot = struct {
    // Two independent word stores deliberately race the 8-byte comparison on
    // x86. The low word toggles once per publication; per-pair acknowledgments
    // prevent ABA for even the 1-byte waits. Payload precedes that release.
    value: [2]A(u32) align(8) = @splat(.init(0)),
    published: A(u32) = .init(0),
    ack: A(u32) = .init(0),
};
var slots: [256]Slot = @splat(.{});
var stop = A(bool).init(false);
var handshakes = A(u32).init(0);
fn random(seed: *u32) u32 {
    seed.* = seed.* *% 1664525 +% 1013904223;
    return seed.*;
}
// Peers derive the same random pool index from the sequence. Each pair owns
// eight slots, keeping independent publications out of one another's state.
fn poolIndex(id: usize, n: u32) usize {
    var bits = @as(u32, @intCast(id)) *% 0x9e3779b9 ^ n;
    bits ^= bits << 13;
    bits ^= bits >> 17;
    bits ^= bits << 5;
    return bits % 8;
}
fn publish(s: *Slot, n: u32) void {
    s.published.store(n, .monotonic);
    s.value[0].store(s.value[0].load(.monotonic) ^ 1, .release);
    s.value[1].store(n, .release);
}
fn producer(id: usize) void {
    var seed: u32 = @intCast(id + 1);
    var n: u32 = 0;
    while (!stop.load(.acquire)) {
        n +%= 1;
        const s = &slots[id * 8 + poolIndex(id, n)];
        publish(s, n);
        if (random(&seed) % 2 == 0) nt.RtlWakeAddressSingle(&s.value) else nt.RtlWakeAddressAll(&s.value);
        while (s.ack.load(.acquire) != n) {
            const seen = s.ack.load(.acquire);
            if (seen == n) break;
            if (random(&seed) % 4 == 0) {
                // Timeout retries cannot rescue these waits after a lost wake.
                _ = nt.RtlWaitOnAddress(&s.ack.raw, &seen, 4, null);
            } else _ = wait(&s.ack.raw, seen, 1 + random(&seed) % 3);
        }
        _ = handshakes.fetchAdd(1, .monotonic);
        _ = progress.fetchAdd(1, .monotonic);
        if (random(&seed) % 8 == 0) Sleep(1);
    }
    // Acknowledge the last data publication before publishing the stop marker.
    const s = &slots[id * 8 + poolIndex(id, n +% 1)];
    publish(s, 0xffffffff);
    nt.RtlWakeAddressAll(&s.value);
}
fn consumer(id: usize) void {
    var seed: u32 = @intCast(id + 99);
    var n: u32 = 1;
    var previous: [8]u32 = @splat(0);
    while (true) {
        const index = poolIndex(id, n);
        const s = &slots[id * 8 + index];
        const seen = s.value[0].load(.acquire);
        if (seen == previous[index]) {
            const ms = 1 + random(&seed) % 3;
            switch (id % 4) {
                0 => {
                    _ = wait(&s.value, @as(u8, @intCast(seen)), ms);
                },
                1 => {
                    _ = wait(&s.value, @as(u16, @intCast(seen)), ms);
                },
                2 => {
                    _ = wait(&s.value, seen, ms);
                },
                3 => {
                    const expected = @as(u64, s.value[1].load(.acquire)) << 32 | seen;
                    _ = wait(&s.value, expected, ms);
                },
                else => unreachable,
            }
            continue;
        }
        const published = s.published.load(.acquire);
        if (published == 0xffffffff) return;
        check(published == n, "lost, duplicated or out-of-order publication");
        check(s.ack.load(.acquire) != n, "duplicated acknowledgment");
        previous[index] = seen;
        if (random(&seed) % 8 == 0) Sleep(1);
        s.ack.store(n, .release);
        nt.RtlWakeAddressSingle(&s.ack.raw);
        n +%= 1;
    }
}

var mutex: std.Io.Mutex = .init;
var condition: std.Io.Condition = .init;
var counter: u32 = 0;
var turn: u32 = 0;
fn contention(id: u32) void {
    const io = (ghost.TinyIo.init).io();
    for (0..2000) |_| {
        mutex.lockUncancelable(io);
        while (turn != id) condition.waitUncancelable(io, &mutex);
        counter += 1;
        turn = (turn + 1) % 16;
        condition.broadcast(io);
        mutex.unlock(io);
        _ = progress.fetchAdd(1, .monotonic);
    }
}
fn stress(seconds: u32) !void {
    var threads: [64]std.Thread = undefined;
    for (0..32) |i| {
        threads[2 * i] = try std.Thread.spawn(.{}, producer, .{i});
        threads[2 * i + 1] = try std.Thread.spawn(.{}, consumer, .{i});
    }
    const start = GetTickCount();
    while (elapsed(start) < seconds * 1000) Sleep(100);
    stop.store(true, .release);
    for (threads) |t| t.join();
    std.debug.print("PASS random addresses=512 threads=64 sizes=1,2,4,8 elapsed_ms={d} handshakes={d}\n", .{ elapsed(start), handshakes.load(.monotonic) });
    var contending: [16]std.Thread = undefined;
    const cs = GetTickCount();
    for (&contending, 0..) |*t, i| t.* = try std.Thread.spawn(.{}, contention, .{@as(u32, @intCast(i))});
    for (contending) |t| t.join();
    check(counter == 32000, "mutex/condition count");
    std.debug.print("PASS TinyIo std.Io mutex/condition threads=16 iterations={d} elapsed_ms={d}\n", .{ counter, elapsed(cs) });
}
var pressure_ready = A(bool).init(false);
var pressure_done = A(bool).init(false);
fn pressure(mb: usize) void {
    // Separate chunks allow a 32-bit process to use fragmented address space.
    var blocks: [4096]?[*]u8 = @splat(null);
    const chunk = 1024 * 1024;
    var allocated: usize = 0;
    for (blocks[0..@min(mb, blocks.len)]) |*b| {
        const p = allocate(null, chunk, 0x2000 | 0x1000, 0x04) catch break;
        b.* = @ptrCast(p);
        @memset(b.*.?[0..chunk], 0xa5);
        allocated += 1;
    }
    std.debug.print("pressure requested_mb={d} allocated_mb={d}\n", .{ mb, allocated });
    pressure_ready.store(true, .release);
    while (!pressure_done.load(.acquire)) Sleep(10);
    for (blocks) |b| if (b) |p| free(p, 0, 0x8000);
}
fn memory(mb: usize) !void {
    const p = try allocate(null, 2 * 1024 * 1024, 0x2000 | 0x1000, 0x04);
    defer free(p, 0, 0x8000);
    const base: [*]align(4096) u8 = @ptrCast(@alignCast(p));
    const thread = try std.Thread.spawn(.{}, pressure, .{mb});
    while (!pressure_ready.load(.acquire)) Sleep(10);
    const start = GetTickCount();
    var ranges: u32 = 0;
    for (0..200) |iteration| {
        for ([_]usize{ 1, 2, 3, 15, 16, 17, 64, 255 }) |pages| {
            const offset = (iteration % 17) * 4096;
            const range: []align(4096) u8 = @alignCast(base[offset..][0 .. pages * 4096]);
            // Sentinels outside each range catch over-wide reset/decommit.
            @memset(base[0 .. 2 * 1024 * 1024], 0x6d);
            check(ghost.mem.decommit(.strict, range, range.len), "MEM_RESET succeeds");
            var sum: u8 = 0;
            for (range) |b| sum +%= b;
            std.mem.doNotOptimizeAway(sum);
            @memset(range, 0xab);
            for (range) |b| check(b == 0xab, "MEM_RESET writable");
            check(ghost.mem.decommit(.zero, range, range.len), "zero decommit succeeds");
            for (range) |b| check(b == 0, "zero reset byte");
            if (offset > 0) check(base[offset - 1] == 0x6d, "prefix sentinel");
            check(base[offset + range.len] == 0x6d, "suffix sentinel");
            ghost.mem.recommit(range);
            @memset(range, 0x55);
            ranges += 1;
            _ = progress.fetchAdd(1, .monotonic);
        }
    }
    pressure_done.store(true, .release);
    thread.join();
    std.debug.print("PASS memory ranges={d} modes=2 elapsed_ms={d} offsets=0..65536 page_counts=1,2,3,15,16,17,64,255\n", .{ ranges, elapsed(start) });
}
fn run(init: std.process.Init.Minimal) !void {
    var args = try init.args.iterateAllocator(std.heap.page_allocator);
    _ = args.next();
    const seconds = if (args.next()) |s| try std.fmt.parseInt(u32, s, 10) else 60;
    const mb = if (args.next()) |s| try std.fmt.parseInt(usize, s, 10) else 256;
    const wd = try std.Thread.spawn(.{}, watchdog, .{});
    try groups();
    timing();
    try stress(seconds);
    try memory(mb);
    done.store(true, .release);
    wd.join();
    std.debug.print("PASS runtime complete pointer_bits={d}\n", .{@bitSizeOf(usize)});
}

pub fn main(init: std.process.Init.Minimal) void {
    run(init) catch |err| {
        std.debug.print("FAIL error {s}\n", .{@errorName(err)});
        ExitProcess(1);
    };
}
