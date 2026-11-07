//! Inspector state is absent while closed. Capture is confined to explicit hooks.
use alloc::{format, string::String};
use v7_core::inspector_events::History;
use v7_core::inspector_view::{self as view, Group, Sheet};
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
        let millis =
            u64::try_from(crate::platform::fonts::elapsed_us(self.started) / 1000).unwrap_or(0);
        self.keys.record(format!(
            "{}{}\t{}",
            view::ROW,
            view::seconds(millis),
            v7_core::inspector_events::key_line(key, &self.matched, encoding, bytes)
        ));
    }
    pub fn keyboard(&self) -> String {
        let mut sheet = Sheet::default();
        sheet.columns(&v7_core::inspector_events::KEY_COLUMNS);
        sheet.lines(self.keys.lines());
        sheet.into_string()
    }
    pub fn transport(&self) -> String {
        let mut sheet = Sheet::default();
        sheet.columns(&v7_core::inspector_events::IO_COLUMNS);
        sheet.lines(self.io.lines());
        sheet.into_string()
    }
    pub fn backend(backend: Option<&v7_backend_conpty::ConPty>) -> String {
        let mut sheet = Sheet::default();
        sheet.heading("Provider");
        let Some(report) = backend.map(v7_backend_conpty::ConPty::inspector) else {
            sheet.field("ConPTY provider", "None");
            sheet.note("No pseudoconsole or child process: this is a replay, or ConPTY is unavailable on this version of Windows.");
            return sheet.into_string();
        };
        if report.bundled {
            sheet.field("ConPTY provider", "Bundled (conpty.dll)");
            sheet.heading("Modules");
            sheet.code("conpty.dll", &report.module);
            sheet.field("conpty.dll version", &report.module_version);
            sheet.code("OpenConsole.exe", &report.companion);
            sheet.field("OpenConsole.exe version", &report.companion_version);
        } else {
            sheet.field("ConPTY provider", "System (kernel32)");
            sheet.note("System ConPTY is the kernel32 API: Voyager7 loads no conpty.dll or OpenConsole.exe, and Windows manages the console host.");
        }
        sheet.heading("Child process");
        sheet.code("Command", &report.command);
        sheet.field("Process ID", &format!("{}", report.pid));
        sheet.code("Pseudoconsole flags", &format!("{:#x}", report.flags));
        sheet.heading("Compatibility");
        sheet.field(
            "Legacy default colors",
            if report.legacy_colors {
                "Active"
            } else {
                "Inactive"
            },
        );
        sheet.field("Color rewrites", &format!("{}", report.rewrites));
        sheet.into_string()
    }
    pub fn screen(
        terminal: &v7_vt::Terminal,
        state: &v7_vt::render::RenderState,
        geometry: v7_core::Geometry,
        window: &crate::platform::Window,
    ) -> String {
        let mut sheet = Sheet::default();
        sheet.heading("Grid");
        sheet.field(
            "Size",
            &format!("{} columns × {} rows", state.columns, state.row_count),
        );
        sheet.field(
            "Cell",
            &format!(
                "{} × {} px",
                geometry.cell_width_px().0,
                geometry.cell_height_px().0
            ),
        );
        let client = window.client_size().map_or_else(
            |_| String::from("Unavailable"),
            |(w, h)| format!("{w} × {h} px"),
        );
        sheet.field("Client area", &client);
        let (width, height) = window.inspector_window_size();
        sheet.field("Window", &format!("{width} × {height} px"));
        let dpi = crate::platform::system_dpi();
        sheet.field(
            "Display scale",
            &format!("{}% ({dpi} DPI)", u32::from(dpi) * 100 / 96),
        );
        cursor(&mut sheet, state);
        let report = terminal.inspector_screen();
        sheet.heading("Screen");
        sheet.field(
            "Active screen",
            if state.alternate {
                "Alternate"
            } else {
                "Primary"
            },
        );
        sheet.field("Scrollback", &format!("{} rows", report.scrollback_rows));
        sheet.field(
            "Viewport offset",
            &format!("{} rows", report.viewport_offset),
        );
        sheet.field("Title", &report.title);
        sheet.code("Working directory", &report.directory);
        sheet.field("Kitty keyboard", &view::kitty_flags(report.kitty_flags));
        for (group, title) in [
            (Group::Input, "Input modes"),
            (Group::Mouse, "Mouse modes"),
            (Group::Display, "Display modes"),
        ] {
            sheet.heading(title);
            for (code, private, _, name) in view::MODES.iter().filter(|m| m.2 == group) {
                let on = terminal.inspector_mode(*code, *private);
                sheet.flag(name, &view::mode_code(*code, *private), on);
            }
        }
        sheet.into_string()
    }
    /// Cell picker sheet from the style query, resolved render colors and font probe.
    pub fn cell(
        &self,
        position: v7_core::Cell,
        report: &v7_vt::CellReport,
        resolved: ([u8; 3], [u8; 3]),
    ) -> String {
        let mut sheet = Sheet::default();
        sheet.heading("Cell");
        sheet.field(
            "Position",
            &format!(
                "Row {}, column {} (zero-based)",
                position.row.0, position.column.0
            ),
        );
        sheet.field("Text", &report.text);
        sheet.code("Codepoints", &report.codepoints);
        sheet.field("Width", view::cell_width(report.width));
        sheet.heading("Colors");
        sheet.color("Foreground", resolved.0, &source(report.foreground));
        sheet.color("Background", resolved.1, &source(report.background));
        sheet.heading("Style");
        sheet.field("Underline", view::underline(report.underline));
        for (name, on) in report.attributes {
            sheet.flag(name, "", on);
        }
        sheet.heading("Hyperlink");
        sheet.code("URI", &report.hyperlink);
        let mut text = sheet.into_string();
        text.push_str(&self.font_info);
        text
    }
}
fn cursor(sheet: &mut Sheet, state: &v7_vt::render::RenderState) {
    sheet.heading("Cursor");
    sheet.field(
        "Position",
        &format!("Row {}, column {}", state.cursor.row, state.cursor.column),
    );
    sheet.field(
        "Shape",
        match state.cursor.shape {
            0 => "Bar",
            1 => "Block",
            2 => "Underline",
            _ => "Hollow block",
        },
    );
    sheet.field("Blinking", view::yes_no(state.cursor.blinking));
    sheet.field(
        "Visibility",
        if state.cursor.visible {
            "Visible"
        } else {
            "Hidden"
        },
    );
}
fn source(color: v7_vt::ColorSource) -> String {
    match color {
        v7_vt::ColorSource::Default => String::from("Default"),
        v7_vt::ColorSource::Palette(index) => format!("Palette index {index}"),
        v7_vt::ColorSource::Rgb(rgb) => format!("RGB {}", view::hex(rgb)),
    }
}
/// Sheet shown before any cell is picked.
pub fn no_cell(message: &str) -> String {
    let mut sheet = Sheet::default();
    sheet.heading("Cell");
    sheet.note(message);
    sheet.into_string()
}
