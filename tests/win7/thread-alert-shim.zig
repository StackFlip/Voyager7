// Test-runner support only. Zig 0.17 Io.Threaded requires Win8 thread alerts.
// An auto-reset event per TID preserves an unpark that arrives before park.
// Slots/handles live until process exit, avoiding any thread-exit lifetime race.
// This does NOT replace or intercept the RtlWaitOnAddress code under test.
const TestAlert = struct {
    extern "kernel32" fn GetCurrentThreadId() callconv(.winapi) DWORD;
    extern "kernel32" fn CreateEventW(?*anyopaque, BOOL, BOOL, ?[*:0]const u16) callconv(.winapi) ?HANDLE;
    extern "kernel32" fn SetEvent(HANDLE) callconv(.winapi) BOOL;
    const Entry = struct { tid: DWORD = 0, event: ?HANDLE = null };
    var lock: SRWLOCK = .{};
    var entries: [32768]Entry = @splat(.{});
    fn event(tid: DWORD) HANDLE {
        RtlAcquireSRWLockExclusive(&lock);
        defer RtlReleaseSRWLockExclusive(&lock);
        for (&entries) |*e| {
            if (e.tid == tid) return e.event.?;
            if (e.tid != 0) continue;
            e.event = CreateEventW(null, .FALSE, .FALSE, null) orelse @panic("test alert event allocation failed");
            e.tid = tid;
            return e.event.?;
        }
        @panic("test alert slot capacity exceeded");
    }
};
pub fn NtWaitForAlertByThreadId(_: ?*const anyopaque, timeout: ?*const LARGE_INTEGER) NTSTATUS {
    const status = NtWaitForSingleObject(TestAlert.event(TestAlert.GetCurrentThreadId()), .FALSE, timeout);
    return if (status == .SUCCESS) .ALERTED else status;
}
pub fn NtAlertThreadByThreadId(tid: DWORD) NTSTATUS {
    return if (TestAlert.SetEvent(TestAlert.event(tid)).toBool()) .SUCCESS else .UNSUCCESSFUL;
}

// The suite's full I/O backend also requests a precise realtime clock and a
// best-effort prefetch hint. Win7 supplies a coarser FILETIME clock. Prefetch
// can safely be ignored; no memory reset/discard operations are intercepted.
extern "kernel32" fn GetSystemTimeAsFileTime(*LARGE_INTEGER) callconv(.winapi) void;
pub fn RtlGetSystemTimePrecise() LARGE_INTEGER {
    var now: LARGE_INTEGER = undefined;
    GetSystemTimeAsFileTime(&now);
    return now;
}
pub fn NtSetInformationVirtualMemory(_: HANDLE, kind: VIRTUAL_MEMORY.INFORMATION_CLASS, _: SIZE_T, _: [*]const MEMORY_RANGE_ENTRY, _: *anyopaque, _: DWORD) NTSTATUS {
    return if (kind == .Prefetch) .SUCCESS else .NOT_IMPLEMENTED;
}
