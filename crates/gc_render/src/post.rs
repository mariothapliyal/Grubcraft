//! The frame after the world is drawn: the HDR image the world renders
//! into, the glow (a chain of half-size images, see `shaders/post.wgsl`),
//! and the composite that grades both onto the screen.

use std::cell::Cell;

use crate::grade_lut::{self, GradeKey};
use crate::look::{Look, rgba};
use crate::quality::{Air, Quality, Tier};

/// How strongly the glow adds to the frame.
const BLOOM_STRENGTH: f64 = 0.55;
/// Levels in the glow chain, at most; each is half the size of the last,
/// the first half the frame's.
const BLOOM_LEVELS: u32 = 6;

pub(crate) struct PostGpu {
    /// The format of the HDR image and the glow chain.
    hdr_format: wgpu::TextureFormat,
    chain_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    prefilter: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    /// The glow's first and last steps as High and Ultra draw them (Karis
    /// averaging, a lower threshold, a warm halation on the coarse levels).
    prefilter_hq: wgpu::RenderPipeline,
    up_hq: wgpu::RenderPipeline,
    /// The composite of the Standard text, and of the High and Ultra text
    /// (`PostGpu::composite` picks).
    composite_std: wgpu::RenderPipeline,
    composite_hq: wgpu::RenderPipeline,
    glow: bool,
    /// The grade (see [`Grade`]), read by the composite and the glow.
    grade: wgpu::Buffer,
    /// The grade table (`grade_lut`), read by the composite on High and
    /// Ultra, and what it was last made from.
    lut: wgpu::Texture,
    lut_view: wgpu::TextureView,
    lut_key: Cell<Option<GradeKey>>,
    /// Frames to wait before the table is made again (see `LUT_EVERY`).
    lut_wait: Cell<u32>,
    /// Whether the High and Ultra glow is the one drawn this frame.
    hq: Cell<bool>,
}

/// The picture's own motion: the screen shake and the letterbox bars
/// (`Renderer::set_cinema`). Both leave the HUD alone: it draws after the
/// composite.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cinema {
    /// How far the picture is moved, as a share of its width and height.
    pub shake: [f32; 2],
    /// The height of each black bar at the top and bottom, as a share of
    /// the screen's height (0 for none).
    pub bars: f32,
    /// How much the top and bottom of the picture are softened, 0 to 1
    /// (the tilt-shift look; 0 for none).
    pub tilt: f32,
    /// How strong the sun's shafts are, 0 to 1 (0 for none), and where the
    /// sun is on the screen, as a share of its width and height.
    pub shafts: f32,
    pub sun: [f32; 2],
    /// How much the finished picture is sharpened against its neighbours
    /// at full resolution, 0 to 1 (0 for none): the textures a few paces
    /// from the eye (the ride and first person) stay crisp.
    pub sharpen: f32,
}

/// The tallest each letterbox bar may be.
const MAX_BARS: f32 = 0.2;

/// What the composite grades the frame with (`Grade` in `post.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Grade {
    /// Exposure, contrast, saturation, vignette.
    tone: [f32; 4],
    /// Tint for the dark end (rgb).
    shadow_tint: [f32; 4],
    /// Tint for the bright end (rgb).
    light_tint: [f32; 4],
    /// Film grain, time in seconds, the world's resolution as a share of
    /// the screen's (under 1, the composite sharpens as it scales up), and
    /// how much it sharpens at full resolution (`Cinema::sharpen`).
    film: [f32; 4],
    /// The screen's shake as an offset of the picture (a share of its
    /// size), the zoom that hides its edges, the height of each letterbox
    /// bar (a share of the screen's height).
    camera: [f32; 4],
    /// Tilt-shift strength, sun shaft strength, and the sun's place on the
    /// screen.
    focus: [f32; 4],
    /// x: the tier (0 standard, 1 High, 2 Ultra), y: 1 for the hue-keeping
    /// film curve and the grade table (0 for the plain curve), z: the peak
    /// white of the display in the HDR scale (1 for an ordinary screen; a
    /// bright display raises it, `Renderer::set_peak_white`), w: the height of
    /// the glow's first level in texels.
    mode: [f32; 4],
    /// The glow of High and Ultra: x the threshold, y the knee, z how
    /// strongly it adds (a multiplier on the glow's own strength), w how warm
    /// the coarse levels are (the halation).
    bloom: [f32; 4],
    /// The weather's veils (High and Ultra). x: rain, y: snow, z: the
    /// waste's dust (each 0 to 1), w: how many layers of rain and snow to
    /// draw (0 for none).
    air: [f32; 4],
    /// x: how far the rain leans across the screen (a shear of its streaks),
    /// y: how strong the veils are at this zoom, z: 1 where Ultra's
    /// extras (the lens ghosts) are on, w: how many distortions there are.
    view: [f32; 4],
    /// Heat haze and shock rings (High and Ultra), at most
    /// [`MAX_DISTORTIONS`]: the source's place on the screen (xy, a share of
    /// its size), its radius (z, a share of the screen's height) and its
    /// strength (w, a share of the screen's height the picture is moved by;
    /// above zero a column of shimmering air over a fire, below it a ring
    /// of shocked air). `view.w` counts them.
    distort: [[f32; 4]; MAX_DISTORTIONS],
    /// The way out of the eye through the screen: its middle, and what a step
    /// of 1 across and up the screen (-1 to 1) adds. Rain and snow fall
    /// through the world with it, not down the glass.
    ray: [[f32; 4]; 3],
    /// xyz: the way rain falls, w: how far the eye is above the ground.
    fall: [f32; 4],
}

/// What the camera gives the composite.
pub(crate) struct Screened {
    /// The sources that bend the picture ([`Grade::distort`]) and how many.
    pub distort: [[f32; 4]; MAX_DISTORTIONS],
    pub count: usize,
    /// [`Grade::ray`].
    pub ray: [glam::Vec3; 3],
}

/// The way out of the eye through the middle of the screen, and what a step
/// of 1 across and up it adds (not normalised; the middle's is).
fn screen_rays(view_proj: glam::Mat4) -> [glam::Vec3; 3] {
    let inv = view_proj.inverse();
    let (z, w) = (inv.z_axis, inv.w_axis);
    // The eye is where every ray meets: the point the depth axis runs to.
    if !inv.is_finite() || z.w == 0.0 {
        return [-glam::Vec3::Y, glam::Vec3::ZERO, glam::Vec3::ZERO];
    }
    let eye = z.truncate() / z.w;
    let out = |v: glam::Vec4| v.truncate() - eye * v.w;
    let middle = out(w);
    let long = middle.length().max(1e-6);
    [middle, out(inv.x_axis), out(inv.y_axis)].map(|v| v / long)
}

/// A place the air bends the picture (see [`Renderer::set_distortions`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distortion {
    /// Where it is in the world (tiles, `y` up).
    pub pos: glam::Vec3,
    /// How far it reaches, in tiles: the column's width, or the ring's own
    /// radius now.
    pub radius: f32,
    /// 0 to 1.
    pub amount: f32,
    /// A ring of shocked air rather than the shimmer over a fire.
    pub ring: bool,
}

/// The most sources the composite bends the picture for.
pub const MAX_DISTORTIONS: usize = 12;

/// How far a full-strength shimmer moves the picture, and a full-strength
/// ring: shares of the screen's height (about 2.4 and 3.2 pixels at 1080).
const HAZE_SHIFT: f32 = 0.0022;
const SHOCK_SHIFT: f32 = 0.0030;

/// The sources as the composite reads them: where each is on the screen and
/// how big, the first `MAX_DISTORTIONS` that are in front of the camera and
/// near the screen. `aspect` is the screen's width over its height.
pub(crate) fn project_distortions(
    list: &[Distortion],
    view_proj: glam::Mat4,
    aspect: f32,
) -> Screened {
    let mut out = [[0.0; 4]; MAX_DISTORTIONS];
    let mut n = 0;
    let right = glam::Vec3::new(view_proj.x_axis.x, view_proj.y_axis.x, view_proj.z_axis.x)
        .normalize_or_zero();
    for d in list {
        if n == MAX_DISTORTIONS {
            break;
        }
        let at = view_proj * d.pos.extend(1.0);
        let edge = view_proj * (d.pos + right * d.radius).extend(1.0);
        if at.w <= 0.1
            || edge.w <= 0.1
            || d.amount.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        {
            continue;
        }
        let (a, e) = (at.truncate() / at.w, edge.truncate() / edge.w);
        // Wholly off the screen: nothing to bend.
        let reach = (e.x - a.x).abs() * 3.0;
        if a.x.abs() > 1.0 + reach || a.y.abs() > 1.0 + reach * aspect {
            continue;
        }
        let radius = ((e.x - a.x).abs() * 0.5 * aspect).clamp(0.004, 0.6);
        let shift = if d.ring { -SHOCK_SHIFT } else { HAZE_SHIFT } * d.amount.clamp(0.0, 1.0);
        out[n] = [a.x * 0.5 + 0.5, 0.5 - a.y * 0.5, radius, shift];
        n += 1;
    }
    Screened {
        distort: out,
        count: n,
        ray: screen_rays(view_proj),
    }
}

/// Images sized to the frame, remade when the window resizes.
pub(crate) struct PostTargets {
    pub hdr: wgpu::TextureView,
    levels: Vec<Level>,
    /// Read the drawn image, for the glow and the composite.
    drawn: [wgpu::BindGroup; 2],
    /// The same for the two images the frames are gathered in by turns
    /// (temporal.rs), and which of them is this frame's.
    gathered: Option<[[wgpu::BindGroup; 2]; 2]>,
    pub now: usize,
    pub gpu_bytes: u64,
}

impl PostTargets {
    fn groups(&self) -> &[wgpu::BindGroup; 2] {
        (self.gathered.as_ref()).map_or(&self.drawn, |g| &g[self.now])
    }

    pub fn composite_group(&self) -> &wgpu::BindGroup {
        &self.groups()[1]
    }
}

/// One image of the glow chain.
struct Level {
    /// To draw into.
    view: wgpu::TextureView,
    /// To read from.
    group: wgpu::BindGroup,
}

pub(crate) fn make(
    device: &wgpu::Device,
    hdr_format: wgpu::TextureFormat,
    screen_format: wgpu::TextureFormat,
    glow: bool,
) -> PostGpu {
    let texture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let sampler_entry = wgpu::BindGroupLayoutEntry {
        binding: 1,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    let grade_entry = wgpu::BindGroupLayoutEntry {
        binding: 3,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let chain_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("glow level"),
        entries: &[texture(0), sampler_entry, grade_entry],
    });
    let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("composite"),
        entries: &[
            texture(0),
            sampler_entry,
            texture(2),
            grade_entry,
            texture(4),
        ],
    });
    // Two texts of the one file (`variant.rs`): Standard's is what it always
    // was, and High and Ultra's has the filmic curve, the grade table and the
    // weather veils. Neither pays for the other's code.
    let module = |label, high| {
        crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source(high).into()),
            },
        )
    };
    let shader = module("post.wgsl", false);
    let shader_high = module("post.wgsl, High and Ultra", true);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("post"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    // The glow chain's pipelines draw into the HDR format; `None` for
    // `chain` is the composite, drawing to the screen.
    let pipeline =
        |shader: &wgpu::ShaderModule, label, fs, chain: Option<Option<wgpu::BlendState>>| {
            let (layout, format, blend) = match chain {
                Some(blend) => (&chain_layout, hdr_format, blend),
                None => (&composite_layout, screen_format, None),
            };
            let strength = if glow { BLOOM_STRENGTH } else { 0.0 };
            let constants: &[(&str, f64)] = match chain {
                Some(_) => &[],
                None => &[("BLOOM_STRENGTH", strength)],
            };
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
    let lut = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("grade table"),
        size: wgpu::Extent3d {
            width: grade_lut::WIDTH as u32,
            height: grade_lut::SIZE as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let lut_view = lut.create_view(&Default::default());
    let add = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    let add = Some(wgpu::BlendState {
        color: add,
        alpha: add,
    });
    PostGpu {
        hdr_format,
        prefilter: pipeline(&shader, "glow prefilter", "fs_bloom_prefilter", Some(None)),
        down: pipeline(&shader, "glow down", "fs_bloom_down", Some(None)),
        up: pipeline(&shader, "glow up", "fs_bloom_up", Some(add)),
        prefilter_hq: pipeline(
            &shader_high,
            "glow prefilter hq",
            "fs_bloom_prefilter_hq",
            Some(None),
        ),
        up_hq: pipeline(&shader_high, "glow up hq", "fs_bloom_up_hq", Some(add)),
        composite_std: pipeline(&shader, "composite", "fs_composite", None),
        composite_hq: pipeline(&shader_high, "composite hq", "fs_composite", None),
        chain_layout,
        composite_layout,
        sampler,
        glow,
        lut,
        lut_view,
        lut_key: Cell::new(None),
        lut_wait: Cell::new(0),
        hq: Cell::new(false),
        grade: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grade"),
            size: size_of::<Grade>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    }
}

/// The post shader's text for Standard (`high` false) or for High and Ultra.
fn source(high: bool) -> String {
    crate::variant::select(
        &crate::real::text("post.wgsl", include_str!("shaders/post.wgsl")),
        high,
    )
}

/// The fewest frames between two makes of the grade table.
const LUT_EVERY: u32 = 8;

impl PostGpu {
    /// The pipeline that grades the frame onto the screen: the High and Ultra
    /// one when this frame's grade is theirs (`write_grade` says).
    pub fn composite(&self) -> &wgpu::RenderPipeline {
        if self.hq.get() {
            &self.composite_hq
        } else {
            &self.composite_std
        }
    }

    /// Upload the grade of `look`, and the time for the film grain.
    #[allow(clippy::too_many_arguments)]
    pub fn write_grade(
        &self,
        queue: &wgpu::Queue,
        look: &Look,
        time_seconds: f32,
        cinema: &Cinema,
        world_scale: f32,
        quality: &Quality,
        filmic: bool,
        world_height: u32,
        peak_white: f32,
        air: &Air,
        screen_right_wind: f32,
        screened: &Screened,
    ) {
        // Clarity keeps the plain curve and the plain glow, whatever the tier.
        let tier = if quality.clarity {
            Tier::Standard
        } else {
            quality.tier
        };
        self.hq.set(tier != Tier::Standard);
        if tier != Tier::Standard {
            let key = GradeKey::of(look);
            // The table is made on the CPU, so a look that moves every frame
            // (the clock, the land under the camera, the weather) is let be
            // for a few frames between makes; the first is at once.
            let wait = self.lut_wait.get().saturating_sub(1);
            self.lut_wait.set(wait);
            let first = self.lut_key.get().is_none();
            if self.lut_key.get() != Some(key) && (first || wait == 0) {
                self.lut_key.set(Some(key));
                self.lut_wait.set(LUT_EVERY);
                queue.write_texture(
                    self.lut.as_image_copy(),
                    &grade_lut::build(&key),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(grade_lut::WIDTH as u32 * 4),
                        rows_per_image: Some(grade_lut::SIZE as u32),
                    },
                    wgpu::Extent3d {
                        width: grade_lut::WIDTH as u32,
                        height: grade_lut::SIZE as u32,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let ultra = tier == Tier::Ultra;
        // Ultra's extras go while the governor holds the sky's off.
        let extras = ultra && quality.shed_lane() < 8.5;
        let veils = tier != Tier::Standard;
        let grade = Grade {
            tone: [look.exposure, look.contrast, look.saturation, look.vignette],
            shadow_tint: rgba(look.shadow_tint, 0.0),
            light_tint: rgba(look.light_tint, 0.0),
            film: [
                look.grain,
                time_seconds,
                world_scale,
                cinema.sharpen.clamp(0.0, 1.0),
            ],
            camera: [
                cinema.shake[0],
                cinema.shake[1],
                // Zoomed in just enough that the shaken picture still
                // fills the screen.
                1.0 + 2.0 * cinema.shake[0].abs().max(cinema.shake[1].abs()),
                cinema.bars.clamp(0.0, MAX_BARS),
            ],
            focus: [
                cinema.tilt.clamp(0.0, 1.0),
                cinema.shafts.clamp(0.0, 1.0),
                cinema.sun[0],
                cinema.sun[1],
            ],
            mode: [
                tier.lane(),
                f32::from(u8::from(tier != Tier::Standard && filmic)),
                peak_white,
                (world_height / 2).max(1) as f32,
            ],
            // The plain glow: a threshold of 2.2 and a knee of 0.8, as it always
            // was. High and Ultra: light from about the white of sunlit paint
            // glows, over a knee that starts it near 0.55, less strongly and with a warm halation.
            bloom: if tier == Tier::Standard {
                [2.2, 0.8, 1.0, 0.0]
            } else {
                [
                    1.15,
                    0.6,
                    if ultra { 0.7 } else { 0.62 },
                    if ultra { 0.55 } else { 0.35 },
                ]
            },
            air: [
                if veils { air.rain } else { 0.0 },
                if veils { air.snow } else { 0.0 },
                if veils { air.dust } else { 0.0 },
                // Three layers on High, five (two nearer ones) on Ultra.
                match (veils, extras) {
                    (false, _) => 0.0,
                    (true, false) => 3.0,
                    (true, true) => 5.0,
                },
            ],
            view: [
                screen_right_wind,
                // The rain the particles draw thins out toward the strategy
                // view's far zooms, where these take over.
                0.55 + 0.45 * ((air.zoom - 40.0) / 90.0).clamp(0.0, 1.0),
                f32::from(u8::from(extras)),
                // Under Clarity (the plain tier above) there is no haze.
                if tier == Tier::Standard {
                    0.0
                } else {
                    screened.count as f32
                },
            ],
            distort: screened.distort,
            ray: screened.ray.map(|v| v.extend(0.0).to_array()),
            fall: {
                let right = screened.ray[1];
                // Rain always slants a little; a wind across the view more.
                let slant = right.normalize_or_zero() * (screen_right_wind * 1.6);
                (slant + glam::Vec3::new(0.10, -1.0, 0.06))
                    .normalize()
                    .extend(air.eye)
                    .to_array()
            },
        };
        queue.write_buffer(&self.grade, 0, bytemuck::bytes_of(&grade));
    }

    /// The HDR image and glow chain for a `width × height` frame.
    pub fn targets(&self, device: &wgpu::Device, width: u32, height: u32) -> PostTargets {
        let image = |label, width, height, mips| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.hdr_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let texel_bytes = u64::from(self.hdr_format.block_copy_size(None).unwrap_or(8));
        let hdr = image("hdr", width, height, 1);
        let hdr = hdr.create_view(&Default::default());
        let mut gpu_bytes = u64::from(width) * u64::from(height) * texel_bytes;
        let mut levels = Vec::new();
        let (w, h) = ((width / 2).max(1), (height / 2).max(1));
        if self.glow {
            let count = (w.min(h).max(1).ilog2().saturating_sub(2)).clamp(1, BLOOM_LEVELS);
            let chain = image("glow", w, h, count);
            for mip in 0..count {
                let view = chain.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    ..Default::default()
                });
                let group = self.group(device, &self.chain_layout, &view, None);
                levels.push(Level { view, group });
                gpu_bytes +=
                    u64::from((w >> mip).max(1)) * u64::from((h >> mip).max(1)) * texel_bytes;
            }
        }
        // With the glow off the composite never reads its glow binding.
        PostTargets {
            drawn: self.groups(device, &hdr, levels.first().map_or(&hdr, |l| &l.view)),
            hdr,
            levels,
            gathered: None,
            now: 0,
            gpu_bytes,
        }
    }

    /// Read `images` by turns in place of the drawn image.
    pub fn gather_from(
        &self,
        device: &wgpu::Device,
        t: &mut PostTargets,
        images: &[wgpu::TextureView; 2],
    ) {
        let glow = t.levels.first().map(|l| &l.view);
        t.gathered =
            Some([0, 1].map(|i| self.groups(device, &images[i], glow.unwrap_or(&images[i]))));
    }

    /// The groups that read `view`: for the glow, and for the composite.
    fn groups(
        &self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        glow: &wgpu::TextureView,
    ) -> [wgpu::BindGroup; 2] {
        [
            self.group(device, &self.chain_layout, view, None),
            self.group(device, &self.composite_layout, view, Some(glow)),
        ]
    }

    /// A bind group reading `view` (and, for the composite, `glow`).
    fn group(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
        glow: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: self.grade.as_entire_binding(),
            },
        ];
        if let Some(glow) = glow {
            entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(glow),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&self.lut_view),
            });
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout,
            entries: &entries,
        })
    }

    /// Build the glow chain from the drawn HDR image. Returns the passes run.
    pub fn glow(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        t: &PostTargets,
        timer: Option<&mut crate::timing::GpuTimer>,
    ) -> u32 {
        // The chain is timed as one: from the start of its first pass to the
        // end of its last.
        let passes = (t.levels.len() * 2).saturating_sub(1);
        // No queries are taken for a chain with no passes (glow off): none
        // would write them.
        let span = timer
            .filter(|_| passes > 0)
            .and_then(|timer| timer.span("glow"));
        let mut index = 0;
        let mut pass = |encoder: &mut wgpu::CommandEncoder,
                        pipeline: &wgpu::RenderPipeline,
                        from: &wgpu::BindGroup,
                        to: &wgpu::TextureView,
                        load| {
            let (first_pass, last_pass) = (index == 0, index + 1 == passes);
            let timestamp_writes =
                span.filter(|_| first_pass || last_pass)
                    .map(|(set, first, last)| wgpu::RenderPassTimestampWrites {
                        query_set: set,
                        beginning_of_pass_write_index: first_pass.then_some(first),
                        end_of_pass_write_index: last_pass.then_some(last),
                    });
            index += 1;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glow"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, from, &[]);
            pass.draw(0..3, 0..1);
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        let Some(first) = t.levels.first() else {
            return 0;
        };
        let (prefilter, up) = if self.hq.get() {
            (&self.prefilter_hq, &self.up_hq)
        } else {
            (&self.prefilter, &self.up)
        };
        pass(encoder, prefilter, &t.groups()[0], &first.view, clear);
        for pair in t.levels.windows(2) {
            let [big, small] = pair else { unreachable!() };
            pass(encoder, &self.down, &big.group, &small.view, clear);
        }
        for pair in t.levels.windows(2).rev() {
            let [big, small] = pair else { unreachable!() };
            pass(encoder, up, &small.group, &big.view, wgpu::LoadOp::Load);
        }
        (t.levels.len() * 2 - 1) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's `Grade` is ten vec4s, the distortions, the camera's three
    /// rays and the way rain falls; the buffer must match it.
    #[test]
    fn the_grade_uniform_matches_the_shaders() {
        assert_eq!(size_of::<Grade>(), (14 + MAX_DISTORTIONS) * 16);
        let shader = include_str!("shaders/post.wgsl");
        assert!(shader.contains(&format!("distort: array<vec4<f32>, {MAX_DISTORTIONS}>")));
    }

    #[test]
    fn the_screens_rays_run_from_the_eye_through_the_corners() {
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        let (eye, at) = (
            glam::Vec3::new(3.0, 12.0, 9.0),
            glam::Vec3::new(1.0, 0.0, -2.0),
        );
        let view = perspective(0.6, 1.5, 0.5, 200.0) * look_at_mat4(eye, at, glam::Vec3::Y);
        let [middle, right, up] = screen_rays(view);
        assert!(middle.dot((at - eye).normalize()) > 0.9999);
        for (x, y) in [(-1.0, -1.0), (1.0, 0.5), (0.3, 1.0)] {
            let seen = view * (eye + (middle + right * x + up * y) * 7.0).extend(1.0);
            assert!((seen.x / seen.w - x).abs() < 1e-3 && (seen.y / seen.w - y).abs() < 1e-3);
        }
    }

    #[test]
    fn a_source_on_the_screen_is_projected_and_one_behind_the_camera_is_not() {
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        let view = perspective(0.6, 16.0 / 9.0, 0.5, 200.0)
            * look_at_mat4(
                glam::Vec3::new(0.0, 10.0, 10.0),
                glam::Vec3::ZERO,
                glam::Vec3::Y,
            );
        let list = [
            Distortion {
                pos: glam::Vec3::ZERO,
                radius: 2.0,
                amount: 1.0,
                ring: false,
            },
            Distortion {
                pos: glam::Vec3::new(0.0, 10.0, 30.0),
                radius: 2.0,
                amount: 1.0,
                ring: false,
            },
            Distortion {
                pos: glam::Vec3::ZERO,
                radius: 2.0,
                amount: 1.0,
                ring: true,
            },
        ];
        let Screened {
            distort: out,
            count: n,
            ..
        } = project_distortions(&list, view, 16.0 / 9.0);
        assert_eq!(n, 2);
        // The middle of the screen, a positive radius, shimmer then ring (the
        // ring's strength is negative).
        assert!((out[0][0] - 0.5).abs() < 0.05 && (out[0][1] - 0.5).abs() < 0.05);
        assert!(out[0][2] > 0.01 && out[0][3] > 0.0 && out[0][3] < 0.005);
        assert!(out[1][3] < 0.0 && out[1][3] > -0.005);
    }
}
