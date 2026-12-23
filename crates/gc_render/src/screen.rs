//! Where finished frames go: a window, or an image in memory, which the
//! picture tests draw into and read back.

/// The place frames are drawn into.
pub(crate) enum Screen {
    Window(wgpu::Surface<'static>),
    Image(wgpu::Texture),
}

/// One frame's texture: the window's next one, or the image.
pub(crate) enum Drawn {
    Window(wgpu::SurfaceTexture),
    Image(wgpu::Texture),
}

impl Drawn {
    pub(crate) fn texture(&self) -> &wgpu::Texture {
        match self {
            Drawn::Window(t) => &t.texture,
            Drawn::Image(t) => t,
        }
    }
}

impl Screen {
    /// Take on a new size or present mode.
    pub(crate) fn configure(&mut self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        match self {
            Screen::Window(surface) => surface.configure(device, config),
            Screen::Image(texture) => *texture = image(device, config),
        }
    }
}

/// An image to draw frames into in place of a window.
pub(crate) fn image(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("image in place of a window"),
        size: wgpu::Extent3d {
            width: config.width,
            height: config.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: config.usage,
        view_formats: &[],
    })
}

/// The settings of an image that stands in for a window.
pub(crate) fn image_config(width: u32, height: u32) -> wgpu::SurfaceConfiguration {
    wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        color_space: Default::default(),
        width,
        height,
        present_mode: wgpu::PresentMode::AutoNoVsync,
        desired_maximum_frame_latency: 1,
        alpha_mode: wgpu::CompositeAlphaMode::Opaque,
        view_formats: vec![],
    }
}

/// The image's pixels as RGBA bytes, row by row from the top. None if the GPU
/// cannot hand them back.
pub(crate) fn read(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Option<Vec<u8>> {
    let (width, height) = (texture.width(), texture.height());
    let row = width * 4;
    let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("image read back"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    let mapped = slice.get_mapped_range().ok()?;
    Some(
        mapped
            .chunks_exact(padded as usize)
            .flat_map(|r| &r[..row as usize])
            .copied()
            .collect(),
    )
}
