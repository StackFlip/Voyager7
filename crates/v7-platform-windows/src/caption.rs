//! Windows 10+ frame host. HWND properties contain only copied scalar geometry;
//! synchronous nonclient callbacks never borrow the live GPU widget.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::WindowsAndMessaging::{
        DefWindowProcW, GetClientRect, GetCursorPos, GetPropW, GetSystemMenu, IsZoomed,
        NCCALCSIZE_PARAMS, PostMessageW, RemovePropW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE,
        SC_RESTORE, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYCAPTION, SM_CYSIZEFRAME, SendMessageW,
        SetPropW, SystemParametersInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
        WM_ACTIVATE, WM_CANCELMODE, WM_CAPTURECHANGED, WM_LBUTTONUP, WM_NCACTIVATE, WM_NCCALCSIZE,
        WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
        WM_NCRBUTTONDOWN, WM_NCRBUTTONUP, WM_SYSCOMMAND,
    },
};
use windows_sys::w;

pub fn supported() -> bool {
    build() >= 10240
}
pub fn legacy() -> bool {
    let version = build();
    (6000..7602).contains(&version)
}
pub(crate) fn build() -> u32 {
    use core::sync::atomic::{AtomicU32, Ordering};
    static BUILD: AtomicU32 = AtomicU32::new(0);
    let cached = BUILD.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    let version = query_build();
    BUILD.store(version, Ordering::Relaxed);
    version
}
fn query_build() -> u32 {
    // SAFETY: Resolve the stable ntdll ABI without adding a post-Win7 import.
    unsafe {
        use windows_sys::Win32::System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            SystemInformation::OSVERSIONINFOW,
        };
        let module = GetModuleHandleW(w!("ntdll.dll"));
        let Some(address) = GetProcAddress(module, c"RtlGetVersion".as_ptr().cast()) else {
            return 0;
        };
        let query: unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32 =
            core::mem::transmute(address);
        let mut version = OSVERSIONINFOW {
            dwOSVersionInfoSize: core::mem::size_of::<OSVERSIONINFOW>() as u32,
            ..core::mem::zeroed()
        };
        if query(&raw mut version) == 0 {
            version.dwBuildNumber
        } else {
            0
        }
    }
}
pub fn high_contrast() -> bool {
    // SAFETY: Sized system output buffer.
    unsafe {
        use windows_sys::Win32::UI::Accessibility::HIGHCONTRASTW;
        let mut hc = HIGHCONTRASTW {
            cbSize: core::mem::size_of::<HIGHCONTRASTW>() as u32,
            ..core::mem::zeroed()
        };
        SystemParametersInfoW(0x42, hc.cbSize, (&raw mut hc).cast(), 0) != 0 && hc.dwFlags & 1 != 0
    }
}
pub fn enabled(window: HWND) -> bool {
    // SAFETY: Read-only scalar property on a live HWND.
    unsafe { !GetPropW(window, w!("V7Caption")).is_null() }
}
pub fn height() -> i32 {
    height_at(crate::dpi::current())
}
/// The caption height at `dpi`.
pub fn height_at(dpi: u16) -> i32 {
    (i32::from(dpi) * 324 + 480) / 960
}
pub fn button() -> i32 {
    (i32::from(crate::dpi::current()) * 408 + 480) / 960
}
/// The strip's ☰ input span in client x: the Windows 7 application button's
/// slot, or the Windows 10+ ☰ cell. The ☰ never moves (docs/history/w70-2026-11-09.txt).
pub fn app_span() -> (i32, i32) {
    if legacy() {
        (0, crate::glass::app_slot())
    } else {
        (0, button())
    }
}
pub fn layout(window: HWND) -> v7_core::caption::Layout {
    // SAFETY: Read-only client and system metrics.
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(window, &raw mut rect);
        v7_core::caption::Layout {
            width: rect.right,
            height: height(),
            button: button(),
            top: (i32::from(crate::dpi::current()) * 36 + 480) / 960,
            corner: crate::dpi::metric(window, SM_CXSIZEFRAME)
                + crate::dpi::metric(window, SM_CXPADDEDBORDER),
            maximized: IsZoomed(window) != 0,
        }
    }
}
pub fn hit(window: HWND, long: isize) -> i32 {
    // SAFETY: Coordinate conversion and copied property rectangles only.
    unsafe {
        let mut p = POINT {
            x: i32::from(long as i16),
            y: i32::from((long >> 16) as i16),
        };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(window, &raw mut p);
        let interactive = interactive(window, p.x);
        layout(window).hit(p.x, p.y, interactive)
    }
}
pub fn interactive(window: HWND, x: i32) -> bool {
    // SAFETY: Read-only copied hit intervals on the owner HWND.
    unsafe {
        (0..GetPropW(window, w!("V7CaptionRegions")) as usize).any(|i| {
            let left = GetPropW(window, key(i, false).as_ptr()) as isize as i32 - 1;
            let right = GetPropW(window, key(i, true).as_ptr()) as isize as i32 - 1;
            left >= 0 && x >= left && x < right
        })
    }
}
fn key(index: usize, right: bool) -> [u16; 8] {
    [
        86,
        55,
        67,
        (65 + index / 26) as u16,
        (65 + index % 26) as u16,
        if right { 82 } else { 76 },
        0,
        0,
    ]
}

pub fn regions(window: HWND, widget: &v7_tab_strip::Widget) {
    // SAFETY: Publish scalar hit intervals; no widget references escape.
    unsafe {
        let mut intervals = [(-1, -1); 66];
        let mut count = 0;
        let row = widget.layout;
        // No tab in the title bar (`tab_bounds` is None): only "+" and ▾
        // take clicks there; the title and the rest drag, double-click and
        // snap the window as any caption does.
        for i in 0..widget.model.len() {
            if let Some(rect) = widget.tab_bounds(i)
                && let Some(slot) = intervals.get_mut(count)
            {
                *slot = (
                    rect.x.max(row.viewport.x) as i32,
                    rect.right().min(row.row.right()) as i32,
                );
                count += 1;
            }
        }
        let plus = if widget.titled() {
            widget.new_tab_bounds().x
        } else {
            widget
                .model
                .len()
                .checked_sub(1)
                .and_then(|i| widget.tab_bounds(i))
                .map_or(row.viewport.x, |r| r.right() + row.gap)
        };
        if let Some(slot) = intervals.get_mut(count) {
            *slot = (
                plus.max(row.viewport.x) as i32,
                // "+" and the ▾ profile dropdown beside it.
                (plus + row.button + widget.dropdown_width()).min(row.row.right()) as i32,
            );
            count += 1;
        }
        if row.viewport.x > row.row.x
            && !widget.titled()
            && let Some(slot) = intervals.get_mut(count)
        {
            *slot = (row.row.x as i32, row.viewport.x as i32);
            count += 1;
        }
        SetPropW(window, w!("V7CaptionRegions"), count as _);
        for i in 0..count {
            let (left, right) = intervals.get(i).copied().unwrap_or((-1, -1));
            SetPropW(window, key(i, false).as_ptr(), (left + 1) as usize as _);
            SetPropW(window, key(i, true).as_ptr(), (right + 1) as usize as _);
        }
    }
}
fn repaint(window: HWND) {
    // SAFETY: Queued strip-only damage; never starts an idle timer.
    unsafe {
        PostMessageW(window, 0x804b, 0, 0);
    }
}
/// Returns None for the unmodified native path.
#[allow(clippy::too_many_lines)]
pub unsafe fn message(window: HWND, message: u32, word: usize, long: isize) -> Option<isize> {
    // SAFETY: Caller is the HWND callback; message pointers follow the Win32 ABI.
    unsafe {
        if !enabled(window) {
            return None;
        }
        match message {
            WM_NCCALCSIZE => {
                let rect = if word != 0 {
                    core::ptr::addr_of_mut!((*(long as *mut NCCALCSIZE_PARAMS)).rgrc[0])
                } else {
                    long as *mut RECT
                };
                let top = (*rect).top;
                DefWindowProcW(window, message, word, long);
                (*rect).top = top
                    + if IsZoomed(window) != 0 {
                        crate::dpi::metric(window, SM_CYSIZEFRAME)
                            + crate::dpi::metric(window, SM_CXPADDEDBORDER)
                    } else {
                        0
                    };
                Some(0)
            }
            WM_NCHITTEST => {
                let native = DefWindowProcW(window, message, word, long);
                if matches!(native, 10 | 11 | 15 | 16 | 17) {
                    return Some(native);
                }
                Some(hit(window, long) as isize)
            }
            WM_NCACTIVATE => {
                repaint(window);
                Some(DefWindowProcW(window, message, word, -1))
            }
            WM_ACTIVATE | 0x031a | 0x0320 | 0x02e0 => {
                frame(window);
                repaint(window);
                None
            }
            0x0200 if pressed(window) => {
                let mut p = POINT::default();
                GetCursorPos(&raw mut p);
                let at = hit(window, ((p.x & 0xffff) | ((p.y & 0xffff) << 16)) as isize) as usize;
                let hover = if matches!(at, 8 | 9 | 20) { at } else { 0 };
                if GetPropW(window, w!("V7CaptionHover")) as usize != hover {
                    SetPropW(window, w!("V7CaptionHover"), hover as _);
                    repaint(window);
                }
                Some(0)
            }
            WM_NCMOUSEMOVE => {
                let hover = if matches!(word, 8 | 9 | 20) { word } else { 0 };
                if GetPropW(window, w!("V7CaptionHover")) as usize != hover {
                    SetPropW(window, w!("V7CaptionHover"), hover as _);
                    repaint(window);
                }
                let mut track = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                    cbSize: core::mem::size_of::<
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT,
                    >() as u32,
                    dwFlags: 0x12,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&raw mut track);
                None // DefWindowProc receives maximize hover for Win11 Snap Layouts.
            }
            WM_NCRBUTTONDOWN if word == 2 => Some(0),
            WM_NCRBUTTONUP if word == 2 => {
                let command = TrackPopupMenu(
                    GetSystemMenu(window, 0),
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    i32::from(long as i16),
                    i32::from((long >> 16) as i16),
                    0,
                    window,
                    core::ptr::null(),
                );
                if command != 0 {
                    SendMessageW(window, WM_SYSCOMMAND, command as usize, 0);
                }
                Some(0)
            }
            WM_NCMOUSELEAVE => {
                RemovePropW(window, w!("V7CaptionHover"));
                repaint(window);
                None
            }
            WM_NCLBUTTONDOWN if matches!(word, 8 | 9 | 20) => {
                SetPropW(window, w!("V7CaptionPressed"), word as _);
                windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(window);
                repaint(window);
                Some(0)
            }
            WM_LBUTTONUP | WM_NCLBUTTONUP
                if !GetPropW(window, w!("V7CaptionPressed")).is_null() =>
            {
                let pressed = RemovePropW(window, w!("V7CaptionPressed")) as usize;
                let mut point = POINT::default();
                GetCursorPos(&raw mut point);
                let at = hit(
                    window,
                    ((point.x & 0xffff) | ((point.y & 0xffff) << 16)) as isize,
                );
                windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                repaint(window);
                if at as usize == pressed {
                    let command = match pressed {
                        8 => SC_MINIMIZE,
                        9 if IsZoomed(window) != 0 => SC_RESTORE,
                        9 => SC_MAXIMIZE,
                        _ => SC_CLOSE,
                    };
                    PostMessageW(window, WM_SYSCOMMAND, command as usize, 0);
                }
                Some(0)
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                RemovePropW(window, w!("V7CaptionPressed"));
                repaint(window);
                None
            }
            _ => None,
        }
    }
}

/// Keep the restored top pixel on the parent's DWM surface. The child keeps
/// its existing coordinates, so caption hit tests and tab geometry do not move.
pub fn clip_strip(owner: HWND, child: HWND, width: u32, height: u32, resized: bool) {
    // SAFETY: Both HWNDs belong to this strip host. SetWindowRgn owns a successful
    // region; on failure we retain ownership and must delete it.
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn};
        let top = i32::from(enabled(owner) && IsZoomed(owner) == 0);
        if !resized && GetPropW(child, w!("V7FrameTop")) as usize == (top + 1) as usize {
            return;
        }
        let region = CreateRectRgn(0, top, width as i32, height as i32);
        if !region.is_null() {
            if SetWindowRgn(child, region, 1) == 0 {
                DeleteObject(region);
            } else {
                SetPropW(child, w!("V7FrameTop"), (top + 1) as usize as _);
            }
        }
    }
}

/// Caption geometry uses the strip's white mask pixel, with no extra atlas/font.
#[allow(clippy::too_many_lines)] // Four small vector glyphs share one bounded draw pass.
pub fn draw(
    window: HWND,
    widget: &mut v7_tab_strip::Widget,
    (glyphs, label): (Option<&Glyphs>, Option<&Label>),
    hover_menu: bool,
) {
    let row = layout(window);
    let theme = widget.theme;
    widget.instances.insert(
        0,
        v7_gpu_d3d11::Instance {
            rect: [0.0, 0.0, row.width as f32, row.height as f32],
            uv: [0.5 / 2048.0; 4],
            color: [
                f32::from(theme.background[0]) / 255.0,
                f32::from(theme.background[1]) / 255.0,
                f32::from(theme.background[2]) / 255.0,
                1.0,
            ],
        },
    );
    if crate::elevation::shield() {
        status(window, widget, label, row);
    }
    let out = &mut widget.instances;
    let mut quad = |x: f32, y: f32, width: f32, height: f32, color: [u8; 3]| {
        out.push(v7_gpu_d3d11::Instance {
            rect: [x, y, x + width, y + height],
            uv: [0.5 / 2048.0; 4],
            color: [
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
                1.0,
            ],
        });
    };
    // SAFETY: Scalar button state belongs to this HWND; no retained pointer.
    let (hover, pressed) = unsafe {
        (
            GetPropW(window, w!("V7CaptionHover")) as usize,
            GetPropW(window, w!("V7CaptionPressed")) as usize,
        )
    };
    let scale = f32::from(crate::dpi::current()) / 96.0;
    let stroke = v7_core::tab_strip::pixels(scale).max(1.0);
    for (index, code) in [8, 9, 20].into_iter().enumerate() {
        let x = (row.width - row.button * (3 - index as i32)) as f32;
        let mut fg = theme.foreground;
        if hover == code {
            let color = if code == 20 {
                if pressed == code {
                    [180, 0, 0]
                } else {
                    [232, 17, 35]
                }
            } else if pressed == code {
                theme.active
            } else {
                theme.hover
            };
            quad(x, 0.0, row.button as f32, row.height as f32, color);
            if code == 20 {
                fg = [255; 3];
            }
        }
        let cx = v7_core::tab_strip::pixels(x + row.button as f32 / 2.0);
        let cy = v7_core::tab_strip::pixels(row.height as f32 / 2.0);
        let r = v7_core::tab_strip::pixels(5.0 * scale);
        if glyphs.is_some() {
            continue;
        }
        if code == 8 {
            quad(cx - r, cy, r * 2.0, stroke, fg);
        }
        if code == 9 {
            let offset = if row.maximized {
                v7_core::tab_strip::pixels(2.0 * scale)
            } else {
                0.0
            };
            for d in [offset, 0.0] {
                let left = cx - r + d;
                let top = cy - r - d;
                quad(left, top, r * 2.0, stroke, fg);
                quad(left, top, stroke, r * 2.0, fg);
                quad(left + r * 2.0 - stroke, top, stroke, r * 2.0, fg);
                quad(left, top + r * 2.0 - stroke, r * 2.0, stroke, fg);
            }
        }
        if code == 20 {
            for n in -(r as i32)..=r as i32 {
                quad(cx + n as f32, cy + n as f32, stroke, stroke, fg);
                quad(cx + n as f32, cy - n as f32, stroke, stroke, fg);
            }
        }
    }
    // SAFETY: Read-only scalars on this live caption owner.
    let (menu_pressed, menu_focus) = unsafe {
        (
            !GetPropW(window, w!("V7AppMenuPressed")).is_null(),
            !GetPropW(window, w!("V7AppFocus")).is_null(),
        )
    };
    // The ☰ belongs to the tab row, not to the caption buttons: nothing at rest,
    // and a rounded plate centred on the tabs on hover, press (menu open) and
    // keyboard focus, in the tabs' hover colour and the close button's radius.
    let unit = f32::from(crate::dpi::current()) / 8.0;
    let tab_top = v7_core::tab_strip::pixels(unit / 3.0);
    let centre = v7_core::tab_strip::pixels(f32::midpoint(tab_top, row.height as f32));
    let plate_height = v7_core::tab_strip::pixels(24.0 * scale);
    let inset = v7_core::tab_strip::pixels(5.0 * scale);
    let plate = v7_core::tab_strip::Rect::new(
        inset,
        centre - plate_height / 2.0,
        row.button as f32 - inset * 2.0,
        plate_height,
    );
    let radius = unit * 7.0 / 12.0;
    if menu_pressed || menu_focus || hover_menu {
        // Pressed goes one step past the tab hover, to the active tab's colour
        // (the terminal background), as the menu opens from it.
        let fill = if menu_pressed {
            theme.active
        } else {
            theme.hover
        };
        if menu_focus {
            // Keyboard focus only (Alt, or a bound v7_focus_app_menu): a 1 px
            // ring on the plate's own outline.
            pill(&mut quad, plate, radius, theme.foreground);
            let ring = v7_core::tab_strip::Rect::new(
                plate.x + stroke,
                plate.y + stroke,
                plate.width - stroke * 2.0,
                plate.height - stroke * 2.0,
            );
            pill(&mut quad, ring, (radius - stroke).max(0.0), fill);
        } else {
            pill(&mut quad, plate, radius, fill);
        }
    }
    // Three bars in the tab text colour and the "+" button's stroke.
    let cx = row.button as f32 / 2.0;
    for d in [-4.0, 0.0, 4.0] {
        quad(
            v7_core::tab_strip::pixels(cx - 5.0 * scale),
            centre + v7_core::tab_strip::pixels(d * scale),
            v7_core::tab_strip::pixels(10.0 * scale),
            stroke,
            theme.foreground,
        );
    }
    if let Some(glyphs) = glyphs {
        for (index, code) in [8, 9, 20].into_iter().enumerate() {
            let cx = (row.width - row.button * (3 - index as i32)) as f32 + row.button as f32 / 2.0;
            let fg = if code == 20 && hover == code {
                [255; 3]
            } else {
                theme.foreground
            };
            let glyph = match code {
                8 => 0,
                9 if row.maximized => 2,
                9 => 1,
                _ => 3,
            };
            if let Some(instance) = glyphs.instance(glyph, cx, row.height as f32 / 2.0, fg) {
                out.push(instance);
            }
        }
    }
}

/// The elevated status at the right end of the tab row
/// (docs/history/w71-2026-11-09.txt): the shield, and the "Administrator" label while
/// the tabs leave room for it (`v7_core::caption::status`). A status, not a
/// control: no plate, no tooltip, and it drags the window (HTCAPTION, being
/// outside every tab and "+" interval).
///
/// The room is judged from the "+" where the tabs are heading and where they
/// are, whichever is further right. A tab being added hides the label at once,
/// before the "+" slides under it; a tab being closed shows it only once the
/// "+" has cleared it. Each change flips the state once, so it never flickers.
fn status(
    window: HWND,
    widget: &mut v7_tab_strip::Widget,
    label: Option<&Label>,
    row: v7_core::caption::Layout,
) {
    let dpi = crate::dpi::current();
    let layout = widget.layout;
    let plus = (layout.maximum_scroll <= 0.0).then(|| {
        let heading = layout.viewport.x
            + f32::from(layout.count) * layout.pitch()
            + layout.button
            + widget.dropdown_width();
        let slot = heading.max(widget.dropdown_bounds().right());
        // The "+" hover plate is the slot less a third of a unit, centred.
        libm::ceilf(slot - v7_core::tab_strip::pixels(layout.unit / 3.0) * 0.5) as i32
    });
    let width = label.map_or(0, |l| l.width);
    let Some(at) = v7_core::caption::status(row.width, row.button, dpi, width, plus) else {
        return;
    };
    let (top, baseline) = v7_core::caption::status_rows(row.height, dpi);
    let theme = widget.theme;
    shield_glyph(&mut widget.instances, (at.shield, top), theme.foreground);
    if let (Some(x), Some(label)) = (at.label, label) {
        // Secondary text: three quarters of the way from the row to the tab
        // text (Fluent's secondary text is its primary at 61-79 % opacity).
        // 6.3:1 on the dark row, 4.5:1 on the light one. High Contrast keeps
        // the window-text system colour: no blended tones there.
        let color = if high_contrast() {
            theme.foreground
        } else {
            core::array::from_fn(|i| {
                let (text, back) = (
                    u16::from(*theme.foreground.get(i).unwrap_or(&0)),
                    u16::from(*theme.background.get(i).unwrap_or(&0)),
                );
                ((text * 3 + back + 2) / 4) as u8
            })
        };
        label.draw(&mut widget.instances, x, baseline, color);
    }
    // SAFETY: Scalar probe properties on this live caption owner.
    unsafe {
        SetPropW(window, w!("V7AdminShield"), (at.shield + 1) as usize as _);
        SetPropW(
            window,
            w!("V7AdminLabel"),
            at.label.map_or(0, |x| x + 1) as usize as _,
        );
    }
}
/// The administrator shield's outline at `(left, top)`, in the tab text
/// colour (so it dims with the ☰ when the window is inactive, and is the
/// window-text colour in High Contrast). One premultiplied quad per covered
/// pixel.
fn shield_glyph(
    out: &mut alloc::vec::Vec<v7_gpu_d3d11::Instance>,
    (x0, y0): (i32, i32),
    color: [u8; 3],
) {
    let (width, tall, stroke) =
        v7_core::shield::size(v7_core::caption::SHIELD_FLAT, crate::dpi::current());
    for y in 0..tall {
        for x in 0..width {
            let alpha = v7_core::shield::pixel(x, y, width, tall, stroke).outline;
            if alpha <= 0.0 {
                continue;
            }
            let (px, py) = ((x0 + x) as f32, (y0 + y) as f32);
            out.push(v7_gpu_d3d11::Instance {
                rect: [px, py, px + 1.0, py + 1.0],
                uv: [0.5 / 2048.0; 4],
                color: [
                    f32::from(color[0]) / 255.0 * alpha,
                    f32::from(color[1]) / 255.0 * alpha,
                    f32::from(color[2]) / 255.0 * alpha,
                    alpha,
                ],
            });
        }
    }
}
/// A rounded rectangle as one quad per row, the way the tab strip draws its
/// rounded tabs and close-button plate.
fn pill(
    quad: &mut impl FnMut(f32, f32, f32, f32, [u8; 3]),
    r: v7_core::tab_strip::Rect,
    radius: f32,
    color: [u8; 3],
) {
    let radius = radius.min(r.height / 2.0).min(r.width / 2.0);
    for y in 0..r.height as u32 {
        let distance = (y as f32 + 0.5).min(r.height - y as f32 - 0.5);
        let dy = (radius - distance).max(0.0);
        let inset = radius - libm::sqrtf((radius * radius - dy * dy).max(0.0));
        quad(
            r.x + libm::roundf(inset),
            r.y + y as f32,
            (r.width - 2.0 * libm::roundf(inset)).max(0.0),
            1.0,
            color,
        );
    }
}
pub fn pressed(window: HWND) -> bool {
    // SAFETY: Read-only scalar property, owned by the window callback.
    unsafe { !GetPropW(window, w!("V7CaptionPressed")).is_null() }
}
/// Preserve DWM frame policy with an exposed one-pixel top border. Kept
/// dynamic so the Windows 7 path neither loads DWM nor alters its native frame.
pub fn frame(window: HWND) {
    // SAFETY: The DLL remains loaded during the synchronous documented ABI call.
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(w!("dwmapi.dll"));
        if dll.is_null() {
            return;
        }
        if let Some(address) = GetProcAddress(dll, c"DwmSetWindowAttribute".as_ptr().cast()) {
            let set: unsafe extern "system" fn(HWND, u32, *const i32, u32) -> i32 =
                core::mem::transmute(address);
            // The app UI theme (`window-theme`) picks DWM's dark or light
            // frame, which the strip leaves showing at the top edge.
            let dark = i32::from(crate::theme::dark());
            // DWM caches this separately from the application's colour theme.
            // Set it before the first nonclient paint (as Windows Terminal does).
            // Older Win10 builds used attribute 19; both are resolved dynamically.
            if set(window, 20, &raw const dark, 4) < 0 && build() >= 17763 {
                set(window, 19, &raw const dark, 4);
            }
        }
        if let Some(address) = GetProcAddress(dll, c"DwmExtendFrameIntoClientArea".as_ptr().cast())
        {
            let extend: unsafe extern "system" fn(HWND, *const i32) -> i32 =
                core::mem::transmute(address);
            // Extending only one pixel loses the inactive top border on Win10.
            // Extend the native caption height, then expose only its first row.
            let top = crate::dpi::metric(window, SM_CYCAPTION)
                + crate::dpi::metric(window, SM_CYSIZEFRAME)
                + crate::dpi::metric(window, SM_CXPADDEDBORDER);
            let margins = if crate::backdrop::active(window) {
                crate::backdrop::MARGINS
            } else {
                [0, 0, top, 0]
            };
            extend(window, margins.as_ptr());
        }
        FreeLibrary(dll);
    }
}
/// Cloak (hide from the screen, still laid out and painted) or uncloak
/// `window` with `DWMWA_CLOAK`; false where that does not exist (before
/// Windows 8) or failed. Resolved dynamically, like `frame`.
pub(crate) fn cloak(window: HWND, on: bool) -> bool {
    if build() < 9200 {
        return false;
    }
    // SAFETY: The DLL stays loaded across the synchronous documented call.
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(w!("dwmapi.dll"));
        if dll.is_null() {
            return false;
        }
        let mut done = false;
        if let Some(address) = GetProcAddress(dll, c"DwmSetWindowAttribute".as_ptr().cast()) {
            let set: unsafe extern "system" fn(HWND, u32, *const i32, u32) -> i32 =
                core::mem::transmute(address);
            let value = i32::from(on);
            done = set(window, 13, &raw const value, 4) >= 0; // DWMWA_CLOAK
        }
        FreeLibrary(dll);
        done
    }
}
/// Wait for DWM's next composition (`DwmFlush`), so what was painted is
/// what an uncloak shows. Only called where `cloak` succeeded.
pub(crate) fn dwm_flush() {
    // SAFETY: The DLL stays loaded across the synchronous documented call.
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(w!("dwmapi.dll"));
        if dll.is_null() {
            return;
        }
        if let Some(address) = GetProcAddress(dll, c"DwmFlush".as_ptr().cast()) {
            let flush: unsafe extern "system" fn() -> i32 = core::mem::transmute(address);
            flush();
        }
        FreeLibrary(dll);
    }
}

#[derive(Debug)]
pub struct Glyphs(alloc::vec::Vec<v7_text::Bitmap>);
impl Glyphs {
    pub fn load() -> Option<Self> {
        for (file, family) in [
            ("SegoeIcons.ttf", "Segoe Fluent Icons"),
            ("segmdl2.ttf", "Segoe MDL2 Assets"),
        ] {
            let path = alloc::format!("{}\\Fonts\\{}", crate::fonts::environment("WINDIR"), file);
            let Ok(font) = crate::read_file(&path) else {
                continue;
            };
            let mut engine = v7_text::Engine::new(&[&font], v7_text::Limits::default()).ok()?;
            let mut run = v7_text::GlyphRun::new(8);
            let mut masks = alloc::vec::Vec::with_capacity(4);
            for text in ["\u{e921}", "\u{e922}", "\u{e923}", "\u{e8bb}"] {
                engine.shape(
                    text,
                    &v7_text::Attrs::new().family(v7_text::Family::Name(family)),
                    f32::from(crate::dpi::current()) / 9.6,
                    &mut run,
                );
                let glyph = run.glyphs().first()?;
                if glyph.glyph_id() == 0 {
                    return None;
                }
                let mut bitmap = v7_text::Bitmap::new(64 * 64 * 4);
                engine.rasterize(glyph, f32::from(crate::dpi::current()) / 9.6, &mut bitmap);
                if bitmap.width() >= 64 || bitmap.height() >= 64 {
                    return None;
                }
                masks.push(bitmap);
            }
            return Some(Self(masks));
        }
        None
    }
    pub fn atlas(&self, atlas: &mut [u8]) {
        for (i, bitmap) in self.0.iter().enumerate() {
            for y in 0..bitmap.height() {
                for x in 0..bitmap.width() {
                    if let Some(pixel) = atlas.get_mut(((1984 + y) * 2048 + x) as usize + i * 64) {
                        *pixel = bitmap
                            .data()
                            .get((y * bitmap.width() + x) as usize)
                            .copied()
                            .unwrap_or(0);
                    }
                }
            }
        }
    }
    fn instance(
        &self,
        index: usize,
        cx: f32,
        cy: f32,
        color: [u8; 3],
    ) -> Option<v7_gpu_d3d11::Instance> {
        let mask = self.0.get(index)?;
        let w = mask.width() as f32;
        let h = mask.height() as f32;
        let x = v7_core::tab_strip::pixels(cx - w / 2.0);
        let y = v7_core::tab_strip::pixels(cy - h / 2.0);
        Some(v7_gpu_d3d11::Instance {
            rect: [x, y, x + w, y + h],
            uv: [
                index as f32 * 64.0 / 2048.0,
                1984.0 / 2048.0,
                (index as f32 * 64.0 + w) / 2048.0,
                (1984.0 + h) / 2048.0,
            ],
            color: [
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
                1.0,
            ],
        })
    }
}

/// The "Administrator" label of the elevated Windows 10/11 tab row
/// (docs/history/w71-2026-11-09.txt): the tab titles' font (the strip's Segoe UI) at
/// their size, rasterized once into the caption band of the atlas, after the
/// four caption-button glyphs.
#[derive(Debug)]
pub struct Label {
    /// Left edge from the pen origin, top above the baseline, atlas x, mask.
    glyphs: alloc::vec::Vec<(i32, i32, u32, v7_text::Bitmap)>,
    /// Advance width in physical pixels.
    width: i32,
}
impl Label {
    pub fn load(engine: &mut v7_text::Engine, size: f32) -> Option<Self> {
        let mut run = v7_text::GlyphRun::new(32);
        engine.shape(
            "Administrator",
            &v7_text::Attrs::new().family(v7_text::Family::SansSerif),
            size,
            &mut run,
        );
        let mut glyphs = alloc::vec::Vec::with_capacity(run.glyphs().len());
        let (mut width, mut atlas) = (0.0_f32, 256_u32);
        for glyph in run.glyphs() {
            if glyph.glyph_id() == 0 {
                return None;
            }
            let mut bitmap = v7_text::Bitmap::new(64 * 64 * 4);
            engine.rasterize(glyph, size, &mut bitmap);
            if bitmap.width() >= 64 || bitmap.height() >= 64 || atlas + bitmap.width() >= 2048 {
                return None;
            }
            let (ox, oy) = glyph.offset();
            glyphs.push((
                libm::roundf(glyph.x() + ox) as i32 + bitmap.left(),
                libm::roundf(oy) as i32 + bitmap.top(),
                atlas,
                bitmap,
            ));
            atlas += glyphs.last().map_or(0, |g| g.3.width()) + 1;
            width = width.max(glyph.x() + glyph.advance());
        }
        Some(Self {
            glyphs,
            width: libm::ceilf(width) as i32,
        })
    }
    /// Copy the masks into the caption band (rows 1984..2048) of the atlas.
    pub fn atlas(&self, atlas: &mut [u8]) {
        for (_, _, left, bitmap) in &self.glyphs {
            let stride = if bitmap.format() == v7_text::BitmapFormat::Alpha {
                1
            } else {
                4
            };
            for y in 0..bitmap.height() {
                for x in 0..bitmap.width() {
                    let index = ((y * bitmap.width() + x) * stride + stride / 4 * 3) as usize;
                    if let Some(pixel) = atlas.get_mut(((1984 + y) * 2048 + left + x) as usize) {
                        *pixel = bitmap.data().get(index).copied().unwrap_or(0);
                    }
                }
            }
        }
    }
    fn draw(
        &self,
        out: &mut alloc::vec::Vec<v7_gpu_d3d11::Instance>,
        left: i32,
        baseline: i32,
        color: [u8; 3],
    ) {
        for (x, rise, atlas, bitmap) in &self.glyphs {
            let (w, h) = (bitmap.width() as f32, bitmap.height() as f32);
            let (px, py) = ((left + x) as f32, (baseline - rise) as f32);
            out.push(v7_gpu_d3d11::Instance {
                rect: [px, py, px + w, py + h],
                uv: [
                    *atlas as f32 / 2048.0,
                    1984.0 / 2048.0,
                    (*atlas as f32 + w) / 2048.0,
                    (1984.0 + h) / 2048.0,
                ],
                color: [
                    f32::from(color[0]) / 255.0,
                    f32::from(color[1]) / 255.0,
                    f32::from(color[2]) / 255.0,
                    1.0,
                ],
            });
        }
    }
}
