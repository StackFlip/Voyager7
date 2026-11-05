#!/bin/sh
# Rust linker wrapper: zig cc targeting x86_64-windows-gnu (Zig's mingw is UCRT-only).
# Drops libgcc/winpthreads/msvcrt/synchronization flags Zig cannot satisfy and lets Zig link its default libc (UCRT).
echo "$@" >> /tmp/claude-1000/-home-sal-dev-Voyager7/6cde4e4d-976b-4457-b7ef-14fea77def15/scratchpad/rust-std-win7-spike/tools/link-args.log
set -- $(for a in "$@"; do case "$a" in -lgcc_eh) printf "%s\n" -lunwind;; -lgcc|-lgcc_s|-l:libpthread.a|-lwindows|-lmsvcrt|-lsynchronization|-nodefaultlibs|-fno-use-linker-plugin) ;; *) printf '%s\n' "$a";; esac; done)
exec /nix/store/5mdxh0yjxggcpwykxpvx8fyaf3aj77mq-zig-0.17.0/bin/zig cc -target x86_64-windows-gnu "$@"
