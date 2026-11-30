# Architecture decision records

Each record states one decision, the reasons for it and its consequences. Start
here for why Voyager7 is the way it is.

- [0001](0001-cosmic-text-as-text-engine.md): cosmic-text is the Text Engine on every platform.
- [0002](0002-rust-for-the-application.md): the application is written in Rust.
- [0003](0003-gpu-backends.md): D3D11 on Windows, wgpu on Linux and macOS.
- [0004](0004-no-std-on-windows.md): crates shipped on Windows are `no_std`.
- [0005](0005-allocation-policy.md): allocate at initialization and reconfiguration only.
- [0006](0006-implicit-bidi-in-the-alpha.md): reorder right-to-left text per row from the alpha.
- [0007](0007-paragraph-bidi-policy.md): direction and alignment of right-to-left text per paragraph.
- [0008](0008-alpha-selection.md): alpha selection belongs to the visible snapshot.
- [0009](0009-config-superset-of-ghostty.md): configuration is a superset of pinned Ghostty.
- [0010](0010-cli-superset-of-ghostty.md): the CLI is a one-way superset of pinned Ghostty.
- [0011](0011-windows-packaging.md): Windows packaging.
- [0012](0012-optional-modern-conpty.md): optional Microsoft ConPTY sidecar.
- [0013](0013-shell-profiles.md): shell profiles.
- [0014](0014-default-terminal.md): Voyager7 as Windows' default terminal application.
- [0015](0015-default-terminal-hook.md): the default terminal without console delegation (hook).
- [0016](0016-themes.md): themes, per-profile colours and `+list-themes`.
- [0017](0017-kitty-graphics.md): kitty graphics protocol.
- [0018](0018-explorer-context-menu.md): "Open in Voyager7" in Explorer's context menu.
- [0019](0019-windows-terminal-fragments.md): Windows Terminal JSON fragments.
- [0020](0020-per-monitor-dpi.md): per-monitor DPI awareness.
- [0021](0021-quick-terminal.md): quick terminal and global keybinds.
