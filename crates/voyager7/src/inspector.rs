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
    pub last_click: Option<v7_core::PhysicalPoint>,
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
        if report.scraper {
            sheet.field("Backend", "Console scraper agent");
            sheet.note("Hidden console with adaptive polling; WinEvents and hook interception are disabled.");
        } else if report.bundled {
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
        sheet.field(
            "Clear API",
            if report.clear {
                if report.bundled {
                    "conpty.dll (coordinated)"
                } else {
                    "kernel32 (coordinated)"
                }
            } else {
                "Unavailable (local clear/reset)"
            },
        );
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
        // The window's own DPI: its monitor's (ADR 0020).
        let dpi = window.dpi();
        sheet.field(
            "Display scale",
            &format!("{}% ({dpi} DPI)", v7_core::dpi::percent(dpi)),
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
        screen_details(&mut sheet, &report);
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
    pub fn modes(terminal: &v7_vt::Terminal) -> String {
        let mut sheet = Sheet::default();
        sheet.heading("Terminal modes");
        for (code, private, _, name) in view::MODES {
            sheet.flag(
                name,
                &view::mode_code(*code, *private),
                terminal.inspector_mode(*code, *private),
            );
        }
        sheet.into_string()
    }
    pub fn surface(
        geometry: v7_core::Geometry,
        window: &crate::platform::Window,
        font_points: f32,
        inspector: &Self,
    ) -> String {
        let mut sheet = Sheet::default();
        sheet.heading("Dimensions");
        let rect = geometry.grid_rect();
        let client = window.client_size().unwrap_or((0, 0));
        sheet.field("Screen size", &format!("{} × {} px", client.0, client.1));
        sheet.field(
            "Cell size",
            &format!(
                "{} × {} px",
                geometry.cell_width_px().0,
                geometry.cell_height_px().0
            ),
        );
        sheet.field(
            "Grid size",
            &format!(
                "{} × {}",
                rect.width().0 / geometry.cell_width_px().0,
                rect.height().0 / geometry.cell_height_px().0
            ),
        );
        sheet.field(
            "Padding T/B/L/R",
            &format!(
                "{} / {} / {} / {} px",
                rect.top.0,
                i64::from(client.1) - i64::from(rect.bottom.0),
                rect.left.0,
                i64::from(client.0) - i64::from(rect.right.0)
            ),
        );
        sheet.heading("Font");
        sheet.field(
            "Size",
            &format!("{font_points} pt / {} px", font_points * 4.0 / 3.0),
        );
        sheet.heading("Mouse");
        let (grid, point, buttons) = window.inspector_pointer(geometry);
        sheet.field("Hover grid", &grid);
        sheet.field("Hover point", &point);
        sheet.field("Buttons", &buttons);
        if let Some(p) = inspector.last_click {
            sheet.field("Last click point", &format!("{}, {} px", p.x.0, p.y.0));
        } else {
            sheet.field("Last click point", "None");
        }
        if let Some(c) = inspector.picked {
            sheet.field(
                "Last click grid",
                &format!("Row {}, column {}", c.row.0, c.column.0),
            );
        } else {
            sheet.field("Last click grid", "None");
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

fn screen_details(sheet: &mut Sheet, report: &v7_vt::ScreenReport) {
    sheet.heading("Keyboard");
    sheet.field(
        "Protocol",
        if report.kitty_flags == 0 {
            "Legacy"
        } else {
            "Kitty"
        },
    );
    sheet.field(
        "Xterm modify keys",
        if report.modify_other_keys_2 {
            "Mode 2"
        } else {
            "Off"
        },
    );
    sheet.heading("Kitty Graphics");
    sheet.note("Not supported by Voyager7 yet (libghostty-vt built without Kitty graphics).");
    sheet.heading("Internal Terminal State");
    if report.memory_available {
        sheet.field(
            "Memory usage",
            &format!(
                "{} bytes resident, {} bytes virtual",
                report.memory.primary[2] + report.memory.alternate[2],
                report.memory.primary[1] + report.memory.alternate[1]
            ),
        );
        sheet.field(
            "Pages",
            &format!("{}", report.memory.primary[0] + report.memory.alternate[0]),
        );
    } else {
        sheet.field("Memory usage", "Not available");
    }
    sheet.field(
        "Scrollback memory limit",
        &report.memory_limit.map_or_else(
            || String::from("Unlimited"),
            |limit| format!("{limit} bytes"),
        ),
    );
    sheet.field(
        "Screen page memory limit",
        &format!("{} bytes", report.screen_max_bytes),
    );
    sheet.field("Viewport location", &report.viewport_location);
    sheet.field(
        "Total terminal memory limit",
        "Not available (only page-storage and subsystem limits exist)",
    );
    active_page(sheet, report);
}

fn active_page(sheet: &mut Sheet, report: &v7_vt::ScreenReport) {
    sheet.heading("Active Page");
    let page = &report.page;
    for (name, value) in [
        ("Memory size", page.memory_bytes),
        ("VM pages", page.vm_pages),
        ("Unique styles", page.unique_styles),
        ("Grapheme entries", page.grapheme_entries),
        ("Capacity columns", page.capacity_columns),
        ("Capacity rows", page.capacity_rows),
        ("Capacity unique styles", page.capacity_styles),
        ("Capacity grapheme bytes", page.capacity_grapheme_bytes),
        ("Size columns", page.columns),
        ("Size rows", page.rows),
    ] {
        sheet.field(
            name,
            &if !report.page_available {
                String::from("Not available (active-page getter failed)")
            } else if name == "Memory size" {
                view::bytes(value)
            } else {
                format!("{value}")
            },
        );
    }
}
