const std = @import("std");
pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const dll = b.option(bool, "dll", "Link the shared library instead") orelse false;
    const dep = b.dependency("ghostty", .{ .target = target, .optimize = optimize });
    const windows = target.result.os.tag == .windows;
    const mod = b.createModule(.{ .target = target, .optimize = optimize, .link_libc = !windows });
    mod.addCSourceFiles(.{ .files = &.{"vt_harness.c"}, .flags = &.{ "-std=c11", "-Wall", "-Wextra", "-Werror" } });
    if (windows) {
        // Use MinGW declarations with the in-box CRT, without linking Zig's UCRT.
        mod.addSystemIncludePath(std.Build.LazyPath.zig_lib.path(b, "libc/include/any-windows-any"));
        mod.addSystemIncludePath(std.Build.LazyPath.zig_lib.path(b, "libc/include/x86_64-windows-any"));
        mod.addSystemIncludePath(std.Build.LazyPath.zig_lib.path(b, "libc/include/generic-mingw"));
        mod.addSystemIncludePath(std.Build.LazyPath.zig_lib.path(b, "libc/include/x86_64-windows-gnu"));
        mod.addCMacro("__MSVCRT_VERSION__", "0x700");
        mod.addCMacro("__USE_MINGW_ANSI_STDIO", "0");
        mod.addCMacro("snprintf", "_snprintf");
        mod.addCMacro("strtoull", "_strtoui64");
        mod.addCSourceFile(.{ .file = b.path("msvcrt_start.c"), .flags = &.{} });
        const imports = b.addSystemCommand(&.{ "llvm-dlltool", "-m", "i386:x86-64", "-d" });
        imports.addFileArg(b.path("msvcrt.def"));
        imports.addArg("-l");
        mod.addObjectFile(imports.addOutputFileArg("msvcrt.lib"));
    }
    if (!dll) mod.addCMacro("GHOSTTY_STATIC", "");
    mod.linkLibrary(dep.artifact(if (dll) "ghostty-vt" else "ghostty-vt-static"));
    const exe = b.addExecutable(.{ .name = "vt_harness", .root_module = mod });
    if (windows) exe.entry = .{ .symbol_name = "mainCRTStartup" };
    b.installArtifact(exe);
    if (dll) b.installArtifact(dep.artifact("ghostty-vt"));
}
