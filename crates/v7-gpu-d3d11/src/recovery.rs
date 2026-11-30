//! GPU-only recovery. CPU uploads survive while every COM reference is released.
use crate::{
    Instance,
    loss_policy::{LossPolicy, device_lost},
    renderer::GpuObjects,
};
use alloc::{boxed::Box, format, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};
use windows_sys::Win32::{
    Foundation::HWND,
    System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
};
/// A layer's last uploads, replayed onto a recreated device.
#[derive(Debug, Default)]
struct Saved {
    atlas: Vec<u8>,
    color: Vec<u8>,
    instances: Vec<Instance>,
}
#[derive(Debug)]
struct State {
    metrics: Rc<Cell<[u64; 6]>>,
    device: Option<GpuObjects>,
    layers: Vec<Saved>,
    /// Placed layer rectangles and the backdrop; empty when unplaced.
    rects: Vec<[u32; 4]>,
    backdrop: [f32; 4],
    selected: usize,
    size: (u32, u32),
    policy: LossPolicy,
    retry: u64,
    attempts: u32,
}
#[derive(Debug)]
pub struct Renderer {
    state: Box<RefCell<State>>,
    window: Option<HWND>,
    pub warp: Cell<bool>,
    pub feature_level: u32,
    pub sync_interval: u32,
    pub metrics: Rc<Cell<[u64; 6]>>,
    pub software_notice: Cell<bool>,
    /// The move to software rendering followed a lost device, as opposed to a
    /// machine that offered no Direct3D 11 hardware when the window was created.
    pub reset: Cell<bool>,
    pub log: Option<fn(&str)>,
    pub diagnostic_log: RefCell<Vec<u8>>,
    /// Hidden probe: inject one loss after this many successful frames.
    pub inject_after: Cell<Option<u64>>,
    alpha: Cell<f32>,
    /// What `paint` clears to where nothing opaque covers the target: 1 for
    /// an opaque window, 0 for a see-through one (`background-opacity`).
    pub clear_alpha: Cell<f32>,
}
impl Renderer {
    /// # Errors
    /// Returns device creation failure after hardware and WARP have been tried.
    pub fn new(window: Option<HWND>, width: u32, height: u32, warp: bool) -> Result<Self, i32> {
        let device = GpuObjects::new(window, width, height, warp).or_else(|code| {
            if warp {
                Err(code)
            } else {
                GpuObjects::new(window, width, height, true)
            }
        })?;
        let software = device.warp;
        let metrics = Rc::new(Cell::new([0; 6]));
        Ok(Self {
            feature_level: device.feature_level,
            warp: Cell::new(software),
            sync_interval: 1,
            metrics: metrics.clone(),
            software_notice: Cell::new(software && !warp),
            reset: Cell::new(false),
            log: None,
            diagnostic_log: RefCell::new(Vec::new()),
            inject_after: Cell::new(None),
            alpha: Cell::new(1.0),
            clear_alpha: Cell::new(1.0),
            window,
            state: Box::new(RefCell::new(State {
                metrics,
                device: Some(device),
                layers: alloc::vec![Saved {
                    instances: Vec::with_capacity(crate::INSTANCE_CAP),
                    ..Saved::default()
                }],
                rects: Vec::new(),
                backdrop: [0.0, 0.0, 0.0, 1.0],
                selected: 0,
                size: (width, height),
                policy: LossPolicy::default(),
                retry: 0,
                attempts: 0,
            })),
        })
    }
    pub fn software_rendering(&self) {
        if !self.warp.replace(true) {
            self.state.borrow_mut().device = None;
        }
    }
    pub fn recovering(&self) -> bool {
        self.state.borrow().device.is_none()
    }
    fn report(&self, message: &str) {
        let mut history = self.diagnostic_log.borrow_mut();
        if history.len() + message.len() <= 65536 {
            history.extend_from_slice(message.as_bytes());
        }
        if let Some(log) = self.log {
            log(message);
        }
    }
    fn restore(&self, s: &mut State) -> Result<(), i32> {
        s.attempts += 1;
        self.report(&format!(
            "D3D recreate attempt={} warp={}\n",
            s.attempts,
            self.warp.get()
        ));
        let mut d = GpuObjects::new(self.window, s.size.0, s.size.1, self.warp.get())?;
        if d.warp && !self.warp.replace(d.warp) {
            self.software_notice.set(true);
            self.reset.set(true);
        }
        d.sync_interval = self.sync_interval;
        if !s.rects.is_empty() {
            d.set_layers(&s.rects, s.backdrop)?;
        }
        for (index, saved) in s.layers.iter().enumerate() {
            if saved.atlas.is_empty() {
                continue;
            }
            d.select(index)?;
            if let Err(code) = d.configure(&saved.atlas, &saved.color, &saved.instances) {
                self.report(&format!(
                    "D3D restore upload {code:08x} GetDeviceRemovedReason={:08x}\n",
                    d.removed_reason()
                ));
                return Err(code);
            }
        }
        d.select(s.selected)?;
        s.device = Some(d);
        Ok(())
    }
    fn run(
        &self,
        mut operation: impl FnMut(&mut GpuObjects, bool) -> Result<(), i32>,
    ) -> Result<(), i32> {
        let mut s = self.state.borrow_mut();
        if now_ms() < s.retry {
            return Ok(());
        }
        for _ in 0..3 {
            let restored = s.device.is_none();
            if s.device.is_none()
                && let Err(code) = self.restore(&mut s)
            {
                self.report(&format!("D3D recreate failed {code:08x}\n"));
                if !self.warp.replace(true) {
                    self.software_notice.set(true);
                }
                s.retry = now_ms() + 1000;
                return Ok(());
            }
            let Some(d) = s.device.as_mut() else {
                return Ok(());
            };
            d.sync_interval = self.sync_interval;
            match operation(d, restored) {
                Ok(()) => {
                    self.metrics.set(d.metrics.get());
                    return Ok(());
                }
                Err(code) if device_lost(code) => {
                    self.report(&format!(
                        "D3D loss {code:08x} GetDeviceRemovedReason={:08x}\n",
                        d.removed_reason()
                    ));
                    let software = s.policy.lost(now_ms());
                    if software && !self.warp.replace(true) {
                        self.software_notice.set(true);
                    }
                    s.device = None;
                }
                Err(code) => return Err(code),
            }
        }
        s.retry = now_ms() + 1000;
        Ok(())
    }
    /// # Errors
    /// Returns non-device-loss upload failures.
    pub fn configure(
        &mut self,
        atlas: &[u8],
        color: &[u8],
        instances: &[Instance],
    ) -> Result<(), i32> {
        {
            let s = self.state.get_mut();
            let saved = s.layers.get_mut(s.selected).ok_or(-1)?;
            saved.atlas.clear();
            saved.atlas.extend_from_slice(atlas);
            saved.color.clear();
            saved.color.extend_from_slice(color);
            saved.instances.clear();
            // Reconfiguration reserves what later frames may upload.
            saved
                .instances
                .reserve(crate::INSTANCE_CAP.max(instances.len()));
            saved.instances.extend_from_slice(instances);
        }
        self.run(|d, _| d.configure(atlas, color, instances))
    }
    /// # Errors
    /// Returns non-device-loss buffer failures.
    pub fn update_instances(&mut self, instances: &[Instance]) -> Result<(), i32> {
        let s = self.state.get_mut();
        let saved = s.layers.get_mut(s.selected).ok_or(-1)?;
        saved.instances.clear();
        saved.instances.extend_from_slice(instances);
        self.run(|d, _| d.update_instances(instances))
    }
    /// Place one layer per rectangle (x, y, width, height) over `backdrop`
    /// (see `GpuObjects::set_layers`).
    /// # Errors
    /// Returns -1 for an invalid placement.
    pub fn set_layers(&mut self, rects: &[[u32; 4]], backdrop: [f32; 4]) -> Result<(), i32> {
        if rects.is_empty() || rects.len() > crate::LAYERS_MAX {
            return Err(-1);
        }
        {
            let s = self.state.get_mut();
            s.rects.clear();
            s.rects.extend_from_slice(rects);
            s.backdrop = backdrop;
            s.layers.truncate(rects.len());
            s.layers.resize_with(rects.len(), Saved::default);
            s.selected = s.selected.min(rects.len() - 1);
        }
        self.run(|d, _| d.set_layers(rects, backdrop))
    }
    /// Route later uploads to layer `index`.
    /// # Errors
    /// Returns -1 for a layer that is not placed.
    pub fn select(&mut self, index: usize) -> Result<(), i32> {
        let s = self.state.get_mut();
        if index >= s.layers.len() {
            return Err(-1);
        }
        s.selected = index;
        self.run(|d, _| d.select(index))
    }
    /// Recreate a lost device now, before the next paint, so callers can
    /// upload what it lacks (images) first.
    /// # Errors
    /// Returns non-device-loss failures.
    pub fn restore_device(&self) -> Result<(), i32> {
        self.run(|_, _| Ok(()))
    }
    /// Whether image `key`'s texture is on the device. After a lost device it
    /// is not, and the caller uploads it again from terminal storage: the
    /// Renderer keeps no CPU copy of any image (ADR 0017).
    #[must_use]
    pub fn has_image(&self, key: u64) -> bool {
        self.state
            .borrow()
            .device
            .as_ref()
            .is_some_and(|d| d.has_image(key))
    }
    /// The largest image side the device takes; larger images are reduced
    /// before upload.
    #[must_use]
    pub fn max_texture_side(&self) -> u32 {
        self.state
            .borrow()
            .device
            .as_ref()
            .map_or(8192, GpuObjects::max_texture_side)
    }
    /// Upload image `key` as premultiplied RGBA8 for every layer to draw.
    /// # Errors
    /// Returns invalid sizes and non-device-loss creation failures.
    pub fn upload_image(
        &mut self,
        key: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), i32> {
        self.run(|d, _| d.upload_image(key, width, height, rgba))
    }
    /// The number of placed layers.
    #[must_use]
    pub fn layers(&self) -> usize {
        self.state.borrow().layers.len()
    }
    /// # Errors
    /// Returns invalid dimensions or non-device-loss resize failures.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), i32> {
        self.state.get_mut().size = (width, height);
        self.run(|d, _| d.resize(width, height))
    }
    /// # Errors
    /// Returns non-device-loss presentation failures.
    pub fn paint(&self) -> Result<(), i32> {
        self.paint_alpha(self.clear_alpha.get())
    }
    /// # Errors
    /// Returns non-device-loss presentation failures.
    pub fn paint_alpha(&self, alpha: f32) -> Result<(), i32> {
        self.alpha.set(alpha);
        self.run(|d, _| {
            let frames = self.metrics.get().first().copied().unwrap_or(0);
            if self.inject_after.get().is_some_and(|n| frames >= n) {
                self.inject_after.set(None);
                return Err(0x887a_0005_u32.cast_signed());
            }
            d.paint_alpha(alpha)
        })?;
        // Publish stable state only once a complete frame has been drawn.
        if let Some(window) = self.window {
            // SAFETY: Box keeps the state stable; Drop removes the property.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SetPropW(
                    window,
                    windows_sys::w!("V7GpuPaint"),
                    core::ptr::from_ref(self.state.as_ref()).cast_mut().cast(),
                );
            }
        }
        let mut s = self.state.borrow_mut();
        if s.device.is_some() {
            s.policy.presented();
        }
        Ok(())
    }
    /// Repaint retained terminal instances during a synchronous native paint.
    /// Returns false when the regular event loop must handle GPU recovery.
    /// # Safety
    /// Must run on the HWND's owning UI thread while its Renderer is alive.
    pub unsafe fn repaint(window: HWND) -> bool {
        // SAFETY: The property points to boxed state owned by this live HWND's
        // Renderer. Reentrant paints during a GPU operation defer to the loop.
        unsafe {
            let raw = windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(
                window,
                windows_sys::w!("V7GpuPaint"),
            ) as *const RefCell<State>;
            let Some(state) = raw.as_ref() else {
                return false;
            };
            let Ok(state) = state.try_borrow() else {
                return false;
            };
            let Some(device) = &state.device else {
                return false;
            };
            if device.paint_alpha(1.0).is_err() {
                return false;
            }
            state.metrics.set(device.metrics.get());
            true
        }
    }
    /// # Errors
    /// Returns readback failures.
    pub fn bitmap(&self) -> Result<Vec<u8>, i32> {
        let size = self.state.borrow().size;
        let mut out = alloc::vec![0;54+size.0 as usize*size.1 as usize*4];
        self.bitmap_into(&mut out)?;
        Ok(out)
    }
    /// # Errors
    /// Returns non-device-loss readback failures.
    pub fn bitmap_into(&self, out: &mut [u8]) -> Result<(), i32> {
        self.run(|d, restored| {
            if restored {
                d.paint_alpha(self.alpha.get())?;
            }
            d.bitmap_into(out)
        })
    }
}
fn now_ms() -> u64 {
    let mut ticks = 0;
    let mut frequency = 0;
    // SAFETY: Valid output pointers, performance counter is available on supported Windows.
    unsafe {
        QueryPerformanceCounter(&raw mut ticks);
        QueryPerformanceFrequency(&raw mut frequency);
    }
    u64::try_from(ticks / (frequency / 1000).max(1)).unwrap_or(0)
}

impl Drop for Renderer {
    fn drop(&mut self) {
        if let Some(window) = self.window {
            // SAFETY: State remains alive until after this property is removed.
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{GetPropW, RemovePropW};
                let key = windows_sys::w!("V7GpuPaint");
                if GetPropW(window, key)
                    == core::ptr::from_ref(self.state.as_ref()).cast_mut().cast()
                {
                    RemovePropW(window, key);
                }
            }
        }
    }
}
