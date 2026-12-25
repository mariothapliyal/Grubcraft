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

/// The world as a frame drew it, before the interface: sRGB, RGBA bytes.
pub struct Photograph {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

pub(crate) fn photograph(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    picture: &wgpu::Texture,
) -> Option<Photograph> {
    let mut rgba = read(device, queue, picture)?;
    if matches!(
        picture.format(),
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    ) {
        for px in rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
    }
    Some(Photograph {
        width: picture.width() as usize,
        height: picture.height() as usize,
        rgba,
    })
}

/// `GC_SHOT=N[+M...]:PATH` (a dev knob): the frames, counted from the first
/// drawn, that a window saves as `PATH-N.png`.
pub(crate) fn shot_wanted() -> Option<&'static (Vec<u32>, String)> {
    static SHOT: std::sync::OnceLock<Option<(Vec<u32>, String)>> = std::sync::OnceLock::new();
    SHOT.get_or_init(|| {
        let v = std::env::var("GC_SHOT").ok()?;
        let (frames, path) = v.split_once(':')?;
        let frames = frames
            .split('+')
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        Some((frames, path.to_string()))
    })
    .as_ref()
}

/// `GC_FILM=FROM,TO,STEP:PATH` (a dev knob, with `GC_SHOT`): every STEPth
/// frame from FROM to TO, added to the file or pipe PATH as raw RGBA or BGRA
/// (whichever the screen's format is), for a video encoder to read.
fn film(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, now: u32) {
    type Film = Option<([u32; 3], std::sync::Mutex<std::fs::File>)>;
    static FILM: std::sync::OnceLock<Film> = std::sync::OnceLock::new();
    let wanted = FILM.get_or_init(|| {
        let v = std::env::var("GC_FILM").ok()?;
        let (frames, path) = v.split_once(':')?;
        let mut n = frames.split(',').map(|n| n.parse().ok());
        let frames = [n.next()??, n.next()??, n.next()??];
        let file = std::fs::OpenOptions::new().append(true).open(path).ok()?;
        Some((frames, std::sync::Mutex::new(file)))
    });
    let Some(([from, to, step], file)) = wanted else {
        return;
    };
    if !(*from..*to).contains(&now) || !(now - from).is_multiple_of((*step).max(1)) {
        return;
    }
    if let (Some(px), Ok(mut file)) = (read(device, queue, texture), file.lock())
        && let Err(e) = std::io::Write::write_all(&mut *file, &px)
    {
        eprintln!("GC_FILM: {e}");
    }
}

/// Save this frame if `GC_SHOT` asks for it.
pub(crate) fn shoot(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) {
    static FRAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let Some((frames, path)) = shot_wanted() else {
        return;
    };
    let now = 1 + FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    film(device, queue, texture, now);
    if !frames.contains(&now) {
        return;
    }
    let Some(mut px) = read(device, queue, texture) else {
        return;
    };
    let bgra = matches!(
        texture.format(),
        wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
    );
    for p in px.as_chunks_mut::<4>().0 {
        if bgra {
            p.swap(0, 2);
        }
        p[3] = 255;
    }
    let save = || -> Result<(), Box<dyn std::error::Error>> {
        let file = std::fs::File::create(format!("{path}-{now}.png"))?;
        let mut png = png::Encoder::new(
            std::io::BufWriter::new(file),
            texture.width(),
            texture.height(),
        );
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()?.write_image_data(&px)?;
        Ok(())
    };
    if let Err(e) = save() {
        eprintln!("GC_SHOT: {e}");
    }
}
