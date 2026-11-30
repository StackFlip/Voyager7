use crate::{
    ATLAS_SIZE, Instance,
    abi::{
        Blend, BlendTarget, Buffer, Com, D3D11CreateDeviceAndSwapChain, Data, Element, Mapped,
        Mode, Rasterizer, Raw, Sample, Sampler, Swap, Texture, check, com,
    },
};
use alloc::vec::Vec;
use core::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr,
};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::{Win32::Foundation::HWND, core::GUID};
const VS: &[u8] = include_bytes!("../shaders/vs.dxbc");
const VS_WARP: &[u8] = include_bytes!("../shaders/vs_warp.dxbc");
const PS: &[u8] = include_bytes!("../shaders/ps.dxbc");
// D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS: small WARP
// batches use less CPU with this worker limit. Hardware keeps standard flags.
const WARP_FLAGS: u32 = 0x8;

/// One placed drawing: its atlases, instances and damage, and where it goes.
#[derive(Debug, Default)]
struct Layer {
    atlas: Com,
    resource: Com,
    color_atlas: Com,
    color_resource: Com,
    instances: Com,
    vertices: Vec<crate::vertices::Vertex>,
    count: u32,
    instance_capacity: usize,
    solid_texel: bool,
    clear_color: Option<[f32; 4]>,
    damage: RefCell<crate::damage::Damage>,
    /// x, y, width, height on the target; None fills it (one layer).
    rect: Option<[u32; 4]>,
    /// The image quads among the instances: index and texture key, in order.
    images: Vec<(u32, u64)>,
}
/// One kitty image's texture (ADR 0017), shared by every layer.
#[derive(Debug)]
struct Image {
    key: u64,
    _texture: Com,
    view: Com,
}
/// All resources remain alive until after submission and readback.
#[derive(Debug)]
pub struct GpuObjects {
    device: Com,
    context: Com,
    swap: Com,
    target: Com,
    view: Com,
    /// CPU-readable copy of `target`, created by the first readback
    /// (`bitmap_into`) and dropped by `resize`; most targets only present.
    staging: Com,
    /// Layer 0 fills the target unless layers are placed (`set_layers`).
    layers: Vec<Layer>,
    /// The layer `configure` and `update_instances` change.
    selected: usize,
    /// Placed layers: the colour between them (split dividers).
    backdrop: [f32; 4],
    /// Placed layers moved: clear and draw every layer in full once.
    placement_dirty: Cell<bool>,
    layout: Com,
    vertex: Com,
    pixel: Com,
    blend: Com,
    sampler: Com,
    /// Bilinear sampling for scaled images.
    linear: Com,
    images: Vec<Image>,
    scissor: Com,
    width: u32,
    height: u32,
    pub feature_level: u32,
    pub warp: bool,
    pub sync_interval: u32,
    pub metrics: Cell<[u64; 6]>,
}
impl GpuObjects {
    /// Create a Windows 7 blt/discard swap chain or an offscreen Surface.
    /// # Errors
    /// Returns the failing D3D HRESULT. Hardware failure falls back to WARP.
    /// # Panics
    /// Panics for zero or excessive dimensions.
    pub fn new(window: Option<HWND>, width: u32, height: u32, warp: bool) -> Result<Self, i32> {
        assert!(width > 0);
        assert!(height > 0);
        assert!(width <= 8192);
        assert!(height <= 8192);
        let mut r = Self {
            device: Com::default(),
            context: Com::default(),
            swap: Com::default(),
            target: Com::default(),
            view: Com::default(),
            staging: Com::default(),
            layers: alloc::vec![Layer::default()],
            selected: 0,
            backdrop: [0.0, 0.0, 0.0, 1.0],
            placement_dirty: Cell::new(false),
            layout: Com::default(),
            vertex: Com::default(),
            pixel: Com::default(),
            blend: Com::default(),
            sampler: Com::default(),
            linear: Com::default(),
            images: Vec::new(),
            scissor: Com::default(),
            width,
            height,
            sync_interval: 1,
            metrics: Cell::new([0; 6]),
            feature_level: 0,
            warp,
        };
        r.create_device(window, warp)?;
        r.limit_frame_latency()?;
        r.create_target()?;
        r.create_pipeline()?;
        r.create_scissor()?;
        Ok(r)
    }
    pub fn removed_reason(&self) -> i32 {
        // SAFETY: ID3D11Device slot 39 is GetDeviceRemovedReason.
        unsafe { com!(self.device.0,39,fn()->i32;) }
    }
    /// Resize the blt buffers after dropping every reference to the old target.
    /// # Errors
    /// Returns the resize or target creation HRESULT.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), i32> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return Err(-1);
        }
        // SAFETY: Unbinding releases context references before ResizeBuffers.
        unsafe {
            com!(self.context.0,33,fn(u32,*const Raw,Raw)->();0,ptr::null(),ptr::null_mut());
        }
        self.view = Com::default();
        self.target = Com::default();
        self.staging = Com::default();
        if !self.swap.0.is_null() {
            // SAFETY: No old backbuffer references survive and dimensions are validated.
            unsafe {
                check(com!(self.swap.0,13,fn(u32,u32,u32,u32,u32)->i32;1,width,height,87,0))?;
            }
        }
        let mut metrics = self.metrics.get();
        metrics[3] += 1;
        self.metrics.set(metrics);
        self.width = width;
        self.height = height;
        for layer in &mut self.layers {
            layer.damage.get_mut().invalidate();
        }
        self.placement_dirty.set(true);
        self.create_target()
    }
    fn create_device(&mut self, window: Option<HWND>, force_warp: bool) -> Result<(), i32> {
        let mut desc = Swap {
            mode: Mode {
                width: self.width,
                height: self.height,
                format: 87,
                ..Mode::default()
            },
            sample: Sample {
                count: 1,
                quality: 0,
            },
            usage: 32,
            count: 1,
            window: window.unwrap_or(ptr::null_mut()),
            windowed: 1,
            effect: 0,
            flags: 0,
        };
        let mut error = -1;
        for driver in [1, 5] {
            // The Win7 bitblt sequential model preserves buffer zero after Present.
            // Hardware retains the original discard model and full redraw path.
            desc.effect = u32::from(driver == 5);
            if force_warp && driver == 1 {
                continue;
            }
            for level in [0xb100, 0xb000, 0xa100, 0xa000] {
                // SAFETY: Output pointers own the returned COM references; descriptor follows DXGI 1.0 ABI.
                error = unsafe {
                    D3D11CreateDeviceAndSwapChain(
                        ptr::null_mut(),
                        driver,
                        ptr::null_mut(),
                        if driver == 5 { WARP_FLAGS } else { 0 },
                        &raw const level,
                        1,
                        7,
                        if window.is_some() {
                            &raw const desc
                        } else {
                            ptr::null()
                        },
                        if window.is_some() {
                            &raw mut self.swap.0
                        } else {
                            ptr::null_mut()
                        },
                        &raw mut self.device.0,
                        &raw mut self.feature_level,
                        &raw mut self.context.0,
                    )
                };
                if error >= 0 {
                    self.warp = driver == 5;
                    return Ok(());
                }
            }
        }
        Err(error)
    }
    fn limit_frame_latency(&self) -> Result<(), i32> {
        let iid = GUID::from_u128(0x77db970f_6276_48ba_ba28_070143b4392c);
        let mut dxgi = Com::default();
        // SAFETY: QueryInterface returns an owned IDXGIDevice1; slot 12 sets its queue cap.
        unsafe {
            let result =
                com!(self.device.0,0,fn(*const GUID,*mut Raw)->i32;&raw const iid,&raw mut dxgi.0);
            if result >= 0 {
                check(com!(dxgi.0,12,fn(u32)->i32;1))?;
            }
        }
        Ok(())
    }
    fn texture(&self, desc: &Texture, data: Option<&Data>) -> Result<Com, i32> {
        let mut out = Com::default();
        // SAFETY: Typed descriptor and optional upload cover the complete texture.
        unsafe {
            check(
                com!(self.device.0,5,fn(*const Texture,*const Data,*mut Raw)->i32;desc,data.map_or(ptr::null(),ptr::from_ref),&raw mut out.0),
            )?;
        }
        Ok(out)
    }
    fn create_target(&mut self) -> Result<(), i32> {
        let desc = Texture {
            width: self.width,
            height: self.height,
            mips: 1,
            arrays: 1,
            format: 87,
            sample: Sample {
                count: 1,
                quality: 0,
            },
            bind: 32,
            ..Texture::default()
        };
        if self.swap.0.is_null() {
            self.target = self.texture(&desc, None)?;
        } else {
            let iid = GUID::from_u128(0x6f15aaf2_d208_4e89_9ab4_489535d34f9c);
            // SAFETY: IDXGISwapChain slot 9 returns an owned ID3D11Texture2D for buffer zero.
            unsafe {
                check(
                    com!(self.swap.0,9,fn(u32,*const GUID,*mut Raw)->i32;0,&raw const iid,&raw mut self.target.0),
                )?;
            }
        }
        // SAFETY: Default RTV describes the target's single mip and compatible format.
        unsafe {
            check(
                com!(self.device.0,9,fn(Raw,*const c_void,*mut Raw)->i32;self.target.0,ptr::null(),&raw mut self.view.0),
            )?;
        }
        Ok(())
    }
    /// The staging texture `bitmap_into` copies `target` into: the target's
    /// description, CPU-readable.
    fn create_staging(&self) -> Result<Com, i32> {
        self.texture(
            &Texture {
                width: self.width,
                height: self.height,
                mips: 1,
                arrays: 1,
                format: 87,
                sample: Sample {
                    count: 1,
                    quality: 0,
                },
                usage: 3,
                bind: 0,
                access: 0x20000,
                misc: 0,
            },
            None,
        )
    }
    fn create_pipeline(&mut self) -> Result<(), i32> {
        let vertex = if self.warp { VS_WARP } else { VS };
        // SAFETY: Precompiled SM4 DXBC blobs and the matching instance layout remain readable through creation.
        unsafe {
            check(
                com!(self.device.0,12,fn(*const u8,usize,Raw,*mut Raw)->i32;vertex.as_ptr(),vertex.len(),ptr::null_mut(),&raw mut self.vertex.0),
            )?;
            check(
                com!(self.device.0,15,fn(*const u8,usize,Raw,*mut Raw)->i32;PS.as_ptr(),PS.len(),ptr::null_mut(),&raw mut self.pixel.0),
            )?;
            self.create_layout(vertex)?;
            let desc = Buffer {
                bytes: self.buffer_bytes(1)?,
                usage: 0,
                bind: 1,
                ..Buffer::default()
            };
            let layer = self.layers.first_mut().ok_or(-1)?;
            check(
                com!(self.device.0,3,fn(*const Buffer,*const Data,*mut Raw)->i32;&raw const desc,ptr::null(),&raw mut layer.instances.0),
            )?;
            layer.instance_capacity = 1;
            let sampler = Sampler {
                filter: 0,
                u: 3,
                v: 3,
                w: 3,
                bias: 0.0,
                anisotropy: 1,
                comparison: 1,
                border: [0.0; 4],
                min: 0.0,
                max: f32::MAX,
            };
            check(
                com!(self.device.0,23,fn(*const Sampler,*mut Raw)->i32;&raw const sampler,&raw mut self.sampler.0),
            )?;
            // D3D11_FILTER_MIN_MAG_MIP_LINEAR, clamped.
            let linear = Sampler {
                filter: 0x15,
                ..sampler
            };
            check(
                com!(self.device.0,23,fn(*const Sampler,*mut Raw)->i32;&raw const linear,&raw mut self.linear.0),
            )?;
            let blend = Blend {
                coverage: 0,
                independent: 0,
                targets: core::array::from_fn(|_| BlendTarget {
                    enable: 1,
                    source: 2,
                    destination: 6,
                    operation: 1,
                    source_alpha: 2,
                    destination_alpha: 6,
                    operation_alpha: 1,
                    mask: 15,
                }),
            };
            check(
                com!(self.device.0,20,fn(*const Blend,*mut Raw)->i32;&raw const blend,&raw mut self.blend.0),
            )?;
        }
        Ok(())
    }
    fn create_layout(&mut self, vertex: &[u8]) -> Result<(), i32> {
        let mut elements = [
            element(c"RECT".as_ptr().cast(), 0),
            element(c"TEXCOORD".as_ptr().cast(), 16),
            element(c"COLOR".as_ptr().cast(), 32),
            element(c"CORNER".as_ptr().cast(), 48),
        ];
        if self.warp {
            for element in &mut elements {
                element.class = 0;
                element.step = 0;
            }
            elements.get_mut(3).ok_or(-1)?.format = 16;
        }
        let count = if self.warp { 4 } else { 3 };
        // SAFETY: The selected shader signature matches the active layout prefix.
        unsafe {
            check(
                com!(self.device.0,11,fn(*const Element,u32,*const u8,usize,*mut Raw)->i32;elements.as_ptr(),count,vertex.as_ptr(),vertex.len(),&raw mut self.layout.0),
            )
        }
    }
    fn buffer_bytes(&self, count: usize) -> Result<u32, i32> {
        let stride = if self.warp {
            size_of::<crate::vertices::Vertex>() * 6
        } else {
            size_of::<Instance>()
        };
        u32::try_from(count.checked_mul(stride).ok_or(-1)?).map_err(|_| -1)
    }
    fn create_scissor(&mut self) -> Result<(), i32> {
        let desc = Rasterizer {
            fill: 3,
            cull: 3,
            counterclockwise: 0,
            depth_bias: 0,
            depth_clamp: 0.0,
            slope_bias: 0.0,
            depth_clip: 1,
            scissor: 1,
            multisample: 0,
            antialiased_line: 0,
        };
        // SAFETY: Standard D3D11 defaults with scissor enabled; slot 22 owns the state.
        unsafe {
            check(
                com!(self.device.0,22,fn(*const Rasterizer,*mut Raw)->i32;&raw const desc,&raw mut self.scissor.0),
            )
        }
    }
    /// Place the layers: one per pixel rectangle (x, y, width, height) on the
    /// target, drawn in order over `backdrop`. Existing layers keep their
    /// uploads; new ones start empty; extra ones are released. One layer
    /// covering the whole target draws exactly as an unplaced one.
    /// # Errors
    /// Returns -1 for no layers, too many, or a rectangle outside the target.
    pub fn set_layers(&mut self, rects: &[[u32; 4]], backdrop: [f32; 4]) -> Result<(), i32> {
        if rects.is_empty() || rects.len() > crate::LAYERS_MAX {
            return Err(-1);
        }
        for rect in rects {
            let [x, y, width, height] = *rect;
            if width == 0 || height == 0 {
                return Err(-1);
            }
            if x.checked_add(width).is_none_or(|r| r > self.width)
                || y.checked_add(height).is_none_or(|b| b > self.height)
            {
                return Err(-1);
            }
        }
        self.layers.truncate(rects.len());
        self.layers.resize_with(rects.len(), Layer::default);
        let full = [0, 0, self.width, self.height];
        let single = rects.len() == 1 && rects.first() == Some(&full);
        for (layer, rect) in self.layers.iter_mut().zip(rects) {
            let wanted = (!single).then_some(*rect);
            if layer.rect != wanted {
                layer.rect = wanted;
                layer.damage.get_mut().invalidate();
            }
        }
        self.backdrop = backdrop;
        self.selected = self.selected.min(self.layers.len() - 1);
        self.placement_dirty.set(true);
        self.evict_images();
        Ok(())
    }
    /// Whether the texture for image `key` is uploaded.
    #[must_use]
    pub fn has_image(&self, key: u64) -> bool {
        self.images.iter().any(|image| image.key == key)
    }
    /// The largest texture side this device takes (feature level 11: 16384).
    #[must_use]
    pub fn max_texture_side(&self) -> u32 {
        if self.feature_level >= 0xb000 {
            16384
        } else {
            8192
        }
    }
    /// Upload image `key`: premultiplied RGBA8, `width * height * 4` bytes.
    /// # Errors
    /// Returns -1 for a size mismatch, too large a side or too many images,
    /// else the creation HRESULT.
    pub fn upload_image(
        &mut self,
        key: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), i32> {
        let side = self.max_texture_side();
        if width == 0 || height == 0 || width > side || height > side {
            return Err(-1);
        }
        let len = usize::try_from(u64::from(width) * u64::from(height) * 4).map_err(|_| -1)?;
        if rgba.len() != len || self.images.len() >= crate::IMAGES_MAX {
            return Err(-1);
        }
        if self.has_image(key) {
            return Ok(());
        }
        let texture = self.texture(
            &Texture {
                width,
                height,
                mips: 1,
                arrays: 1,
                format: 28,
                sample: Sample {
                    count: 1,
                    quality: 0,
                },
                // Immutable, shader resource.
                usage: 1,
                bind: 8,
                ..Texture::default()
            },
            Some(&Data {
                pixels: rgba.as_ptr().cast(),
                pitch: width * 4,
                slice: 0,
            }),
        )?;
        let mut view = Com::default();
        // SAFETY: A default SRV matches the owned RGBA texture.
        unsafe {
            check(
                com!(self.device.0,7,fn(Raw,*const c_void,*mut Raw)->i32;texture.0,ptr::null(),&raw mut view.0),
            )?;
        }
        self.images.push(Image {
            key,
            _texture: texture,
            view,
        });
        // A layer drawing this image changed pixels without changing instances.
        for layer in &mut self.layers {
            if layer.images.iter().any(|(_, k)| *k == key) {
                layer.damage.get_mut().invalidate();
            }
        }
        Ok(())
    }
    /// Release the textures no layer draws.
    fn evict_images(&mut self) {
        let layers = &self.layers;
        self.images.retain(|image| {
            layers
                .iter()
                .any(|l| l.images.iter().any(|(_, k)| *k == image.key))
        });
    }
    /// Route `configure` and `update_instances` to layer `index`.
    /// # Errors
    /// Returns -1 for a layer that is not placed.
    pub fn select(&mut self, index: usize) -> Result<(), i32> {
        if index >= self.layers.len() {
            return Err(-1);
        }
        self.selected = index;
        Ok(())
    }
    /// The selected layer's size: its rectangle, else the target.
    fn layer_size(&self, layer: &Layer) -> (u32, u32) {
        layer
            .rect
            .map_or((self.width, self.height), |r| (r[2], r[3]))
    }
    /// Upload the complete immutable frame during initialization/reconfiguration.
    /// # Errors
    /// Returns a D3D resource creation HRESULT.
    /// # Panics
    /// Panics if the atlas or instance cap is violated.
    pub fn configure(
        &mut self,
        atlas: &[u8],
        color: &[u8],
        instances: &[Instance],
    ) -> Result<(), i32> {
        assert_eq!(atlas.len(), (ATLAS_SIZE * ATLAS_SIZE) as usize);
        let desc = Texture {
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            mips: 1,
            arrays: 1,
            format: 61,
            sample: Sample {
                count: 1,
                quality: 0,
            },
            bind: 8,
            ..Texture::default()
        };
        let atlas_texture = self.texture(
            &desc,
            Some(&Data {
                pixels: atlas.as_ptr().cast(),
                pitch: ATLAS_SIZE,
                slice: 0,
            }),
        )?;
        assert_eq!(color.len(), 256 * 256 * 4);
        let color_texture = self.texture(
            &Texture {
                width: 256,
                height: 256,
                format: 28,
                ..desc
            },
            Some(&Data {
                pixels: color.as_ptr().cast(),
                pitch: 256 * 4,
                slice: 0,
            }),
        )?;
        let mut color_resource = Com::default();
        let mut resource = Com::default();
        // SAFETY: Default SRVs match the owned R8 and RGBA textures.
        unsafe {
            check(
                com!(self.device.0,7,fn(Raw,*const c_void,*mut Raw)->i32;color_texture.0,ptr::null(),&raw mut color_resource.0),
            )?;
            check(
                com!(self.device.0,7,fn(Raw,*const c_void,*mut Raw)->i32;atlas_texture.0,ptr::null(),&raw mut resource.0),
            )?;
        }
        let layer = self.layers.get_mut(self.selected).ok_or(-1)?;
        layer.atlas = atlas_texture;
        layer.color_atlas = color_texture;
        layer.color_resource = color_resource;
        layer.resource = resource;
        layer.solid_texel = atlas.first() == Some(&255);
        layer.damage.get_mut().invalidate();
        let mut metrics = self.metrics.get();
        metrics[4] += 1;
        self.metrics.set(metrics);
        self.update_instances(instances)
    }
    /// Upload a prepared prefix; WARP expands it into a bounded triangle list.
    /// # Errors
    /// Returns an invalid-capacity error.
    pub fn update_instances(&mut self, instances: &[Instance]) -> Result<(), i32> {
        let warp = self.warp;
        let stride_bytes = self.buffer_bytes(1)?;
        let mut layer = core::mem::take(self.layers.get_mut(self.selected).ok_or(-1)?);
        let result = self.upload(&mut layer, instances, warp, stride_bytes);
        if let Some(slot) = self.layers.get_mut(self.selected) {
            *slot = layer;
        }
        self.evict_images();
        result
    }
    fn upload(
        &self,
        layer: &mut Layer,
        instances: &[Instance],
        warp: bool,
        stride_bytes: u32,
    ) -> Result<(), i32> {
        let clear_color = opaque_backdrop(instances, layer.solid_texel);
        let (source, bytes) = if warp {
            crate::vertices::expand(&mut layer.vertices, instances)?;
            (
                layer.vertices.as_ptr().cast::<c_void>(),
                core::mem::size_of_val(layer.vertices.as_slice()),
            )
        } else {
            (
                instances.as_ptr().cast::<c_void>(),
                core::mem::size_of_val(instances),
            )
        };
        if instances.len() > layer.instance_capacity {
            let desc = Buffer {
                bytes: u32::try_from(instances.len())
                    .ok()
                    .and_then(|n| n.checked_mul(stride_bytes))
                    .ok_or(-1)?,
                usage: 0,
                bind: 1,
                ..Buffer::default()
            };
            let mut buffer = Com::default();
            // SAFETY: Descriptor is initialized and output owns the returned buffer.
            unsafe {
                check(
                    com!(self.device.0,3,fn(*const Buffer,*const Data,*mut Raw)->i32;&raw const desc,ptr::null(),&raw mut buffer.0),
                )?;
            }
            layer.instances = buffer;
            layer.instance_capacity = instances.len();
        }
        if !instances.is_empty() {
            let size = u32::try_from(bytes).map_err(|_| -1)?;
            let region = [0_u32, 0, 0, size, 1, 1];
            // SAFETY: The byte box and input slice describe the same initialized buffer prefix.
            unsafe {
                com!(self.context.0,48,fn(Raw,u32,*const c_void,*const c_void,u32,u32)->();layer.instances.0,0,region.as_ptr().cast(),source,0,0);
            }
        }
        let mut metrics = self.metrics.get();
        metrics[5] += 1;
        self.metrics.set(metrics);
        layer.count = u32::try_from(instances.len()).map_err(|_| -1)?;
        layer.clear_color = clear_color;
        layer.images.clear();
        for (index, instance) in instances.iter().enumerate() {
            if let Some(key) = instance.image_key() {
                layer
                    .images
                    .push((u32::try_from(index).map_err(|_| -1)?, key));
            }
        }
        let (width, height) = self.layer_size(layer);
        layer
            .damage
            .get_mut()
            .prepare(instances, width, height, warp && clear_color.is_some());
        Ok(())
    }
    /// Draw with an explicit clear alpha for an offscreen glass surface.
    /// # Errors
    /// Returns the failing presentation HRESULT.
    pub fn paint_alpha(&self, alpha: f32) -> Result<(), i32> {
        let stride = if self.warp { 56_u32 } else { 48_u32 };
        let topology = if self.warp { 4 } else { 5 };
        // SAFETY: All bound objects belong to this device and outlive GPU submission.
        unsafe {
            com!(self.context.0,33,fn(u32,*const Raw,Raw)->();1,&raw const self.view.0,ptr::null_mut());
            com!(self.context.0,17,fn(Raw)->();self.layout.0);
            com!(self.context.0,24,fn(u32)->();topology);
            com!(self.context.0,11,fn(Raw,*const Raw,u32)->();self.vertex.0,ptr::null(),0);
            com!(self.context.0,9,fn(Raw,*const Raw,u32)->();self.pixel.0,ptr::null(),0);
            com!(self.context.0,10,fn(u32,u32,*const Raw)->();0,1,&raw const self.sampler.0);
            com!(self.context.0,35,fn(Raw,*const f32,u32)->();self.blend.0,ptr::null(),u32::MAX);
            if self.layers.iter().any(|l| l.rect.is_some()) {
                self.draw_layers(stride)?;
            } else if let Some(layer) = self.layers.first() {
                self.bind(layer, stride, [0, 0, self.width, self.height])?;
                let clear = layer.clear_color.unwrap_or([0.0, 0.0, 0.0, alpha]);
                self.draw_damage(layer, &clear);
            }
            self.present()?;
            for layer in &self.layers {
                layer.damage.borrow_mut().commit();
            }
        }
        self.placement_dirty.set(false);
        Ok(())
    }
    /// Present and record its timing.
    unsafe fn present(&self) -> Result<(), i32> {
        if self.swap.0.is_null() {
            return Ok(());
        }
        let mut start = 0;
        let mut end = 0;
        let mut frequency = 0;
        // SAFETY: The swap chain belongs to this device; counters are writable.
        unsafe {
            QueryPerformanceCounter(&raw mut start);
            let result = com!(self.swap.0,8,fn(u32,u32)->i32;self.sync_interval,0);
            QueryPerformanceCounter(&raw mut end);
            QueryPerformanceFrequency(&raw mut frequency);
            check(result)?;
        }
        let mut metrics = self.metrics.get();
        metrics[0] += 1;
        metrics[1] = u64::try_from((end - start) * 1_000_000 / frequency.max(1)).unwrap_or(0);
        metrics[2] = metrics[2].max(metrics[1]);
        self.metrics.set(metrics);
        Ok(())
    }
    /// Bind one layer's instances and atlases and map its NDC to `rect`.
    unsafe fn bind(&self, layer: &Layer, stride: u32, rect: [u32; 4]) -> Result<(), i32> {
        let offset = 0_u32;
        let [x, y, width, height] = rect;
        let viewport = [
            f32::from(u16::try_from(x).map_err(|_| -1)?),
            f32::from(u16::try_from(y).map_err(|_| -1)?),
            f32::from(u16::try_from(width).map_err(|_| -1)?),
            f32::from(u16::try_from(height).map_err(|_| -1)?),
            0.0,
            1.0,
        ];
        // SAFETY: The layer's buffer and views belong to this device.
        unsafe {
            com!(self.context.0,44,fn(u32,*const f32)->();1,viewport.as_ptr());
            com!(self.context.0,18,fn(u32,u32,*const Raw,*const u32,*const u32)->();0,1,&raw const layer.instances.0,&raw const stride,&raw const offset);
            com!(self.context.0,8,fn(u32,u32,*const Raw)->();0,2,[layer.resource.0,layer.color_resource.0].as_ptr());
        }
        Ok(())
    }
    /// Placed layers, one draw each (one per damaged band on WARP). After a
    /// placement change every layer draws in full over the cleared backdrop;
    /// otherwise an unchanged layer is skipped, which the Windows 7 bitblt
    /// sequential swap effect allows because it keeps buffer zero.
    unsafe fn draw_layers(&self, stride: u32) -> Result<(), i32> {
        let full = self.placement_dirty.get() || !self.warp;
        // SAFETY: All state, instance ranges and scissors belong to this target.
        unsafe {
            if full {
                com!(self.context.0,43,fn(Raw)->();ptr::null_mut());
                com!(self.context.0,50,fn(Raw,*const f32)->();self.view.0,self.backdrop.as_ptr());
            } else {
                com!(self.context.0,43,fn(Raw)->();self.scissor.0);
            }
            for layer in &self.layers {
                let Some(rect) = layer.rect else {
                    continue;
                };
                self.bind(layer, stride, rect)?;
                let damage = layer.damage.borrow();
                if full
                    || !damage.initialized()
                    || layer.clear_color.is_none()
                    || !layer.images.is_empty()
                {
                    if !full {
                        let scissor = [
                            i32::try_from(rect[0]).map_err(|_| -1)?,
                            i32::try_from(rect[1]).map_err(|_| -1)?,
                            i32::try_from(rect[0] + rect[2]).map_err(|_| -1)?,
                            i32::try_from(rect[1] + rect[3]).map_err(|_| -1)?,
                        ];
                        com!(self.context.0,45,fn(u32,*const i32)->();1,scissor.as_ptr());
                    }
                    self.draw_span(layer, 0, layer.count);
                    continue;
                }
                let origin = [rect[0].cast_signed(), rect[1].cast_signed()];
                for (band, draws) in damage.batches() {
                    let scissor = [
                        band[0] + origin[0],
                        band[1] + origin[1],
                        band[2] + origin[0],
                        band[3] + origin[1],
                    ];
                    com!(self.context.0,45,fn(u32,*const i32)->();1,scissor.as_ptr());
                    for [first, count] in draws {
                        self.draw_range(*first, *count);
                    }
                }
            }
        }
        Ok(())
    }
    unsafe fn draw_damage(&self, layer: &Layer, clear: &[f32; 4]) {
        let damage = layer.damage.borrow();
        let full = [0, 0, self.width.cast_signed(), self.height.cast_signed()];
        // Damage follows instances, not texture contents: images draw in full.
        let partial = self.warp
            && layer.clear_color.is_some()
            && layer.images.is_empty()
            && damage.initialized()
            && damage.rectangles() != [full];
        // SAFETY: All state, instance ranges and scissors belong to this target.
        unsafe {
            if partial {
                com!(self.context.0,43,fn(Raw)->();self.scissor.0);
                for (rectangle, draws) in damage.batches() {
                    com!(self.context.0,45,fn(u32,*const i32)->();1,rectangle.as_ptr());
                    // The opaque first quad clears this band before glyphs blend.
                    for [first, count] in draws {
                        self.draw_range(*first, *count);
                    }
                }
            } else {
                com!(self.context.0,43,fn(Raw)->();ptr::null_mut());
                com!(self.context.0,50,fn(Raw,*const f32)->();self.view.0,clear.as_ptr());
                let first = u32::from(layer.clear_color.is_some());
                self.draw_span(layer, first, layer.count.saturating_sub(first));
            }
        }
    }
    /// Draw `count` instances from `first`, binding each image quad's own
    /// texture and the linear sampler for that quad alone. An image whose
    /// texture is missing (after a lost device, until it is uploaded again)
    /// is skipped.
    unsafe fn draw_span(&self, layer: &Layer, first: u32, count: u32) {
        let end = first.saturating_add(count);
        let mut at = first;
        // SAFETY: The caller bound this layer; every range is within its prefix.
        unsafe {
            for &(index, key) in &layer.images {
                if index < at || index >= end {
                    continue;
                }
                if index > at {
                    self.draw_range(at, index - at);
                }
                if let Some(image) = self.images.iter().find(|image| image.key == key) {
                    com!(self.context.0,8,fn(u32,u32,*const Raw)->();1,1,&raw const image.view.0);
                    com!(self.context.0,10,fn(u32,u32,*const Raw)->();0,1,&raw const self.linear.0);
                    self.draw_range(index, 1);
                    com!(self.context.0,8,fn(u32,u32,*const Raw)->();1,1,&raw const layer.color_resource.0);
                    com!(self.context.0,10,fn(u32,u32,*const Raw)->();0,1,&raw const self.sampler.0);
                }
                at = index + 1;
            }
            if end > at {
                self.draw_range(at, end - at);
            }
        }
    }
    unsafe fn draw_range(&self, first: u32, count: u32) {
        // SAFETY: Upload caps WARP's quad count; every range is within its prefix.
        unsafe {
            if self.warp {
                com!(self.context.0,13,fn(u32,u32)->();count * 6,first * 6);
            } else {
                com!(self.context.0,21,fn(u32,u32,u32,u32)->();4,count,0,first);
            }
        }
    }
    /// Read into a preallocated BMP buffer, avoiding allocation during strip frames.
    /// # Errors
    /// Returns Map failure or invalid buffer dimensions.
    pub fn bitmap_into(&mut self, out: &mut [u8]) -> Result<(), i32> {
        let bytes = self
            .width
            .checked_mul(self.height)
            .and_then(|n| n.checked_mul(4))
            .ok_or(-1)?;
        if out.len() != 54 + bytes as usize {
            return Err(-1);
        }
        bmp_header(out, self.width, self.height, bytes)?;
        if self.staging.0.is_null() {
            self.staging = self.create_staging()?;
        }
        let mut mapped = Mapped::default();
        // SAFETY: Staging matches target dimensions, is CPU-readable, and is unmapped after copying each pitched row.
        unsafe {
            com!(self.context.0,47,fn(Raw,Raw)->();self.staging.0,self.target.0);
            check(
                com!(self.context.0,14,fn(Raw,u32,u32,u32,*mut Mapped)->i32;self.staging.0,0,1,0,&raw mut mapped),
            )?;
            for (row, dest) in out
                .get_mut(54..)
                .ok_or(-1)?
                .chunks_exact_mut(self.width as usize * 4)
                .enumerate()
            {
                dest.copy_from_slice(core::slice::from_raw_parts(
                    mapped.data.cast::<u8>().add(row * mapped.pitch as usize),
                    dest.len(),
                ));
            }
            com!(self.context.0,15,fn(Raw,u32)->();self.staging.0,0);
        }
        Ok(())
    }
}
// A fully opaque, solid, full-target first quad overwrites the preceding clear.
// Folding it into that clear retains identical UNORM color/alpha and glyph order.
#[allow(
    clippy::float_cmp,
    reason = "Only exact full-target solid quads may replace the clear."
)]
fn opaque_backdrop(instances: &[Instance], white: bool) -> Option<[f32; 4]> {
    let first = instances.first()?;
    (white
        && first.rect == [-1.0, 1.0, 1.0, -1.0]
        && first.uv == [0.5 / 2048.0; 4]
        && first.color[3] == 1.0
        && first.color.iter().all(|value| (0.0..=1.0).contains(value)))
    .then_some(first.color)
}

fn element(name: *const u8, offset: u32) -> Element {
    Element {
        name,
        index: 0,
        format: 2,
        slot: 0,
        offset,
        class: 1,
        step: 1,
    }
}
fn bmp_header(out: &mut [u8], width: u32, height: u32, bytes: u32) -> Result<(), i32> {
    out.get_mut(..2).ok_or(-1)?.copy_from_slice(b"BM");
    for (offset, value) in [
        (2, 54 + bytes),
        (10, 54),
        (14, 40),
        (18, width),
        (22, 0_u32.wrapping_sub(height)),
        (34, bytes),
    ] {
        out.get_mut(offset..offset + 4)
            .ok_or(-1)?
            .copy_from_slice(&value.to_le_bytes());
    }
    out.get_mut(26..30)
        .ok_or(-1)?
        .copy_from_slice(&[1, 0, 32, 0]);
    Ok(())
}
