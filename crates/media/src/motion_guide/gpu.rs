//! The graphics-card path of the Rust guide renderer: the reference
//! engine's Direct3D 11 path (`renderer.cpp` + `preview.hlsl`) ported to
//! wgpu and WGSL through spike #606. wgpu picks Direct3D 12 on Windows
//! (WARP when there is no graphics card), Vulkan on Linux, Metal on a Mac.
//! Up to four frames are in flight, as the reference's four staging
//! textures.

use bardo_domain::{FrameConstants as Constants, GuideTriangle as Triangle};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Bytes of one triangle as the shader reads it (`api.hpp`).
const TRIANGLE_BYTES: u64 = 44;
/// Bytes of the frame's constants as the shader reads them.
const CONSTANTS_BYTES: u64 = 128;

/// Why the graphics card could not draw.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub(super) struct GpuError(pub(super) String);

type Result<T> = std::result::Result<T, GpuError>;

fn fail(what: &str, error: impl std::fmt::Debug) -> GpuError {
    GpuError(format!("{what}: {error:?}"))
}

/// The triangles in the shader's layout, little-endian as every target
/// wgpu draws on.
fn triangle_bytes(tris: &[Triangle], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(tris.len() * TRIANGLE_BYTES as usize);
    for t in tris {
        for x in t.a {
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.extend_from_slice(&t.color.to_le_bytes());
        for x in t.b {
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.extend_from_slice(&t.group.to_le_bytes());
        for x in t.c {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
}

/// The constants in the shader's layout, with the shadow flag given.
fn constant_bytes(c: &Constants, shadow: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(CONSTANTS_BYTES as usize);
    for q in [
        c.origin,
        c.forward,
        c.horizontal,
        c.vertical,
        c.sun,
        c.low,
        c.high,
    ] {
        for x in q {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    for w in [c.layer, shadow, c.pad[0], c.pad[1]] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out
}

/// The device's first reported trouble, as an error.
fn check(trouble: &Trouble) -> Result<()> {
    match trouble.lock().unwrap_or_else(|e| e.into_inner()).take() {
        Some(error) => Err(GpuError(error)),
        None => Ok(()),
    }
}

/// What wgpu offers: the adapter it would draw with, before any device.
pub(super) struct Adapter {
    adapter: wgpu::Adapter,
    pub(super) name: String,
    /// Only a software device (WARP, llvmpipe): the processor path is
    /// faster there (spike timings).
    pub(super) software: bool,
}

impl Adapter {
    /// The best adapter wgpu finds, or `None` when it finds none.
    pub(super) fn find() -> Option<Adapter> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .ok()?;
        let info = adapter.get_info();
        Some(Adapter {
            name: format!("{} ({:?})", info.name, info.backend),
            software: info.device_type == wgpu::DeviceType::Cpu,
            adapter,
        })
    }

    /// Whether it can hold a picture this size.
    pub(super) fn fits(&self, width: u32, height: u32) -> bool {
        let most = self.adapter.limits().max_texture_dimension_2d;
        width <= most && height <= most
    }
}

pub(super) struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    padded_row: u32,
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    sky: wgpu::RenderPipeline,
    surface: wgpu::RenderPipeline,
    main_constants: wgpu::Buffer,
    shadow_constants: wgpu::Buffer,
    main_group: wgpu::BindGroup,
    shadow_group: wgpu::BindGroup,
    mesh: Option<wgpu::Buffer>,
    ring: Vec<Slot>,
    next: usize,
    staging: Vec<u8>,
    /// What the device reported outside any call's result (out of memory,
    /// a lost device): wgpu's default for it is a panic.
    trouble: Trouble,
}

type Trouble = std::sync::Arc<std::sync::Mutex<Option<String>>>;

/// Frames kept in flight, as the reference's four staging textures.
const RING: usize = 4;

type Mapped = std::sync::mpsc::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>;

struct Slot {
    buffer: wgpu::Buffer,
    pending: Option<(wgpu::SubmissionIndex, Mapped)>,
}

impl Gpu {
    pub(super) fn new(adapter: &Adapter, width: u32, height: u32) -> Result<Gpu> {
        let adapter = &adapter.adapter;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("motion guide"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| fail("no device", e))?;
        let trouble = Trouble::default();
        let report = std::sync::Arc::clone(&trouble);
        device.on_uncaptured_error(std::sync::Arc::new(move |error: wgpu::Error| {
            let mut slot = report.lock().unwrap_or_else(|e| e.into_inner());
            slot.get_or_insert_with(|| error.to_string());
        }));
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("guide.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Float32x3, 3 => Uint32, 4 => Float32x3];
        let pipeline = |vs: &str, fs: &str, buffers: &[wgpu::VertexBufferLayout], test: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(test),
                    depth_compare: Some(if test {
                        wgpu::CompareFunction::Greater
                    } else {
                        wgpu::CompareFunction::Always
                    }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sky = pipeline("screen", "sky", &[], false);
        let surface = pipeline(
            "draw",
            "surface",
            &[wgpu::VertexBufferLayout {
                array_stride: TRIANGLE_BYTES,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attrs,
            }],
            true,
        );
        let uniform = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: CONSTANTS_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let main_constants = uniform("camera");
        let shadow_constants = uniform("shadow camera");
        let group = |b: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: b.as_entire_binding(),
                }],
            })
        };
        let main_group = group(&main_constants);
        let shadow_group = group(&shadow_constants);
        let padded_row = (width * 4).div_ceil(256) * 256;
        let ring = (0..RING)
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("readback"),
                    size: padded_row as u64 * height as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                pending: None,
            })
            .collect();
        check(&trouble)?;
        Ok(Gpu {
            color_view: color.create_view(&Default::default()),
            depth_view: depth.create_view(&Default::default()),
            color,
            device,
            queue,
            width,
            height,
            padded_row,
            sky,
            surface,
            main_constants,
            shadow_constants,
            main_group,
            shadow_group,
            mesh: None,
            ring,
            next: 0,
            staging: Vec::new(),
            trouble,
        })
    }

    /// Draws one frame. Up to `RING` frames stay in flight: once the ring
    /// is full, each call returns the oldest frame (width × height × 3 RGB).
    pub(super) fn frame(&mut self, cam: &Constants, tris: &[Triangle]) -> Result<Option<Vec<u8>>> {
        let slot = self.next % RING;
        let done = if self.ring[slot].pending.is_some() {
            Some(self.collect(slot)?)
        } else {
            None
        };
        let mut staging = std::mem::take(&mut self.staging);
        triangle_bytes(tris, &mut staging);
        let bytes: &[u8] = &staging;
        if !bytes.is_empty()
            && self
                .mesh
                .as_ref()
                .is_none_or(|m| m.size() < bytes.len() as u64)
        {
            self.mesh = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("triangles"),
                size: (bytes.len() as u64).max(4 << 20),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(m) = &self.mesh
            && !bytes.is_empty()
        {
            self.queue.write_buffer(m, 0, bytes);
        }
        self.queue
            .write_buffer(&self.main_constants, 0, &constant_bytes(cam, 0));
        let shadows = cam.sun[3] > 0.0 && cam.layer == 0;
        if shadows {
            self.queue
                .write_buffer(&self.shadow_constants, 0, &constant_bytes(cam, 1));
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(0, &self.main_group, &[]);
            pass.draw(0..3, 0..1);
            if let Some(m) = &self.mesh
                && !tris.is_empty()
            {
                let n = tris.len() as u32;
                pass.set_pipeline(&self.surface);
                pass.set_vertex_buffer(0, m.slice(..bytes.len() as u64));
                if shadows {
                    pass.set_bind_group(0, &self.shadow_group, &[]);
                    pass.draw(0..3, 0..n);
                }
                pass.set_bind_group(0, &self.main_group, &[]);
                pass.draw(0..3, 0..n);
            }
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.ring[slot].buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.staging = staging;
        let index = self.queue.submit([enc.finish()]);
        check(&self.trouble)?;
        let (tx, rx) = std::sync::mpsc::channel();
        self.ring[slot]
            .buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
        self.ring[slot].pending = Some((index, rx));
        self.next += 1;
        Ok(done)
    }

    /// The frames still in flight, oldest first.
    pub(super) fn finish(&mut self) -> Result<Vec<Vec<u8>>> {
        let mut out = vec![];
        for k in 0..RING {
            let slot = (self.next + k) % RING;
            if self.ring[slot].pending.is_some() {
                out.push(self.collect(slot)?);
            }
        }
        Ok(out)
    }

    fn collect(&mut self, slot: usize) -> Result<Vec<u8>> {
        let (index, mapped) = self.ring[slot]
            .pending
            .take()
            .ok_or_else(|| GpuError("no frame in this slot".into()))?;
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            })
            .map_err(|e| fail("waiting for the frame", e))?;
        check(&self.trouble)?;
        mapped
            .recv()
            .map_err(|e| fail("the frame was never mapped", e))?
            .map_err(|e| fail("reading the frame back", e))?;
        let buffer = &self.ring[slot].buffer;
        let (w, h) = (self.width as usize, self.height as usize);
        let mut rgb = vec![0; w * h * 3];
        {
            let data = buffer.slice(..).get_mapped_range();
            for y in 0..h {
                let row = &data[y * self.padded_row as usize..][..w * 4];
                let out = &mut rgb[y * w * 3..][..w * 3];
                for x in 0..w {
                    out[3 * x..3 * x + 3].copy_from_slice(&row[4 * x..4 * x + 3]);
                }
            }
        }
        buffer.unmap();
        Ok(rgb)
    }
}
