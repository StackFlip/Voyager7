//! Print the pinned Ghostty terminfo for scripts/gen-ghostty-cli.py: its
//! content-derived version on the first line, then the source `tic` compiles.
//! Run with `zig run --dep terminfo -Mroot=<this> -Mterminfo=<ghostty.zig>`.
const std = @import("std");
const terminfo = @import("terminfo");

pub fn main(init: std.process.Init) !void {
    var buffer: [4096]u8 = undefined;
    var stdout = std.Io.File.stdout().writer(init.io, &buffer);
    try stdout.interface.print("{s}\n", .{terminfo.version});
    try terminfo.ghostty.encode(&stdout.interface);
    try stdout.interface.flush();
}
