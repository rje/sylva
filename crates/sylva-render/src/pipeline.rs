//! `wgpu 30` instanced PBR+SSS rendering pipeline for headless PNG contact sheets
//! and live `sylva-studio` viewport rendering.

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use image::RgbaImage;
use sylva_core::{GeneratedAsset, ImageBuf, MeshData, PlantGraph};
use wgpu::util::DeviceExt;

/// Pictures get a finer shadow map than the studio's live view. In a coarse one the needles of a tall tree do not shade each other.
fn shadow_size(target: wgpu::TextureFormat) -> u32 {
    if target == HDR_FORMAT { 8192 } else { 4096 }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 3],
    wind_w: f32,
    sky: [f32; 4],
    /// `TEXCOORD_2` and `TEXCOORD_3` of the exports. Row 65535 stands for something that is not part of the plant and never moves.
    held: [[u16; 2]; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    m0: [f32; 4],
    m1: [f32; 4],
    m2: [f32; 4],
    m3: [f32; 4],
    tint: [f32; 4],
    sky: [f32; 4],
    /// How the wind carries a placed part. Below 0 for a mesh whose vertices know that themselves.
    wind: [f32; 4],
}

/// Twin of `SylvaWind` in wind.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WindUniform {
    dir: [f32; 3],
    speed: f32,
    delay: f32,
    time: f32,
    size: f32,
    gain: f32,
    seed: u32,
    base: u32,
    pad: [u32; 2],
}

impl Instance {
    fn identity() -> Self {
        Self {
            m0: [1.0, 0.0, 0.0, 0.0],
            m1: [0.0, 1.0, 0.0, 0.0],
            m2: [0.0, 0.0, 1.0, 0.0],
            m3: [0.0, 0.0, 0.0, 1.0],
            tint: [1.0, 1.0, 1.0, 0.999],
            sky: [0.0, 0.0, 0.0, 1.0],
            wind: [-1.0, 0.0, 0.0, 0.0],
        }
    }

    fn from_mat4_proto(m: Mat4, tint: Vec3, occ: f32, proto_id: f32, sky: glam::Vec4) -> Self {
        let cols = m.to_cols_array_2d();
        Self {
            m0: cols[0],
            m1: cols[1],
            m2: cols[2],
            m3: cols[3],
            tint: [tint.x, tint.y, tint.z, proto_id + 0.999 * occ.clamp(0.0, 1.0)],
            sky: sky.to_array(),
            wind: [-1.0, 0.0, 0.0, 0.0],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobalsUniform {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    sun_dir: [f32; 4],
    cam_pos: [f32; 4],
    sss_color: [f32; 4],
    flags: [f32; 4],
    diag: [f32; 4],
    bark_base: [f32; 4],
    crown_c: [f32; 4],
    crown_h: [f32; 4],
    imp: [f32; 4],
    look: LookUniform,
}

/// `LookLight` as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct LookUniform {
    /// 1 with a look, tones, softness of their edges, how dark hollows are.
    how: [f32; 4],
    shade: [f32; 4],
    sun: [f32; 4],
    low_sky: [f32; 4],
    high_sky: [f32; 4],
    ground: [f32; 4],
}

impl LookUniform {
    fn of(light: Option<&sylva_core::LookLight>) -> Self {
        let Some(l) = light else { return Self::default() };
        let four = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
        Self { how: [1.0, l.steps as f32, l.edge, l.hollow], shade: [l.shade[0], l.shade[1], l.shade[2], l.cast], sun: four(l.sun), low_sky: [l.sky[0][0], l.sky[0][1], l.sky[0][2], l.haze * 0.01], high_sky: four(l.sky[1]), ground: four(l.ground) }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DiagMode {
    #[default]
    PbrSss = 0,
    WireframeDensity = 1,
    PrototypeClusters = 2,
    BranchOrderSkel = 3,
    VoxelLightOcclusion = 4,
    /// The surface's own colour, without any light.
    Albedo = 5,
    /// Direction of the surface and distance from the eye, to find edges in.
    Edges = 6,
}

/// In a scene, gaps that get an ink line are shares of this much of the distance: what is twice as far is drawn half as finely.
const INK_GROWS: f32 = 1.1;

/// How a plant is looked at and lit, as seen from the plant.
#[derive(Clone, Copy)]
struct Stage {
    view_proj: Mat4,
    light_vp: Mat4,
    sun_dir: Vec3,
    eye: Vec3,
    fov_y_deg: f32,
    /// In a scene, metres to one of the plant's own.
    size: f32,
    /// Half a picture to the right and up, and straight on, for the sky of a scene.
    sides: Option<[Vec3; 3]>,
    /// How far away in the shadow map its own parts are at most.
    own: f32,
    inked: bool,
    clouds: f32,
}

/// What to draw of a plant, and whether over what is there.
#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Alone,
    Shadow { first: bool },
    Colour { first: bool },
}

/// One thing in a scene: which of them, where it stands, and how it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub what: usize,
    /// Turned, moved and sized the same in all directions.
    pub at: Mat4,
    pub drawn: Representation,
    /// Shadows from farther away than this, in metres, are another thing's.
    pub own: f32,
    /// Whether ink lines go round it, in a look that has them. Thousands of tufts would turn black.
    pub inked: bool,
}

/// Which representation of the plant to draw.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Representation {
    /// Instanced opaque prototypes (what a Nanite-style engine renders).
    #[default]
    Instanced,
    /// Discrete LOD mesh `0..=3`.
    Lod(usize),
    /// Hemi-octahedral impostor.
    Impostor,
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_y_deg: f32,
}

#[derive(Clone, Debug)]
pub struct RenderSceneSettings {
    pub sun_azimuth_deg: f32,
    pub sun_elevation_deg: f32,
    pub sun_intensity: f32,
    /// A sky full of cloud, and how much brighter than a clear one: 0 is clear.
    pub cloud: f32,
    pub show_mannequin: bool,
    pub show_ground: bool,
    pub hide_foliage: bool,
    /// Seconds.
    pub wind_time: f32,
    /// Metres per second, blowing toward +X.
    pub wind_speed: f32,
    pub diag_mode: DiagMode,
    pub dark_backdrop: bool,
    pub representation: Representation,
    /// Render only the plant over transparent black, without fog (for masks and measurements).
    pub isolate: bool,
    /// In a scene: how far from the middle of the picture shadows are drawn, in metres.
    pub shadow_reach: Option<f32>,
}

impl Default for RenderSceneSettings {
    fn default() -> Self {
        Self {
            sun_azimuth_deg: 42.0,
            sun_elevation_deg: 44.0,
            sun_intensity: 2.8,
            cloud: 0.0,
            show_mannequin: true,
            show_ground: true,
            hide_foliage: false,
            wind_time: 0.0,
            wind_speed: 0.0,
            diag_mode: DiagMode::PbrSss,
            dark_backdrop: false,
            representation: Representation::Instanced,
            isolate: false,
            shadow_reach: None,
        }
    }
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
}

/// Wood, foliage and accent meshes of a prototype, then its instance buffer and instance count.
type GpuProto = (Option<GpuMesh>, Option<GpuMesh>, Option<GpuMesh>, wgpu::Buffer, u32);

pub struct GpuAsset {
    light: Option<sylva_core::LookLight>,
    /// Tells uploads apart, for as long as the program runs.
    id: u64,
    /// By material. The builders of soft plants mark some of a body as leaf; it is drawn with the bark all the same.
    skeleton: [GpuMesh; 3],
    debris: Option<GpuMesh>,
    bones_overlay: GpuMesh,
    identity_inst: wgpu::Buffer,
    protos: Vec<GpuProto>,
    bark_bind: wgpu::BindGroup,
    foliage_bind: wgpu::BindGroup,
    accent_bind: wgpu::BindGroup,
    bark_tint: Vec3,
    leaf_tint: Vec3,
    sss_color: Vec3,
    bark_rough: f32,
    leaf_rough: f32,
    bounds_min: Vec3,
    bounds_max: Vec3,
    mannequin_inst: wgpu::Buffer,
    mannequin_pos: Vec3,
    use_scale_rod: bool,
    crown: Option<sylva_core::CrownField>,
    /// Bark, foliage and accent parts of each discrete LOD.
    lods: Vec<[GpuMesh; 3]>,
    card_bind: Option<wgpu::BindGroup>,
    /// Textures, then centre and radius, then the share of depth-map shading.
    impostor: Option<(wgpu::BindGroup, [f32; 4], f32)>,
    /// The table of limbs, and the moment.
    wind_bind: wgpu::BindGroup,
    wind_buf: wgpu::Buffer,
}

impl GpuAsset {
    pub fn supports(&self, r: Representation) -> bool {
        match r {
            Representation::Instanced => true,
            Representation::Lod(i) => i < self.lods.len(),
            Representation::Impostor => self.impostor.is_some(),
        }
    }
}

pub struct ViewportTarget {
    pub width: u32,
    pub height: u32,
    pub color_tex: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
}

/// A picture as light, before exposure. See [`SylvaRenderer::render_samples`].
pub struct Samples {
    width: u32,
    height: u32,
    raw: Vec<u8>,
}

impl Samples {
    /// Each pixel of the smaller picture shows the mean light of what is covered under it, then exposed and weighted by coverage.
    pub fn image(&self, width: u32, height: u32) -> RgbaImage {
        let mut out = RgbaImage::new(width, height);
        // The samples whose middle lies in a pixel.
        let from = |i: u32, few: u32, many: u32| (2 * i * many + few - 1) / (2 * few);
        for (i, px) in out.pixels_mut().enumerate() {
            let (x, y) = (i as u32 % width, i as u32 / width);
            let (columns, rows) = (from(x, width, self.width)..from(x + 1, width, self.width), from(y, height, self.height)..from(y + 1, height, self.height));
            let (mut light, mut alpha) = ([0.0f32; 3], 0.0f32);
            for sy in rows.clone() {
                let row = (sy * self.width) as usize * 8;
                for p in self.raw[row + columns.start as usize * 8..row + columns.end as usize * 8].as_chunks::<8>().0 {
                    let v = |c: usize| half_to_f32(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]]));
                    let a = v(3);
                    if a > 0.0 {
                        alpha += a;
                        for (c, l) in light.iter_mut().enumerate() {
                            *l += v(c) * a;
                        }
                    }
                }
            }
            let cover = alpha / (rows.len() * columns.len()).max(1) as f32;
            let [r, g, b] = light.map(|v| (to_display(v / alpha.max(1e-6)) * cover * 255.0).round() as u8);
            px.0 = [r, g, b, (cover * 255.0).round() as u8];
        }
        out
    }
}

/// All that a shadow map in still air depends on: the plant, how the sun looks at it, how it is drawn, whether its leaves and the figure beside
/// it are there.
type ShadowOf = (u64, Mat4, Representation, bool, bool);

pub struct SylvaRenderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// What the shadow map holds, if it can serve again.
    shadow_of: std::sync::Mutex<Option<ShadowOf>>,
    target_format: wgpu::TextureFormat,
    #[allow(dead_code)]
    globals_bgl: wgpu::BindGroupLayout,
    mat_bgl: wgpu::BindGroupLayout,
    wind_bgl: wgpu::BindGroupLayout,
    globals_buf: wgpu::Buffer,
    globals_buf_foliage: wgpu::Buffer,
    globals_buf_accent: wgpu::Buffer,
    globals_buf_ground: wgpu::Buffer,
    globals_buf_ref: wgpu::Buffer,
    globals_bg_bark: wgpu::BindGroup,
    globals_bg_shadow: wgpu::BindGroup,
    globals_bg_foliage: wgpu::BindGroup,
    globals_bg_accent: wgpu::BindGroup,
    globals_bg_ground: wgpu::BindGroup,
    globals_bg_ref: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_pipe: wgpu::RenderPipeline,
    shadow_alpha_pipe: wgpu::RenderPipeline,
    main_pipe: wgpu::RenderPipeline,
    main_pipe_foliage: wgpu::RenderPipeline,
    main_pipe_xray: wgpu::RenderPipeline,
    sky_pipe: wgpu::RenderPipeline,
    impostor_pipe: wgpu::RenderPipeline,
    impostor_shadow_pipe: wgpu::RenderPipeline,
    mat_sampler: wgpu::Sampler,
    ground_mesh: GpuMesh,
    ground_inst: wgpu::Buffer,
    mannequin_mesh: GpuMesh,
    scale_rod_mesh: GpuMesh,
    white_bind: wgpu::BindGroup,
}

/// Scene light, for pictures that are averaged down before tone mapping.
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

impl SylvaRenderer {
    /// A renderer without a window, for pictures: light is averaged before tone mapping.
    pub fn new_headless() -> Result<Self> {
        Self::headless(HDR_FORMAT)
    }

    /// A renderer without a window whose targets are ready to show, for drawing inside a user interface.
    pub fn new_headless_display() -> Result<Self> {
        Self::headless(wgpu::TextureFormat::Rgba8Unorm)
    }

    fn headless(format: wgpu::TextureFormat) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .context("No GPU adapter available for headless wgpu rendering")?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("sylva_headless_device"),
            ..Default::default()
        }))
        .context("Failed to request wgpu device")?;

        Self::from_device_queue(device, queue, format)
    }

    pub fn from_device_queue(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sylva_shader"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("wind.wgsl"), include_str!("shader.wgsl")).into()),
        });

        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });

        let mat_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mat_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_map"),
            size: wgpu::Extent3d {
                width: shadow_size(target_format),
                height: shadow_size(target_format),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&Default::default());
        let shadow_smp = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });

        let zero_g = GlobalsUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            light_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            sun_dir: [0.5, 0.7, 0.5, 2.5],
            cam_pos: [0.0, 5.0, 12.0, 0.0],
            sss_color: [0.3, 0.5, 0.1, 0.0],
            flags: [0.0, 0.0, 0.9, 0.45],
            diag: [0.0; 4],
            bark_base: [0.21, 0.16, 0.11, 1.0],
            crown_c: [0.0; 4],
            crown_h: [0.0; 4],
            imp: [0.0, 0.0, 0.0, 1.0],
            look: LookUniform::default(),
        };
        let mk_gbuf = |label| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::bytes_of(&zero_g),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        };
        let globals_buf = mk_gbuf("globals_bark");
        let globals_buf_foliage = mk_gbuf("globals_foliage");
        let globals_buf_accent = mk_gbuf("globals_accent");
        let globals_buf_ground = mk_gbuf("globals_ground");
        let globals_buf_ref = mk_gbuf("globals_ref");

        let mk_gbg = |buf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("globals_bg"),
                layout: &globals_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&shadow_smp) },
                ],
            })
        };
        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_bg_shadow = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals_bg_shadow"),
            layout: &shadow_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });
        let globals_bg_bark = mk_gbg(&globals_buf);
        let globals_bg_foliage = mk_gbg(&globals_buf_foliage);
        let globals_bg_accent = mk_gbg(&globals_buf_accent);
        let globals_bg_ground = mk_gbg(&globals_buf_ground);
        let globals_bg_ref = mk_gbg(&globals_buf_ref);

        let buffer = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let wind_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wind_bgl"),
            entries: &[buffer(0, wgpu::BufferBindingType::Storage { read_only: true }), buffer(1, wgpu::BufferBindingType::Uniform)],
        });

        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_pl"),
            bind_group_layouts: &[Some(&shadow_bgl), None, Some(&wind_bgl)],
            immediate_size: 0,
        });
        let shadow_alpha_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_alpha_pl"),
            bind_group_layouts: &[Some(&shadow_bgl), Some(&mat_bgl), Some(&wind_bgl)],
            immediate_size: 0,
        });
        let main_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("main_pl"),
            bind_group_layouts: &[Some(&globals_bgl), Some(&mat_bgl), Some(&wind_bgl)],
            immediate_size: 0,
        });
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky_pl"),
            bind_group_layouts: &[Some(&globals_bgl)],
            immediate_size: 0,
        });

        let vbuf_layouts = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x3,
                    2 => Float32x2,
                    3 => Float32x3,
                    4 => Float32,
                    10 => Float32x4,
                    12 => Unorm16x2,
                    13 => Unorm16x2,
                ],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    5 => Float32x4,
                    6 => Float32x4,
                    7 => Float32x4,
                    8 => Float32x4,
                    9 => Float32x4,
                    11 => Float32x4,
                    14 => Float32x4,
                ],
            }),
        ];

        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_pipe"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &vbuf_layouts,
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let shadow_alpha_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_alpha_pipe"),
            layout: Some(&shadow_alpha_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &vbuf_layouts,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_shadow_alpha"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let hdr = [("HDR", f64::from(u8::from(target_format == HDR_FORMAT))), ("SHADOW_PX", f64::from(shadow_size(target_format)))];
        let to_target = || wgpu::PipelineCompilationOptions { constants: &hdr, ..Default::default() };
        let mk_main = |label, cull| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&main_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &vbuf_layouts,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: to_target(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let main_pipe = mk_main("main_pipe_solid", None);
        let main_pipe_foliage = mk_main("main_pipe_foliage", None);
        let main_pipe_xray = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("main_pipe_xray"),
            layout: Some(&main_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &vbuf_layouts,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: to_target(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky_pipe"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sky"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sky"),
                compilation_options: to_target(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let mk_impostor = |label, layout, vs, fs, color: bool| {
            let targets = [Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: to_target(),
                    targets: if color { &targets } else { &[] },
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(if color { wgpu::CompareFunction::Greater } else { wgpu::CompareFunction::Less }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let impostor_pipe = mk_impostor("impostor_pipe", &main_layout, "vs_impostor", "fs_impostor", true);
        let impostor_shadow_pipe =
            mk_impostor("impostor_shadow_pipe", &shadow_alpha_layout, "vs_impostor_shadow", "fs_impostor_shadow", false);

        let ground_mesh = upload_mesh(&device, &build_ground_plane(65.0));
        let ground_inst = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ground_inst"),
            contents: bytemuck::bytes_of(&Instance::identity()),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mannequin_mesh = upload_mesh(&device, &build_mannequin_180cm());
        let scale_rod_mesh = upload_mesh(&device, &build_scale_rod_50cm());

        let mut white = ImageBuf::new(2, 2);
        let mut flat_n = ImageBuf::new(2, 2);
        let mut def_orm = ImageBuf::new(2, 2);
        for y in 0..2 {
            for x in 0..2 {
                white.set_rgba(x, y, 255, 255, 255, 255);
                flat_n.set_rgba(x, y, 128, 128, 255, 255);
                def_orm.set_rgba(x, y, 255, 190, 0, 255);
            }
        }
        let white_bind = upload_material_bg(&device, &queue, &mat_bgl, &mat_sampler, [&white, &flat_n, &def_orm, &white]);

        Ok(Self {
            device,
            queue,
            shadow_of: Default::default(),
            target_format,
            globals_bgl,
            mat_bgl,
            wind_bgl,
            globals_buf,
            globals_buf_foliage,
            globals_buf_accent,
            globals_buf_ground,
            globals_buf_ref,
            globals_bg_bark,
            globals_bg_shadow,
            globals_bg_foliage,
            globals_bg_accent,
            globals_bg_ground,
            globals_bg_ref,
            shadow_view,
            shadow_pipe,
            shadow_alpha_pipe,
            main_pipe,
            main_pipe_foliage,
            main_pipe_xray,
            sky_pipe,
            impostor_pipe,
            impostor_shadow_pipe,
            mat_sampler,
            ground_mesh,
            ground_inst,
            mannequin_mesh,
            scale_rod_mesh,
            white_bind,
        })
    }

    pub fn create_target(&self, width: u32, height: u32) -> ViewportTarget {
        let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vp_color"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());
        let depth_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vp_depth"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());
        ViewportTarget {
            width: width.max(1),
            height: height.max(1),
            color_tex,
            color_view,
            depth_view,
        }
    }

    pub fn upload_asset(&self, asset: &GeneratedAsset) -> GpuAsset {
        // Drafts and other programs' models come without measured light; a smooth crown stands in for it.
        let crown = sylva_core::CrownField::measure(asset);
        let skeleton = [0u8, 1, 2].map(|m| upload_lit(&self.device, &asset.skeleton_mesh.split_by_material(m), crown));
        let bones_overlay = upload_mesh(&self.device, &build_bones_overlay_mesh(&asset.graph.skeleton));
        let identity_inst = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("id_inst"),
            contents: bytemuck::bytes_of(&Instance::identity()),
            usage: wgpu::BufferUsages::VERTEX,
        });

        // Bucket OrganInstanceTable rows by proto_id for hardware instancing
        let pcount = asset.prototypes.len();
        let mut buckets: Vec<Vec<Instance>> = vec![Vec::new(); pcount];
        let org = asset.organs();
        for i in 0..org.len() {
            let pid = org.proto_id[i].0 as usize;
            if pid < pcount {
                let part = Instance::from_mat4_proto(
                    org.matrix(i),
                    org.colour(i),
                    org.occlusion_rank[i],
                    pid as f32,
                    org.sky.get(i).copied().or(crown.map(|c| glam::Vec4::W * c.ambient(org.position[i]))).unwrap_or(glam::Vec4::W),
                );
                let wind = if asset.wind.is_still() { part.wind } else { asset.wind.organ(i).to_vec4().to_array() };
                buckets[pid].push(Instance { wind, ..part });
            }
        }

        let mut protos = Vec::with_capacity(pcount);
        for (pi, proto) in asset.prototypes.iter().enumerate() {
            let rows = &buckets[pi];
            if rows.is_empty() {
                continue;
            }
            let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("proto_inst"),
                contents: bytemuck::cast_slice(rows),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let wood = (!proto.wood.is_empty()).then(|| upload_mesh(&self.device, &proto.wood));
            let fol = (!proto.foliage.is_empty()).then(|| upload_mesh(&self.device, &proto.foliage));
            let acc = (!proto.accent.is_empty()).then(|| upload_mesh(&self.device, &proto.accent));
            protos.push((wood, fol, acc, ibuf, rows.len() as u32));
        }

        let mut white_sss = ImageBuf::new(2, 2);
        for y in 0..2 {
            for x in 0..2 {
                white_sss.set_rgba(x, y, 200, 200, 200, 255);
            }
        }
        let bark_bind = upload_material_bg(&self.device, &self.queue, &self.mat_bgl, &self.mat_sampler, [&asset.textures.bark_albedo, &asset.textures.bark_normal, &asset.textures.bark_orm, &white_sss]);
        let foliage_bind = upload_material_bg(&self.device, &self.queue, &self.mat_bgl, &self.mat_sampler, [&asset.textures.leaf_albedo, &asset.textures.leaf_normal, &asset.textures.leaf_orm, &asset.textures.leaf_sss]);
        let t = &asset.textures;
        let mut through = ImageBuf::new(1, 1);
        through.data[..3].fill((asset.accent_through() * 255.0).round() as u8);
        let accent_bind = upload_material_bg(&self.device, &self.queue, &self.mat_bgl, &self.mat_sampler, [&t.accent_albedo, &t.accent_normal, &t.accent_orm, &through]);

        let (m_pos, use_scale_rod, _) = scale_reference(&asset.graph);
        let m_mat = Mat4::from_translation(m_pos);
        let mannequin_inst = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mannequin_inst"),
            contents: bytemuck::bytes_of(&Instance::from_mat4_proto(m_mat, Vec3::ONE, 1.0, 0.0, glam::Vec4::W)),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let debris = if !asset.debris_mesh.is_empty() {
            Some(upload_mesh(&self.device, &asset.debris_mesh))
        } else {
            None
        };

        let mut lods = Vec::new();
        let mut card_bind = None;
        let mut impostor = None;
        if let Some(set) = &asset.lods {
            for l in &set.levels {
                lods.push([0u8, 1, 2].map(|m| upload_lit(&self.device, &l.mesh.split_by_material(m), crown)));
            }
            if let (true, Some(a), Some(n), Some(o), Some(t)) =
                (set.uses_alpha_cards, &set.lod_card_albedo, &set.lod_card_normal, &set.lod_card_orm, &set.lod_card_sss)
            {
                card_bind = Some(upload_material_bg(&self.device, &self.queue, &self.mat_bgl, &self.mat_sampler, [a, n, o, t]));
            }
            if let (Some(a), Some(n), Some(d), Some(o), Some(t), Some(sun)) = (
                &set.impostor_atlas,
                &set.impostor_normal_os,
                &set.impostor_depth,
                &set.impostor_orm,
                &set.impostor_sss,
                &set.impostor_sun,
            ) {
                let mut nd = n.clone();
                for (dst, src) in nd.data.as_chunks_mut::<4>().0.iter_mut().zip(d.data.as_chunks::<4>().0) {
                    dst[3] = src[0];
                }
                // Impostors are never metal: the free channel carries light transmission.
                let mut o = o.clone();
                for (dst, src) in o.data.as_chunks_mut::<4>().0.iter_mut().zip(t.data.as_chunks::<4>().0) {
                    dst[2] = src[0];
                }
                let bg = upload_material_bg(&self.device, &self.queue, &self.mat_bgl, &self.mat_sampler, [a, &nd, &o, sun]);
                let c = set.impostor_meta.center_m;
                impostor = Some((bg, [c[0], c[1], c[2], set.impostor_meta.radius_m], set.impostor_meta.depth_shadow));
            }
        }

        let wind_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wind"),
            size: std::mem::size_of::<WindUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let rows = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("wind_rows"),
            contents: bytemuck::cast_slice(&asset.wind.flat()),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let wind_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wind_bind"),
            layout: &self.wind_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: rows.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wind_buf.as_entire_binding() },
            ],
        });

        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        GpuAsset {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            light: asset.light,
            wind_bind,
            wind_buf,
            crown,
            lods,
            card_bind,
            impostor,
            skeleton,
            debris,
            bones_overlay,
            identity_inst,
            protos,
            bark_bind,
            foliage_bind,
            accent_bind,
            bark_tint: asset.bark_tint,
            leaf_tint: asset.leaf_tint,
            sss_color: asset.leaf_sss_tint,
            bark_rough: asset.bark_roughness,
            leaf_rough: asset.leaf_roughness,
            bounds_min: asset.graph.bounds_min,
            bounds_max: asset.graph.bounds_max,
            mannequin_inst,
            mannequin_pos: m_pos,
            use_scale_rod,
        }
    }

    pub fn render_to_target(
        &self,
        gpu: &GpuAsset,
        cam: &Camera,
        target: &ViewportTarget,
        settings: &RenderSceneSettings,
    ) {
        let aspect = target.width as f32 / target.height.max(1) as f32;
        let view = look_at_rh(cam.eye, cam.target, Vec3::Y);
        let proj = {
            let far = ((cam.eye - cam.target).length() * 3.0).max(220.0);
            // Reversed: 1 at the eye, 0 far away. Otherwise the far side of a distant twig shows through its near side.
            perspective_rh(cam.fov_y_deg.to_radians(), aspect, far, 0.005)
        };
        let view_proj = proj * view;

        let az = settings.sun_azimuth_deg.to_radians();
        let el = settings.sun_elevation_deg.to_radians();
        let sun_dir = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize();

        // The shadow map fits what casts shadows, whether that is an oak or a 6 cm succulent: a map wider or
        // deeper than the plant needs a bias as big as the leaves, and their shadows vanish.
        let mid = (gpu.bounds_min + gpu.bounds_max) * 0.5;
        let mut full_ext = (gpu.bounds_max - gpu.bounds_min).length() * 0.53 + 0.01;
        if settings.show_mannequin {
            let half = if gpu.use_scale_rod { 0.28 } else { 0.95 };
            full_ext = full_ext.max((gpu.mannequin_pos + Vec3::Y * half - mid).length() + half);
        }
        let deep = full_ext * 2.1;
        let lview = look_at_rh(mid + sun_dir * deep, mid, Vec3::Y);
        // The whole plant in every view: a map cropped to the view leaves a straight edge on the ground. But no more than the plant: across, a tall
        // tree is a third of its height, and there the needles need the pixels. A little room is left for wind.
        let half = (gpu.bounds_max - gpu.bounds_min) * 0.5;
        let across = |axis: glam::Vec4| (axis.truncate().abs().dot(half) * 1.06 + 0.01).min(full_ext);
        let (mut w, mut h) = (across(lview.row(0)), across(lview.row(1)));
        if settings.show_mannequin {
            (w, h) = (full_ext, full_ext);
        }
        let lproj = orthographic_rh(-w, w, -h, h, 0.0, deep * 2.0);
        let light_vp = lproj * lview;
        let stage = Stage { view_proj, light_vp, sun_dir, eye: cam.eye, fov_y_deg: cam.fov_y_deg, size: 1.0, sides: None, own: 0.0, inked: true, clouds: 0.0 };
        self.draw(gpu, &stage, target, settings, Pass::Alone);
    }

    /// Draws things that stand together into one picture, under one sun. `settings` may not ask for the figure or the ground.
    pub fn render_scene(&self, things: &[GpuAsset], placed: &[Placed], cam: &Camera, width: u32, height: u32, clouds: f32, settings: &RenderSceneSettings) -> Result<RgbaImage> {
        anyhow::ensure!(self.target_format == HDR_FORMAT && !placed.is_empty(), "a scene needs a renderer made with new_headless, and something in it");
        let (w, h) = (width * 2, height * 2);
        let target = self.create_target(w, h);
        let aspect = width as f32 / height as f32;
        let view = look_at_rh(cam.eye, cam.target, Vec3::Y);
        let view_proj = perspective_rh(cam.fov_y_deg.to_radians(), aspect, 4000.0, 0.03) * view;
        let (az, el) = (settings.sun_azimuth_deg.to_radians(), settings.sun_elevation_deg.to_radians());
        let sun_dir = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize();
        // The shadow map takes in what lies round the middle of the picture. The farther, the coarser; what is beyond it lies in the sun.
        let near = (cam.target - cam.eye).length();
        let forward = (cam.target - cam.eye) / near.max(1e-3);
        let reach = settings.shadow_reach.unwrap_or(near * 1.2);
        let mid = cam.eye + forward * reach * 0.8;
        let deep = reach * 6.0 + 200.0;
        let light_vp = orthographic_rh(-reach, reach, -reach, reach, 0.0, 2.0 * deep) * look_at_rh(mid + sun_dir * deep, mid, Vec3::Y);
        let tan = (cam.fov_y_deg.to_radians() * 0.5).tan();
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let sides = [right * tan * aspect, right.cross(forward) * tan, forward];
        let quiet = RenderSceneSettings { show_mannequin: false, show_ground: false, isolate: false, ..settings.clone() };
        let shot = |p: &Placed, settings: &RenderSceneSettings, pass: Pass| {
            let back = p.at.inverse();
            let stage = Stage {
                view_proj: view_proj * p.at,
                light_vp: light_vp * p.at,
                sun_dir: back.transform_vector3(sun_dir).normalize(),
                eye: back.transform_point3(cam.eye),
                fov_y_deg: cam.fov_y_deg,
                size: p.at.x_axis.truncate().length(),
                sides: Some(sides),
                own: (p.own / (2.0 * deep)).max(1e-6),
                inked: p.inked,
                clouds,
            };
            self.draw(&things[p.what], &stage, &target, &RenderSceneSettings { representation: p.drawn, ..settings.clone() }, pass);
        };
        let all = |settings: &RenderSceneSettings| {
            for (i, p) in placed.iter().enumerate() {
                shot(p, settings, Pass::Colour { first: i == 0 });
            }
        };
        for (i, p) in placed.iter().enumerate() {
            shot(p, &quiet, Pass::Shadow { first: i == 0 });
        }
        all(&quiet);
        let mut raw = self.read_texture(&target.color_tex, w, h, 8)?;
        if let Some(light) = things[placed[0].what].light.filter(|l| l.line > 0.0) {
            all(&RenderSceneSettings { diag_mode: DiagMode::Edges, isolate: true, ..quiet.clone() });
            let edges = self.read_texture(&target.color_tex, w, h, 8)?;
            crate::ink::draw(&mut raw, &edges, w as usize, h as usize, &light, (0.0, INK_GROWS));
        }
        Ok(Samples { width: w, height: h, raw }.image(width, height))
    }

    fn draw(&self, gpu: &GpuAsset, stage: &Stage, target: &ViewportTarget, settings: &RenderSceneSettings, pass: Pass) {
        let Stage { view_proj, light_vp, sun_dir, eye, .. } = *stage;
        let mid = (gpu.bounds_min + gpu.bounds_max) * 0.5;
        let diag_f = settings.diag_mode as u32 as f32;
        let (crown_c, crown_h) = gpu.crown.map_or(([0.0; 4], [0.0; 4]), |c| {
            (
                [c.center[0], c.center[1], c.center[2], c.extinction],
                [c.half[0], c.half[1], c.half[2], 1.0],
            )
        });
        let imp = gpu.impostor.as_ref().map_or([0.0, 0.0, 0.0, 1.0], |i| i.1);
        let iso = if settings.isolate { 1.0 } else { 0.0 };
        let mut look = LookUniform::of(gpu.light.as_ref());
        // Distances are in the plant's own metres.
        look.low_sky[3] *= if stage.sides.is_some() { stage.size } else { 0.0 };
        look.high_sky[3] = stage.own;
        let sky = stage.sides.map(|[x, y, z]| ([x.x, x.y, x.z, stage.clouds], [y.x, y.y, y.z, 0.0], [z.x, z.y, z.z, -1.0]));
        let write_g = |buf: &wgpu::Buffer, is_fol: f32, is_gnd: f32, is_acc: f32| {
            let ref_col = if is_acc > 0.5 { Vec3::splat(sylva_core::ACCENT_REF) } else if is_fol > 0.5 { gpu.leaf_tint } else { gpu.bark_tint };
            let g = GlobalsUniform {
                view_proj: view_proj.to_cols_array_2d(),
                light_view_proj: light_vp.to_cols_array_2d(),
                sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, settings.sun_intensity],
                cam_pos: [eye.x, eye.y, eye.z, settings.wind_time],
                sss_color: [gpu.sss_color.x, gpu.sss_color.y, gpu.sss_color.z, settings.cloud],
                flags: [is_fol, is_gnd, gpu.bark_rough, gpu.leaf_rough],
                diag: [diag_f, is_acc, gpu.impostor.as_ref().map_or(0.0, |i| i.2), if stage.inked { iso } else { 2.0 * iso }],
                bark_base: [ref_col.x, ref_col.y, ref_col.z, 1.0],
                crown_c: if is_gnd > 0.5 { sky.map_or(crown_c, |s| s.0) } else { crown_c },
                crown_h: if is_gnd > 0.5 { sky.map_or(crown_h, |s| s.1) } else { crown_h },
                imp: if is_gnd > 0.5 { sky.map_or(imp, |s| s.2) } else { imp },
                look,
            };
            self.queue.write_buffer(buf, 0, bytemuck::bytes_of(&g));
        };
        write_g(&self.globals_buf, 0.0, 0.0, 0.0);
        write_g(&self.globals_buf_foliage, 1.0, 0.0, 0.0);
        write_g(&self.globals_buf_accent, 0.0, 0.0, 1.0);
        write_g(&self.globals_buf_ground, 0.0, 1.0, 0.0);
        // Clean neutral PBR uniform for scale mannequin / rod & X-ray bone overlay (never tinted by diagnostics!)
        let g_ref = GlobalsUniform {
            view_proj: view_proj.to_cols_array_2d(),
            light_view_proj: light_vp.to_cols_array_2d(),
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, settings.sun_intensity],
            cam_pos: [eye.x, eye.y, eye.z, settings.wind_time],
            sss_color: [gpu.sss_color.x, gpu.sss_color.y, gpu.sss_color.z, settings.cloud],
            flags: [0.0, 0.0, 0.72, 0.72],
            diag: [0.0, 1.0, 0.0, 0.0],
            bark_base: [1.0; 4],
            crown_c: [0.0; 4],
            crown_h: [0.0; 4],
            imp,
            look,
        };
        self.queue.write_buffer(&self.globals_buf_ref, 0, bytemuck::bytes_of(&g_ref));

        let height = gpu.bounds_max.y - gpu.bounds_min.y;
        let wind = WindUniform {
            dir: [1.0, 0.0, 0.0],
            speed: settings.wind_speed,
            delay: 0.0,
            time: settings.wind_time.rem_euclid(1024.0),
            size: height / (2.0 * (eye - mid).length().max(1e-3) * (stage.fov_y_deg.to_radians() * 0.5).tan()),
            gain: sylva_core::wind::GAIN,
            seed: 1,
            base: 0,
            pad: [0; 2],
        };
        self.queue.write_buffer(&gpu.wind_buf, 0, bytemuck::bytes_of(&wind));

        let repr = if gpu.supports(settings.representation) { settings.representation } else { Representation::Instanced };
        let mut enc = self.device.create_command_encoder(&Default::default());

        // 1. Directional Shadow Map Pass. For a large tree it is as much work as the picture, so the last one is used again where it fits.
        let shadow = (settings.wind_speed == 0.0 && pass == Pass::Alone).then_some((gpu.id, light_vp, repr, settings.hide_foliage, settings.show_mannequin));
        let kept = std::mem::replace(&mut *self.shadow_of.lock().unwrap(), shadow);
        if !matches!(pass, Pass::Colour { .. }) && (shadow.is_none() || kept != shadow) {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: if pass == (Pass::Shadow { first: false }) { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(1.0) },
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            rp.set_bind_group(2, &gpu.wind_bind, &[]);
            rp.set_pipeline(&self.shadow_pipe);
            rp.set_bind_group(0, &self.globals_bg_shadow, &[]);
            match repr {
                Representation::Instanced => {
                    for m in &gpu.skeleton {
                        draw_mesh(&mut rp, m, &gpu.identity_inst, 1);
                    }
                    if let Some(ref d) = gpu.debris {
                        draw_mesh(&mut rp, d, &gpu.identity_inst, 1);
                    }
                    for (wood, fol, acc, ibuf, cnt) in &gpu.protos {
                        for m in [wood, acc].into_iter().flatten() {
                            draw_mesh(&mut rp, m, ibuf, *cnt);
                        }
                        // Instanced foliage is opaque geometry: no alpha test needed.
                        if let (false, Some(m)) = (settings.hide_foliage, fol) {
                            draw_mesh(&mut rp, m, ibuf, *cnt);
                        }
                    }
                }
                Representation::Lod(i) => {
                    let [bark, fol, acc] = &gpu.lods[i];
                    draw_mesh(&mut rp, bark, &gpu.identity_inst, 1);
                    draw_mesh(&mut rp, acc, &gpu.identity_inst, 1);
                    rp.set_pipeline(&self.shadow_alpha_pipe);
                    rp.set_bind_group(1, gpu.card_bind.as_ref().unwrap_or(&gpu.foliage_bind), &[]);
                    draw_mesh(&mut rp, fol, &gpu.identity_inst, 1);
                }
                Representation::Impostor => {
                    if let Some((bg, ..)) = &gpu.impostor {
                        rp.set_pipeline(&self.impostor_shadow_pipe);
                        rp.set_bind_group(1, bg, &[]);
                        rp.draw(0..6, 0..1);
                    }
                }
            }
            rp.set_pipeline(&self.shadow_pipe);
            rp.set_bind_group(0, &self.globals_bg_shadow, &[]);
            if settings.show_mannequin {
                let ref_mesh = if gpu.use_scale_rod { &self.scale_rod_mesh } else { &self.mannequin_mesh };
                draw_mesh(&mut rp, ref_mesh, &gpu.mannequin_inst, 1);
            }
        }

        // 2. Main PBR + SSS Pass
        let over = pass == (Pass::Colour { first: false });
        if !matches!(pass, Pass::Shadow { .. }) {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: if over { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(if settings.isolate {
                            wgpu::Color::TRANSPARENT
                        } else if settings.dark_backdrop {
                            wgpu::Color { r: 0.11, g: 0.13, b: 0.16, a: 1.0 }
                        } else {
                            wgpu::Color { r: 0.45, g: 0.56, b: 0.68, a: 1.0 }
                        }) },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: if over { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(0.0) },
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            rp.set_bind_group(2, &gpu.wind_bind, &[]);
            // Sky backdrop (suppressed for high-contrast dark slate Leaf/Prototype Lab!)
            if !settings.dark_backdrop && !settings.isolate && !over {
                rp.set_pipeline(&self.sky_pipe);
                rp.set_bind_group(0, &self.globals_bg_ground, &[]);
                rp.draw(0..3, 0..1);
            }

            // Ground plane with 1m grid
            if settings.show_ground && (!settings.isolate || settings.diag_mode == DiagMode::Edges) {
                rp.set_pipeline(&self.main_pipe);
                rp.set_bind_group(0, &self.globals_bg_ground, &[]);
                rp.set_bind_group(1, &self.white_bind, &[]);
                draw_mesh(&mut rp, &self.ground_mesh, &self.ground_inst, 1);
            }

            rp.set_pipeline(&self.main_pipe);
            rp.set_bind_group(0, &self.globals_bg_bark, &[]);
            rp.set_bind_group(1, &gpu.bark_bind, &[]);
            match repr {
                Representation::Instanced => {
                    let [bark, leaf, accent] = &gpu.skeleton;
                    draw_mesh(&mut rp, bark, &gpu.identity_inst, 1);
                    draw_mesh(&mut rp, leaf, &gpu.identity_inst, 1);
                    if let Some(ref d) = gpu.debris {
                        draw_mesh(&mut rp, d, &gpu.identity_inst, 1);
                    }
                    for (wood, _, _, ibuf, cnt) in &gpu.protos {
                        if let Some(m) = wood {
                            draw_mesh(&mut rp, m, ibuf, *cnt);
                        }
                    }
                    rp.set_bind_group(0, &self.globals_bg_accent, &[]);
                    rp.set_bind_group(1, &gpu.accent_bind, &[]);
                    draw_mesh(&mut rp, accent, &gpu.identity_inst, 1);
                    for (_, _, acc, ibuf, cnt) in &gpu.protos {
                        if let Some(m) = acc {
                            draw_mesh(&mut rp, m, ibuf, *cnt);
                        }
                    }
                }
                Representation::Lod(i) => {
                    let [bark, fol, acc] = &gpu.lods[i];
                    draw_mesh(&mut rp, bark, &gpu.identity_inst, 1);
                    rp.set_bind_group(0, &self.globals_bg_accent, &[]);
                    rp.set_bind_group(1, &gpu.accent_bind, &[]);
                    draw_mesh(&mut rp, acc, &gpu.identity_inst, 1);
                    if !settings.hide_foliage {
                        rp.set_pipeline(&self.main_pipe_foliage);
                        rp.set_bind_group(0, &self.globals_bg_foliage, &[]);
                        rp.set_bind_group(1, gpu.card_bind.as_ref().unwrap_or(&gpu.foliage_bind), &[]);
                        draw_mesh(&mut rp, fol, &gpu.identity_inst, 1);
                    }
                }
                Representation::Impostor => {
                    if let Some((bg, ..)) = &gpu.impostor {
                        rp.set_pipeline(&self.impostor_pipe);
                        rp.set_bind_group(0, &self.globals_bg_foliage, &[]);
                        rp.set_bind_group(1, bg, &[]);
                        rp.draw(0..6, 0..1);
                    }
                }
            }
            rp.set_pipeline(&self.main_pipe);

            // 1.8m scale mannequin (or 0.50m metric scale rod) — always rendered cleanly untinted!
            if settings.show_mannequin {
                rp.set_bind_group(0, &self.globals_bg_ref, &[]);
                rp.set_bind_group(1, &self.white_bind, &[]);
                let ref_mesh = if gpu.use_scale_rod { &self.scale_rod_mesh } else { &self.mannequin_mesh };
                draw_mesh(&mut rp, ref_mesh, &gpu.mannequin_inst, 1);
            }

            // Instanced opaque 3D foliage with SSS translucency
            if repr == Representation::Instanced && !settings.hide_foliage {
                rp.set_pipeline(&self.main_pipe_foliage);
                rp.set_bind_group(0, &self.globals_bg_foliage, &[]);
                rp.set_bind_group(1, &gpu.foliage_bind, &[]);
                for (_, fol, _, ibuf, cnt) in &gpu.protos {
                    if let Some(m) = fol {
                        draw_mesh(&mut rp, m, ibuf, *cnt);
                    }
                }
            }

            // X-ray UsdSkel structural bone hierarchy overlay when `BranchOrderSkel` diagnostic active
            if settings.diag_mode == DiagMode::BranchOrderSkel && gpu.bones_overlay.index_count > 0 {
                rp.set_pipeline(&self.main_pipe_xray);
                rp.set_bind_group(0, &self.globals_bg_ref, &[]);
                rp.set_bind_group(1, &self.white_bind, &[]);
                draw_mesh(&mut rp, &gpu.bones_overlay, &gpu.identity_inst, 1);
            }
        }

        self.queue.submit(Some(enc.finish()));
    }

    pub fn render_to_image(
        &self,
        gpu: &GpuAsset,
        cam: &Camera,
        width: u32,
        height: u32,
        settings: &RenderSceneSettings,
    ) -> Result<RgbaImage> {
        let ss = if width <= 1200 && height <= 1200 { 2 } else { 1 };
        self.render_supersampled(gpu, cam, width, height, ss, settings)
    }

    /// Render at `ss` x `ss` samples per pixel and box-filter down (alpha included).
    pub fn render_supersampled(
        &self,
        gpu: &GpuAsset,
        cam: &Camera,
        width: u32,
        height: u32,
        ss: u32,
        settings: &RenderSceneSettings,
    ) -> Result<RgbaImage> {
        if self.target_format != HDR_FORMAT {
            anyhow::ensure!(ss == 1, "only a renderer made with new_headless can average samples");
            let target = self.create_target(width, height);
            self.render_to_target(gpu, cam, &target, settings);
            return self.read_texture_to_image(&target.color_tex, width, height);
        }
        Ok(self.render_samples(gpu, cam, width * ss, height * ss, settings)?.image(width, height))
    }

    /// Draws one picture whose pixels can be averaged to a picture of any smaller size. For a large tree that saves drawing it again.
    pub fn render_samples(&self, gpu: &GpuAsset, cam: &Camera, width: u32, height: u32, settings: &RenderSceneSettings) -> Result<Samples> {
        anyhow::ensure!(self.target_format == HDR_FORMAT, "only a renderer made with new_headless can average samples");
        let target = self.create_target(width, height);
        self.render_to_target(gpu, cam, &target, settings);
        let mut raw = self.read_texture(&target.color_tex, width, height, 8)?;
        if let (Some(light), DiagMode::PbrSss) = (gpu.light.filter(|l| l.line > 0.0), settings.diag_mode) {
            let bare = RenderSceneSettings { diag_mode: DiagMode::Edges, isolate: true, show_mannequin: false, ..settings.clone() };
            self.render_to_target(gpu, cam, &target, &bare);
            let edges = self.read_texture(&target.color_tex, width, height, 8)?;
            crate::ink::draw(&mut raw, &edges, width as usize, height as usize, &light, (gpu.bounds_max.y - gpu.bounds_min.y, 0.0));
        }
        Ok(Samples { width, height, raw })
    }

    pub fn read_texture_to_image(
        &self,
        tex: &wgpu::Texture,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage> {
        RgbaImage::from_raw(width, height, self.read_texture(tex, width, height, 4)?).context("Invalid readback buffer size")
    }

    fn read_texture(&self, tex: &wgpu::Texture, width: u32, height: u32, pixel_bytes: u32) -> Result<Vec<u8>> {
        let unpadded_bpr = width * pixel_bytes;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;

        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded_bpr * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        rx.recv().context("map_async channel closed")?.context("map_async failed")?;

        let mapped = slice.get_mapped_range().context("get_mapped_range failed")?;
        let mut pixels = Vec::with_capacity((unpadded_bpr * height) as usize);
        for row in 0..height {
            let start = (row * padded_bpr) as usize;
            pixels.extend_from_slice(&mapped[start..start + unpadded_bpr as usize]);
        }
        drop(mapped);
        buf.unmap();

        Ok(pixels)
    }
}

fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Mat4 {
    let f = (center - eye).normalize_or(Vec3::NEG_Z);
    let s = f.cross(up).normalize_or(Vec3::X);
    let u = s.cross(f);
    Mat4::from_cols(
        Vec4::new(s.x, u.x, -f.x, 0.0),
        Vec4::new(s.y, u.y, -f.y, 0.0),
        Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

fn perspective_rh(fov_y_radians: f32, aspect: f32, z_near: f32, z_far: f32) -> Mat4 {
    let f = 1.0 / (0.5 * fov_y_radians).tan();
    let r = 1.0 / (z_near - z_far);
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, z_far * r, -1.0),
        Vec4::new(0.0, 0.0, z_near * z_far * r, 0.0),
    )
}

fn orthographic_rh(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    let rcp_w = 1.0 / (right - left);
    let rcp_h = 1.0 / (top - bottom);
    let rcp_d = 1.0 / (near - far);
    Mat4::from_cols(
        Vec4::new(2.0 * rcp_w, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 * rcp_h, 0.0, 0.0),
        Vec4::new(0.0, 0.0, rcp_d, 0.0),
        Vec4::new(-(right + left) * rcp_w, -(top + bottom) * rcp_h, near * rcp_d, 1.0),
    )
}

fn draw_mesh<'a>(
    rp: &mut wgpu::RenderPass<'a>,
    mesh: &'a GpuMesh,
    inst_buf: &'a wgpu::Buffer,
    count: u32,
) {
    if mesh.index_count == 0 || count == 0 {
        return;
    }
    rp.set_vertex_buffer(0, mesh.vb.slice(..));
    rp.set_vertex_buffer(1, inst_buf.slice(..));
    rp.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
    rp.draw_indexed(0..mesh.index_count, 0, 0..count);
}

fn upload_lit(device: &wgpu::Device, mesh: &MeshData, crown: Option<sylva_core::CrownField>) -> GpuMesh {
    match crown {
        Some(c) if mesh.sky.is_empty() => {
            let sky = mesh.positions.iter().map(|p| glam::Vec4::W * c.ambient(*p)).collect();
            upload_mesh(device, &MeshData { sky, ..mesh.clone() })
        }
        _ => upload_mesh(device, mesh),
    }
}

const LOOSE: [[u16; 2]; 2] = [[u16::MAX, 0], [0; 2]];

fn upload_mesh(device: &wgpu::Device, mesh: &MeshData) -> GpuMesh {
    let mut verts = Vec::with_capacity(mesh.positions.len());
    for i in 0..mesh.positions.len() {
        verts.push(Vertex {
            pos: mesh.positions[i].to_array(),
            normal: mesh.normals.get(i).copied().unwrap_or(Vec3::Y).to_array(),
            uv: mesh.uvs.get(i).copied().unwrap_or(glam::Vec2::ZERO).to_array(),
            color: mesh.colors.get(i).copied().unwrap_or(Vec3::ONE).to_array(),
            wind_w: mesh.wind_weights.get(i).copied().unwrap_or(0.0),
            sky: mesh.sky.get(i).map_or([0.0, 0.0, 0.0, 1.0], |s| s.to_array()),
            held: mesh.wind.get(i).map_or(LOOSE, |a| a.pack()),
        });
    }
    if verts.is_empty() {
        verts.push(Vertex {
            pos: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            color: [1.0; 3],
            wind_w: 0.0,
            sky: [0.0, 0.0, 0.0, 1.0],
            held: LOOSE,
        });
    }
    let indices: &[u32] = if mesh.indices.is_empty() { &[0, 0, 0] } else { &mesh.indices };
    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("mesh_vb"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("mesh_ib"),
        contents: bytemuck::cast_slice(indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    GpuMesh {
        vb,
        ib,
        index_count: if mesh.indices.is_empty() { 0 } else { mesh.indices.len() as u32 },
    }
}

/// The shader's exposure, tone curve and display encoding.
/// Scene light that comes out as this linear colour of the screen. The shader has the same.
pub(crate) fn from_display(c: f32) -> f32 {
    let y = c.clamp(0.0, 0.989);
    let (a, b) = (2.43 * y - 2.51, 0.59 * y - 0.03);
    (-b - (b * b - 0.56 * a * y).max(0.0).sqrt()) / (2.0 * a)
}

fn to_display(light: f32) -> f32 {
    let x = light.max(0.0);
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0).powf(1.0 / 2.2)
}

/// A finite 16-bit float.
pub(crate) fn half_to_f32(h: u16) -> f32 {
    let (sign, exp, frac) = (u32::from(h >> 15) << 31, u32::from(h >> 10 & 31), u32::from(h & 1023));
    if exp == 0 {
        return f32::from_bits(sign | (frac as f32 / 16_777_216.0).to_bits());
    }
    f32::from_bits(sign | (exp + 112) << 23 | frac << 13)
}

fn upload_material_bg(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    bgl: &wgpu::BindGroupLayout,
    smp: &wgpu::Sampler,
    [albedo, normal, orm, sss]: [&ImageBuf; 4],
) -> wgpu::BindGroup {
    let mk_view = |img: &ImageBuf, fmt: wgpu::TextureFormat| {
        let mips = img.mips(fmt == wgpu::TextureFormat::Rgba8UnormSrgb);
        let mip_count = mips.len() as u32;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mat_tex"),
            size: wgpu::Extent3d {
                width: img.width.max(1),
                height: img.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (lvl, mip) in mips.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: lvl as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &mip.data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip.width * 4),
                    rows_per_image: Some(mip.height),
                },
                wgpu::Extent3d {
                    width: mip.width.max(1),
                    height: mip.height.max(1),
                    depth_or_array_layers: 1,
                },
            );
        }
        tex.create_view(&Default::default())
    };
    let a_view = mk_view(albedo, wgpu::TextureFormat::Rgba8UnormSrgb);
    let n_view = mk_view(normal, wgpu::TextureFormat::Rgba8Unorm);
    let o_view = mk_view(orm, wgpu::TextureFormat::Rgba8Unorm);
    let s_view = mk_view(sss, wgpu::TextureFormat::Rgba8Unorm);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("mat_bg"),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&a_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(smp) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&n_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&o_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&s_view) },
        ],
    })
}

fn build_ground_plane(half: f32) -> MeshData {
    MeshData {
    positions: vec![
        Vec3::new(-half, 0.0, -half),
        Vec3::new(half, 0.0, -half),
        Vec3::new(half, 0.0, half),
        Vec3::new(-half, 0.0, half),
    ],
    normals: vec![Vec3::Y; 4],
    uvs: vec![
        glam::Vec2::new(0.0, 0.0),
        glam::Vec2::new(1.0, 0.0),
        glam::Vec2::new(1.0, 1.0),
        glam::Vec2::new(0.0, 1.0),
    ],
    colors: vec![Vec3::ONE; 4],
    wind_weights: vec![0.0; 4],
    mat_ids: vec![0; 4],
    indices: vec![0, 2, 1, 0, 3, 2],
    ..Default::default()
    }
}

/// Where the scale reference stands, whether it is the 0.5 m rod for small plants instead of the 1.8 m person, and whether the plant is
/// broad: much wider than deep, so that it is seen from +z.
pub(crate) fn scale_reference(graph: &PlantGraph) -> (Vec3, bool, bool) {
    let half = (graph.bounds_max - graph.bounds_min) * 0.5;
    let broad = half.x > half.z * 2.0;
    let rod = graph.height() < 0.70;
    let at = if rod {
        Vec3::new(-half.x * 0.45 - 0.14, 0.0, (half.z * 0.65 + 0.10).clamp(0.14, 0.75))
    } else if broad {
        Vec3::new(-half.x - 0.75, 0.0, 0.55)
    } else {
        let r_drip = half.x.max(half.z).max(0.35);
        Vec3::new(-(r_drip * 0.25).min(1.8), 0.0, (r_drip * 0.96 + 0.55).clamp(0.75, 5.4))
    };
    (at, rod, broad)
}

/// 1.80 m high-contrast human silhouette mannequin for unmistakable real-world scale.
fn build_mannequin_180cm() -> MeshData {
    let mut m = MeshData::default();
    let col = Vec3::new(0.86, 0.28, 0.12); // Safety-orange high contrast against dark earth & green canopy
    let mut add_box = |cx: f32, cy: f32, cz: f32, hx: f32, hy: f32, hz: f32| {
        let base = m.positions.len() as u32;
        let corners = [
            Vec3::new(cx - hx, cy - hy, cz - hz),
            Vec3::new(cx + hx, cy - hy, cz - hz),
            Vec3::new(cx + hx, cy + hy, cz - hz),
            Vec3::new(cx - hx, cy + hy, cz - hz),
            Vec3::new(cx - hx, cy - hy, cz + hz),
            Vec3::new(cx + hx, cy - hy, cz + hz),
            Vec3::new(cx + hx, cy + hy, cz + hz),
            Vec3::new(cx - hx, cy + hy, cz + hz),
        ];
        let faces: &[(usize, usize, usize, usize, Vec3)] = &[
            (4, 5, 6, 7, Vec3::Z),
            (1, 0, 3, 2, -Vec3::Z),
            (5, 1, 2, 6, Vec3::X),
            (0, 4, 7, 3, -Vec3::X),
            (7, 6, 2, 3, Vec3::Y),
            (0, 1, 5, 4, -Vec3::Y),
        ];
        for (k, &(a, b, c, d, n)) in faces.iter().enumerate() {
            let vb = base + (k * 4) as u32;
            for &vi in &[a, b, c, d] {
                m.positions.push(corners[vi]);
                m.normals.push(n);
                m.uvs.push(glam::Vec2::ZERO);
                m.colors.push(col);
                m.wind_weights.push(0.0);
                m.mat_ids.push(0);
            }
            m.indices.extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
        }
    };
    // Legs (0..0.90m)
    add_box(-0.10, 0.45, 0.0, 0.07, 0.45, 0.08);
    add_box(0.10, 0.45, 0.0, 0.07, 0.45, 0.08);
    // Torso (0.90..1.48m)
    add_box(0.0, 1.19, 0.0, 0.21, 0.29, 0.11);
    // Arms
    add_box(-0.27, 1.14, 0.0, 0.055, 0.28, 0.06);
    add_box(0.27, 1.14, 0.0, 0.055, 0.28, 0.06);
    // Head (1.52..1.80m)
    add_box(0.0, 1.66, 0.0, 0.11, 0.14, 0.12);
    let _ = Vec4::ZERO;
    m
}

/// Diagnostic 3D visualization of `SkeletonRig` bone pivots and parent→child links.
fn build_bones_overlay_mesh(rig: &sylva_core::SkeletonRig) -> MeshData {
    let mut m = MeshData::default();
    if rig.is_empty() {
        return m;
    }
    let joint_col = Vec3::new(1.0, 0.92, 0.25);
    let bone_col = Vec3::new(0.22, 0.95, 0.98);
    let add_box = |m: &mut MeshData, c: Vec3, r: f32, col: Vec3| {
        let base = m.positions.len() as u32;
        let corners = [
            c + Vec3::new(-r, -r, -r), c + Vec3::new(r, -r, -r),
            c + Vec3::new(r, r, -r), c + Vec3::new(-r, r, -r),
            c + Vec3::new(-r, -r, r), c + Vec3::new(r, -r, r),
            c + Vec3::new(r, r, r), c + Vec3::new(-r, r, r),
        ];
        let faces: &[(usize, usize, usize, usize, Vec3)] = &[
            (4, 5, 6, 7, Vec3::Z), (1, 0, 3, 2, -Vec3::Z),
            (5, 1, 2, 6, Vec3::X), (0, 4, 7, 3, -Vec3::X),
            (7, 6, 2, 3, Vec3::Y), (0, 1, 5, 4, -Vec3::Y),
        ];
        for (k, &(a, b, cc, d, n)) in faces.iter().enumerate() {
            let vb = base + (k * 4) as u32;
            for &vi in &[a, b, cc, d] {
                m.positions.push(corners[vi]);
                m.normals.push(n);
                m.uvs.push(glam::Vec2::ZERO);
                m.colors.push(col);
                m.wind_weights.push(1.0);
                m.mat_ids.push(2);
            }
            m.indices.extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
        }
    };

    for i in 0..rig.len() {
        let p = rig.bind_world[i].transform_point3(Vec3::ZERO);
        add_box(&mut m, p, 0.14, joint_col);
        let par = rig.parents[i];
        if par >= 0 && (par as usize) < rig.len() {
            let pp = rig.bind_world[par as usize].transform_point3(Vec3::ZERO);
            let dir = p - pp;
            let len = dir.length();
            if len > 0.05 {
                let d = dir / len;
                let side = d.cross(Vec3::Y).normalize_or(Vec3::X) * 0.06;
                let up = side.cross(d).normalize_or(Vec3::Z) * 0.06;
                let vb = m.positions.len() as u32;
                for &pt in &[pp - side, pp + side, p + side, p - side] {
                    m.positions.push(pt);
                    m.normals.push(d);
                    m.uvs.push(glam::Vec2::ZERO);
                    m.colors.push(bone_col);
                    m.wind_weights.push(1.0);
                    m.mat_ids.push(2);
                }
                m.indices.extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
                let vb2 = m.positions.len() as u32;
                for &pt in &[pp - up, pp + up, p + up, p - up] {
                    m.positions.push(pt);
                    m.normals.push(d);
                    m.uvs.push(glam::Vec2::ZERO);
                    m.colors.push(bone_col);
                    m.wind_weights.push(1.0);
                    m.mat_ids.push(2);
                }
                m.indices.extend_from_slice(&[vb2, vb2 + 1, vb2 + 2, vb2, vb2 + 2, vb2 + 3]);
            }
        }
    }
    m
}

/// True 0.50 m metric scale rod with alternating 10 cm safety-orange/white bands
/// (used honestly for small ferns, rosettes, mosses, and fungi instead of shrinking the human!).
fn build_scale_rod_50cm() -> MeshData {
    let mut m = MeshData::default();
    let orange = Vec3::new(0.88, 0.30, 0.10);
    let white = Vec3::new(0.88, 0.88, 0.86);
    for seg in 0..5 {
        let y0 = seg as f32 * 0.10;
        let cy = y0 + 0.05;
        let col = if seg % 2 == 0 { orange } else { white };
        let hx = 0.016;
        let hy = 0.05;
        let hz = 0.016;
        let base = m.positions.len() as u32;
        let corners = [
            Vec3::new(-hx, cy - hy, -hz), Vec3::new(hx, cy - hy, -hz),
            Vec3::new(hx, cy + hy, -hz), Vec3::new(-hx, cy + hy, -hz),
            Vec3::new(-hx, cy - hy, hz), Vec3::new(hx, cy - hy, hz),
            Vec3::new(hx, cy + hy, hz), Vec3::new(-hx, cy + hy, hz),
        ];
        let faces: &[(usize, usize, usize, usize, Vec3)] = &[
            (4, 5, 6, 7, Vec3::Z), (1, 0, 3, 2, -Vec3::Z),
            (5, 1, 2, 6, Vec3::X), (0, 4, 7, 3, -Vec3::X),
            (7, 6, 2, 3, Vec3::Y), (0, 1, 5, 4, -Vec3::Y),
        ];
        for (k, &(a, b, c, d, n)) in faces.iter().enumerate() {
            let vb = base + (k * 4) as u32;
            for &vi in &[a, b, c, d] {
                m.positions.push(corners[vi]);
                m.normals.push(n);
                m.uvs.push(glam::Vec2::ZERO);
                m.colors.push(col);
                m.wind_weights.push(0.0);
                m.mat_ids.push(0);
            }
            m.indices.extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate whose map leans one way must catch the light like a plate that really leans that way, seen from either side.
    #[test]
    fn bumps_lean_the_way_their_map_says() {
        let renderer = SylvaRenderer::new_headless().unwrap();
        let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../recipes/amanita_mushroom.toml")).unwrap();
        let season = sylva_core::Season::Summer;
        let mut opts = sylva_mesh::MeshOptions::hero_with_tex(64);
        (opts.lods, opts.draft) = (false, true);
        let mut asset = sylva_mesh::plant(&recipe, 1, recipe.age, season, opts);
        asset.graph.organs = Default::default();
        asset.prototypes.clear();
        let mut light = |lean: Vec3, by_map: bool| {
            let turn = if by_map { glam::Quat::IDENTITY } else { glam::Quat::from_rotation_arc(Vec3::Z, lean) };
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Vec3::new(x, y, 0.0));
            asset.skeleton_mesh = MeshData {
                positions: corners.map(|c| turn * c + Vec3::Y * 3.0).to_vec(),
                normals: vec![turn * Vec3::Z; 4],
                uvs: corners.map(|c| c.truncate() * 0.5 + 0.5).to_vec(),
                colors: vec![asset.bark_tint; 4],
                wind_weights: vec![0.0; 4],
                mat_ids: vec![0; 4],
                indices: vec![0, 1, 2, 0, 2, 3],
                ..Default::default()
            };
            let n = ((if by_map { lean } else { Vec3::Z }) * 0.5 + 0.5) * 255.0;
            for (img, c) in [
                (&mut asset.textures.bark_albedo, [128, 128, 128]),
                (&mut asset.textures.bark_normal, n.to_array().map(|v| v.round() as u8)),
                (&mut asset.textures.bark_orm, [255, 230, 0]),
            ] {
                img.data.as_chunks_mut::<4>().0.fill([c[0], c[1], c[2], 255]);
            }
            let gpu = renderer.upload_asset(&asset);
            let set = RenderSceneSettings { isolate: true, show_ground: false, show_mannequin: false, ..Default::default() };
            [4.0, -4.0].map(|z| {
                let cam = Camera { eye: Vec3::new(0.0, 3.0, z), target: Vec3::Y * 3.0, fov_y_deg: 20.0 };
                f32::from(renderer.render_to_image(&gpu, &cam, 64, 64, &set).unwrap().get_pixel(32, 32)[1])
            })
        };
        for lean in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            let lean = (Vec3::Z + lean * 0.5).normalize();
            let (map, real, other) = (light(lean, true), light(lean, false), light(lean * Vec3::new(-1.0, -1.0, 1.0), false));
            println!("{lean}: by its map {map:?}, really leaning {real:?}, the other way {other:?}");
            assert!((map[0] - real[0]).abs() < 0.25 * (other[0] - real[0]).abs(), "{lean}: {map:?} {real:?} {other:?}");
        }
    }

    #[test]
    fn half_floats_decode() {
        for (bits, v) in [(0x0000, 0.0), (0x3C00, 1.0), (0xC000, -2.0), (0x3555, 0.333_251_95), (0x7BFF, 65504.0), (0x0001, 5.960_464_5e-8)] {
            assert_eq!(half_to_f32(bits), v);
        }
    }
}
