//! Ghostty keybind actions on the active surface: viewport scrolling, select
//! all, `text:`/`csi:`/`esc:` input, `write_*_file`, and the window-state
//! toggles. Title actions live with the tabs (`tabs.rs`).
use super::{Presentation, platform};
use alloc::{format, string::String};
use v7_core::bindings::{Action, WriteFile, WriteFormat, WriteSource, WriteThen};
use v7_vt::viewport::{Content, Emit, Scroll};

impl Presentation {
    /// Actions `Presentation::action` does not handle itself.
    pub(super) fn surface_action(
        &mut self,
        action: Action,
        window: &mut platform::Window,
        terminal: &mut v7_vt::Terminal,
        input: &mut crate::backend::SurfaceInput,
    ) -> Result<(), String> {
        if let Some(target) = v7_core::surface_actions::viewport(action, self.screen.rows) {
            use v7_core::surface_actions::Viewport;
            let before = terminal.scrollbar().map(|s| s.offset);
            terminal.scroll_to(match target {
                Viewport::Top => Scroll::Top,
                Viewport::Bottom => Scroll::Bottom,
                Viewport::Delta(rows) => Scroll::Delta(rows),
                Viewport::Row(row) => Scroll::Row(row),
                Viewport::Prompts(prompts) => Scroll::Prompts(prompts),
            });
            // A route that lost OSC 133;A has no prompt rows for
            // libghostty-vt; the scrollbar's prompt marks still know them.
            if let Viewport::Prompts(prompts) = target
                && terminal.scrollbar().map(|s| s.offset) == before
            {
                terminal.jump_to_mark(prompts);
            }
            return Ok(());
        }
        match action {
            // GTK's stateful `surface.notify-on-next-command-finish`.
            Action::NotifyOnNextCommandFinish => input.notify_next = !input.notify_next,
            Action::ScrollToSelection => {
                terminal
                    .scroll_to_selection()
                    .map_err(|e| format!("scroll to selection failed: {e:?}"))?;
            }
            Action::SelectAll => {
                terminal
                    .select_all()
                    .map_err(|e| format!("select all failed: {e:?}"))?;
            }
            Action::AdjustSelection(adjust) => {
                terminal
                    .adjust_selection(adjust)
                    .map_err(|e| format!("adjust selection failed: {e:?}"))?;
            }
            Action::Text(_) => {
                if let Some(bytes) = self.settings.bindings.text(action) {
                    send(input, terminal, bytes)?;
                    // Ghostty: text input scrolls to the bottom.
                    terminal.scroll_to(Scroll::Bottom);
                }
            }
            Action::WriteFile(request) => {
                if write_file(request, window, terminal, input)? {
                    copied_toast(window, &self.settings);
                }
            }
            Action::InspectorShow | Action::InspectorHide => {
                if window.inspector_open() != (action == Action::InspectorShow) {
                    window.toggle_inspector()?;
                }
            }
            Action::CopyVersionInfo => copy_version_info(window, &self.settings)?,
            Action::ToggleMaximize => window.toggle_maximize(),
            Action::ToggleFullscreen => window
                .toggle_fullscreen()
                .map_err(|e| format!("fullscreen failed: {e}"))?,
            Action::ToggleFloatOnTop => window
                .toggle_float_on_top()
                .map_err(|e| format!("float on top failed: {e}"))?,
            _ => {}
        }
        Ok(())
    }
}
impl Presentation {
    /// The terminal cell under the mouse pointer, in logical order. With
    /// `Terminal::link_at` it gives the link under the pointer whatever
    /// modifiers are held (Ghostty's double/right click `linkAtPin`).
    pub(super) fn pointer_cell(&self, window: &platform::Window) -> Option<v7_core::Cell> {
        let (x, y) = window.pointer()?;
        // Splits: the pointer over another pane is not over this terminal.
        let point = v7_core::PhysicalPoint {
            x: v7_core::PhysicalPx(x - self.pointer_origin.0),
            y: v7_core::PhysicalPx(y - self.pointer_origin.1),
        };
        if point.x.0 < 0
            || point.y.0 < 0
            || u32::try_from(point.x.0).is_ok_and(|x| x >= self.frame.width)
            || u32::try_from(point.y.0).is_ok_and(|y| y >= self.frame.height)
        {
            return None;
        }
        let row = self.geometry.hit_test(point)?.row;
        v7_core::logical_hit(
            self.geometry,
            point,
            self.frame.inverse_maps.get(usize::from(row.0))?,
        )
    }
}
/// Ghostty toasts every copy to the system clipboard (`app-notifications`).
pub(super) fn copied_toast(window: &platform::Window, settings: &crate::settings::Settings) {
    if let Some(message) = settings
        .notifications
        .toast(v7_core::notifications::Toast::Copied)
    {
        window.toast(message);
    }
}
/// Write bytes to the PTY as a key binding's text: raw, not a bracketed paste.
fn send(
    input: &mut crate::backend::SurfaceInput,
    terminal: &v7_vt::Terminal,
    bytes: &[u8],
) -> Result<(), String> {
    use crate::backend::Backend;
    let Some(backend) = input.backend.as_mut() else {
        return Ok(());
    };
    let result = match core::str::from_utf8(bytes) {
        // Win32 input mode carries astral characters as key records.
        Ok(text) if terminal.mode(9001) && !backend.console_input() => {
            let encoded = v7_core::win32_input::encode_paste(text)
                .map_err(|_| String::from("out of memory"))?;
            Backend::write(backend, encoded.as_bytes())
        }
        _ => Backend::write(backend, bytes),
    };
    result.map_err(|e| format!("write to the terminal failed: {e}"))
}
static SERIAL: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Ghostty's `write_screen_file`, `write_scrollback_file` and
/// `write_selection_file`: a new temporary folder holding `screen.txt`,
/// `history.txt` or `selection.txt` (`.html` for HTML; text files use CRLF
/// line endings for Notepad). Nothing happens
/// without content (no selection, or no scrollback). Returns whether the
/// path was copied to the clipboard.
fn write_file(
    request: WriteFile,
    window: &platform::Window,
    terminal: &v7_vt::Terminal,
    input: &mut crate::backend::SurfaceInput,
) -> Result<bool, String> {
    let (content, name) = match request.source {
        WriteSource::Screen => (Content::Screen, "screen"),
        WriteSource::Scrollback => (Content::History, "history"),
        WriteSource::Selection => (Content::Selection, "selection"),
    };
    let emit = match request.format {
        WriteFormat::Plain => Emit::Plain,
        WriteFormat::Vt => Emit::Vt,
        WriteFormat::Html => Emit::Html,
    };
    let Some(bytes) = terminal
        .format(content, emit)
        .map_err(|e| format!("cannot format the screen: {e:?}"))?
    else {
        return Ok(false);
    };
    let mut temp = platform::fonts::environment("TEMP");
    if temp.is_empty() {
        temp = platform::fonts::environment("TMP");
    }
    if temp.is_empty() {
        return Err(String::from("TEMP is not set"));
    }
    let serial = SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let directory = format!(
        "{}\\Voyager7-{}-{serial}",
        temp.trim_end_matches('\\'),
        platform::fonts::ticks()
    );
    platform::fonts::create_directory(&directory);
    let extension = if request.format == WriteFormat::Html {
        "html"
    } else {
        "txt"
    };
    let path = format!("{directory}\\{name}.{extension}");
    // Text files get Windows line endings, as Voyager7's clipboard copy does.
    let bytes = if request.format == WriteFormat::Html {
        bytes
    } else {
        v7_core::surface_actions::windows_newlines(&bytes)
    };
    platform::write_file(&path, &bytes).map_err(|e| format!("cannot write {path}: {e}"))?;
    match request.then {
        WriteThen::Copy => platform::set_clipboard(window, &path)
            .map(|()| true)
            .map_err(|e| format!("clipboard failed: {e}")),
        WriteThen::Paste => send(input, terminal, path.as_bytes()).map(|()| false),
        WriteThen::Open => platform::cli::open_file(&path)
            .map(|()| false)
            .map_err(|e| format!("cannot open {path}: {e}")),
    }
}

/// The palette's Copy Version Info: the same text as
/// `voyager7 +version --full`, with CRLF so Notepad and browser text boxes
/// keep the lines.
fn copy_version_info(
    window: &platform::Window,
    settings: &crate::settings::Settings,
) -> Result<(), String> {
    let text = crate::cli::version::text(true).replace('\n', "\r\n");
    platform::set_clipboard(window, &text)
        .map(|()| copied_toast(window, settings))
        .map_err(|e| format!("copy version info failed: Windows error {e}"))
}
