//! The interface's look: the frames, emblems and icons of `assets/ui-*`
//! (baked by `assets-src/ui/bake_ui.py`), and the quads that draw with them
//! or with plain arithmetic: soft shadows, rounded and shaded fills.
//!
//! A look quad's code is `parameter << 21 | FIRST + kind`, in the numbers no
//! character has. The other half of this list is `gc_ui::skin`.

/// The first code of a look quad, and how many kinds there are.
const FIRST: u32 = 0x0011_0000;
const KINDS: u32 = 10;
/// Kinds are drawn as these numbers and up in `ui.wgsl`.
const SHAPES: u32 = 5;
/// The kinds that need a place in a picture.
const FRAME: u32 = 6;
const SPRITE: u32 = 7;
const ICON: u32 = 8;

const SKIN: &[u8] = include_bytes!("../../../../assets/ui-skin.png");
const PARTS: &str = include_str!("../../../../assets/ui-skin.txt");
const ICONS: &[u8] = include_bytes!("../../../../assets/ui-icons.png");
const GRAIN: &[u8] = include_bytes!("../../../../assets/ui-grain.png");
/// An icon's side in texels, and icons to a row.
const ICON_SIDE: u32 = 96;
const ICON_COLUMNS: u32 = 16;

/// A part of the skin: its place, size and the corner a frame keeps whole,
/// in texels.
type Part = [u16; 5];

pub(crate) fn parts() -> Vec<Part> {
    PARTS
        .lines()
        .map(|line| {
            let mut numbers = line.split('\t').skip(1).map(|n| n.parse().unwrap_or(0));
            std::array::from_fn(|_| numbers.next().unwrap_or(0))
        })
        .collect()
}

/// What `ui.wgsl` needs for the look quad `code`: its kind there, where its
/// picture starts, and the picture's size, corner or the quad's parameter.
/// `None` for a code that is no look quad.
pub(crate) fn look(code: u32, parts: &[Part]) -> Option<(u32, [u16; 2], [u16; 3])> {
    let (kind, param) = ((code & 0x001F_FFFF).checked_sub(FIRST)?, code >> 21);
    if kind >= KINDS {
        return None;
    }
    let (at, more) = match kind {
        FRAME | SPRITE => {
            let [x, y, w, h, corner] = *parts.get(param as usize)?;
            ([x, y], [w, h, corner])
        }
        ICON => {
            let cell = [param % ICON_COLUMNS, param / ICON_COLUMNS];
            let side = ICON_SIDE as u16;
            (cell.map(|c| (c * ICON_SIDE) as u16), [side, side, 0])
        }
        _ => ([0; 2], [param as u16, 0, 0]),
    };
    Some((SHAPES + kind, at, more))
}

fn linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(v: f32) -> u8 {
    if v <= 0.0 {
        return 0;
    }
    let v = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0 + 0.5) as u8
}

/// A picture with its smaller copies. `srgb` ones are kept with their colour
/// multiplied by their alpha, so that clear texels never tint an edge.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    png: &[u8],
    srgb: bool,
) -> Option<wgpu::Texture> {
    let mut reader = png::Decoder::new(png).read_info().ok()?;
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).ok()?;
    bytes.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    let mut size = (info.width as usize, info.height as usize);
    let mut level: Vec<f32> = if srgb {
        let table: [f32; 256] = std::array::from_fn(|v| linear(v as u8));
        bytes
            .chunks_exact(4)
            .flat_map(|p| {
                let a = f32::from(p[3]) / 255.0;
                [0, 1, 2]
                    .map(|c| table[usize::from(p[c])] * a)
                    .into_iter()
                    .chain([a])
            })
            .collect()
    } else {
        bytes.iter().map(|&v| f32::from(v) / 255.0).collect()
    };
    // Fine enough that the darkest colours, where the curve is steepest,
    // land on their own value.
    const STEPS: usize = 1 << 14;
    let encode: Vec<u8> = (0..=STEPS)
        .map(|i| encoded(i as f32 / STEPS as f32))
        .collect();
    let levels = 6;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: info.width,
            height: info.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: match (srgb, channels) {
            (true, _) => wgpu::TextureFormat::Rgba8UnormSrgb,
            (_, 1) => wgpu::TextureFormat::R8Unorm,
            _ => wgpu::TextureFormat::Rgba8Unorm,
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for mip in 0..levels {
        if mip > 0 {
            let (w, h) = size;
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut next = Vec::with_capacity(nw * nh * channels);
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..channels {
                        let at = |dx: usize, dy: usize| {
                            let (x, y) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                            level[(y * w + x) * channels + c]
                        };
                        next.push((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4.0);
                    }
                }
            }
            (level, size) = (next, (nw, nh));
        }
        let texels: Vec<u8> = (level.iter().enumerate())
            .map(|(i, &v)| match srgb && i % 4 < 3 {
                true => encode[(v * STEPS as f32 + 0.5) as usize],
                false => (v * 255.0 + 0.5) as u8,
            })
            .collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((size.0 * channels) as u32),
                rows_per_image: Some(size.1 as u32),
            },
            wgpu::Extent3d {
                width: size.0 as u32,
                height: size.1 as u32,
                depth_or_array_layers: 1,
            },
        );
    }
    Some(texture)
}

/// The look's three pictures and what they are sampled with.
pub(crate) struct Skin {
    pub(crate) skin: wgpu::Texture,
    pub(crate) icons: wgpu::Texture,
    pub(crate) grain: wgpu::Texture,
    /// Trilinear, tiling.
    pub(crate) sampler: wgpu::Sampler,
    /// The pictures are the real ones, not [`Skin::blank`]'s.
    pub(crate) loaded: bool,
}

fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("ui skin"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

impl Skin {
    /// Clear pictures to bind until the first interface is drawn.
    pub(crate) fn blank(device: &wgpu::Device) -> Skin {
        let one = || crate::ui_pictures::texture(device, "ui skin, not loaded", 1, 1);
        Skin {
            skin: one(),
            icons: one(),
            grain: one(),
            sampler: sampler(device),
            loaded: false,
        }
    }

    /// The files are built in, and a test reads them all.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Skin {
        let load = |label, png, srgb| {
            upload(device, queue, label, png, srgb).expect("the interface's pictures are PNGs")
        };
        Skin {
            skin: load("ui skin", SKIN, true),
            icons: load("ui icons", ICONS, false),
            grain: load("ui grain", GRAIN, false),
            sampler: sampler(device),
            loaded: true,
        }
    }

    pub(crate) fn gpu_bytes(&self) -> u64 {
        let of = |t: &wgpu::Texture, texel| u64::from(t.width() * t.height()) * texel * 4 / 3;
        of(&self.skin, 4) + of(&self.icons, 1) + of(&self.grain, 4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_lies_inside_the_skin() {
        let size = |png| {
            let reader = png::Decoder::new(png).read_info().unwrap();
            (reader.info().width, reader.info().height)
        };
        let (w, h) = size(SKIN);
        let parts = parts();
        assert!(parts.len() > 10);
        for [x, y, pw, ph, corner] in parts {
            assert!(u32::from(x + pw) <= w && u32::from(y + ph) <= h);
            assert!(pw > 0 && ph > 0 && corner * 2 <= pw.min(ph));
        }
        assert_eq!(size(ICONS).0, ICON_SIDE * ICON_COLUMNS);
        let (w, h) = size(GRAIN);
        assert_eq!(w, h);
    }

    #[test]
    fn look_codes_are_no_characters_and_no_pictures() {
        let parts = parts();
        assert!(look(u32::from('a'), &parts).is_none());
        assert!(look(0x001F_0000, &parts).is_none());
        assert!(look(u32::MAX, &parts).is_none());
        let (kind, at, more) = look((17 << 21) | (FIRST + ICON), &parts).unwrap();
        assert_eq!((kind, at, more[0]), (SHAPES + ICON, [96, 96], 96));
        let (kind, _, more) = look((9 << 21) | FIRST, &parts).unwrap();
        assert_eq!((kind, more[0]), (SHAPES, 9));
        // The last shape there is, and the first code that is none.
        let (kind, ..) = look(FIRST + KINDS - 1, &parts).unwrap();
        assert_eq!(kind, SHAPES + KINDS - 1);
    }
}
