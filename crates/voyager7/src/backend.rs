//! Surface Backend seam for `ConPTY` and the future Scraper and Hook.
use v7_backend_conpty::ConPty;
pub trait Backend {
    fn write(&mut self, bytes: &[u8]) -> Result<(), u32>;
    fn drain(&mut self, bytes: &mut [u8]) -> usize;
    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), u32>;
}
impl Backend for ConPty {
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
    settings: &v7_core::interaction::Interaction,
) -> Result<bool, ()> {
    use v7_vt::key::{Action, Event, Key};
    let windows_input = input;
    let input = v7_core::input::translate(input);
    if input.action != v7_core::input::Action::Release
        && ((input.key.code() == Key::V.code() && input.mods & 7 == 3)
            || (input.key.code() == Key::INSERT.code() && input.mods & 7 == 1))
    {
        return paste(backend, terminal, settings);
    }
    if terminal.mode(9001) {
        let mut bytes = [0; 1024];
        let count = v7_core::win32_input::encode(windows_input, &mut bytes).ok_or(())?;
        backend
            .write(bytes.get(..count).ok_or(())?)
            .map_err(|_| ())?;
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
    backend
        .write(bytes.get(..count).ok_or(())?)
        .map_err(|_| ())?;
    Ok(input.is_typing(count != 0))
}
// Each UI tick consumes at most 32 KiB, then builds one frame.
pub fn drain(backend: &mut dyn Backend, terminal: &mut v7_vt::Terminal) -> bool {
    let mut bytes = [0; 8192];
    let mut changed = false;
    for _ in 0..4 {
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

pub fn paste(
    backend: &mut dyn Backend,
    terminal: &v7_vt::Terminal,
    settings: &v7_core::interaction::Interaction,
) -> Result<bool, ()> {
    let Ok(mut text) = crate::platform::clipboard_bytes() else {
        return Ok(false);
    };
    if settings.unsafe_paste(&text, terminal.mode(2004)) && !crate::platform::confirm_paste() {
        return Ok(false);
    }
    let capacity = text.len().checked_add(16).ok_or(())?;
    let mut bytes = alloc::vec::Vec::new();
    bytes.try_reserve_exact(capacity).map_err(|_| ())?;
    bytes.resize(capacity, 0);
    let count = v7_vt::paste::encode(terminal, &mut text, &mut bytes).map_err(|_| ())?;
    backend
        .write(bytes.get(..count).ok_or(())?)
        .map_err(|_| ())?;
    Ok(count != 0)
}

pub struct SurfaceInput {
    pub settings: v7_core::interaction::Interaction,
    pub typed: bool,
    pub backend: Option<ConPty>,
    encoder: v7_vt::key::Encoder,
    focused: bool,
}
impl SurfaceInput {
    pub fn new(
        window: &crate::platform::Window,
        terminal: &mut v7_vt::Terminal,
        cols: u16,
        rows: u16,
        shell: Option<&str>,
        preference: (&str, bool),
    ) -> Result<Self, ()> {
        let mut backend = if let Some(shell) = shell.filter(|_| ConPty::available()) {
            terminal.set_resize_pull_scrollback(false).map_err(|_| ())?;
            Some(
                ConPty::start_selected(
                    shell,
                    cols,
                    rows,
                    window.handle(),
                    0,
                    match preference.0 {
                        "system" => v7_backend_conpty::Preference::System,
                        "bundled" => v7_backend_conpty::Preference::Bundled,
                        _ => v7_backend_conpty::Preference::Auto,
                    },
                )
                .map_err(|_| ())?,
            )
        } else {
            None
        };
        if let Some(backend) = &mut backend {
            backend.set_legacy_default_colors(preference.1);
        }
        Ok(Self {
            settings: v7_core::interaction::Interaction::default(),
            typed: false,
            backend,
            encoder: v7_vt::key::Encoder::new().map_err(|_| ())?,
            focused: window.focused(),
        })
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
            return Ok((false, false));
        };
        if window.focused() != self.focused {
            self.focused = window.focused();
            if terminal.mode(1004) {
                let mut bytes = [0; 8];
                let count = v7_vt::mouse::focus(self.focused, &mut bytes).map_err(|_| ())?;
                backend
                    .write(bytes.get(..count).ok_or(())?)
                    .map_err(|_| ())?;
            }
        }
        if let Some(input) = window.input().filter(|_| !skip_key) {
            terminal.scroll(None);
            self.typed = key(backend, &mut self.encoder, terminal, input, &self.settings)?;
        }
        let changed = drain(backend, terminal) || (window.input().is_some() && !skip_key);
        if window.backend_wake() {
            backend.rearm();
        }
        replies(backend, terminal)?;
        Ok((changed, backend.exit_code().is_some()))
    }
    pub fn arrow(&mut self, terminal: &v7_vt::Terminal, up: bool) -> Result<(), ()> {
        use v7_vt::key::{Action, Event, Key};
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
            backend
                .write(bytes.get(..count).ok_or(())?)
                .map_err(|_| ())?;
        }
        Ok(())
    }
    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        terminal: &mut v7_vt::Terminal,
    ) -> Result<(), ()> {
        if let Some(backend) = &mut self.backend {
            Backend::resize(backend, cols, rows).map_err(|_| ())?;
            replies(backend, terminal)?;
        }
        Ok(())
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
    backend.write(bytes.get(..count).ok_or(())?).map_err(|_| ())
}
