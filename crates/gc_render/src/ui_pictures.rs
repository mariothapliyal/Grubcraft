//! The UI pass's two pictures: the portrait atlas, loaded once, and the
//! live picture (the minimap or a map's preview), uploaded when it changes.

/// The side of a cell of the portrait atlas, in texels.
pub const PORTRAIT_SIDE: u32 = 96;
/// The side of the live picture, in texels.
pub const PICTURE_SIDE: u32 = 512;

pub(crate) fn texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write(queue: &wgpu::Queue, texture: &wgpu::Texture, rgba: &[u8]) {
    queue.write_texture(
        texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(texture.width() * 4),
            rows_per_image: Some(texture.height()),
        },
        texture.size(),
    );
}

/// The pictures and what the pass binds them with.
pub(crate) struct Pictures {
    pub(crate) portraits: wgpu::Texture,
    pub(crate) sampler: wgpu::Sampler,
    pub(crate) live_layout: wgpu::BindGroupLayout,
    pub(crate) live_group: wgpu::BindGroup,
    live: wgpu::Texture,
    /// The live picture now in `live`.
    shown: Option<u64>,
}

impl Pictures {
    pub(crate) fn new(device: &wgpu::Device) -> Pictures {
        let live = texture(device, "ui live picture", PICTURE_SIDE, PICTURE_SIDE);
        let live_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui live picture"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let view = live.create_view(&wgpu::TextureViewDescriptor::default());
        let live_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui live picture"),
            layout: &live_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui pictures"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Pictures {
            // Empty until the atlas is given.
            portraits: texture(device, "ui portraits", PORTRAIT_SIDE, PORTRAIT_SIDE),
            sampler,
            live_layout,
            live_group,
            live,
            shown: None,
        }
    }

    /// Take the portrait atlas: straight RGBA, sRGB, row by row.
    pub(crate) fn set_portraits(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (width, height): (u32, u32),
        rgba: &[u8],
    ) {
        self.portraits = texture(device, "ui portraits", width, height);
        write(queue, &self.portraits, rgba);
    }

    /// Take the live picture, [`PICTURE_SIDE`] a side. One of another size
    /// is ignored.
    pub(crate) fn set_live(&mut self, queue: &wgpu::Queue, id: u64, rgba: &[u8]) {
        if self.shown != Some(id) && rgba.len() == (PICTURE_SIDE * PICTURE_SIDE * 4) as usize {
            write(queue, &self.live, rgba);
            self.shown = Some(id);
        }
    }

    pub(crate) fn gpu_bytes(&self) -> u64 {
        let of = |t: &wgpu::Texture| u64::from(t.width()) * u64::from(t.height()) * 4;
        of(&self.portraits) + of(&self.live)
    }
}

/// A PNG's size and its pixels as straight RGBA; `None` if it is not an
/// 8-bit RGBA one.
pub(crate) fn decode_rgba(bytes: &[u8]) -> Option<((u32, u32), Vec<u8>)> {
    let mut reader = png::Decoder::new(bytes).read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    rgba.truncate(info.buffer_size());
    Some(((info.width, info.height), rgba))
}
