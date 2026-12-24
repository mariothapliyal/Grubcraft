//! The realistic look's weather and sky (docs/53-weather-and-sky.md).
//!
//! Two parts. [`apply`] puts `shaders/weather.wgsl` into the High and Ultra
//! text of the world shader: it renames world.wgsl's own sky, cloud shadow,
//! mist, snow and `light_ground` functions and adds new ones of those names,
//! so the ground, the water, the grass, the scenery and the soldiers all
//! draw the new weather with no change to their files. [`WeatherGpu`] owns the two
//! textures those read: tiling noise made once, and a dome with the whole sky
//! and its clouds in it, a 32nd of it made again each frame
//! (`shaders/weather_sky.wgsl`).
//!
//! Only with `GC_REAL=1`; the painted look keeps its text byte for byte.

use crate::look::{Look, rgba};

/// The names world.wgsl's own functions take, and the constants whose
/// values change. Each `from` must be there exactly once.
const RENAMES: [(&str, &str); 9] = [
    ("fn clouds(", "fn clouds_painted("),
    ("fn sky_color(", "fn sky_color_painted("),
    ("fn sky_clouds(", "fn sky_clouds_painted("),
    ("fn fs_sky(", "fn fs_sky_painted("),
    ("fn fog_bank(", "fn fog_bank_painted("),
    ("fn snow_blanket(", "fn snow_blanket_painted("),
    ("fn light_ground(", "fn light_ground_painted("),
    // Snow on a roof, a helmet or a crown is as white as on the ground; a
    // team's colours are spared where the models shade them.
    (
        "const SNOW_ON_MODELS: f32 = 0.4;",
        "const SNOW_ON_MODELS: f32 = 0.46;",
    ),
    (
        "const SNOW_ON_SCENERY: f32 = 0.7;",
        "const SNOW_ON_SCENERY: f32 = 0.88;",
    ),
];

/// `body` (the High and Ultra cut of world.wgsl) with the weather in it.
pub(crate) fn apply(body: &str) -> Result<String, String> {
    let mut out = body.replace("\r\n", "\n");
    for (from, to) in RENAMES {
        let count = out.matches(from).count();
        if count != 1 {
            return Err(format!(
                "world.wgsl has {count} of `{from}` (the weather renames it)"
            ));
        }
        out = out.replace(from, to);
    }
    out.push('\n');
    out.push_str(
        &crate::real::text("weather.wgsl", include_str!("shaders/weather.wgsl"))
            .replace("\r\n", "\n"),
    );
    Ok(out)
}

fn sky_source() -> String {
    crate::real::text("weather_sky.wgsl", include_str!("shaders/weather_sky.wgsl"))
}

/// Texels a side of the noise, and across and up the dome.
const NOISE: u32 = 512;
const DOME: [u32; 2] = [2048, 512];
/// The dome is made again over this many frames.
const PHASES: u32 = 32;
/// The cover of a clear sky.
const FAIR: f32 = 0.34;
/// How far the deck drifts in a second, in repeats of the noise, in a calm
/// and for each tile a second of wind.
const DRIFT_CALM: f32 = 0.0006;
const DRIFT_WIND: f32 = 0.0011;
/// A sky this much brighter or darker than the dome's (of its luminance), or
/// a sun this far round, is a cut, not a change: the dome is made again whole.
const CUT: f32 = 0.35;
const CUT_SUN: f32 = 0.985;

/// `Sky` in weather_sky.wgsl.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sky {
    sun: [f32; 4],
    sun_color: [f32; 4],
    top: [f32; 4],
    horizon: [f32; 4],
    haze: [f32; 4],
    drift: [f32; 4],
}

pub(crate) struct WeatherGpu {
    /// Bindings 27 and 28 of the world's group.
    pub dome: wgpu::TextureView,
    pub noise: wgpu::TextureView,
    /// The passes, and the noise's group until it has been made; `None` with
    /// the painted look, which has two blank texels in place of the pictures.
    passes: Option<Passes>,
}

struct Passes {
    noise: wgpu::ComputePipeline,
    noise_group: wgpu::BindGroup,
    noise_made: bool,
    dome: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    phase: u32,
    drift: glam::Vec2,
    last_time: Option<f32>,
    /// What the dome is of: the sky last frame that no lightning lit.
    shown: Option<Look>,
}

/// The world's bind group layout entry for one of the two pictures.
pub(crate) fn layout_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

impl WeatherGpu {
    pub fn new(device: &wgpu::Device) -> WeatherGpu {
        let on = crate::real::on();
        let texture = |label, [width, height]: [u32; 2], format| {
            let mut usage = wgpu::TextureUsages::TEXTURE_BINDING;
            if on {
                usage |= wgpu::TextureUsages::STORAGE_BINDING;
            }
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let dome = texture(
            "sky dome",
            if on { DOME } else { [1, 1] },
            wgpu::TextureFormat::Rgba16Float,
        );
        let noise = texture(
            "weather noise",
            if on { [NOISE; 2] } else { [1, 1] },
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let passes = on.then(|| Passes::new(device, &dome, &noise));
        WeatherGpu {
            dome,
            noise,
            passes,
        }
    }

    /// The bytes the pictures take on the GPU.
    pub fn gpu_bytes(&self) -> u64 {
        if self.passes.is_none() {
            return 12;
        }
        u64::from(DOME[0] * DOME[1]) * 8 + u64::from(NOISE * NOISE) * 4
    }

    /// Bring the sky up to `look` at `time` seconds, under a `wind` in tiles a
    /// second: this frame's share of the dome, or all of it on the first
    /// frame and after a cut. Before the world pass.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        look: &Look,
        time: f32,
        wind: [f32; 2],
    ) {
        let Some(p) = &mut self.passes else {
            return;
        };
        let dt = p.last_time.map_or(0.0, |t| (time - t).clamp(0.0, 0.25));
        p.last_time = Some(time);
        // Always along the prevailing wind, as the shadows on the land go
        // (`WIND_DIR` in world.wgsl): only its pace is the match's.
        let pace = DRIFT_CALM + DRIFT_WIND * glam::Vec2::from(wind).length();
        p.drift = (p.drift - glam::Vec2::new(0.8, 0.6) * pace * dt).fract();
        // A flash is laid over the dome where it is read (`wx_dome`).
        let shown = match p.shown {
            Some(old) if look.flash > 0.0 => old,
            _ => *look,
        };
        let whole = p.shown.is_none_or(|old| cut(&old, &shown));
        p.shown = Some(shown);
        p.phase = (p.phase + 1) % PHASES;
        let sun = shown.sun_dir();
        let night = shown.stars.clamp(0.0, 1.0).sqrt();
        let sky = Sky {
            sun: sun.extend(night).to_array(),
            sun_color: rgba(shown.sun_color, cover(&shown)),
            top: rgba(shown.hdr(shown.sky_top), storm(&shown)),
            horizon: rgba(shown.hdr(shown.sky_horizon), time),
            haze: rgba(
                shown.hdr(shown.haze),
                if whole { -1.0 } else { p.phase as f32 },
            ),
            drift: [p.drift.x, p.drift.y, DOME[0] as f32, DOME[1] as f32],
        };
        queue.write_buffer(&p.uniform, 0, bytemuck::bytes_of(&sky));
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sky"),
            timestamp_writes: None,
        });
        if !p.noise_made {
            p.noise_made = true;
            pass.set_pipeline(&p.noise);
            pass.set_bind_group(0, &p.noise_group, &[]);
            pass.dispatch_workgroups(NOISE.div_ceil(8), NOISE.div_ceil(8), 1);
        }
        pass.set_pipeline(&p.dome);
        pass.set_bind_group(0, &p.group, &[]);
        // Eight by four texels to a cell (`cs_dome`), eight by eight to a
        // workgroup.
        let [x, y] = if whole {
            DOME
        } else {
            [DOME[0] / 8, DOME[1] / 4]
        };
        pass.dispatch_workgroups(x.div_ceil(8), y.div_ceil(8), 1);
    }
}

/// How much of the sky the deck covers: the look's own cloud, and a scatter of
/// fair-weather heaps under a sky it calls clear.
fn cover(look: &Look) -> f32 {
    FAIR + (1.0 - FAIR) * look.cloud.clamp(0.0, 1.0)
}

/// How stormy the deck is: dark-footed, thick, and broken only low toward the
/// sun. A full cover alone is a grey day; it takes a dimmed sky too.
fn storm(look: &Look) -> f32 {
    let deep = |v: f32, a: f32, b: f32| {
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    deep(look.cloud, 0.7, 0.95) * deep(-luma(look.sky_top), -0.5, -0.38)
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Whether the sky has jumped rather than changed.
fn cut(old: &Look, new: &Look) -> bool {
    let far = |a: [f32; 3], b: [f32; 3]| {
        let (a, b) = (luma(a), luma(b));
        (a - b).abs() > CUT * a.max(b).max(0.02)
    };
    old.sun_dir().dot(new.sun_dir()) < CUT_SUN
        || far(old.sky_top, new.sky_top)
        || far(old.sky_horizon, new.sky_horizon)
        || (old.cloud - new.cloud).abs() > CUT
}

impl Passes {
    fn new(device: &wgpu::Device, dome: &wgpu::TextureView, noise: &wgpu::TextureView) -> Passes {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("weather_sky.wgsl"),
            source: wgpu::ShaderSource::Wgsl(sky_source().into()),
        });
        let pipeline = |entry, layout: &wgpu::BindGroupLayout| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let storage = |binding, format| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format,
                view_dimension: wgpu::TextureViewDimension::D2,
            },
            count: None,
        };
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let noise_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("weather noise"),
            entries: &[storage(4, wgpu::TextureFormat::Rgba8Unorm)],
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky dome"),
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
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                storage(3, wgpu::TextureFormat::Rgba16Float),
            ],
        });
        let wrap = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("weather noise"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky"),
            size: size_of::<Sky>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Passes {
            noise: pipeline("cs_noise", &noise_layout),
            noise_group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("weather noise"),
                layout: &noise_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(noise),
                }],
            }),
            noise_made: false,
            dome: pipeline("cs_dome", &layout),
            group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sky dome"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(noise),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&wrap),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(dome),
                    },
                ],
            }),
            uniform,
            phase: 0,
            drift: glam::Vec2::ZERO,
            last_time: None,
            shown: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, source: &str) -> naga::Module {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
        module
    }

    /// The names world.wgsl's own functions had, all still there to call.
    #[test]
    fn the_weather_goes_into_the_world_shader() {
        let world = apply(&crate::rock::world_body(true)).expect("applies");
        for (from, _) in RENAMES.iter().take(7) {
            assert_eq!(world.matches(from).count(), 1, "{from}");
        }
        check("high", &(crate::rock::world_head() + &world));
        let ultra = crate::shadow_ultra::apply(&world).expect("Ultra's shadows still apply");
        check("ultra", &(crate::rock::world_head() + &ultra));
        assert!(apply(&world).is_err(), "twice is refused");
    }

    #[test]
    fn the_sky_shader_is_valid() {
        let module = check("weather_sky.wgsl", &sky_source());
        assert_eq!(module.entry_points.len(), 2);
    }

    #[test]
    fn only_a_thick_dark_deck_is_a_storm() {
        use crate::LookPreset;
        assert_eq!(storm(&LookPreset::GoldenHour.look()), 0.0);
        assert!(storm(&LookPreset::Overcast.look()) < 0.2);
        assert!(storm(&LookPreset::Storm.look()) > 0.9);
    }

    #[test]
    fn a_new_look_is_a_cut_and_a_passing_minute_is_not() {
        use crate::LookPreset;
        let noon = LookPreset::Noon.look();
        let dusk = LookPreset::Dusk.look();
        assert!(cut(&noon, &dusk));
        assert!(!cut(&noon, &noon.blend(&dusk, 0.02)));
    }
}
