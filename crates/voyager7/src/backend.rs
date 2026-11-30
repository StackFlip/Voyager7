//! Surface Backend seam for `ConPTY` and the future Scraper and Hook.
use v7_backend_conpty::ConPty;
pub trait Backend {
    fn console_input(&self) -> bool {
        false
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), u32>;
    fn drain(&mut self, bytes: &mut [u8]) -> usize;
    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), u32>;
}
impl Backend for ConPty {
    fn console_input(&self) -> bool {
        self.is_scraper()
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), u32> {
        self.write(bytes)
    }
    fn drain(&mut self, bytes: &mut [u8]) -> usize {
        self.drain(bytes)
    }
    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), u32> {
        self.resize(cols, rows)
    }
}
pub fn key(
    backend: &mut dyn Backend,
    encoder: &mut v7_vt::key::Encoder,
    terminal: &v7_vt::Terminal,
    input: v7_core::input::WindowsKey<'_>,
    _settings: &v7_core::interaction::Interaction,
) -> Result<bool, ()> {
    use v7_vt::key::{Action, Event, Key};
    let windows_input = input;
    let input = v7_core::input::translate(input);
    // Composition notifications update the UI without creating a console key.
    if input.composing && windows_input.virtual_key == 0 {
        return Ok(input.is_typing(false));
    }
    if terminal.mode(9001) || backend.console_input() {
        let mut bytes = [0; 1024];
        let count = v7_core::win32_input::encode(windows_input, &mut bytes).ok_or(())?;
        send(backend, bytes.get(..count).ok_or(())?);
        return Ok(input.is_typing(count != 0));
    }
    let mut fallback = [0; 4];
    let text = if input.text.is_empty() && input.mods & 2 != 0 {
        input
            .unshifted
            .filter(|c| !c.is_control())
            .map_or("", |c| c.encode_utf8(&mut fallback))
    } else {
        input.text
    };
    let event = Event {
        key: Key::from_code(input.key.code()).ok_or(())?,
        action: match input.action {
            v7_core::input::Action::Press => Action::Press,
            v7_core::input::Action::Repeat => Action::Repeat,
            v7_core::input::Action::Release => Action::Release,
        },
        mods: input.mods,
        consumed_mods: input.consumed_mods,
        text,
        composing: input.composing,
        unshifted: input.unshifted,
    };
    encoder.sync_terminal(terminal);
    let mut bytes = [0; 1024];
    let count = encoder.encode(event, &mut bytes).map_err(|_| ())?;
    send(backend, bytes.get(..count).ok_or(())?);
    Ok(input.is_typing(count != 0))
}
/// Write `bytes` to a surface's program. A failed write (its console host or
/// agent has gone, or does not answer) drops the bytes and is traced: it ends
/// neither the app nor the other tabs, and the program's exit closes its tab
/// as usual (F5). A paste reports its failure instead (`paste_text`).
pub fn send(backend: &mut dyn Backend, bytes: &[u8]) {
    if let Err(code) = backend.write(bytes) {
        lost("write", code);
    }
}
/// Trace a failed write or resize of a surface's program, once per error code
/// in a row: a held key on a dying program does not fill the log.
fn lost(step: &str, code: u32) {
    use core::sync::atomic::{AtomicU32, Ordering};
    static LAST: AtomicU32 = AtomicU32::new(0);
    if LAST.swap(code, Ordering::Relaxed) != code {
        crate::platform::trace(format_args!("{step} to a program failed ({code})"));
    }
}
/// Reads per UI tick. A burst larger than this is spread over several frames,
/// and every frame built during a flood slows the program producing it.
const DRAIN_READS: usize = 32;
// Each UI tick consumes at most 256 KiB, then builds one frame.
pub fn drain(backend: &mut dyn Backend, terminal: &mut v7_vt::Terminal) -> bool {
    let mut bytes = [0; 8192];
    let mut changed = false;
    for _ in 0..DRAIN_READS {
        let count = backend.drain(&mut bytes);
        if let Some(bytes) = bytes.get(..count) {
            terminal.write(bytes);
        }
        changed |= count != 0;
        if count < bytes.len() {
            break;
        }
    }
    if changed {
        crate::platform::desktop::trace_mark(6);
    }
    changed
}

/// Paste the clipboard. An empty or unreadable clipboard pastes nothing, as
/// does a declined confirmation. The error is a message for a notice: a paste
/// never ends the session or the app.
pub fn paste(
    window: &crate::platform::Window,
    backend: &mut dyn Backend,
    terminal: &v7_vt::Terminal,
    settings: &v7_core::interaction::Interaction,
) -> Result<bool, alloc::string::String> {
    let Ok(text) = crate::platform::clipboard_bytes() else {
        return Ok(false);
    };
    paste_text(window, backend, terminal, settings, text)
}

/// Paste `text` as the clipboard's would be (a drop's paths or text):
/// Ghostty's paste protection, then bracketed when the program asked.
pub fn paste_text(
    window: &crate::platform::Window,
    backend: &mut dyn Backend,
    terminal: &v7_vt::Terminal,
    settings: &v7_core::interaction::Interaction,
    mut text: alloc::vec::Vec<u8>,
) -> Result<bool, alloc::string::String> {
    use alloc::format;
    if settings.paste_trim {
        let line = v7_core::interaction::trim_single_line(&text).len();
        text.truncate(line);
    }
    if settings.unsafe_paste(&text, terminal.mode(2004))
        && !crate::platform::confirm_paste(
            window,
            v7_core::interaction::PASTE_WARNING_TITLE,
            &v7_core::interaction::paste_confirmation(&text),
        )
    {
        return Ok(false);
    }
    let too_large = || format!("The text ({} bytes) is too large to paste.", text.len());
    let capacity = text.len().checked_add(16).ok_or_else(too_large)?;
    let mut bytes = alloc::vec::Vec::new();
    bytes.try_reserve_exact(capacity).map_err(|_| too_large())?;
    bytes.resize(capacity, 0);
    let count = v7_vt::paste::encode(terminal, &mut text, &mut bytes)
        .map_err(|_| alloc::string::String::from("The pasted text could not be encoded."))?;
    let bytes = bytes.get(..count).unwrap_or_default();
    let sent = if terminal.mode(9001) && !backend.console_input() {
        let encoded = core::str::from_utf8(bytes)
            .ok()
            .and_then(|paste| v7_core::win32_input::encode_paste(paste).ok())
            .ok_or_else(|| alloc::string::String::from("The pasted text could not be encoded."))?;
        backend.write(encoded.as_bytes())
    } else {
        backend.write(bytes)
    };
    sent.map_err(|error| format!("The shell did not accept the text (error {error})."))?;
    Ok(count != 0)
}

#[allow(clippy::struct_excessive_bools)] // Independent per-surface input switches.
pub struct SurfaceInput {
    pub settings: v7_core::interaction::Interaction,
    pub typed: bool,
    /// `scroll-to-bottom = keystroke`.
    pub scroll_on_key: bool,
    pub backend: Option<ConPty>,
    grid: (u16, u16),
    encoder: v7_vt::key::Encoder,
    focused: bool,
    pub inspector: Option<alloc::boxed::Box<crate::inspector::Inspector>>,
    /// The context menu's one-shot "Notify on Next Command Finish".
    pub notify_next: bool,
}
impl SurfaceInput {
    #[allow(clippy::too_many_arguments)] // One Backend creation transaction.
    pub fn new(
        window: &crate::platform::Window,
        terminal: &mut v7_vt::Terminal,
        cols: u16,
        rows: u16,
        shell: Option<&str>,
        preference: &str,
        settings: &crate::settings::Settings,
        handoff: Option<&v7_core::default_terminal::Console>,
    ) -> Result<Self, ()> {
        use v7_core::default_terminal::Console;
        let mut backend = if let Some(handoff) = handoff {
            terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
            Some(
                match handoff {
                    Console::Handoff(handoff) => {
                        ConPty::adopt(handoff, cols, rows, window.handle())
                    }
                    Console::Agent(agent) => {
                        ConPty::adopt_agent(agent, cols, rows, window.handle())
                    }
                }
                .map_err(|_| ())?,
            )
        } else if let Some(shell) = shell {
            terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
            Some(
                ConPty::start_configured(
                    shell,
                    cols,
                    rows,
                    window.handle(),
                    0,
                    match preference {
                        "scraper" => v7_backend_conpty::Preference::Scraper,
                        "system" => v7_backend_conpty::Preference::System,
                        "bundled" => v7_backend_conpty::Preference::Bundled,
                        _ => v7_backend_conpty::Preference::Auto,
                    },
                    settings.win7_vt,
                )
                .map_err(|_| ())?,
            )
        } else {
            None
        };
        if let Some(backend) = &mut backend {
            terminal.set_resize_reflow(!backend.is_scraper());
            // Keys reach the Win7 agent as console records and inbox conhost
            // parses no CSI u, so neither may answer CSI ? u (win32_input).
            terminal.set_kitty_keyboard(v7_core::win32_input::offers_kitty_keyboard(
                backend.is_scraper(),
                backend.is_inbox(),
            ));
            if backend.is_scraper() {
                terminal.cmd_directory.enabled = true;
                // The Win7 agent resizes its hidden console for DECCOLM in band;
                // the window follows the forwarded mode switch here.
                terminal
                    .enable_column_resize_requests(false)
                    .map_err(|_| ())?;
            } else {
                // Conhost resizes its main buffer only when the alternate
                // buffer ends; follow it so absolute moves after exit agree.
                terminal.set_resize_defer_primary(true).map_err(|_| ())?;
                terminal
                    .enable_column_resize_requests(backend.is_inbox())
                    .map_err(|_| ())?;
                // Inbox conhost forwards XTVERSION but types a DCS reply into
                // the console input after answering DA1 itself, so it reaches
                // the shell as text once the client stops reading.
                terminal.set_dcs_replies(!backend.is_inbox());
                terminal.set_size_reports(!backend.is_inbox());
            }
            backend.set_legacy_default_colors(settings.legacy_default_colors);
        }
        Ok(Self {
            settings: v7_core::interaction::Interaction::default(),
            typed: false,
            scroll_on_key: true,
            backend,
            grid: (cols, rows),
            encoder: v7_vt::key::Encoder::new().map_err(|_| ())?,
            focused: window.focused(),
            inspector: None,
            notify_next: false,
        })
    }
    /// After the program exited: its console host crashed instead
    /// (`ConPty::host_crashed`). The backend goes, so the pane keeps its
    /// screen and reads no more input or output.
    pub fn host_crashed(&mut self) -> bool {
        let crashed = self.backend.as_ref().is_some_and(ConPty::host_crashed);
        if crashed {
            self.backend = None;
        }
        crashed
    }
    pub fn inspector_visibility(&mut self, open: bool) {
        sync_inspector(&mut self.inspector, open);
    }
    pub fn tick(
        &mut self,
        window: &crate::platform::Window,
        terminal: &mut v7_vt::Terminal,
        skip_key: bool,
    ) -> Result<(bool, bool), ()> {
        self.typed = window
            .input()
            .is_some_and(|key| v7_core::input::translate(key).composing);
        let Some(backend) = &mut self.backend else {
            self.preview_key(window, terminal, skip_key)?;
            return Ok((false, false));
        };
        if window.focused() != self.focused {
            self.focused = window.focused();
            if terminal.mode(1004) {
                let mut bytes = [0; 8];
                let count = v7_vt::mouse::focus(self.focused, &mut bytes).map_err(|_| ())?;
                send(backend, bytes.get(..count).ok_or(())?);
            }
        }
        if let Some(input) = window.input().filter(|_| !skip_key) {
            if let Some(inspector) = &mut self.inspector {
                let mut observed = Observed {
                    backend,
                    inspector,
                    key: input,
                    encoding: if terminal.mode(9001) {
                        "win32-input-mode"
                    } else if terminal.kitty_keyboard() && terminal.inspector_kitty_flags() != 0 {
                        "kitty"
                    } else {
                        "legacy"
                    },
                };
                self.typed = key(
                    &mut observed,
                    &mut self.encoder,
                    terminal,
                    input,
                    &self.settings,
                )?;
            } else {
                self.typed = key(backend, &mut self.encoder, terminal, input, &self.settings)?;
            }
            // Only a key that types returns to the bottom (Ghostty's
            // scroll-to-bottom on keystroke): not a modifier or a release,
            // such as the Shift up after Shift+PgUp scrolled the view.
            if self.typed && self.scroll_on_key {
                terminal.scroll(None);
            }
            // Enter at cmd's marked prompt starts the command (OSC 133;C).
            if input.virtual_key == 0x0D && input.action == v7_core::input::Action::Press {
                terminal.submit_line();
            }
        }
        let changed = drain_inspected(
            backend,
            terminal,
            self.inspector.as_deref_mut(),
            window,
            skip_key,
        ) || (window.input().is_some() && !skip_key);
        if window.backend_wake() {
            backend.rearm();
        }
        replies(backend, terminal)?;
        Ok((changed, backend.exit_code().is_some()))
    }
    /// Drain a background tab: whether its program exited, and whether its
    /// screen received output.
    pub fn background(
        &mut self,
        window: &crate::platform::Window,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<(bool, bool), ()> {
        let Some(backend) = &mut self.backend else {
            return Ok((false, false));
        };
        if self.focused {
            self.focused = false;
            if terminal.mode(1004) {
                send(backend, b"\x1b[O");
            }
        }
        if !window.inspector_open() {
            self.inspector = None;
        }
        let output = drain_inspected(
            backend,
            terminal,
            self.inspector.as_deref_mut(),
            window,
            false,
        );
        backend.rearm();
        replies(backend, terminal)?;
        Ok((backend.exit_code().is_some(), output))
    }
    fn preview_key(
        &mut self,
        window: &crate::platform::Window,
        terminal: &v7_vt::Terminal,
        skip: bool,
    ) -> Result<(), ()> {
        if let Some(inspector) = &mut self.inspector
            && let Some(event) = window.input()
        {
            if skip {
                inspector.key(event, "consumed", &[]);
            } else {
                let mut sink = NoBackend {
                    inspector,
                    key: event,
                };
                key(
                    &mut sink,
                    &mut self.encoder,
                    terminal,
                    event,
                    &self.settings,
                )?;
            }
        }
        Ok(())
    }
    pub fn arrow(&mut self, terminal: &v7_vt::Terminal, up: bool) -> Result<(), ()> {
        use v7_vt::key::{Action, Event, Key};
        if let Some(backend) = &mut self.backend
            && backend.is_scraper()
        {
            send(
                backend,
                if up {
                    b"\x1b[38;72;0;1;256;1_"
                } else {
                    b"\x1b[40;80;0;1;256;1_"
                },
            );
            return Ok(());
        }
        self.encoder.sync_terminal(terminal);
        let mut bytes = [0; 128];
        let count = self
            .encoder
            .encode(
                Event {
                    key: if up { Key::ARROW_UP } else { Key::ARROW_DOWN },
                    action: Action::Press,
                    mods: 0,
                    consumed_mods: 0,
                    text: "",
                    composing: false,
                    unshifted: None,
                },
                &mut bytes,
            )
            .map_err(|_| ())?;
        if let Some(backend) = &mut self.backend {
            send(backend, bytes.get(..count).ok_or(())?);
        }
        Ok(())
    }
    pub fn column_resize(&mut self, terminal: &mut v7_vt::Terminal) -> Option<v7_vt::ColumnResize> {
        let request = terminal.take_column_resize_request()?;
        // ConPTY has already processed DECCOLM at its new width. Sending
        // another resize could race with the next mode switch.
        // RIS is the exception: OpenConsole resets the mode but keeps its width.
        // The Win7 agent follows both itself, ordered after the switch.
        let grid = (request.columns, request.rows);
        if let Some(backend) = &mut self.backend
            && v7_core::column_resize::host_resizes_pty(request.reset, backend.is_scraper())
            && let Err(code) = Backend::resize(backend, grid.0, grid.1)
        {
            lost("resize", code);
        }
        self.grid = grid;
        Some(request)
    }

    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<bool, ()> {
        if self.grid == (cols, rows) {
            // DECCOLM may have left the VT at 80 or 132 columns while the PTY
            // keeps this grid; a window resize returns the VT to it.
            if terminal.size().map_err(|_| ())? == (cols, rows) {
                return Ok(false);
            }
            terminal.resize(cols, rows).map_err(|_| ())?;
            return Ok(true);
        }
        if let Some(backend) = &mut self.backend {
            // A program that does not answer keeps its reflow setting.
            match backend.resize_barrier(|bytes| terminal.write(bytes)) {
                Ok(reflow) => terminal.set_resize_reflow(reflow),
                Err(code) => lost("resize barrier", code),
            }
        }
        terminal.resize(cols, rows).map_err(|_| ())?;
        if let Some(backend) = &mut self.backend {
            if let Err(code) = Backend::resize(backend, cols, rows) {
                lost("resize", code);
            }
            replies(backend, terminal)?;
        }
        self.grid = (cols, rows);
        Ok(true)
    }
}

fn replies(backend: &mut dyn Backend, terminal: &mut v7_vt::Terminal) -> Result<(), ()> {
    let mut large = alloc::vec::Vec::new();
    let mut small = [0; 8192];
    let bytes = if terminal.reply_len() > small.len() {
        large
            .try_reserve_exact(terminal.reply_len())
            .map_err(|_| ())?;
        large.resize(terminal.reply_len(), 0);
        large.as_mut_slice()
    } else {
        &mut small
    };
    let count = terminal.replies(bytes).map_err(|_| ())?;
    send(backend, bytes.get(..count).ok_or(())?);
    Ok(())
}

struct Observed<'a> {
    backend: &'a mut ConPty,
    inspector: &'a mut crate::inspector::Inspector,
    key: v7_core::input::WindowsKey<'a>,
    encoding: &'static str,
}
impl Backend for Observed<'_> {
    fn console_input(&self) -> bool {
        self.backend.is_scraper()
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), u32> {
        let result = self.backend.write(bytes);
        if result.is_ok() {
            self.inspector.key(self.key, self.encoding, bytes);
        }
        result
    }
    fn drain(&mut self, bytes: &mut [u8]) -> usize {
        self.backend.drain(bytes)
    }
    fn resize(&mut self, c: u16, r: u16) -> Result<(), u32> {
        self.backend.resize(c, r)
    }
}

struct NoBackend<'a> {
    inspector: &'a mut crate::inspector::Inspector,
    key: v7_core::input::WindowsKey<'a>,
}
impl Backend for NoBackend<'_> {
    fn write(&mut self, b: &[u8]) -> Result<(), u32> {
        self.inspector.key(self.key, "encoded preview (no PTY)", b);
        Ok(())
    }
    fn drain(&mut self, _: &mut [u8]) -> usize {
        0
    }
    fn resize(&mut self, _: u16, _: u16) -> Result<(), u32> {
        Ok(())
    }
}

fn drain_inspected(
    backend: &mut ConPty,
    terminal: &mut v7_vt::Terminal,
    inspector: Option<&mut crate::inspector::Inspector>,
    window: &crate::platform::Window,
    skip: bool,
) -> bool {
    let Some(inspector) = inspector else {
        return drain(backend, terminal);
    };
    if skip && let Some(key) = window.input() {
        inspector.key(key, "consumed", &[]);
    }
    let mut bytes = [0; 8192];
    let mut changed = false;
    for _ in 0..DRAIN_READS {
        let n = backend.drain(&mut bytes);
        if let Some(b) = bytes.get(..n) {
            inspector.receive(b);
            terminal.write(b);
        }
        changed |= n != 0;
        if n < bytes.len() {
            break;
        }
    }
    changed
}

fn sync_inspector(state: &mut Option<alloc::boxed::Box<crate::inspector::Inspector>>, open: bool) {
    if open != state.is_some() {
        *state = open.then(|| alloc::boxed::Box::new(crate::inspector::Inspector::default()));
    }
}
