//! The war scroll on screen (docs/54-war-scroll.md): a tall painted sheet,
//! kept on the GPU as strips, drawn over the whole window as far as it is
//! unrolled. And photographs: the world as a frame draws it, before the
//! interface, read back for the scroll's painter.

use bytemuck::{Pod, Zeroable};

/// The sheet's width, in pixels.
pub const SCROLL_WIDE: u32 = 1440;
/// The rows of the sheet one strip holds.
pub const SCROLL_STRIP: u32 = 1000;
/// The rows it repeats of the strips above and below it, so the sheet has no
/// seams when it is drawn small.
const PAD: u32 = 12;
const ROWS: u32 = SCROLL_STRIP + 2 * PAD;
/// The sheet at full size, a half, a quarter and an eighth.
const MIPS: u32 = 4;
/// The most scenes whose ink can be coming out.
pub const SCROLL_SCENES: usize = 8;

/// One strip of the sheet with its smaller copies, ready to upload. Made
/// away from the frame loop: it takes some milliseconds.
pub struct ScrollStrip {
    k: u32,
    mips: Vec<Vec<u8>>,
}

impl ScrollStrip {
    /// Strip `k` of a sheet of sRGB pixels, [`SCROLL_WIDE`] to a row.
    pub fn of(sheet: &[[u8; 3]], k: u32) -> ScrollStrip {
        let wide = SCROLL_WIDE as usize;
        let rows = (sheet.len() / wide).max(1);
        let first = i64::from(k * SCROLL_STRIP) - i64::from(PAD);
        let mut full = Vec::with_capacity(wide * ROWS as usize * 4);
        for y in 0..i64::from(ROWS) {
            let y = (first + y).clamp(0, rows as i64 - 1) as usize;
            for &[r, g, b] in sheet.iter().skip(y * wide).take(wide) {
                full.extend([r, g, b, 255]);
            }
        }
        full.resize(wide * ROWS as usize * 4, 255);
        let mut mips = vec![full];
        let (mut w, mut h) = (wide, ROWS as usize);
        for _ in 1..MIPS {
            let from = &mips[mips.len() - 1];
            let mut to = Vec::with_capacity(w * h);
            for y in 0..h / 2 {
                for x in 0..w / 2 {
                    for i in 0..4 {
                        let at = |dx, dy| u32::from(from[((2 * y + dy) * w + 2 * x + dx) * 4 + i]);
                        to.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                    }
                }
            }
            mips.push(to);
            (w, h) = (w / 2, h / 2);
        }
        ScrollStrip { k, mips }
    }

    /// How many strips a sheet `height` rows tall takes.
    pub fn count(height: u32) -> u32 {
        height.div_ceil(SCROLL_STRIP)
    }
}

/// How the scroll hangs this frame. Lengths are in the sheet's own pixels
/// unless they say otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollView {
    /// The sheet's left edge in the window and how large it is drawn, in
    /// window pixels (a pixel).
    pub left: f32,
    pub scale: f32,
    /// What part of the sheet is at the window's top edge.
    pub top: f32,
    /// How far down it is unrolled.
    pub unrolled: f32,
    /// How tall the roller at its foot is, and where the silk's edge is.
    pub roller: f32,
    pub silk: f32,
    /// How far the field has faded away behind it, 0 to 1.
    pub opacity: f32,
    /// Each scene's top, foot and left edge, and how far its ink has come
    /// out (0 to 1).
    pub scenes: [[f32; 4]; SCROLL_SCENES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    size: [f32; 2],
    left: f32,
    scale: f32,
    top: f32,
    unrolled: f32,
    total: f32,
    roller: f32,
    opacity: f32,
    silk: f32,
    wide: f32,
    strip: f32,
    scenes: [[f32; 4]; SCROLL_SCENES],
}

/// The sheet on the GPU, and what draws it.
pub(crate) struct Scroll {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    strips: wgpu::Texture,
    height: u32,
    pub(crate) view: Option<ScrollView>,
}

impl Scroll {
    /// Room for a sheet `height` rows tall. `None` if the GPU can't hold it.
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        height: u32,
    ) -> Option<Scroll> {
        let layers = ScrollStrip::count(height).max(1);
        if layers > device.limits().max_texture_array_layers {
            return None;
        }
        let strips = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("war scroll"),
            size: wgpu::Extent3d {
                width: SCROLL_WIDE,
                height: ROWS,
                depth_or_array_layers: layers,
            },
            mip_level_count: MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("war scroll"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/scroll.wgsl").into()),
        });
        let seen = wgpu::ShaderStages::FRAGMENT;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: seen,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("war scroll"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("war scroll"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("war scroll"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let view = strips.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("war scroll"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("war scroll"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("war scroll"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Some(Scroll {
            pipeline,
            uniform,
            group,
            strips,
            height,
            view: None,
        })
    }

    pub(crate) fn upload(&self, queue: &wgpu::Queue, strip: &ScrollStrip) {
        if strip.k >= self.strips.depth_or_array_layers() {
            return;
        }
        for (level, pixels) in (0u32..).zip(&strip.mips) {
            let (width, height) = (SCROLL_WIDE >> level, ROWS >> level);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.strips,
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: strip.k,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Set this frame's uniform; whether there is anything to draw.
    pub(crate) fn prepare(&self, queue: &wgpu::Queue, size: (u32, u32)) -> bool {
        let Some(v) = self.view.filter(|v| v.scale > 0.0 && v.opacity > 0.0) else {
            return false;
        };
        let uniform = Uniform {
            size: [size.0 as f32, size.1 as f32],
            left: v.left,
            scale: v.scale,
            top: v.top,
            unrolled: v.unrolled,
            total: self.height as f32,
            roller: v.roller,
            opacity: v.opacity,
            silk: v.silk,
            wide: SCROLL_WIDE as f32,
            strip: SCROLL_STRIP as f32,
            scenes: v.scenes,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        true
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_repeats_its_neighbours_rows() {
        // Each row its own brightness.
        let wide = SCROLL_WIDE as usize;
        let rows = 2300;
        let sheet: Vec<[u8; 3]> = (0..rows * wide)
            .map(|k| [(k / wide / 10) as u8; 3])
            .collect();
        assert_eq!(ScrollStrip::count(rows as u32), 3);
        let row =
            |k: u32, y: u32| ScrollStrip::of(&sheet, k).mips[0][(y * SCROLL_WIDE) as usize * 4];
        // The first strip's padding is its own first row again.
        assert_eq!(row(0, 0), 0);
        assert_eq!(row(0, PAD + 500), 50);
        // The second begins with the first one's last rows.
        assert_eq!(row(1, 0), 98);
        assert_eq!(row(1, PAD), 100);
        // Past the sheet's foot, its last row.
        assert_eq!(row(2, ROWS - 1), 229);
        let strip = ScrollStrip::of(&sheet, 1);
        assert_eq!(strip.mips.len(), MIPS as usize);
        for (level, m) in (0..).zip(&strip.mips) {
            assert_eq!(m.len() as u32, (SCROLL_WIDE >> level) * (ROWS >> level) * 4);
        }
    }

    #[test]
    fn the_shader_is_sound() {
        let module = naga::front::wgsl::parse_str(include_str!("shaders/scroll.wgsl"))
            .unwrap_or_else(|e| panic!("{e}"));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("a sound shader");
    }
}
