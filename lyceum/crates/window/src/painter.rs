//! The painter: egui's triangles and pictures on a wgpu texture.
//!
//! One vertex and one index buffer are kept and grown as frames need them, and egui's own
//! vertices are written into them as they are. A picture is sent whole once, and after that only
//! the part of it that changed: a letter seen for the first time is a patch of a few hundred
//! bytes.

use std::collections::HashMap;

use egui::epaint::{ClippedPrimitive, ImageDelta, Primitive, Vertex};
use egui::{Color32, ImageData, TextureFilter, TextureId, TextureOptions, TextureWrapMode};

use crate::gpu::Gpu;

/// What frames cost: how many there were, and what was sent to the graphics card for them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Frames the interface was run for.
    pub run: u64,
    /// Frames that were painted. One that would look like the last isn't.
    pub painted: u64,
    /// Calls to draw.
    pub draws: u64,
    /// Vertices sent.
    pub vertices: u64,
    /// Bytes sent for vertices and indices.
    pub bytes: u64,
    /// Pictures sent, whole or a part of one.
    pub pictures: u64,
    /// Bytes sent for them.
    pub picture_bytes: u64,
}

impl std::ops::Sub for Counts {
    type Output = Counts;

    fn sub(self, before: Counts) -> Counts {
        Counts {
            run: self.run - before.run,
            painted: self.painted - before.painted,
            draws: self.draws - before.draws,
            vertices: self.vertices - before.vertices,
            bytes: self.bytes - before.bytes,
            pictures: self.pictures - before.pictures,
            picture_bytes: self.picture_bytes - before.picture_bytes,
        }
    }
}

/// A buffer that is kept from frame to frame and grown when it is too small.
#[derive(Debug)]
struct Kept {
    buffer: wgpu::Buffer,
    usage: wgpu::BufferUsages,
    label: &'static str,
}

impl Kept {
    fn new(gpu: &Gpu, label: &'static str, usage: wgpu::BufferUsages, size: u64) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            usage,
            label,
        }
    }

    /// Writes `parts` one after the other from the start.
    fn write<'a>(&mut self, gpu: &Gpu, size: u64, parts: impl Iterator<Item = &'a [u8]>) {
        let Some(size) = wgpu::BufferSize::new(size) else {
            return;
        };
        if self.buffer.size() < size.get() {
            *self = Self::new(gpu, self.label, self.usage, size.get().next_power_of_two());
        }
        // Straight into memory the card reads from: no copy of ours in between.
        let Some(mut view) = gpu.queue.write_buffer_with(&self.buffer, 0, size) else {
            return;
        };
        let mut at = 0;
        for part in parts {
            view.slice(at..at + part.len()).copy_from_slice(part);
            at += part.len();
        }
    }
}

/// A picture on the card.
#[derive(Debug)]
struct Held {
    /// The texture, where it is ours: a picture of the program's own is only looked at.
    texture: Option<wgpu::Texture>,
    options: TextureOptions,
    bind: wgpu::BindGroup,
}

/// Paints egui's frames.
#[derive(Debug)]
pub struct Painter {
    gpu: Gpu,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    screen: wgpu::Buffer,
    screen_bind: wgpu::BindGroup,
    screen_size: [f32; 2],
    picture_layout: wgpu::BindGroupLayout,
    samplers: HashMap<TextureOptions, wgpu::Sampler>,
    pictures: HashMap<TextureId, Held>,
    vertices: Kept,
    indices: Kept,
    next: u64,
    pub(crate) counts: Counts,
}

const VERTEX: u64 = size_of::<Vertex>() as u64;
const INDEX: u64 = size_of::<u32>() as u64;

impl Painter {
    /// A painter on `gpu` for textures of `format`, which holds colors as they are (no `Srgb`).
    #[must_use]
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("interface"),
            source: wgpu::ShaderSource::Wgsl(include_str!("painter.wgsl").into()),
        });
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("interface: screen"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            }],
        });
        let picture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("interface: picture"),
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
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("interface"),
            bind_group_layouts: &[Some(&screen_layout), Some(&picture_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("interface"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("place"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fill"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let screen = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("interface: screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("interface: screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: screen.as_entire_binding(),
            }],
        });
        Self {
            vertices: Kept::new(
                gpu,
                "interface: vertices",
                wgpu::BufferUsages::VERTEX,
                1 << 18,
            ),
            indices: Kept::new(
                gpu,
                "interface: indices",
                wgpu::BufferUsages::INDEX,
                1 << 16,
            ),
            gpu: gpu.clone(),
            format,
            pipeline,
            screen,
            screen_bind,
            screen_size: [0.0; 2],
            picture_layout,
            samplers: HashMap::new(),
            pictures: HashMap::new(),
            next: 0,
            counts: Counts::default(),
        }
    }

    /// The format of the textures it paints on.
    #[must_use]
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// What was run, painted and sent so far.
    #[must_use]
    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// Shows a texture of the program's own in the interface: the answer is what
    /// [`egui::Image`] takes. The view's colors are shown as they are read from it, so a texture
    /// of an `Srgb` format needs a view without one.
    pub fn show(&mut self, view: &wgpu::TextureView, options: TextureOptions) -> TextureId {
        let id = TextureId::User(self.next);
        self.next += 1;
        self.look_at(id, view, options);
        id
    }

    /// Shows another texture under the name an earlier one has: a view that was made anew in
    /// another size.
    pub fn show_as(&mut self, id: TextureId, view: &wgpu::TextureView, options: TextureOptions) {
        self.look_at(id, view, options);
    }

    /// Forgets a texture of the program's own.
    pub fn forget(&mut self, id: TextureId) {
        self.pictures.remove(&id);
    }

    fn look_at(&mut self, id: TextureId, view: &wgpu::TextureView, options: TextureOptions) {
        let bind = self.bind(view, options);
        self.pictures.insert(
            id,
            Held {
                texture: None,
                options,
                bind,
            },
        );
    }

    fn bind(&mut self, view: &wgpu::TextureView, options: TextureOptions) -> wgpu::BindGroup {
        let device = &self.gpu.device;
        let sampler = self.samplers.entry(options).or_insert_with(|| {
            let filter = |f| match f {
                TextureFilter::Nearest => wgpu::FilterMode::Nearest,
                TextureFilter::Linear => wgpu::FilterMode::Linear,
            };
            let wrap = match options.wrap_mode {
                TextureWrapMode::ClampToEdge => wgpu::AddressMode::ClampToEdge,
                TextureWrapMode::Repeat => wgpu::AddressMode::Repeat,
                TextureWrapMode::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
            };
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("interface"),
                address_mode_u: wrap,
                address_mode_v: wrap,
                mag_filter: filter(options.magnification),
                min_filter: filter(options.minification),
                ..Default::default()
            })
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("interface: picture"),
            layout: &self.picture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// Takes one of egui's own pictures, whole, or a part of one it has.
    pub(crate) fn set_picture(&mut self, id: TextureId, delta: &ImageDelta) {
        let ImageData::Color(image) = &delta.image;
        let [width, height] = image.size.map(|v| u32::try_from(v).unwrap_or(u32::MAX));
        if width == 0 || height == 0 {
            return;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let mut origin = wgpu::Origin3d::ZERO;
        if let Some([x, y]) = delta.pos {
            origin.x = u32::try_from(x).unwrap_or(u32::MAX);
            origin.y = u32::try_from(y).unwrap_or(u32::MAX);
        } else {
            let fits = self.pictures.get(&id).is_some_and(|h| {
                h.options == delta.options && h.texture.as_ref().is_some_and(|t| t.size() == size)
            });
            if !fits {
                let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("interface: picture"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                });
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let bind = self.bind(&view, delta.options);
                self.pictures.insert(
                    id,
                    Held {
                        texture: Some(texture),
                        options: delta.options,
                        bind,
                    },
                );
            }
        }
        let Some(texture) = self.pictures.get(&id).and_then(|h| h.texture.as_ref()) else {
            tracing::error!(?id, "a part of a picture that isn't there");
            return;
        };
        let bytes = image.as_raw();
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: None,
            },
            size,
        );
        self.counts.pictures += 1;
        self.counts.picture_bytes += bytes.len() as u64;
    }

    /// Paints a frame on `target`, which is `size` pixels of `scale` to a point.
    pub(crate) fn paint(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: [u32; 2],
        scale: f32,
        ground: Color32,
        primitives: &[ClippedPrimitive],
    ) {
        let meshes = || {
            primitives.iter().filter_map(|p| match &p.primitive {
                Primitive::Mesh(m) => Some((p.clip_rect, m)),
                Primitive::Callback(_) => None,
            })
        };
        let vertices: u64 = meshes().map(|(_, m)| m.vertices.len() as u64).sum();
        let indices: u64 = meshes().map(|(_, m)| m.indices.len() as u64).sum();
        self.vertices.write(
            &self.gpu,
            vertices * VERTEX,
            meshes().map(|(_, m)| bytemuck::cast_slice(&m.vertices)),
        );
        self.indices.write(
            &self.gpu,
            indices * INDEX,
            meshes().map(|(_, m)| bytemuck::cast_slice(&m.indices)),
        );
        #[allow(clippy::cast_precision_loss)] // a picture's size in pixels
        let points = size.map(|v| v as f32 / scale);
        if points != self.screen_size {
            let [w, h] = points;
            self.gpu
                .queue
                .write_buffer(&self.screen, 0, bytemuck::cast_slice(&[w, h, 0.0, 0.0]));
            self.screen_size = points;
        }

        let [r, g, b, a] = ground.to_array().map(|v| f64::from(v) / 255.0);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("interface"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.screen_bind, &[]);
        pass.set_vertex_buffer(0, self.vertices.buffer.slice(..));
        pass.set_index_buffer(self.indices.buffer.slice(..), wgpu::IndexFormat::Uint32);
        let (mut first_vertex, mut first_index) = (0u32, 0u32);
        let (mut clip, mut picture) = (None, None);
        for (rect, mesh) in meshes() {
            let vertices = u32::try_from(mesh.vertices.len()).unwrap_or(0);
            let indices = first_index..first_index + u32::try_from(mesh.indices.len()).unwrap_or(0);
            let base = i32::try_from(first_vertex).unwrap_or(i32::MAX);
            first_vertex += vertices;
            first_index = indices.end;
            let part = scissor(rect, scale, size);
            let Some(held) = self.pictures.get(&mesh.texture_id) else {
                continue;
            };
            if part[2] == 0 || part[3] == 0 || indices.is_empty() {
                continue;
            }
            if clip != Some(part) {
                let [x, y, w, h] = part;
                pass.set_scissor_rect(x, y, w, h);
                clip = Some(part);
            }
            if picture != Some(mesh.texture_id) {
                pass.set_bind_group(1, &held.bind, &[]);
                picture = Some(mesh.texture_id);
            }
            pass.draw_indexed(indices, base, 0..1);
            self.counts.draws += 1;
        }
        drop(pass);
        self.counts.painted += 1;
        self.counts.vertices += vertices;
        self.counts.bytes += vertices * VERTEX + indices * INDEX;
    }
}

/// A clip rectangle in whole pixels: its corner and its size, inside the picture.
fn scissor(rect: egui::Rect, scale: f32, size: [u32; 2]) -> [u32; 4] {
    let edge = |v: f32, most: u32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // not less than nought, and cut to the picture's size
        let v = (v * scale).round().max(0.0) as u32;
        v.min(most)
    };
    let (x, y) = (edge(rect.min.x, size[0]), edge(rect.min.y, size[1]));
    let (to_x, to_y) = (edge(rect.max.x, size[0]), edge(rect.max.y, size[1]));
    [x, y, to_x.saturating_sub(x), to_y.saturating_sub(y)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_is_kept_until_a_frame_needs_a_larger_one() -> Result<(), String> {
        let gpu = Gpu::imaginary()?;
        let mut kept = Kept::new(&gpu, "test", wgpu::BufferUsages::VERTEX, 64);
        let first = kept.buffer.clone();
        for size in [64, 4, 0, 32] {
            let bytes = vec![7; size];
            kept.write(&gpu, size as u64, [&bytes[..]].into_iter());
            assert_eq!(kept.buffer, first, "{size} bytes fit");
        }
        kept.write(&gpu, 300, [&[1; 200][..], &[2; 100][..]].into_iter());
        assert_eq!(
            kept.buffer.size(),
            512,
            "with room for a frame a little larger"
        );
        Ok(())
    }

    #[test]
    fn what_is_cut_off_is_cut_at_whole_pixels_inside_the_picture() {
        let rect = |a: f32, b: f32, c: f32, d: f32| {
            egui::Rect::from_min_max(egui::pos2(a, b), egui::pos2(c, d))
        };
        let size = [300, 200];
        assert_eq!(
            scissor(rect(10.0, 20.0, 50.0, 60.0), 2.0, size),
            [20, 40, 80, 80]
        );
        assert_eq!(
            scissor(rect(-5.0, -5.0, 900.0, 900.0), 1.5, size),
            [0, 0, 300, 200]
        );
        assert_eq!(scissor(rect(500.0, 10.0, 600.0, 20.0), 1.0, size)[2], 0);
        assert_eq!(
            scissor(rect(50.0, 50.0, 40.0, 40.0), 1.0, size)[2..],
            [0, 0]
        );
        assert_eq!(scissor(egui::Rect::EVERYTHING, 1.0, size), [0, 0, 300, 200]);
        assert_eq!(scissor(egui::Rect::NOTHING, 1.0, size)[2..], [0, 0]);
    }
}
