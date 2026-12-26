//! The images the world is drawn into, and how a pipeline is made for them.

use std::num::NonZeroU64;

use crate::shadows::{SHADOW_BIAS, SHADOW_FORMAT};
use crate::{
    BoxInstance, DEPTH_FORMAT, MAX_OVERLAY_CHARS, OverlayGpu, UiQuad, debug_font, overlay,
};

/// The HDR image the world pass draws into: its format, and the samples a
/// pixel takes (1, or 4 with anti-aliasing).
#[derive(Clone, Copy)]
pub(crate) struct Hdr {
    pub format: wgpu::TextureFormat,
    pub samples: u32,
}

impl Hdr {
    pub(crate) fn multisample(self) -> wgpu::MultisampleState {
        wgpu::MultisampleState {
            count: self.samples,
            ..Default::default()
        }
    }
}

/// What a world pipeline draws into.
#[derive(Clone, Copy)]
pub(crate) enum Target<'a> {
    /// The HDR image, with this fragment entry point.
    Color(Hdr, &'a str),
    /// The sun's shadow map: depth only, pushed away from the sun.
    Shadow,
}

impl<'a> Target<'a> {
    pub(crate) fn depth_state(self) -> wgpu::DepthStencilState {
        let shadow = matches!(self, Target::Shadow);
        wgpu::DepthStencilState {
            format: if shadow { SHADOW_FORMAT } else { DEPTH_FORMAT },
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: if shadow {
                SHADOW_BIAS
            } else {
                Default::default()
            },
        }
    }

    pub(crate) fn multisample(self) -> wgpu::MultisampleState {
        match self {
            Target::Color(hdr, _) => hdr.multisample(),
            Target::Shadow => Default::default(),
        }
    }

    /// The colour target (none for the shadow map) and fragment entry point.
    pub(crate) fn color(self) -> ([Option<wgpu::ColorTargetState>; 1], Option<&'a str>) {
        match self {
            Target::Color(hdr, fs) => (
                [Some(wgpu::ColorTargetState {
                    format: hdr.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                Some(fs),
            ),
            Target::Shadow => ([None], None),
        }
    }
}

/// The pipeline that draws the boxes: `entry` is the vertex shader, `color`
/// the target (and its fragment shader).
pub(super) fn make_block_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color: Target<'_>,
    entry: &str,
) -> wgpu::RenderPipeline {
    make_pipeline(
        device,
        layout,
        shader,
        "boxes",
        entry,
        color,
        wgpu::VertexBufferLayout {
            array_stride: size_of::<BoxInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Float32x3, 3 => Unorm8x4,
                4 => Float32
            ],
        },
    )
}

pub(super) fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    vs: &str,
    target: Target<'_>,
    instance_layout: wgpu::VertexBufferLayout<'_>,
) -> wgpu::RenderPipeline {
    let (targets, fs) = target.color();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[Some(instance_layout)],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(target.depth_state()),
        multisample: target.multisample(),
        fragment: fs.map(|fs| wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn make_overlay(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    capacity: usize,
) -> OverlayGpu {
    let font_size = wgpu::Extent3d {
        width: overlay::font_width(),
        height: debug_font::GLYPH_HEIGHT,
        depth_or_array_layers: 1,
    };
    let font = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("overlay font"),
        size: font_size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let texels = overlay::font_texels();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &font,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &texels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(font_size.width),
            rows_per_image: Some(font_size.height),
        },
        font_size,
    );
    let globals = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay globals"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let instances = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay glyphs"),
        size: (capacity * size_of::<UiQuad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("overlay"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(16),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let font_view = font.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("overlay"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&font_view),
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("overlay"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let shader =
        crate::shader::module(device, "overlay.wgsl", include_str!("shaders/overlay.wgsl"));
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("overlay"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_glyph"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<UiQuad>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Uint16x2, 1 => Uint16x2, 2 => Uint32, 3 => Unorm8x4
                ],
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            cull_mode: None,
            ..Default::default()
        },
        // Drawn over the finished frame, in the screen pass.
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_glyph"),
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
    OverlayGpu {
        pipeline,
        bind_group,
        gpu_bytes: texels.len() as u64 + globals.size() + instances.size(),
        globals,
        instances,
        glyphs: Vec::with_capacity(if capacity == MAX_OVERLAY_CHARS {
            capacity
        } else {
            0
        }),
        count: 0,
        scale: 1.0,
    }
}

/// What the world pass draws into besides the HDR image.
pub(super) struct WorldTargets {
    pub(super) depth: wgpu::TextureView,
    /// The multisampled image resolved into the HDR image; none without
    /// anti-aliasing.
    pub(super) color: Option<wgpu::TextureView>,
    pub(super) bytes: u64,
}

pub(super) fn make_world_targets(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    hdr: Hdr,
    transient_saves_memory: bool,
    keep_depth: bool,
) -> WorldTargets {
    let image = |label, format: wgpu::TextureFormat, kept: bool| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: hdr.samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            // Cleared and discarded every pass (the colour after it is
            // resolved), so on Apple GPUs they can live in on-chip tile
            // memory only (zero bytes of RAM). A no-op elsewhere.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | if kept {
                    wgpu::TextureUsages::TEXTURE_BINDING
                } else {
                    wgpu::TextureUsages::TRANSIENT_ATTACHMENT
                },
            view_formats: &[],
        });
        let texel = u64::from(format.block_copy_size(None).unwrap_or(4));
        let bytes = if transient_saves_memory && !kept {
            0
        } else {
            u64::from(width) * u64::from(height) * u64::from(hdr.samples) * texel
        };
        (
            texture.create_view(&wgpu::TextureViewDescriptor::default()),
            bytes,
        )
    };
    let (depth, depth_bytes) = image("depth", DEPTH_FORMAT, keep_depth);
    let (color, color_bytes) = if hdr.samples > 1 {
        let (view, bytes) = image("multisampled hdr", hdr.format, false);
        (Some(view), bytes)
    } else {
        (None, 0)
    };
    WorldTargets {
        depth,
        color,
        bytes: depth_bytes + color_bytes,
    }
}

/// A depth image `side` texels a side for the sun's pass.
pub(super) fn depth_map(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SHADOW_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
        view_formats: &[],
    })
}

/// The sun's shadow map, and the kept one of what holds still.
pub(super) fn sun_maps(device: &wgpu::Device, side: u32) -> [wgpu::Texture; 2] {
    use wgpu::TextureUsages as Use;
    [
        depth_map(
            device,
            "sun shadow map",
            side,
            Use::TEXTURE_BINDING | Use::COPY_DST,
        ),
        depth_map(
            device,
            "sun shadow of what holds still",
            side,
            Use::COPY_SRC,
        ),
    ]
}

/// The sky: one triangle at the far plane, drawn after everything else.
pub(crate) fn make_sky_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    hdr: Hdr,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_sky"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: hdr.multisample(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_sky"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: hdr.format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
