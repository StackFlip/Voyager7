const std = @import("std");
pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const dll = b.option(bool, "dll", "Link the shared library instead") orelse false;
    const dep = b.dependency("ghostty", .{ .target = target, .optimize = optimize });
    const mod = b.createModule(.{ .target = target, .optimize = optimize, .link_libc = true });
    mod.addCSourceFiles(.{ .files = &.{"vt_harness.c"}, .flags = &.{ "-std=c11", "-Wall", "-Wextra", "-Werror" } });
    if (!dll) mod.addCMacro("GHOSTTY_STATIC", "");
    mod.linkLibrary(dep.artifact(if (dll) "ghostty-vt" else "ghostty-vt-static"));
    const exe = b.addExecutable(.{ .name = "vt_harness", .root_module = mod });
    b.installArtifact(exe);
    if (dll) b.installArtifact(dep.artifact("ghostty-vt"));
}
