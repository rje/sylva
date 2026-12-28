//! Finds on the GPU what is in front at each pixel, for everything `sylva-mesh` measures and bakes.

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Vec3};
use std::collections::VecDeque;
use std::sync::Mutex;
use sylva_mesh::raster::MipTex;
use sylva_mesh::visible::{Front, Part, Rasterizer, View};
use wgpu::util::DeviceExt;

/// Lets `sylva-mesh` draw on the GPU if there is one. `SYLVA_CPU=1` keeps it from being used.
pub fn use_gpu() {
    sylva_mesh::visible::use_gpu(|| {
        if std::env::var_os("SYLVA_CPU").is_some() {
            return None;
        }
        Gpu::new().map(|g| Box::new(g) as Box<dyn Rasterizer>)
    });
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Textures kept, as the same few are drawn with again and again.
const KEPT: usize = 12;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewData {
    rows: [[f32; 4]; 3],
    size: [f32; 2],
    every: f32,
    low: f32,
    high: f32,
    reach: f32,
    wide: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PartData {
    id: u32,
    cut: f32,
    texels: f32,
    pad: f32,
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layouts: [wgpu::BindGroupLayout; 3],
    sampler: wgpu::Sampler,
    solid: wgpu::BindGroup,
    textures: Mutex<VecDeque<(u64, wgpu::BindGroup)>>,
}

fn rows(m: &Affine3A) -> [[f32; 4]; 3] {
    let (a, t) = (m.matrix3, m.translation);
    [0, 1, 2].map(|r| [a.x_axis[r], a.y_axis[r], a.z_axis[r], t[r]])
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;
        // A GPU that is imitated in software is slower than drawing here.
        if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
            return None;
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("sylva_visible"), required_limits: adapter.limits(), ..Default::default() })).ok()?;
        let shader = device.create_shader_module(wgpu::include_wgsl!("visible.wgsl"));
        let buffer = |binding, ty, visibility| wgpu::BindGroupLayoutEntry { binding, visibility, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let (uniform, storage) = (wgpu::BufferBindingType::Uniform, wgpu::BufferBindingType::Storage { read_only: true });
        let (both, vertex, fragment) = (wgpu::ShaderStages::VERTEX_FRAGMENT, wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT);
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
        let layouts = [
            layout(&[buffer(0, uniform, both), buffer(1, storage, fragment)]),
            layout(&[buffer(0, uniform, both), buffer(1, storage, vertex), buffer(2, storage, vertex), buffer(3, storage, vertex), buffer(4, storage, vertex)]),
            layout(&[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: fragment, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: fragment, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ]),
        ];
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layouts[0]), Some(&layouts[1]), Some(&layouts[2])], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("visible"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vertex"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fragment"), compilation_options: Default::default(), targets: &[Some(FORMAT.into())] }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Greater), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let solid = Self::upload(&device, &queue, &layouts[2], &sampler, &[(1, 1, vec![255])]);
        Some(Self { device, queue, pipeline, layouts, sampler, solid, textures: Mutex::default() })
    }

    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, levels: &[(u32, u32, Vec<u8>)]) -> wgpu::BindGroup {
        let extent = |(w, h, _): &(u32, u32, Vec<u8>)| wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: 1 };
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(&levels[0]),
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (i, l) in levels.iter().enumerate() {
            let to = wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: i as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All };
            queue.write_texture(to, &l.2, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l.0), rows_per_image: Some(l.1) }, extent(l));
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    fn texture(&self, tex: &MipTex) -> wgpu::BindGroup {
        let mut kept = self.textures.lock().unwrap();
        if let Some((_, b)) = kept.iter().find(|t| t.0 == tex.id()) {
            return b.clone();
        }
        let b = Self::upload(&self.device, &self.queue, &self.layouts[2], &self.sampler, tex.planes());
        if kept.len() == KEPT {
            kept.pop_front();
        }
        kept.push_back((tex.id(), b.clone()));
        b
    }
}

impl Rasterizer for Gpu {
    fn draw(&self, parts: &[Part], view: &View) -> Option<Vec<Front>> {
        let parts: Vec<(usize, &Part)> = parts.iter().enumerate().filter(|(_, p)| !p.indices.is_empty() && !p.places.is_empty()).collect();
        let limits = self.device.limits();
        let fits = |bytes: usize| bytes as u64 <= limits.max_storage_buffer_binding_size;
        let [w, h] = view.size;
        if w.max(h) > limits.max_texture_dimension_2d || parts.iter().any(|(_, p)| !fits(p.positions.len() * 12) || !fits(p.indices.len() * 4) || !fits(p.places.len() * 48)) {
            return None;
        }
        // Heights are spread over what the depth buffer can hold.
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for (_, p) in &parts {
            let (lo, hi) = p.positions.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), q| (l.min(*q), h.max(*q)));
            for place in p.places {
                let m = view.to_px * *place;
                let (mid, half) = (m.transform_point3((lo + hi) * 0.5).z, (hi - lo) * 0.5);
                let reach = (m.matrix3.x_axis.z * half.x).abs() + (m.matrix3.y_axis.z * half.y).abs() + (m.matrix3.z_axis.z * half.z).abs();
                (low, high) = (low.min(mid - reach), high.max(mid + reach));
            }
        }
        let slack = ((high - low) * 0.01).max(1e-6);
        let d = &self.device;
        let make = |contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
        let group = |layout: &wgpu::BindGroupLayout, buffers: &[&wgpu::Buffer]| {
            let entries: Vec<_> = buffers.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
            d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
        };
        let data = ViewData { rows: rows(&view.to_px), size: [w as f32, h as f32], every: view.every as f32, low: low - slack, high: high + slack, reach: view.layer.map_or(0.0, |l| l.1), wide: w as f32, pad: 0.0 };
        // Where there is no height to be near to, nothing is near.
        let layer: Vec<f32> = view.layer.map_or_else(|| vec![0.0], |l| l.0.iter().map(|z| if z.is_finite() { *z } else { 1e30 }).collect());
        if !fits(layer.len() * 4) {
            return None;
        }
        let seen_from = group(&self.layouts[0], &[&make(bytemuck::bytes_of(&data), wgpu::BufferUsages::UNIFORM), &make(bytemuck::cast_slice(&layer), wgpu::BufferUsages::STORAGE)]);
        let ready: Vec<_> = parts
            .iter()
            .map(|(id, p)| {
                let storage = wgpu::BufferUsages::STORAGE;
                let places: Vec<[[f32; 4]; 3]> = p.places.iter().map(rows).collect();
                let head = PartData { id: *id as u32, cut: p.holes.map_or(0.0, |h| h.1), texels: p.holes.map_or(1.0, |h| h.0.texel_count()), pad: 0.0 };
                let none = [[0.0f32; 2]];
                let uvs: &[u8] = if p.holes.is_some() { bytemuck::cast_slice(p.uvs) } else { bytemuck::cast_slice(&none) };
                let buffers = [make(bytemuck::bytes_of(&head), wgpu::BufferUsages::UNIFORM), make(bytemuck::cast_slice(p.positions), storage), make(uvs, storage), make(bytemuck::cast_slice(p.indices), storage), make(bytemuck::cast_slice(&places), storage)];
                (group(&self.layouts[1], &buffers.each_ref()), p.holes.map_or_else(|| self.solid.clone(), |h| self.texture(h.0)), p.indices.len() as u32, p.places.len() as u32)
            })
            .collect();
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let target = |format, usage| d.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[] });
        let (ids, depth) = (target(FORMAT, wgpu::TextureUsages::COPY_SRC), target(DEPTH, wgpu::TextureUsages::empty()));
        let row = (w * 16).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let back = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row) * u64::from(h), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let nothing = f64::from(u32::MAX);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &ids.create_view(&Default::default()), depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: nothing, g: 0.0, b: 0.0, a: 0.0 }), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth.create_view(&Default::default()), depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &seen_from, &[]);
            for (mesh, tex, corners, places) in &ready {
                pass.set_bind_group(1, mesh, &[]);
                pass.set_bind_group(2, tex, &[]);
                pass.draw(0..*corners, 0..*places);
            }
        }
        let from = wgpu::TexelCopyTextureInfo { texture: &ids, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All };
        enc.copy_texture_to_buffer(from, wgpu::TexelCopyBufferInfo { buffer: &back, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } }, size);
        let sent = self.queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        back.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        d.poll(wgpu::PollType::Wait { submission_index: Some(sent), timeout: None }).ok()?;
        rx.recv().ok()?.ok()?;
        let mapped = back.slice(..).get_mapped_range().ok()?;
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            let line = &mapped[y * row as usize..][..w as usize * 16];
            out.extend(line.as_chunks::<16>().0.iter().map(|p| {
                let at = |i: usize| u32::from_le_bytes([p[i * 4], p[i * 4 + 1], p[i * 4 + 2], p[i * 4 + 3]]);
                Front { part: at(0), place: at(1), triangle: at(2), z: f32::from_bits(at(3)) }
            }));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    #[test]
    fn the_gpu_sees_the_nearest_triangle_and_the_holes() {
        // Machines without a GPU draw on the processor.
        let Some(gpu) = Gpu::new() else { return };
        let mut img = sylva_core::ImageBuf::new(32, 32);
        for (i, p) in img.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *p = [90, 90, 90, if i % 32 < 16 { 0 } else { 255 }];
        }
        let tex = MipTex::colour(&img);
        // Two squares over all of the view: a card in front whose left half is empty, and a solid one behind it, there twice.
        let square = [Vec3::ZERO, Vec3::X * 40.0, Vec3::new(40.0, 40.0, 0.0), Vec3::Y * 40.0];
        let (uvs, indices) = ([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], [0, 1, 2, 0, 2, 3]);
        let at = |z: f32| Affine3A::from_translation(Vec3::Z * z);
        let parts = [
            Part { positions: &square, uvs: &[], indices: &indices, places: &[at(1.0), at(2.0)], holes: None },
            Part { positions: &square, uvs: &uvs, indices: &indices, places: &[at(3.0)], holes: Some((&tex, 0.5)) },
        ];
        for every in [1, 5] {
            let n = 40 / every;
            let seen = gpu.draw(&parts, &View { to_px: Affine3A::IDENTITY, size: [n, n], every, layer: None }).unwrap();
            for (i, f) in seen.iter().enumerate() {
                let (x, y) = (i as u32 % n * every, i as u32 / n * every);
                let want = if x < 20 { (0, 1, 2.0) } else { (1, 0, 3.0) };
                assert_eq!((f.part, f.place), (want.0, want.1), "{x} {y}");
                assert!((f.z - want.2).abs() < 1e-4 && (x == y || f.triangle == u32::from(y > x)), "{x} {y} {}", f.triangle);
            }
        }
        // Only what is near the given heights.
        let near = vec![1.0f32; 1600];
        let seen = gpu.draw(&parts, &View { to_px: Affine3A::IDENTITY, size: [40, 40], every: 1, layer: Some((&near, 0.5)) }).unwrap();
        assert!(seen.iter().all(|f| (f.part, f.place) == (0, 0)));
    }
}
