//! Inspector state is absent while closed. Capture is confined to explicit hooks.
use alloc::{format, string::String};
use v7_core::inspector_events::History;
#[derive(Default)]
pub struct Inspector {
    pub io: History,
    pub keys: History,
    pub raw: v7_core::inspector::Capture,
    pub picked: Option<v7_core::Cell>,
    pub matched: String,
    pub last: String,
    pub clear: isize,
    pub refresh: i64,
    pub started: i64,
    pub font_key: String,
    pub font_info: String,
}
impl Inspector {
    pub fn receive(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.started == 0 {
            self.started = crate::platform::fonts::ticks();
        }
        self.raw.push(bytes);
        self.io.receive(
            bytes,
            u64::try_from(crate::platform::fonts::elapsed_us(self.started) / 1000).unwrap_or(0),
        );
    }
    pub fn key(&mut self, key: v7_core::input::WindowsKey<'_>, encoding: &str, bytes: &[u8]) {
        if self.keys.paused {
            return;
        }
        if self.started == 0 {
            self.started = crate::platform::fonts::ticks();
        }
        self.keys.record(format!(
            "{} ms {}",
            crate::platform::fonts::elapsed_us(self.started) / 1000,
            v7_core::inspector_events::key_line(key, &self.matched, encoding, bytes)
        ));
    }
    pub fn backend(backend: Option<&v7_backend_conpty::ConPty>) -> String {
        backend.map_or_else(||String::from("ConPTY provider: none\nNo pseudoconsole or child process (replay / unsupported OS)."),v7_backend_conpty::ConPty::inspector)
    }
    pub fn screen(
        terminal: &v7_vt::Terminal,
        state: &v7_vt::render::RenderState,
        geometry: v7_core::Geometry,
        window: &crate::platform::Window,
    ) -> String {
        format!(
            "Grid: {}×{}\nCell size: {}×{} px\nClient size: {:?}\nWindow size: {:?}\nDPI: {} Scale: {}\nCursor: {},{} shape={} blink={} visible={}\nActive screen: {}\n{}",
            state.columns,
            state.row_count,
            geometry.cell_width_px().0,
            geometry.cell_height_px().0,
            window.client_size(),
            window.inspector_window_size(),
            crate::platform::system_dpi(),
            f32::from(crate::platform::system_dpi()) / 96.0,
            state.cursor.column,
            state.cursor.row,
            match state.cursor.shape {
                0 => "bar",
                1 => "block",
                2 => "underline",
                _ => "hollow block",
            },
            state.cursor.blinking,
            state.cursor.visible,
            if state.alternate {
                "alternate"
            } else {
                "primary"
            },
            terminal.inspector_screen()
        )
    }
}
