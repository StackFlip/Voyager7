//! Surface mouse routing and alpha clipboard shortcuts.
use crate::{backend::SurfaceInput, platform, screen::Screen, selection::Selection};
#[derive(Debug)]
pub struct Input {
    pub settings: v7_core::interaction::Interaction,
    pub notifications: v7_core::notifications::Notifications,
    keys: Option<platform::Trace>,
    encoder: v7_vt::mouse::Encoder,
    pub selection: Selection,
    last_click: Option<(u32, u32)>,
    clicks: u8,
    wheel: f64,
    copied_key: Option<u32>,
    /// A right-click paste that failed, for the window's notice.
    pub paste_failure: Option<alloc::string::String>,
    /// The link under the pointer while its modifiers are held (Ghostty's
    /// `over_link`): Ctrl+click opens it, `copy_url_to_clipboard` copies it.
    pub link: Option<v7_vt::link::Link>,
    link_at: Option<(u16, u16)>,
    mods: u16,
    /// `click-repeat-interval`; 0 is Windows' double-click time.
    pub click_repeat_ms: u32,
    /// This surface's scrollbar (`crate::scrollbar`).
    pub scrollbar: crate::scrollbar::Bar,
    /// The configured font families and size, for formatted copies.
    pub font: (alloc::vec::Vec<alloc::string::String>, f32),
}
impl Input {
    pub fn new(
        settings: v7_core::interaction::Interaction,
        notifications: v7_core::notifications::Notifications,
    ) -> Result<Self, ()> {
        Ok(Self {
            settings,
            notifications,
            keys: platform::Trace::argument("--diag-keys").map_err(|_| ())?,
            encoder: v7_vt::mouse::Encoder::new().map_err(|_| ())?,
            selection: Selection::default(),
            last_click: None,
            clicks: 0,
            click_repeat_ms: 0,
            wheel: 0.0,
            copied_key: None,
            paste_failure: None,
            link: None,
            link_at: None,
            mods: 0,
            scrollbar: crate::scrollbar::Bar::default(),
            font: (alloc::vec::Vec::new(), 12.0),
        })
    }
    /// A configuration reload's interaction, notifications and copy font.
    pub fn configure(
        &mut self,
        settings: &v7_core::interaction::Interaction,
        notifications: v7_core::notifications::Notifications,
        font: (alloc::vec::Vec<alloc::string::String>, f32),
    ) {
        self.settings = settings.clone();
        self.notifications = notifications;
        self.font = font;
    }
    pub fn refresh(&mut self, terminal: &v7_vt::Terminal, screen: &Screen) -> Result<(), ()> {
        // The terminal's own order: `adjust_selection` can move the end
        // past the start, and a block keeps its corners.
        let visible = terminal
            .visible_selection(screen.cols, screen.rows)
            .map_err(|_| ())?;
        self.selection.anchor = visible.map(|(a, _, _)| a);
        self.selection.end = visible.map_or(0, |(_, b, _)| b);
        self.selection.rectangle = visible.is_some_and(|(_, _, r)| r);
        self.selection.cols = screen.cols;
        Ok(())
    }
    /// Every copy to the system clipboard toasts, as in Ghostty.
    pub(crate) fn copied_toast(&self, window: &platform::Window) {
        if let Some(message) = self
            .notifications
            .toast(v7_core::notifications::Toast::Copied)
        {
            window.toast(message);
        }
    }
    /// Ghostty's link hover (`mouseRefreshLinks`) after a mouse or key
    /// event: the link under the pointer `cell` while the link modifiers
    /// are held, with the hand pointer. A left drag off the pressed cell
    /// shows none until release.
    pub fn hover(
        &mut self,
        window: &platform::Window,
        terminal: &v7_vt::Terminal,
        cell: Option<v7_core::Cell>,
        cols: u16,
    ) {
        let event = window.mouse;
        if let Some(mods) = event
            .map(|e| e.mods)
            .or_else(|| window.input().map(|k| v7_core::input::translate(k).mods))
        {
            self.mods = mods;
        }
        let reporting = self.settings.reporting && terminal.mouse_tracking();
        let index = cell.map(|c| u32::from(c.row.0) * u32::from(cols) + u32::from(c.column.0));
        let dragged = event.is_some_and(|e| e.pressed && e.button == 1)
            && self.last_click.map(|(_, i)| i) != index;
        let at = cell
            .filter(|_| {
                !dragged
                    && v7_core::link::hover(
                        self.mods,
                        reporting,
                        self.settings.capture_shift(false),
                    )
            })
            .map(|c| (c.column.0, c.row.0));
        // Over a link every event looks again, as the text may have changed.
        if at == self.link_at && (self.link.is_none() || event.is_none()) {
            return;
        }
        self.link_at = at;
        self.link = at.and_then(|(x, y)| {
            terminal
                .link_at(x, y, self.settings.link_osc8, self.settings.link_url)
                .ok()
                .flatten()
        });
        window.link_pointer(self.link.is_some());
    }
    /// Copy as Ghostty's default `copy_to_clipboard:mixed` does.
    pub fn copy(&mut self, window: &platform::Window, terminal: &v7_vt::Terminal, automatic: bool) {
        self.copy_as(window, terminal, automatic, None);
    }
    /// `copy_to_clipboard` in `format`; None is `mixed`.
    pub fn copy_as(
        &mut self,
        window: &platform::Window,
        terminal: &v7_vt::Terminal,
        automatic: bool,
        format: Option<v7_core::bindings::CopyFormat>,
    ) {
        if self.clipboard(window, terminal, format).is_err() {
            platform::debug("Voyager7: selection copy failed\n");
        } else if !automatic || self.settings.copy_select_standard {
            self.copied_toast(window);
        }
        if !automatic && self.settings.clear_copy {
            self.selection.clear();
        }
    }
    /// Put the selection on the clipboard: `plain` text, `vt` text with its
    /// escape sequences, `html` markup as text and `CF_HTML`, or (`mixed`)
    /// plain text with `CF_HTML` and RTF beside it. A selection over
    /// [`v7_core::rich_copy::LIMIT`] is copied as plain text only.
    fn clipboard(
        &self,
        window: &platform::Window,
        terminal: &v7_vt::Terminal,
        format: Option<v7_core::bindings::CopyFormat>,
    ) -> Result<(), ()> {
        use v7_core::{bindings::CopyFormat, rich_copy};
        let trim = self.settings.trim;
        let plain = || terminal.selected_text(trim).map_err(|_| ());
        let text = match format {
            Some(CopyFormat::Plain) => plain()?,
            Some(CopyFormat::Vt) => terminal.selected_vt(trim).map_err(|_| ())?,
            Some(CopyFormat::Html) | None => {
                let text = plain()?;
                let rich = (text.len() <= rich_copy::LIMIT)
                    .then(|| terminal.selected_vt(trim).ok())
                    .flatten()
                    .filter(|vt| vt.len() <= rich_copy::LIMIT)
                    .zip(terminal.current_colors().ok());
                let Some((vt, (foreground, background, palette))) = rich else {
                    return platform::set_clipboard(window, &text).map_err(|_| ());
                };
                let colors = rich_copy::Colors {
                    foreground,
                    background,
                    palette: &palette,
                };
                let look = rich_copy::Look {
                    families: &self.font.0,
                    size: self.font.1,
                    defaults: format.is_some(),
                };
                let fragment = rich_copy::html(&vt, &colors, &look);
                let envelope = rich_copy::cf_html(&fragment);
                if format.is_some() {
                    return platform::set_clipboard_rich(
                        window,
                        &fragment,
                        &[("HTML Format", envelope.as_bytes())],
                    )
                    .map_err(|_| ());
                }
                let rtf = rich_copy::rtf(&vt, &colors, &look);
                return platform::set_clipboard_rich(
                    window,
                    &text,
                    &[
                        ("HTML Format", envelope.as_bytes()),
                        ("Rich Text Format", rtf.as_bytes()),
                    ],
                )
                .map_err(|_| ());
            }
        };
        platform::set_clipboard(window, &text).map_err(|_| ())
    }
    /// Trace a key and clear the selection on Escape. `bound`: a key binding
    /// took the key (as `end_search` takes Escape while searching); like
    /// Ghostty, only an Escape that reaches the terminal clears the selection.
    pub fn key(
        &mut self,
        window: &platform::Window,
        terminal: &v7_vt::Terminal,
        bound: bool,
    ) -> bool {
        let Some(key) = window.input() else {
            return false;
        };
        let key = v7_core::input::translate(key);
        if let Some(trace) = &mut self.keys {
            let mut bytes = [0; 10];
            bytes
                .get_mut(..4)
                .unwrap_or_else(|| unreachable!())
                .copy_from_slice(&key.key.code().to_le_bytes());
            bytes
                .get_mut(4..8)
                .unwrap_or_else(|| unreachable!())
                .copy_from_slice(&u32::from(key.mods).to_le_bytes());
            if let Some(action) = bytes.get_mut(8) {
                *action = match key.action {
                    v7_core::input::Action::Press => 0,
                    v7_core::input::Action::Repeat => 1,
                    v7_core::input::Action::Release => 2,
                };
            }
            if let Some(selected) = bytes.get_mut(9) {
                *selected = u8::from(terminal.has_selection());
            }
            if trace.record(&bytes).is_err() {
                platform::debug("Voyager7: key trace failed\n");
            }
        }
        if self.copied_key == Some(key.key.code()) && key.action == v7_core::input::Action::Release
        {
            self.copied_key = None;
            return true;
        }
        if !bound
            && key.key.code() == v7_vt::key::Key::ESCAPE.code()
            && key.action != v7_core::input::Action::Release
        {
            self.selection.clear();
        }
        false
    }

    #[allow(clippy::too_many_lines)] // One terminal mouse interaction transaction.
    pub fn event(
        &mut self,
        event: platform::Mouse,
        cell: Option<v7_core::Cell>,
        window: &platform::Window,
        screen: &Screen,
        terminal: &mut v7_vt::Terminal,
        input: &mut SurfaceInput,
    ) -> Result<bool, ()> {
        let reporting = self.settings.reporting
            && terminal.mouse_tracking()
            && (event.mods & 1 == 0 || self.settings.capture_shift(false));
        if event.wheel != 0 {
            return self.scroll(event, cell, screen, terminal, input);
        }
        let Some(cell) = cell else {
            if event.action == 1 {
                self.selection.release();
            }
            return Ok(false);
        };
        if reporting {
            self.report(event, cell, event.button, screen, terminal, input)?;
            return Ok(false);
        }
        let index = u32::from(cell.row.0) * u32::from(screen.cols) + u32::from(cell.column.0);
        if event.button == 1 && event.action == 0 {
            self.clicks = if self.last_click.is_some_and(|(time, i)| {
                let interval = if self.click_repeat_ms == 0 {
                    platform::double_click_time()
                } else {
                    self.click_repeat_ms
                };
                event.time.wrapping_sub(time) <= interval && i == index
            }) {
                self.clicks % 3 + 1
            } else {
                1
            };
            self.last_click = Some((event.time, index));
            if event.mods & 1 != 0 && self.selection.anchor.is_some() {
                self.selection
                    .shift_extend(index, screen, &self.settings.boundaries);
                self.clicks = 1;
            } else {
                // Ghostty's block drag is Ctrl+Alt (Alt on macOS); Windows
                // Terminal and ConEmu use Alt. Either starts a block.
                self.selection
                    .start_shape(index, event.mods & 4 != 0, screen.cols);
            }
            if self.clicks > 1 {
                self.selection.rectangle = false;
                self.selection.expand_with_boundaries(
                    screen,
                    self.clicks == 3,
                    &self.settings.boundaries,
                );
            }
            // Ghostty: a double click on a URL selects the URL, with or
            // without the link modifiers.
            if self.clicks == 2
                && self.settings.link_url
                && let Ok(Some(link)) = terminal.link_at(cell.column.0, cell.row.0, false, true)
                && let (Some(&start), Some(&end)) = (link.cells.first(), link.cells.last())
            {
                self.selection.span(start, end);
            }
        } else if event.action == 2 && event.pressed && self.selection.dragging {
            self.selection
                .extend(index, screen, &self.settings.boundaries);
        } else if event.button == 1 && event.action == 1 {
            self.selection.release();
            if self.settings.copy_select && self.selection.anchor.is_some() {
                terminal
                    .select_shape(
                        self.selection.range(),
                        screen.cols,
                        self.selection.rectangle,
                    )
                    .map_err(|_| ())?;
                self.copy(window, terminal, true);
            }
            // Ghostty opens the hovered link on a release where it was
            // pressed, and the click goes no further.
            if self.last_click.is_some_and(|(_, i)| i == index)
                && let Some(link) = &self.link
            {
                if link.path {
                    self.open_path(window, terminal, &link.url);
                } else {
                    self.open(window, &link.url);
                }
            }
        } else if event.button == 2 && event.action == 0 {
            let action = self.settings.right_click.as_str();
            if action == "context-menu" {
                window.context_menu(terminal.has_selection(), input.notify_next);
                return Ok(false);
            }
            let copy = action == "copy"
                || ((action == "copy-or-paste" || action == "context-menu")
                    && terminal.has_selection());
            if copy {
                self.copy(window, terminal, false);
            } else if action != "ignore"
                && action != "copy"
                && let Some(backend) = &mut input.backend
                && let Err(error) = crate::backend::paste(window, backend, terminal, &self.settings)
            {
                self.paste_failure = Some(error);
            }
        }
        Ok(false)
    }
    fn scroll(
        &mut self,
        event: platform::Mouse,
        cell: Option<v7_core::Cell>,
        screen: &Screen,
        terminal: &mut v7_vt::Terminal,
        input: &mut SurfaceInput,
    ) -> Result<bool, ()> {
        let reporting = self.settings.reporting
            && terminal.mouse_tracking()
            && (event.mods & 1 == 0 || self.settings.capture_shift(false));
        let multiplier = if event.wheel % 120 == 0 {
            self.settings.discrete
        } else {
            self.settings.precision
        };
        self.wheel += f64::from(event.wheel) / 120.0 * multiplier;
        // Accumulator bounded by a Win32 wheel delta and the clamped config multiplier.
        #[allow(clippy::cast_possible_truncation)]
        let ticks = self.wheel.clamp(-32768.0, 32768.0) as i32;
        self.wheel -= f64::from(ticks);
        if reporting {
            if let Some(cell) = cell {
                for _ in 0..ticks.unsigned_abs().min(32) {
                    self.report(
                        event,
                        cell,
                        if ticks > 0 { 4 } else { 5 },
                        screen,
                        terminal,
                        input,
                    )?;
                }
            }
        } else if screen.alternate {
            if terminal.mode(1007) {
                for _ in 0..ticks.unsigned_abs().min(96) {
                    input.arrow(terminal, ticks > 0)?;
                }
            }
        } else if ticks != 0 {
            terminal.scroll(Some(-ticks));
            return Ok(true);
        }
        Ok(false)
    }
    fn report(
        &mut self,
        event: platform::Mouse,
        cell: v7_core::Cell,
        button: u32,
        screen: &Screen,
        terminal: &v7_vt::Terminal,
        input: &mut SurfaceInput,
    ) -> Result<(), ()> {
        let mut bytes = [0; 128];
        let count = self
            .encoder
            .encode(
                terminal,
                v7_vt::mouse::Event {
                    action: event.action,
                    button,
                    mods: event.mods,
                    column: cell.column.0,
                    row: cell.row.0,
                    pressed: event.pressed,
                },
                (screen.cols, screen.rows),
                &mut bytes,
            )
            .map_err(|_| ())?;
        if let Some(backend) = &mut input.backend {
            backend
                .write(bytes.get(..count).ok_or(())?)
                .map_err(|_| ())?;
        }
        Ok(())
    }
}
impl Input {
    /// `copy_url_to_clipboard`: the hovered link only (Ghostty's `over_link`).
    pub fn copy_link(&self, window: &platform::Window) -> Result<(), alloc::string::String> {
        let Some(link) = &self.link else {
            return Ok(());
        };
        platform::set_clipboard(window, &link.url)
            .map_err(|e| alloc::format!("clipboard failed: {e}"))?;
        self.copied_toast(window);
        Ok(())
    }
    /// Open a clicked file path (`v7_core::path_link`) with its application:
    /// relative to the surface's directory, its `:LINE:COL` dropped, under
    /// the same rules as a link. A path that is not there is offered for
    /// copying instead.
    fn open_path(&self, window: &platform::Window, terminal: &v7_vt::Terminal, text: &str) {
        let directory = directory(terminal);
        let resolved = v7_core::path_link::resolve(
            text,
            directory.as_deref(),
            &platform::fonts::environment("USERPROFILE"),
            |name| {
                let value = platform::fonts::environment(name);
                (!value.is_empty()).then_some(value)
            },
        );
        match resolved {
            Some(path) if platform::path_exists(&path) => self.open(window, &path),
            _ => {
                let message = alloc::string::String::from(
                    "Voyager7 could not find this file from the terminal's directory.",
                ) + "\n\n"
                    + text
                    + "\n\nCopy the path?";
                if platform::confirm_paste(window, "File Not Found", &message)
                    && platform::set_clipboard(window, text).is_ok()
                {
                    self.copied_toast(window);
                }
            }
        }
    }
    /// Open a clicked link as Ghostty on Linux does, at once
    /// (`v7_core::link::open`); a target Windows would run as a program, or
    /// a file on another computer, is offered for copying instead.
    fn open(&self, window: &platform::Window, url: &str) {
        use v7_core::link::Open;
        let reason = match v7_core::link::open(url) {
            Open::Folder(path) if platform::is_folder(path) => {
                return platform::shell_open(window, url);
            }
            Open::Allow => return platform::shell_open(window, url),
            Open::Folder(_) => v7_core::link::RUNS_PROGRAM,
            Open::Deny(reason) => reason,
        };
        let text = alloc::string::String::from(reason) + "\n\n" + url + "\n\nCopy the link?";
        if platform::confirm_paste(window, "Voyager7 Did Not Open This Link", &text)
            && platform::set_clipboard(window, url).is_ok()
        {
            self.copied_toast(window);
        }
    }
}

/// A surface's working directory: cmd's shell integration, else the
/// program's OSC 7 report when it is on this computer.
pub fn directory(terminal: &v7_vt::Terminal) -> Option<alloc::string::String> {
    terminal.cmd_directory.directory.clone().or_else(|| {
        v7_core::surface_title::working_directory(
            &terminal.inspector_screen().directory,
            &platform::fonts::environment("COMPUTERNAME"),
        )
    })
}
