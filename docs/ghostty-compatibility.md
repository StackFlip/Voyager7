# Ghostty compatibility on Windows

Voyager7's configuration and CLI are a one-way superset of pinned Ghostty (`c7f68a7`, [ADR 0009](adr/0009-config-superset-of-ghostty.md), [ADR 0010](adr/0010-cli-superset-of-ghostty.md)). This document records the exact status of every Ghostty configuration key, keybind action and CLI `+action` as of Voyager7 1.0.0, verified from the implementation code paths rather than from allowlists alone.

Status definitions:

- **works**: parsed and applied to runtime behaviour on Windows (with any Windows-specific notes listed).
- **partial**: parsed and applied in part, with the missing behaviour stated explicitly.
- **not on Windows**: specific to macOS, Linux, GTK, Wayland, X11 or FreeType. Three quick-terminal keys (`gtk-quick-terminal-layer`, `gtk-quick-terminal-namespace`, `quick-terminal-space-behavior`) are validated and ignored silently; the remaining platform-specific keys are accepted with a `not supported yet` warning rather than failing startup.
- **not yet**: applies to Windows, accepted on load with a `not supported yet` diagnostic (config keys) or rejected as an unsupported action (keybind actions).

## Summary

| Surface | Total | Works | Partial | Not on Windows | Not yet | Windows coverage (works + partial / applicable) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Config keys | 219 | 101 | 10 | 48 | 60 | 111/171 (64.9%) |
| Keybind actions | 88 | 68 | 1 | 5 | 14 | 69/83 (83.1%) |
| CLI `+actions` | 19 | 15 | 4 | 0 | 0 | 19/19 (100.0%) |

All `works` and `partial` config keys that apply in the main configuration file (110 Ghostty keys, including `config-file`, plus the 3 validated quick-terminal platform keys) are classified against a single shared list in `v7_core::config::implemented_keys` used by both GUI startup and `+validate-config`/`+show-config`, and verified by `implemented_ghostty_keys_never_produce_false_warnings` in `crates/v7-core/tests/config.rs`. Voyager7's own `v7-*` configuration extensions and `v7_*` keybind actions are documented in [ADR 0009](adr/0009-config-superset-of-ghostty.md) and `+explain-config`.

## Goal: 100% compatibility on Windows

Voyager7's target is 100% compatibility with every Ghostty feature that applies on Windows: closing the 60 `not yet` config keys, the 14 `not yet` keybind actions (13 excluding `crash`, which is deliberately omitted in release builds per ADR 0010), and the remaining `partial` gaps. Below are the `not yet` items grouped and roughly ordered by user impact.

### 1. Font family variants, bold/faint styling and contrast

- `font-family-bold`, `font-family-italic`, `font-family-bold-italic`: separate font faces per style (also unlocks named faces in `font-style-bold`, `font-style-italic` and `font-style-bold-italic`).
- `bold-color`, `bold-is-bright`: custom bold text colour and classic bold-as-bright palette mapping.
- `minimum-contrast`: automatic foreground contrast adjustment against the background.
- `faint-opacity`: configurable dimming factor for SGR faint text.
- `font-synthetic-style`: control synthetic bold and italic fallback when faces are absent.
- `font-codepoint-map`: explicit font fallback mapping for Unicode codepoint ranges (such as Nerd Font or CJK ranges).
- `font-shaping-break`: control where ligature/shaping runs break (for example at the cursor).

### 2. Window startup state, working directory and command lifecycle

- `maximize`, `fullscreen`: start new windows maximized or fullscreen (runtime `toggle_maximize` and `toggle_fullscreen` already work).
- `wait-after-command`, `abnormal-command-exit-runtime`: keep failed or exited commands readable instead of closing immediately.
- `input`: send initial bytes or file contents to a surface's PTY on startup.
- `initial-window`, `quit-after-last-window-closed-delay`: background/resident startup and delayed shutdown.
- `config-default-files`: CLI flag to skip default `%APPDATA%\Voyager7\config` loading.
- (Partial gap to close alongside these: `working-directory` in the main config file, currently supported on CLI and in profile files.)

### 3. Font, cell and cursor metric adjustments

- `adjust-cell-width`, `adjust-cell-height`, `adjust-font-baseline`: fine-tune grid density and vertical alignment.
- `adjust-underline-position`, `adjust-underline-thickness`, `adjust-strikethrough-position`, `adjust-strikethrough-thickness`, `adjust-overline-position`, `adjust-overline-thickness`: text decoration geometry.
- `adjust-box-thickness`, `adjust-cursor-height`, `adjust-cursor-thickness`, `adjust-icon-height`: box drawing, cursor and Nerd Font icon metrics.

### 4. Advanced keybindings, key tables, sequences and remapping

- `key-remap`: remap modifier keys inside the terminal.
- `activate_key_table`, `activate_key_table_once`, `deactivate_key_table`, `deactivate_all_key_tables`: modal key tables (tmux-style leader modes).
- `end_key_sequence`: multi-key binding sequences (`a>b`).
- `cursor_key`: DECCKM-aware keybind payloads.
- (Partial gap in `keybind`: `all:`, `unconsumed:` and `local:` prefixes.)

### 5. Background images, custom shaders and colour pipeline

- `background-image`, `background-image-opacity`, `background-image-position`, `background-image-fit`, `background-image-repeat`: terminal background images.
- `custom-shader`, `custom-shader-animation`: post-processing custom shaders.
- `alpha-blending`: selectable linear vs native blending colour space.
- `palette-generate`, `palette-harmonious`: auto-generate extended 256-colour palette from the base 16.
- `window-title-font-family`: custom font for window and tab strip titles.

### 6. Mouse, links, command palette and notifications

- `link`: custom regex-to-URL link matchers.
- `middle-click-action`: middle-click paste (`clipboard-paste`) or `ignore`.
- `cursor-click-to-move`: click inside a shell prompt to reposition the cursor.
- `command-palette-entry`: user-defined custom Command Palette actions.
- `desktop-notifications`: toggle for application-triggered OSC 9 / OSC 777 desktop notifications.
- `drag-handle`: split drag handles for mouse rearrangement.
- `clipboard-codepoint-map`: remap codepoints on copy.

### 7. Additional window and surface actions

- `toggle_readonly`: lock a surface against accidental keyboard input.
- `toggle_window_decorations`: toggle borderless mode at runtime.
- `toggle_background_opacity`: toggle between configured translucent `background-opacity` and opaque.
- `reset_window_size`: return a resized window to its initial `window-width` and `window-height`.
- `toggle_visibility`: hide or show all Voyager7 windows together.
- `redo`: redo undone tab/window closes (alongside extending `undo` to closed splits).
- `toggle_tab_overview`: grid overview of open tabs.

### 8. VT protocol switches, memory, localisation and compatibility aliases

- `osc-color-report-format`, `vt-window-resize-allowed`, `vt-kam-allowed`, `enquiry-response`, `grapheme-width-method`: remaining VT protocol options.
- `scrollback-compression`: compress idle scrollback pages in memory.
- `language`: UI localisation override.
- `background-blur-radius`, `cursor-invert-fg-bg`, `selection-invert-fg-bg`: deprecated Ghostty compatibility aliases (easy wins once mapped to existing keys).
- `crash`: deliberately omitted in release builds per [ADR 0010](adr/0010-cli-superset-of-ghostty.md) (tested via the `crash-test` Cargo feature instead).

## Configuration keys

All 219 keys from `crates/v7-core/src/ghostty_keys.rs` (generated from pinned Ghostty `vendor/ghostty/src/config/Config.zig`, commit `c7f68a7`).

| Key | Status | Notes |
| --- | --- | --- |
| `abnormal-command-exit-runtime` | not yet | Fast-exit error banner threshold. |
| `adjust-box-thickness` | not yet | Box-drawing stroke thickness adjustment. |
| `adjust-cell-height` | not yet | Cell height pixel or percentage adjustment. |
| `adjust-cell-width` | not yet | Cell width pixel or percentage adjustment. |
| `adjust-cursor-height` | not yet | Cursor height pixel or percentage adjustment. |
| `adjust-cursor-thickness` | not yet | Bar and hollow cursor thickness adjustment. |
| `adjust-font-baseline` | not yet | Baseline vertical offset adjustment. |
| `adjust-icon-height` | not yet | Nerd Font icon height adjustment. |
| `adjust-overline-position` | not yet | Overline vertical offset adjustment. |
| `adjust-overline-thickness` | not yet | Overline thickness adjustment. |
| `adjust-strikethrough-position` | not yet | Strikethrough vertical offset adjustment. |
| `adjust-strikethrough-thickness` | not yet | Strikethrough thickness adjustment. |
| `adjust-underline-position` | not yet | Underline vertical offset adjustment. |
| `adjust-underline-thickness` | not yet | Underline thickness adjustment. |
| `adw-toolbar-style` | not on Windows | Deprecated libadwaita alias for `gtk-toolbar-style` (Linux/GTK only). |
| `alpha-blending` | not yet | Linear vs native alpha blending colour space. |
| `app-notifications` | works | In-app toasts for `clipboard-copy` and `config-reload`; packed-struct syntax (`v7_core::notifications`, `crates/v7-core/tests/notifications.rs`). |
| `async-backend` | not on Windows | Linux `epoll` vs `io_uring` selector (Linux only). |
| `auto-update` | not on Windows | macOS Sparkle auto-updater; Voyager7 ships no network or updater code (ADR 0010). |
| `auto-update-channel` | not on Windows | macOS Sparkle auto-update release channel. |
| `background` | works | Hex, X11 names, `rgb:` and `rgbi:` applied to libghostty-vt default option and renderer (`v7_core::colors`, `crates/v7-core/tests/colors.rs`). |
| `background-blur` | works | Enables DWM blur-behind (Win10+ accent policy, Win7 Aero glass; opaque without composition). Numeric radius is accepted and enables blur; Win32 accent/Aero blur is on or off (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `background-blur-radius` | not yet | Deprecated Ghostty 1.1 compatibility alias for `background-blur`. |
| `background-image` | not yet | Terminal background image path (PNG/JPEG). |
| `background-image-fit` | not yet | Background image scaling mode (`contain`, `cover`, `stretch`, `none`). |
| `background-image-opacity` | not yet | Background image opacity multiplier. |
| `background-image-position` | not yet | Background image anchor position. |
| `background-image-repeat` | not yet | Background image tiling. |
| `background-opacity` | works | Composes client alpha over DWM frame; stays opaque without desktop composition (`v7_core::window_config`, `crates/v7-core/tests/window_config.rs`). |
| `background-opacity-cells` | works | Applies `background-opacity` to cells with explicit background colours too (`crates/voyager7/src/render.rs`). |
| `bell-audio-path` | works | Plays WAV, MP3 or WMA via MCI DirectShow when `bell-features` includes `audio`; resolves `?`, `~/` and config-relative paths (`v7_core::command_finish`, `crates/v7-core/tests/command_finish.rs`). |
| `bell-audio-volume` | works | Clamped to `0.0..=1.0` and passed to MCI `setaudio volume` (`v7_core::command_finish`, `crates/v7-core/tests/command_finish.rs`). |
| `bell-features` | partial | `system`, `audio`, `attention` and `title` work (`crates/voyager7/src/tabs.rs`). Missing: `border` is parsed and accepted but does not draw a border yet. |
| `bold-color` | not yet | Custom colour or `bright` policy for bold text. |
| `bold-is-bright` | not yet | Deprecated Ghostty 1.2 compatibility alias for `bold-color = bright`. |
| `class` | works | Names the single-instance named pipe, session directory and Jump List (`crates/voyager7/src/instances.rs`, `crates/voyager7/src/app.rs`). |
| `click-repeat-interval` | works | Milliseconds for double/triple click; `0` uses Windows' `GetDoubleClickTime` (`v7_core::terminal_options`, `crates/voyager7/src/mouse.rs`). |
| `clipboard-codepoint-map` | not yet | Codepoint remapping when copying text to the clipboard. |
| `clipboard-paste-bracketed-safe` | works | Skips unsafe-paste confirmation when bracketed paste mode is active (`v7_core::interaction`, `crates/v7-core/tests/interaction.rs`). |
| `clipboard-paste-protection` | works | Shows a confirmation dialog for pastes containing newlines or `ESC[201~` (`v7_core::interaction`, `crates/v7-core/tests/interaction.rs`). |
| `clipboard-read` | works | `allow`, `deny` or `ask` (default) for OSC 52 and OSC 5522 `text/plain` reads (`v7_core::interaction`, `crates/voyager7/src/clipboard.rs`). |
| `clipboard-trim-trailing-spaces` | works | Trims trailing whitespace per line on copy (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `clipboard-write` | works | `allow` (default), `deny` or `ask` for OSC 52 and OSC 5522 `text/plain` writes (`v7_core::interaction`, `crates/voyager7/src/clipboard.rs`). |
| `clipboard-write-limit-bytes` | works | Sets libghostty-vt's OSC 5522 write limit (`unlimited` accepted); OSC 52 uses its own escape limit (`v7_vt::clipboard`, `crates/voyager7/src/render.rs`). |
| `command` | works | Command line for new surfaces; supports `direct:` and `shell:` prefixes (`v7_core::profiles`, `crates/voyager7/src/profiles.rs`). |
| `command-palette-entry` | not yet | User-defined custom entries in the Command Palette. |
| `config-default-files` | not yet | CLI flag to skip loading default `%APPDATA%\Voyager7\config` files. |
| `config-file` | works | Deferred include loading in insertion order with `?` optional prefix, `~/` home expansion, relative paths, cycle detection and empty reset (`v7_core::config`, `crates/v7-core/tests/config.rs`). |
| `confirm-close-surface` | works | `true`, `false` and `always`; checks OSC 133 prompt state and Windows process tree; skipped on Windows session end (`v7_core::confirm_close`, `crates/voyager7/src/closing.rs`). |
| `copy-on-select` | works | `clipboard`, `both`, `true`, `false`, `none` and `primary` accepted. Windows has no primary selection, so `primary` is a no-op and `true` copies to the system clipboard without a toast (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `cursor-click-to-move` | not yet | Click within a shell prompt to move the cursor with arrow keys. |
| `cursor-color` | works | Hex, X11 names, `cell-foreground` or `cell-background`; OSC 12 overrides (`v7_core::colors`, `crates/v7-core/tests/colors.rs`). |
| `cursor-invert-fg-bg` | not yet | Deprecated Ghostty 1.2 compatibility alias for `cursor-color = cell-foreground` and `cursor-text = cell-background`. |
| `cursor-opacity` | works | Clamped to `0.0..=1.0` and blended with the underlying cell (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `cursor-style` | works | `block`, `bar`, `underline` and `block_hollow`; also settable per profile (`v7_core::cursor_config`, `crates/voyager7/src/render.rs`). |
| `cursor-style-blink` | partial | Sets the default cursor blink state (`true`, `false`, empty). Missing: unlike Ghostty, setting `true` or `false` does not block applications from toggling blink with DEC mode 12 (`crates/voyager7/src/render.rs`). |
| `cursor-text` | works | Hex, X11 names, `cell-foreground` or `cell-background` (`v7_core::colors`, `crates/v7-core/tests/colors.rs`). |
| `custom-shader` | not yet | Post-processing custom shaders (Shadertoy-style GLSL/HLSL). |
| `custom-shader-animation` | not yet | Continuous animation control for custom shaders. |
| `desktop-notifications` | not yet | Toggle for application-triggered desktop notifications (OSC 9 / OSC 777). |
| `drag-handle` | not yet | Split drag-handle visibility (`auto`, `always`, `never`). |
| `enquiry-response` | not yet | String sent in reply to ASCII `ENQ` (`0x05`). |
| `env` | works | Repeatable `KEY=VALUE`, `KEY=` removal and empty reset; case-insensitive variable names on Windows; also settable per profile (`v7_core::env`, `crates/voyager7/src/render.rs`). |
| `faint-opacity` | not yet | Opacity factor for SGR faint/dim text. |
| `focus-follows-mouse` | works | Moves split focus to the pane under the pointer within the focused window (`v7_core::splits`, `crates/voyager7/src/tab_splits.rs`). |
| `font-codepoint-map` | not yet | Map Unicode codepoint ranges to specific font families. |
| `font-family` | works | Repeatable primary family list (empty resets to Cascadia Mono then Consolas); also settable per profile (`v7_core::font_config`, `crates/voyager7/src/fonts.rs`). |
| `font-family-bold` | not yet | Separate font family for bold text. |
| `font-family-bold-italic` | not yet | Separate font family for bold-italic text. |
| `font-family-italic` | not yet | Separate font family for italic text. |
| `font-feature` | works | Repeatable OpenType feature tags (`+liga`, `-calt`, `ss01=1`, etc.); also settable per profile (`v7_core::font_config`, `crates/voyager7/src/fonts.rs`). |
| `font-shaping-break` | not yet | Controls where text shaping runs break (for example `cursor`). |
| `font-size` | works | Size in points (`1.0..=128.0`, default `12`); live reload preserves manually zoomed surfaces (`v7_core::font_config`, `v7_core::font_size`). |
| `font-style` | works | `default`, `false`, or a named style (such as `Medium`) selecting the regular face within the configured family (`v7_core::font_config`, `crates/voyager7/src/fonts.rs`). |
| `font-style-bold` | partial | `false` draws bold text in the regular style (`crates/voyager7/src/fonts.rs`). Missing: a named style face is accepted but ignored because Voyager7 renders bold from the regular face. |
| `font-style-bold-italic` | partial | `false` draws bold-italic text in the regular style (`crates/voyager7/src/fonts.rs`). Missing: a named style face is accepted but ignored. |
| `font-style-italic` | partial | `false` draws italic text in the regular style (`crates/voyager7/src/fonts.rs`). Missing: a named style face is accepted but ignored. |
| `font-synthetic-style` | not yet | Controls synthetic bold and italic when real faces are absent. |
| `font-thicken` | not on Windows | macOS CoreText stroke thickening (macOS only in Ghostty). |
| `font-thicken-strength` | not on Windows | macOS CoreText stroke thickening strength (macOS only in Ghostty). |
| `font-variation` | works | Repeatable `axis=value` for variable fonts on the regular style; also per profile (`v7_core::font_config`, `crates/v7-text/src/variation.rs`). |
| `font-variation-bold` | works | Repeatable `axis=value` for variable fonts on bold text (`v7_core::font_config`, `crates/v7-text/src/variation.rs`). |
| `font-variation-bold-italic` | works | Repeatable `axis=value` for variable fonts on bold-italic text (`v7_core::font_config`, `crates/v7-text/src/variation.rs`). |
| `font-variation-italic` | works | Repeatable `axis=value` for variable fonts on italic text (`v7_core::font_config`, `crates/v7-text/src/variation.rs`). |
| `foreground` | works | Hex, X11 names, `rgb:` and `rgbi:` applied to libghostty-vt default option and renderer (`v7_core::colors`, `crates/v7-core/tests/colors.rs`). |
| `freetype-load-flags` | not on Windows | FreeType rasterizer flags (Linux/FreeType only; Voyager7 uses swash and `v7-nostalgia`). |
| `fullscreen` | not yet | Start new windows in fullscreen (`toggle_fullscreen` action works, startup key does not). |
| `grapheme-width-method` | not yet | Unicode vs legacy grapheme cell width calculation. |
| `gtk-custom-css` | not on Windows | GTK stylesheet loading (Linux/GTK only). |
| `gtk-horizontal-tab-scroll` | not on Windows | GTK tab bar touchpad scrolling (Linux/GTK only). |
| `gtk-opengl-debug` | not on Windows | GTK OpenGL debug logging (Linux/GTK only; Voyager7 uses D3D11). |
| `gtk-quick-terminal-layer` | not on Windows | Wayland layer-shell layer for quick terminal; validated and silently ignored on Windows (`v7_core::quick_terminal`). |
| `gtk-quick-terminal-namespace` | not on Windows | Wayland layer-shell namespace for quick terminal; validated and silently ignored on Windows (`v7_core::quick_terminal`). |
| `gtk-single-instance` | not on Windows | GTK D-Bus single-instance mode (Linux/GTK only; Voyager7 uses named-pipe IPC per `class`). |
| `gtk-tabs-inverted` | not on Windows | GTK tab close button side (Linux/GTK only). |
| `gtk-tabs-location` | not on Windows | GTK tab bar placement (Linux/GTK only). |
| `gtk-titlebar` | not on Windows | GTK header bar visibility (Linux/GTK only). |
| `gtk-titlebar-hide-when-maximized` | not on Windows | GTK header bar hide on maximize (Linux/GTK only). |
| `gtk-titlebar-style` | not on Windows | GTK header bar style (Linux/GTK only). |
| `gtk-toolbar-style` | not on Windows | libadwaita toolbar style (Linux/GTK only). |
| `gtk-wide-tabs` | not on Windows | GTK wide tabs layout (Linux/GTK only). |
| `image-storage-limit` | works | Kitty graphics byte limit per screen (`0` disables kitty images) (`crates/voyager7/src/render.rs`). |
| `initial-command` | works | Command run in the first surface on startup, overriding the default profile when no CLI command is given (`v7_core::profiles`, `crates/voyager7/src/app.rs`). |
| `initial-window` | not yet | Start resident without opening an initial window. |
| `input` | not yet | Initial raw or file-backed bytes written to a surface's PTY on startup. |
| `key-remap` | not yet | Modifier key remapping inside the terminal. |
| `keybind` | partial | Triggers, modifiers, `clear`, empty reset, `unbind`, `performable:`, `global:` and 69 Ghostty actions work (`v7_core::bindings`). Missing: `all:`, `unconsumed:` and `local:` prefixes, multi-key sequences (`a>b`), key tables (`table/a=action`), and 19 Ghostty actions. |
| `language` | not yet | Override Voyager7 UI language. |
| `link` | not yet | Custom regex-to-URL link matchers. |
| `link-osc8` | works | Enables or disables Ctrl+hover and Ctrl+click on OSC 8 hyperlinks (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `link-previews` | works | `true`, `false` and `osc8`; shows the hovered link target at the bottom of the terminal (`v7_core::link`, `crates/voyager7/src/render.rs`). |
| `link-url` | works | Enables Ctrl+hover and Ctrl+click on URLs and Windows file paths (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `linux-cgroup` | not on Windows | Linux systemd cgroup scoping (Linux only). |
| `linux-cgroup-hard-fail` | not on Windows | Linux systemd cgroup failure policy (Linux only). |
| `linux-cgroup-memory-limit` | not on Windows | Linux systemd cgroup memory limit (Linux only). |
| `linux-cgroup-processes-limit` | not on Windows | Linux systemd cgroup process limit (Linux only). |
| `macos-applescript` | not on Windows | macOS AppleScript dictionary (macOS only). |
| `macos-auto-secure-input` | not on Windows | macOS Secure Input automation (macOS only). |
| `macos-custom-icon` | not on Windows | macOS custom app bundle icon (macOS only). |
| `macos-dock-drop-behavior` | not on Windows | macOS Dock drag-and-drop behaviour (macOS only). |
| `macos-hidden` | not on Windows | macOS Dock and app switcher hiding (macOS only). |
| `macos-icon` | not on Windows | macOS app icon preset (macOS only). |
| `macos-icon-frame` | not on Windows | macOS app icon frame material (macOS only). |
| `macos-icon-ghost-color` | not on Windows | macOS app icon ghost tint (macOS only). |
| `macos-icon-screen-color` | not on Windows | macOS app icon screen tint (macOS only). |
| `macos-non-native-fullscreen` | not on Windows | macOS Spaces vs non-native fullscreen (macOS only). |
| `macos-option-as-alt` | not on Windows | macOS Option key mapping (macOS only). |
| `macos-secure-input-indication` | not on Windows | macOS Secure Input indicator (macOS only). |
| `macos-shortcuts` | not on Windows | macOS Shortcuts integration (macOS only). |
| `macos-titlebar-proxy-icon` | not on Windows | macOS titlebar proxy icon (macOS only). |
| `macos-titlebar-style` | not on Windows | macOS titlebar style (macOS only). |
| `macos-window-buttons` | not on Windows | macOS traffic-light window buttons (macOS only). |
| `macos-window-shadow` | not on Windows | macOS window shadow toggle (macOS only). |
| `maximize` | not yet | Start new windows maximized (`toggle_maximize` action works, startup key does not). |
| `middle-click-action` | not yet | Action on middle click (`clipboard-paste`, `ignore`; `primary-paste` is Linux-only). |
| `minimum-contrast` | not yet | Minimum WCAG contrast ratio enforced between foreground and background. |
| `mouse-hide-while-typing` | works | Hides the pointer when typing into the terminal (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `mouse-reporting` | works | Enables or disables forwarding mouse events to applications requesting mouse tracking (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `mouse-scroll-multiplier` | works | `discrete:N`, `precision:N`, or single factor (`0.01..=10000`) (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `mouse-shift-capture` | works | `false`, `true`, `always` and `never` (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `notify-on-command-finish` | works | `never`, `unfocused` and `always`, driven by OSC 133 command marks (`v7_core::command_finish`, `crates/voyager7/src/tabs.rs`). |
| `notify-on-command-finish-action` | works | Packed struct (`bell`, `notify`, `no-*`, `true`, `false`); Windows notifications use notification-area balloons on Win7 and Action Center toasts on Win10+ (`v7_core::command_finish`, `crates/voyager7/src/tabs.rs`). |
| `notify-on-command-finish-after` | works | Ghostty duration syntax (default `5s`) (`v7_core::command_finish`, `crates/v7-core/tests/command_finish.rs`). |
| `osc-color-report-format` | not yet | 8-bit vs 16-bit vs `none` reply format for OSC 10/11/12 colour queries. |
| `palette` | works | Repeatable `N=COLOR` (`0..=255`, decimal/`0x`/`0o`/`0b`), empty resets to Ghostty defaults (`v7_core::colors`, `crates/v7-core/tests/colors.rs`). |
| `palette-generate` | not yet | Generate extended 256-colour palette (16 to 255) from base 16 colours. |
| `palette-harmonious` | not yet | Invert generated 256-colour palette order. |
| `progress-style` | works | Enables or disables the OSC 9;4 progress bar, tab marks and taskbar progress (`v7_core::notifications`, `crates/voyager7/src/tabs.rs`). |
| `quick-terminal-animation-duration` | works | Slide duration in seconds (clamped to `5s`, `0` shows immediately; skipped when Windows disables animations) (`v7_core::quick_terminal`, `crates/v7-platform-windows/src/quick.rs`). |
| `quick-terminal-autohide` | works | Hides the quick terminal when focus moves to another window (`v7_core::quick_terminal`, `crates/v7-platform-windows/src/quick.rs`). |
| `quick-terminal-keyboard-interactivity` | works | `none` (`WS_EX_NOACTIVATE`), `on-demand` and `exclusive` (behaves as `on-demand` on Windows) (`v7_core::quick_terminal`, `crates/v7-platform-windows/src/quick.rs`). |
| `quick-terminal-position` | works | `top`, `bottom`, `left`, `right` and `center` (`v7_core::quick_terminal`, `crates/v7-core/tests/quick_terminal.rs`). |
| `quick-terminal-screen` | works | `main`, `mouse` and `macos-menu-bar` (uses primary monitor on Windows) (`v7_core::quick_terminal`, `crates/v7-platform-windows/src/quick.rs`). |
| `quick-terminal-size` | works | Primary and optional secondary size in `N%` or `Npx` (scaled by monitor DPI) (`v7_core::quick_terminal`, `crates/v7-core/tests/quick_terminal.rs`). |
| `quick-terminal-space-behavior` | not on Windows | macOS Spaces behaviour for quick terminal; validated and silently ignored on Windows (`v7_core::quick_terminal`). |
| `quit-after-last-window-closed` | works | `true` (default) exits when the last window closes; `false` keeps the process resident for IPC and global hotkeys (`crates/voyager7/src/tabs.rs`). |
| `quit-after-last-window-closed-delay` | not yet | Delay before quitting after the last window closes. |
| `resize-overlay` | works | `after-first` (default), `always` and `never` (`v7_core::resize_overlay`, `crates/v7-core/tests/resize_overlay.rs`). |
| `resize-overlay-duration` | works | Ghostty duration syntax (default `750ms`) (`v7_core::resize_overlay`, `crates/v7-core/tests/resize_overlay.rs`). |
| `resize-overlay-position` | works | All 7 positions (`center`, `top-left`, `top-center`, `top-right`, `bottom-left`, `bottom-center`, `bottom-right`) (`v7_core::resize_overlay`). |
| `right-click-action` | works | `context-menu` (default), `copy`, `paste`, `copy-or-paste` and `ignore` (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `scroll-to-bottom` | works | Packed struct (`keystroke`, `output`, `no-*`, `true`, `false`) (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `scrollback-compression` | not yet | Compress idle scrollback pages in memory. |
| `scrollback-limit` | works | Compatibility alias for `scrollback-limit-bytes` (`v7_core::scrollback`, `crates/voyager7/src/render.rs`). |
| `scrollback-limit-bytes` | works | Byte limit per surface (default `50000000`, `unlimited` accepted) applied via libghostty-vt (`v7_core::scrollback`, `crates/voyager7/src/render.rs`). |
| `scrollback-limit-lines` | works | Line limit per surface (default `unlimited`) applied via libghostty-vt (`v7_core::scrollback`, `crates/voyager7/src/render.rs`). |
| `scrollbar` | works | `system` (default overlay scrollbar with marks) and `never` (`v7_core::scrollbar`, `crates/voyager7/src/scrollbar.rs`). |
| `search-background` | works | Highlight background for search matches; accepts colours and `cell-foreground`/`cell-background` (`v7_core::colors`). |
| `search-foreground` | works | Highlight foreground for search matches (`v7_core::colors`). |
| `search-selected-background` | works | Highlight background for the active search match (`v7_core::colors`). |
| `search-selected-foreground` | works | Highlight foreground for the active search match (`v7_core::colors`). |
| `selection-background` | works | Selection highlight background; accepts colours and `cell-foreground`/`cell-background` (`v7_core::colors`). |
| `selection-clear-on-copy` | works | Clears the selection after copying (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `selection-clear-on-typing` | works | Clears the selection on typed input or IME composition (`v7_core::interaction`, `crates/voyager7/src/render.rs`). |
| `selection-foreground` | works | Selection highlight foreground; accepts colours and `cell-foreground`/`cell-background` (`v7_core::colors`). |
| `selection-invert-fg-bg` | not yet | Deprecated Ghostty 1.2 compatibility alias for `selection-foreground = cell-background` and `selection-background = cell-foreground`. |
| `selection-word-chars` | works | Custom word-boundary characters with Ghostty escape syntax (`v7_core::interaction`, `crates/voyager7/src/mouse.rs`). |
| `shell-integration` | partial | `detect`, `none`, `cmd`, `powershell` and `pwsh` work (`v7_core::shell_integration`). Missing: Unix shells (`bash`, `zsh`, `fish`, `elvish`, `nushell`) are accepted without warning but do not inject hooks. |
| `shell-integration-features` | partial | `title`, `ssh-env` and `ssh-terminfo` (PowerShell only) work (`v7_core::shell_integration`). Missing: `cursor`, `path` and Unix-only `sudo` are accepted without effect. |
| `split-divider-color` | works | Custom split divider colour; unset mixes 20% foreground into background for visibility on Windows (`v7_core::splits`, `crates/voyager7/src/splits.rs`). |
| `split-inherit-working-directory` | works | New splits inherit the focused split's working directory (`v7_core::splits`, `crates/voyager7/src/tab_splits.rs`). |
| `split-preserve-zoom` | works | `navigation`, `no-navigation`, `true` and `false` (`v7_core::splits`, `crates/voyager7/src/tab_splits.rs`). |
| `tab-inherit-working-directory` | works | New tabs inherit the focused surface's working directory (`crates/voyager7/src/tabs.rs`). |
| `term` | works | Sets `TERM` for spawned shells when configured; unset by default on Windows because `xterm-ghostty` has no native Windows terminfo (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `theme` | works | Built-in Ghostty + Windows Terminal themes, `%APPDATA%\Voyager7\themes`, absolute paths, and `light:NAME,dark:NAME` switching with Windows app mode (`v7_core::themes`, `crates/voyager7/src/settings.rs`). |
| `title` | works | Fixed window and tab title overriding program OSC title changes; also settable per profile (`crates/voyager7/src/tabs.rs`). |
| `title-report` | works | Allows programs to query the window title via `CSI 21 t` (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `undo-timeout` | works | Ghostty duration syntax (default `5s`) for keeping closed tabs and windows alive for `undo` (`v7_core::window_config`, `crates/voyager7/src/undo.rs`). |
| `unfocused-split-fill` | works | Overlay fill colour for unfocused splits; unset uses background (`v7_core::splits`, `crates/voyager7/src/splits.rs`). |
| `unfocused-split-opacity` | works | Clamped to `0.15..=1.0` (default `0.7`) (`v7_core::splits`, `crates/voyager7/src/splits.rs`). |
| `vt-kam-allowed` | not yet | Allow ANSI mode 2 (keyboard action mode) to lock keyboard input. |
| `vt-window-resize-allowed` | not yet | Allow `CSI 8 ; rows ; cols t` window resize requests from applications. |
| `vt-xt-checksum-extension` | works | Packed struct (`negate`, `attributes`, `trim`, `undrawn`, `full`, `no-*`) passed to libghostty-vt (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `vt-xt-checksum-report` | works | Allows `DECRQCRA` checksum queries (`v7_core::terminal_options`, `crates/voyager7/src/render.rs`). |
| `wait-after-command` | not yet | Keep surface open after its command exits until a key is pressed. |
| `window-colorspace` | not on Windows | macOS sRGB vs Display P3 colour space (macOS only). |
| `window-decoration` | works | `none` opens a borderless `WS_POPUP` window; `auto`, `client` and `server` keep the standard Windows frame (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `window-height` | works | Initial height in cells (minimum `4`, requires `window-width` too) (`v7_core::window_config`, `crates/voyager7/src/app.rs`). |
| `window-inherit-font-size` | works | New tabs and windows inherit the focused surface's font size (`v7_core::font_size`, `crates/voyager7/src/tabs.rs`). |
| `window-inherit-working-directory` | works | New windows inherit the focused surface's working directory (`crates/voyager7/src/tabs.rs`). |
| `window-new-tab-position` | works | `current` (after active tab) and `end` (`v7_core::window_config`, `crates/voyager7/src/tabs.rs`). |
| `window-padding-balance` | works | `false`, `true` and `equal` (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `window-padding-color` | partial | `background`, `extend` and `extend-always` work (`crates/voyager7/src/render.rs`). Missing: `extend` checks default-background cells and Powerline glyphs, but does not detect shell prompt rows. |
| `window-padding-x` | works | Horizontal padding in points (`N` or `L,R`, default `2`), scaled by DPI and floored (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `window-padding-y` | works | Vertical padding in points (`N` or `T,B`, default `2`), scaled by DPI and floored (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `window-position-x` | works | Initial X position in pixels (requires `window-position-y`, clamped to monitor work area) (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `window-position-y` | works | Initial Y position in pixels (requires `window-position-x`, clamped to monitor work area) (`v7_core::window_config`, `crates/voyager7/src/render.rs`). |
| `window-save-state` | works | `default` (saves on Windows session end / Restart Manager), `always` (also on quit) and `never` (discards saved state) (`v7_core::window_config`, `crates/voyager7/src/session_state.rs`). |
| `window-show-tab-bar` | works | `always`, `auto` and `never` (`crates/voyager7/src/tabs.rs`). |
| `window-step-resize` | works | Snaps `WM_SIZING` window resizing to whole cell multiples (`v7_core::window_config`, `crates/voyager7/src/tabs.rs`). |
| `window-subtitle` | not on Windows | GTK AdwWindowTitle subtitle (Linux/GTK only). |
| `window-theme` | works | `auto`, `system`, `light`, `dark` and `ghostty` (acts as `auto` on Windows); themes Voyager7's UI windows and Win10+ title bars/menus, leaving the native Win7 caption unchanged (`v7_core::window_theme`, `crates/voyager7/src/settings.rs`). |
| `window-title-font-family` | not yet | Custom font family for window and tab strip titles. |
| `window-titlebar-background` | not on Windows | GTK header bar background colour when `window-theme = ghostty` (Linux/GTK only). |
| `window-titlebar-foreground` | not on Windows | GTK header bar foreground colour when `window-theme = ghostty` (Linux/GTK only). |
| `window-vsync` | not on Windows | macOS DisplayLink/Metal vsync toggle (macOS only in Ghostty; D3D11 present sync is used on Windows). |
| `window-width` | works | Initial width in cells (minimum `10`, requires `window-height` too) (`v7_core::window_config`, `crates/voyager7/src/app.rs`). |
| `working-directory` | partial | Works on the CLI (`--working-directory=`) and in profile files (`profiles\NAME.ghostty`). Missing: not applied in the main config file, where it emits `not supported yet` (`v7_core::profiles`). |
| `x11-instance-name` | not on Windows | X11 `WM_CLASS` instance name (Linux/X11 only). |

## Keybind actions

All 88 actions from `crates/v7-core/src/ghostty_actions.rs` (generated from pinned Ghostty `vendor/ghostty/src/input/Binding.zig`, in Ghostty `+list-actions` order). Every parsed action in `crates/v7-core/src/bindings.rs` has a real runtime handler in `crates/voyager7/src/`; no parsed action is a no-op (other than `ignore`, whose specification is to consume the trigger).

| Action | Status | Notes |
| --- | --- | --- |
| `ignore` | works | Consumes the trigger and takes no action (`v7_core::bindings`). |
| `unbind` | works | Removes any existing binding for the trigger (`v7_core::bindings`). |
| `csi` | works | Sends `ESC [` followed by the payload verbatim to the PTY and scrolls to bottom (`crates/voyager7/src/actions.rs`). |
| `esc` | works | Sends `ESC` followed by the payload verbatim to the PTY and scrolls to bottom (`crates/voyager7/src/actions.rs`). |
| `text` | works | Decodes Zig string escapes and writes raw bytes to the PTY, scrolling to bottom (`crates/voyager7/src/actions.rs`). |
| `cursor_key` | not yet | Not parsed; sends `application` or `normal` payload based on DECCKM mode. |
| `reset` | works | Resets terminal state and clears selection (`crates/voyager7/src/render.rs`). |
| `copy_to_clipboard` | works | Supports bare (`mixed`), `:mixed` (`CF_UNICODETEXT` + `CF_HTML` + RTF), `:plain`, `:vt` and `:html` (`crates/voyager7/src/mouse.rs`). |
| `paste_from_clipboard` | works | Pastes from the Windows clipboard with optional single-line trim and unsafe-paste protection (`crates/voyager7/src/render.rs`). |
| `paste_from_selection` | not on Windows | X11/Wayland primary selection clipboard; Windows has no primary selection. |
| `copy_url_to_clipboard` | works | Copies the hovered URL or OSC 8 link under the pointer (`crates/voyager7/src/mouse.rs`). |
| `copy_title_to_clipboard` | works | Copies the focused surface title to the clipboard (`crates/voyager7/src/tabs.rs`). |
| `increase_font_size` | works | Increases the focused surface's font size in points (`v7_core::font_size`, `crates/voyager7/src/tabs.rs`). |
| `decrease_font_size` | works | Decreases the focused surface's font size in points (`v7_core::font_size`, `crates/voyager7/src/tabs.rs`). |
| `reset_font_size` | works | Restores the surface's original configured or inherited font size (`v7_core::font_size`). |
| `set_font_size` | works | Sets the focused surface's font size in points (`1..=128`) (`v7_core::font_size`). |
| `search` | works | Starts or updates search with the given needle via libghostty-vt (`crates/voyager7/src/tabs.rs`). |
| `search_selection` | works | Starts a search for the currently selected text (`crates/voyager7/src/tabs.rs`). |
| `navigate_search` | works | Moves to `:next` or `:previous` search match (`crates/voyager7/src/tabs.rs`). |
| `start_search` | works | Opens the find bar on the focused split (`crates/voyager7/src/tabs.rs`). |
| `end_search` | works | Ends the active search and closes the find bar (`crates/voyager7/src/tabs.rs`). |
| `clear_screen` | works | Clears the primary screen and scrollback and clears selection (`crates/voyager7/src/render.rs`). |
| `select_all` | works | Selects all text on the terminal screen (`crates/voyager7/src/actions.rs`). |
| `scroll_to_top` | works | Scrolls the viewport to the top of scrollback (`crates/voyager7/src/actions.rs`). |
| `scroll_to_bottom` | works | Scrolls the viewport to the bottom (`crates/voyager7/src/actions.rs`). |
| `scroll_to_selection` | works | Scrolls the viewport to the active selection (`crates/voyager7/src/actions.rs`). |
| `scroll_to_row` | works | Scrolls to absolute row `:N` (`crates/voyager7/src/actions.rs`). |
| `scroll_page_up` | works | Scrolls up by one viewport page (`crates/voyager7/src/actions.rs`). |
| `scroll_page_down` | works | Scrolls down by one viewport page (`crates/voyager7/src/actions.rs`). |
| `scroll_page_fractional` | works | Scrolls by a signed fractional page count (`crates/voyager7/src/actions.rs`). |
| `scroll_page_lines` | works | Scrolls by a signed line count (`crates/voyager7/src/actions.rs`). |
| `adjust_selection` | works | All 10 directions (`left`, `right`, `up`, `down`, `page_up`, `page_down`, `home`, `end`, `beginning_of_line`, `end_of_line`) (`crates/voyager7/src/actions.rs`). |
| `jump_to_prompt` | works | Jumps by `:N` OSC 133 prompts (`crates/voyager7/src/actions.rs`). |
| `write_scrollback_file` | works | Writes history to a temp file (`copy`, `paste`, `open`; `plain`, `vt`, `html`; CRLF for text) (`crates/voyager7/src/actions.rs`). |
| `write_screen_file` | works | Writes visible screen to a temp file (`copy`, `paste`, `open`; `plain`, `vt`, `html`) (`crates/voyager7/src/actions.rs`). |
| `write_selection_file` | works | Writes active selection to a temp file (`copy`, `paste`, `open`; `plain`, `vt`, `html`) (`crates/voyager7/src/actions.rs`). |
| `new_window` | works | Opens a new Voyager7 window (`crates/voyager7/src/tabs.rs`). |
| `new_tab` | works | Opens a new tab respecting `window-new-tab-position` and inheritance settings (`crates/voyager7/src/tabs.rs`). |
| `previous_tab` | works | Switches to the previous tab (`crates/voyager7/src/tabs.rs`). |
| `next_tab` | works | Switches to the next tab (`crates/voyager7/src/tabs.rs`). |
| `last_tab` | works | Switches to the last tab (`crates/voyager7/src/tabs.rs`). |
| `goto_tab` | works | Switches to 1-based tab `:N` (`crates/voyager7/src/tabs.rs`). |
| `move_tab` | works | Moves the active tab by signed offset `:N` (`crates/voyager7/src/tabs.rs`). |
| `move_tab_to_new_window` | works | Detaches the active tab and its live processes into a new window (`crates/voyager7/src/tabs.rs`). |
| `toggle_tab_overview` | not yet | Not parsed; libadwaita tab overview on Linux, no Windows overview UI yet. |
| `prompt_surface_title` | works | Opens a prompt dialog to rename the focused surface (`crates/voyager7/src/tabs.rs`). |
| `prompt_tab_title` | works | Opens a prompt dialog to rename the active tab (`crates/voyager7/src/tabs.rs`). |
| `prompt_window_title` | works | Opens a prompt dialog to rename the window (`crates/voyager7/src/tabs.rs`). |
| `set_surface_title` | works | Sets or clears the focused surface title (`crates/voyager7/src/tabs.rs`). |
| `set_tab_title` | works | Sets or clears the active tab title (`crates/voyager7/src/tabs.rs`). |
| `set_window_title` | works | Sets or clears the window title (`crates/voyager7/src/tabs.rs`). |
| `new_split` | works | Bare (`auto`), `:auto`, `:right`, `:down`, `:left` and `:up` (`crates/voyager7/src/tab_splits.rs`). |
| `goto_split` | works | `:previous`, `:next`, `:up`, `:down`, `:left`, `:right`, `:top` and `:bottom` (`crates/voyager7/src/tab_splits.rs`). |
| `goto_window` | works | `:next` and `:previous`, skipping hidden quick terminals (`crates/voyager7/src/tabs.rs`). |
| `toggle_split_zoom` | works | Zooms or unzooms the focused split (`crates/voyager7/src/tab_splits.rs`). |
| `toggle_readonly` | not yet | Not parsed; read-only surface mode is not implemented yet. |
| `resize_split` | works | `:up|down|left|right,pixels` (`crates/voyager7/src/tab_splits.rs`). |
| `equalize_splits` | works | Equalizes split ratios in the active tab (`crates/voyager7/src/tab_splits.rs`). |
| `reset_window_size` | not yet | Not parsed; resetting a window back to its initial configured size is not implemented yet. |
| `inspector` | works | `:toggle`, `:show` and `:hide` open or close the native Terminal Inspector (`crates/voyager7/src/render.rs`, `crates/voyager7/src/actions.rs`). |
| `show_gtk_inspector` | not on Windows | GTK widget inspector (Linux/GTK only). |
| `show_on_screen_keyboard` | not on Windows | GTK/GNOME Screen Keyboard accessibility toggle (Linux/GTK only). |
| `open_config` | works | Bare `open_config` and `open_config:os_open` open the active config in `VISUAL`, `EDITOR` or Notepad (`crates/voyager7/src/render.rs`). GTK-only `open_config:new_window` is not accepted. |
| `reload_config` | works | Transactional live reload of configuration across open windows with toast notification (`crates/voyager7/src/render.rs`, `crates/voyager7/src/tabs.rs`). |
| `close_surface` | works | Closes the focused split, tab or window with `confirm-close-surface` support (`crates/voyager7/src/tab_splits.rs`, `crates/voyager7/src/closing.rs`). |
| `close_tab` | works | Bare (`this`), `:this`, `:other` and `:right` with `confirm-close-surface` and `undo` (`crates/voyager7/src/tabs.rs`). |
| `close_window` | works | Closes the current window with `confirm-close-surface` and `undo` (`crates/voyager7/src/tabs.rs`). |
| `close_all_windows` | works | Closes all open windows with confirmation (deprecated no-op in Ghostty, working in Voyager7) (`crates/voyager7/src/tabs.rs`). |
| `toggle_maximize` | works | Maximizes or restores the current window (`crates/voyager7/src/actions.rs`). |
| `toggle_fullscreen` | works | Toggles borderless monitor fullscreen (`crates/voyager7/src/actions.rs`). |
| `toggle_window_decorations` | not yet | Not parsed; toggling frame decorations at runtime is not implemented yet. |
| `toggle_window_float_on_top` | works | Toggles `HWND_TOPMOST` always-on-top state (`crates/voyager7/src/actions.rs`). |
| `toggle_secure_input` | not on Windows | macOS Secure Event Input API (macOS only). |
| `toggle_mouse_reporting` | works | Toggles mouse reporting for the active tab until the next config reload (`crates/voyager7/src/render.rs`). |
| `toggle_command_palette` | works | Opens or closes the native Command Palette (`crates/voyager7/src/render.rs`). |
| `toggle_quick_terminal` | works | Shows or hides the drop-down quick terminal, including from `global:` hotkeys (`crates/voyager7/src/quick_terminal.rs`). |
| `toggle_visibility` | not yet | Not parsed; hiding and restoring all Voyager7 windows together is not implemented yet. |
| `toggle_background_opacity` | not yet | Not parsed; toggling between configured translucent `background-opacity` and opaque is not implemented yet. |
| `check_for_updates` | not on Windows | macOS Sparkle update check; Voyager7 has no network or updater code. |
| `undo` | partial | Reopens closed tabs and closed windows within `undo-timeout` with their programs still running (`crates/voyager7/src/undo.rs`). Missing: closing a split is not undone. |
| `redo` | not yet | Not parsed; redo of undone actions is not implemented yet. |
| `end_key_sequence` | not yet | Not parsed; multi-key binding sequences are not implemented yet. |
| `activate_key_table` | not yet | Not parsed; named key tables are not implemented yet. |
| `activate_key_table_once` | not yet | Not parsed; named key tables are not implemented yet. |
| `deactivate_key_table` | not yet | Not parsed; named key tables are not implemented yet. |
| `deactivate_all_key_tables` | not yet | Not parsed; named key tables are not implemented yet. |
| `quit` | works | Exits Voyager7 after `confirm-close-surface` checks and optional session save (`crates/voyager7/src/tabs.rs`). |
| `crash` | not yet | Deliberately omitted in release builds so users cannot trigger crashes via config (ADR 0010); crash reporting is tested via the `crash-test` Cargo feature. |

## CLI actions

All 19 `+actions` from `crates/voyager7/src/cli/inventory.rs` (generated from pinned Ghostty `vendor/ghostty/src/cli/ghostty.zig`). Every action has Windows-specific `--help` output tested by `xtask/src/cli.rs`, and runs synchronously in `cmd` and PowerShell through `voyager7.com`.

| Action | Status | Notes |
| --- | --- | --- |
| `+version` | works | Ghostty layout (Version and Build Config), without OSC 8 links for Win7 conhost safety. Adds Voyager7's `--full` flag for bug reports (`crates/voyager7/src/cli/version.rs`). |
| `+help` | works | Program help and per-action `--help`/`-h` for every Ghostty action (`crates/voyager7/src/cli/help.rs`). |
| `+list-fonts` | works | Supports `--family`, `--style`, `--bold` and `--italic`. Windows notes: includes proportional fonts, and filters exclude non-matching faces rather than reordering them (`crates/voyager7/src/cli/mod.rs`). |
| `+list-keybinds` | works | Supports `--default`, `--docs` (no-op, matching Ghostty) and `--plain` (`crates/voyager7/src/cli/lists.rs`). |
| `+list-themes` | works | Supports `--path`, `--plain`, `--color=all|dark|light` and interactive console TUI preview with search, copy and `w` save (`crates/voyager7/src/cli/list_themes.rs`). |
| `+list-colors` | works | Supports `--plain`; outputs Ghostty's X11 colour table (`crates/voyager7/src/cli/mod.rs`). |
| `+list-actions` | works | Supports `--docs`; lists implemented Ghostty actions in Ghostty order followed by `v7_` actions, with missing Ghostty actions listed in `--help` (`crates/voyager7/src/cli/lists.rs`). |
| `+ssh` | works | Supports `--forward-env`, `--terminfo`, `--cache`, `--ssh`, `--verbose`, `--` and passthrough arguments; installs `xterm-ghostty` terminfo on remote hosts (`crates/voyager7/src/cli/ssh.rs`, `v7_core::ssh`). |
| `+ssh-cache` | works | Supports `--clear`, `--add`, `--remove`, `--prune` and `--host`; stores cache in `%LOCALAPPDATA%\Voyager7\ssh_cache` (`crates/voyager7/src/cli/ssh.rs`, `v7_core::ssh_cache`). |
| `+edit-config` | works | Creates `%APPDATA%\Voyager7\config` from the template if absent and opens it in `VISUAL`, `EDITOR` or Notepad (`crates/voyager7/src/cli/config.rs`). |
| `+show-config` | partial | Supports `--default`, `--changes-only`, `--docs`, `--no-pager` (always plain/unpaged), `--<key>=<value>`, plus Voyager7's `--config` and `--v7-profile`. Missing: `--default` prints only Voyager7's Settings-editor default table rather than every Ghostty default (and omits `title`, `scrollbar`, `image-storage-limit` and `quick-terminal-*` defaults) (`crates/voyager7/src/cli/config.rs`). |
| `+explain-config` | works | Supports positional `<name>`, `--option`, `--keybind` and `--no-pager`; covers every Ghostty option and action (with Windows notes) plus `v7-` extensions (`crates/voyager7/src/cli/config.rs`). |
| `+validate-config` | works | Supports `--config-file` (plus `--v7-profile`), default files, includes, value validation, themes and profiles. Values of unimplemented Ghostty keys cannot be validated and return non-zero with `not supported yet` (`crates/voyager7/src/cli/config.rs`). |
| `+show-face` | partial | Supports `--cp`, `--string`, `--style` and `--presentation` against real font discovery and internal sprites (`crates/voyager7/src/cli/mod.rs`). Missing: always probes against the default `Cascadia Mono` family rather than loading configured `font-family` or CLI `--font-family=` overrides. |
| `+crash-report` | works | Lists local crash reports (`<id>.txt` and `<id>.dmp`) in `%LOCALAPPDATA%\Voyager7\crash`; never uploads anything (ADR 0010) (`crates/voyager7/src/cli/lists.rs`). |
| `+boo` | works | Plays Ghostty's 235-frame animation in a console or dumps one cycle when redirected (`crates/voyager7/src/cli/boo.rs`). |
| `+new-window` | partial | Supports `--class`, `--working-directory`, `--command`, `--title`, `--shell-integration`, `--v7-profile` and `-e` over named-pipe IPC with detached startup fallback (`crates/voyager7/src/instances.rs`). Missing: arbitrary `--<config-key>=<value>` per-window overrides accepted by Ghostty are rejected. |
| `+new-tab` | partial | Supports `--class`, `--surface-id` (and `VOYAGER7_SURFACE_ID`), `--working-directory`, `--command`, `--title`, `--shell-integration`, `--v7-profile` and `-e` (`crates/voyager7/src/instances.rs`). Missing: arbitrary `--<config-key>=<value>` overrides accepted by Ghostty are rejected. |
| `+toggle-quick-terminal` | works | Supports `--class` (and `--config`) over IPC with detached quick-terminal startup fallback (`crates/voyager7/src/instances.rs`). |

Voyager7 also adds `+show-licenses`, which prints the LICENSE and NOTICE texts built into the executable. It is not a Ghostty action and is not counted above.
