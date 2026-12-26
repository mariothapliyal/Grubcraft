//! The weather and the sky (docs/53-weather-and-sky.md).
//!
//! Two parts. [`apply`] puts `shaders/weather.wgsl` (the sky, the clouds'
//! shadows, the mist, the snow and the wet) and `shaders/lands.wgsl` (the
//! ground of the lands' habitats) behind the world shader, which calls them.
//! [`WeatherGpu`] owns the two textures those read: tiling noise made once, and
//! a dome with the whole sky and its clouds in it, a 32nd of it made again each
//! frame (`shaders/weather_sky.wgsl`).

use crate::grade_lut::luma;
use crate::look::{Look, rgba};

/// `body` (world.wgsl) with the weather and the lands behind it.
pub(crate) fn apply(mut body: String) -> String {
    for (name, built_in) in [
        ("weather.wgsl", include_str!("shaders/weather.wgsl")),
        ("lands.wgsl", include_str!("shaders/lands.wgsl")),
    ] {
        body.push('\n');
        body.push_str(&crate::real::text(name, built_in).replace("\r\n", "\n"));
    }
    body
}

pub(crate) fn sky_source() -> String {
    crate::real::text("weather_sky.wgsl", include_str!("shaders/weather_sky.wgsl"))
}

/// Texels a side of the noise, and across and up the dome.
const NOISE: u32 = 512;
const DOME: [u32; 2] = [2048, 512];
/// The dome is made again over this many frames.
const PHASES: u32 = 32;
/// The cover of a clear sky.
const FAIR: f32 = 0.34;
/// `WIND_DIR` in world.wgsl.
const WIND_DIR: glam::Vec2 = glam::Vec2::new(0.8, 0.6);
/// How far the deck drifts in a second, in repeats of the noise, in a calm
/// and for each tile a second of wind.
const DRIFT_CALM: f32 = 0.0006;
const DRIFT_WIND: f32 = 0.0011;
const DRIFT_ROUND: f32 = 10.0;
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
    passes: Passes,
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
        let texture = |label, [width, height]: [u32; 2], format| {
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
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let dome = texture("sky dome", DOME, wgpu::TextureFormat::Rgba16Float);
        let noise = texture("weather noise", [NOISE; 2], wgpu::TextureFormat::Rgba8Unorm);
        let passes = Passes::new(device, &dome, &noise);
        WeatherGpu {
            dome,
            noise,
            passes,
        }
    }

    /// The bytes the pictures take on the GPU.
    pub fn gpu_bytes(&self) -> u64 {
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
        timer: Option<&mut crate::timing::GpuTimer>,
    ) {
        let p = &mut self.passes;
        let dt = p.last_time.map_or(0.0, |t| (time - t).clamp(0.0, 0.25));
        p.last_time = Some(time);
        // Always along the prevailing wind, as the shadows on the land go:
        // only its pace is the match's.
        let pace = DRIFT_CALM + DRIFT_WIND * glam::Vec2::from(wind).length();
        // Round once in `DRIFT_ROUND` repeats, a whole number of them for every
        // layer (they drift at tenths of this: weather_sky.wgsl), or the
        // clouds would jump.
        p.drift = (p.drift - WIND_DIR * pace * dt) % DRIFT_ROUND;
        // A flash is laid over the dome where it is read (`wx_dome`).
        let shown = match p.shown {
            Some(old) if look.flash > 0.0 => old,
            _ => *look,
        };
        let whole = p.shown.is_none_or(|old| cut(&old, &shown));
        p.shown = Some(shown);
        p.phase = (p.phase + 1) % PHASES;
        let sun = shown.sun_dir();
        let sky = Sky {
            sun: sun.extend(shown.moonlit()).to_array(),
            sun_color: rgba(shown.sun_color, cover(&shown)),
            top: rgba(shown.hdr(shown.sky_top), shown.storm.clamp(0.0, 1.0)),
            horizon: rgba(shown.hdr(shown.sky_horizon), 0.0),
            haze: rgba(
                shown.hdr(shown.haze),
                if whole { -1.0 } else { p.phase as f32 },
            ),
            drift: [p.drift.x, p.drift.y, 0.0, 0.0],
        };
        queue.write_buffer(&p.uniform, 0, bytemuck::bytes_of(&sky));
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sky"),
            timestamp_writes: timer.and_then(|t| t.compute_pass("sky")),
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
        let shader = crate::shader::module(device, "weather_sky.wgsl", sky_source());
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

    #[test]
    fn the_weather_goes_into_the_world_shader() {
        let world = crate::rock::world_body();
        for name in [
            "sky_color",
            "clouds",
            "fog_bank",
            "snow_blanket",
            "light_ground",
        ] {
            assert_eq!(world.matches(&format!("fn {name}(")).count(), 1, "{name}");
        }
        let [x, y] = WIND_DIR.to_array();
        assert!(world.contains(&format!("const WIND_DIR = vec2<f32>({x}, {y});")));
    }

    #[test]
    fn a_storm_is_a_storm_at_any_hour_and_a_dark_night_is_not() {
        use crate::{LookPreset, Weather};
        assert_eq!(LookPreset::Storm.look().storm, 1.0);
        for preset in [LookPreset::Night, LookPreset::Dusk, LookPreset::Noon] {
            let look = preset.look();
            assert_eq!(look.storm, 0.0);
            assert_eq!(look.in_weather(Weather::Snow, 1.0).storm, 0.0);
            assert!(look.in_weather(Weather::Rain, 1.0).storm > 0.5);
        }
        // Cloud hides the stars, and it is still night.
        let night = LookPreset::Night.look();
        for w in [Weather::Rain, Weather::Fog] {
            assert_eq!(night.clouded(1.0, 0.0).in_weather(w, 1.0).moonlit(), 1.0);
        }
        assert_eq!(LookPreset::Noon.look().moonlit(), 0.0);
    }

    /// Every layer of the clouds is where it was when the drift comes round.
    #[test]
    fn the_drift_comes_round_without_a_jump() {
        let shader = include_str!("shaders/weather_sky.wgsl");
        let factors: Vec<f32> = shader
            .split("s.drift.xy * ")
            .skip(1)
            .map(|rest| {
                let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'));
                rest[..end.unwrap()].parse().unwrap()
            })
            .collect();
        assert!(factors.len() >= 5);
        for f in factors {
            let turns = f * DRIFT_ROUND;
            assert!((turns - turns.round()).abs() < 1e-3, "{f}");
        }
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
