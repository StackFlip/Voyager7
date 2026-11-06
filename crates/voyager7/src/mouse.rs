//! Surface mouse routing and alpha clipboard shortcuts.
use crate::{backend::SurfaceInput, platform, screen::Screen, selection::Selection};
use alloc::string::String;
#[derive(Debug)]
pub struct Input {
    encoder: v7_vt::mouse::Encoder,
    pub selection: Selection,
    text: String,
    last_click: Option<(u32, u32)>,
    clicks: u8,
    wheel: i32,
    copied_key: bool,
}
impl Input {
    pub fn new() -> Result<Self, ()> {
        Ok(Self {
            encoder: v7_vt::mouse::Encoder::new().map_err(|_| ())?,
            selection: Selection::default(),
            text: String::with_capacity(1_048_576),
            last_click: None,
            clicks: 0,
            wheel: 0,
            copied_key: false,
        })
    }
    fn copy(&mut self, window: &platform::Window, screen: &Screen) {
        if self.selection.anchor.is_none() {
            return;
        }
        if self.selection.text(screen, &mut self.text).is_err()
            || platform::set_clipboard(window, &self.text).is_err()
        {
            platform::debug("Voyager7: selection copy failed or exceeded 1 MiB\n");
        }
    }
    pub fn key(&mut self, window: &platform::Window, screen: &Screen) -> bool {
        let Some(key) = window.input() else {
            return false;
        };
        let key = v7_core::input::translate(key);
        if key.key.code() == v7_vt::key::Key::C.code()
            && key.action == v7_core::input::Action::Release
            && self.copied_key
        {
            self.copied_key = false;
            return true;
        }
        let copy = key.key.code() == v7_vt::key::Key::C.code()
            && key.mods & 2 != 0
            && (key.mods & 1 != 0 || self.selection.anchor.is_some());
        if copy && key.action != v7_core::input::Action::Release {
            self.copied_key = true;
            self.copy(window, screen);
            if key.mods & 1 == 0 {
                self.selection.clear();
            }
        }
        copy
    }
    pub fn event(
        &mut self,
        event: platform::Mouse,
        cell: Option<v7_core::Cell>,
        window: &platform::Window,
        screen: &Screen,
        terminal: &mut v7_vt::Terminal,
        input: &mut SurfaceInput,
    ) -> Result<bool, ()> {
        let reporting = terminal.mouse_tracking() && event.mods & 1 == 0;
        if event.wheel != 0 {
            return self.scroll(event, cell, screen, terminal, input);
        }
        let Some(cell) = cell else {
            if event.action == 1 {
                self.selection.dragging = false;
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
                event.time.wrapping_sub(time) <= platform::double_click_time() && i == index
            }) {
                self.clicks % 3 + 1
            } else {
                1
            };
            self.last_click = Some((event.time, index));
            self.selection.start(index);
            if self.clicks > 1 {
                self.selection.expand(screen, self.clicks == 3);
            }
        } else if event.action == 2 && event.pressed && self.selection.dragging {
            self.selection.end = index;
        } else if event.action == 1 {
            self.selection.dragging = false;
        } else if event.button == 2 && event.action == 0 {
            if self.selection.anchor.is_some() {
                self.copy(window, screen);
                self.selection.clear();
            } else if let Some(backend) = &mut input.backend {
                crate::backend::paste(backend, terminal)?;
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
        let reporting = terminal.mouse_tracking() && event.mods & 1 == 0;
        self.wheel += event.wheel;
        let ticks = self.wheel / 120;
        self.wheel %= 120;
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
            if terminal.mode(1007)
                && let Some(backend) = &mut input.backend
            {
                for _ in 0..ticks.unsigned_abs().min(32) * 3 {
                    backend
                        .write(if ticks > 0 { b"\x1b[A" } else { b"\x1b[B" })
                        .map_err(|_| ())?;
                }
            }
        } else if ticks != 0 {
            self.selection.clear();
            terminal.scroll(Some(-ticks * 3));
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
