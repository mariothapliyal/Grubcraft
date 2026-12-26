//! The battle effects of the realistic look: fire, smoke, dust, bursts,
//! liquids and breaking glass drawn from animated picture sheets
//! ([`gc_assets::effects`], `shaders/battle_fx.wgsl`).
//!
//! The recipes ([`crate::Effects`]) make them as [`Particle`]s whose
//! [`Shape`](crate::Shape) is a sheet's, so they reach the renderer the way
//! every particle does; [`ParticlesGpu`](crate::particles::ParticlesGpu)
//! hands them here. What differs from the small particles:
//!
//! - One picture is a whole cloud or fire with its own shading, where the
//!   old way piled up dozens of puffs. A few hundred live at once, not
//!   thousands, so the CPU can move them, leave out what is out of sight and
//!   draw them from the furthest to the nearest.
//! - A fire that burns on is one picture that goes on playing. Its recipe
//!   asks for it again every frame; asking for a looping sheet where one
//!   already plays keeps that one alive.
//! - What they cost is the area of the screen they cover, one over another.
//!   [`BattleFx::frame`] adds it up before drawing and thins the dust, then
//!   the smoke, when it passes the tier's [`budget`], and at the last some of
//!   the fires. Bursts and blood stay.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use gc_assets::effects::{self, FRAMES, Kind, LARGE, SHEETS, SMALL, Shown};
use gc_platform::logln;
use glam::{Mat4, Vec2, Vec3};

use crate::Tier;
use crate::particles::{Particle, Shape, flags};

/// The most clouds drawn in a frame; the nearest stay.
const MOST: usize = 3072;
/// The most alive at once; new ones are refused past it, fires aside.
const MOST_ALIVE: usize = 8192;
/// Seconds a looping sheet takes to come up, and to go when nothing asks for
/// it any longer.
const COMES: f32 = 0.5;
const GOES: f32 = 0.7;
/// Looping sheets nearer to each other than this (tiles) are the same one.
const SAME: f32 = 0.2;
/// The wind as the shaders have it (`WIND_DIR` in world.wgsl).
const WIND: Vec2 = Vec2::new(0.8, 0.6);
/// How far a column's top leans with the wind for each tile it rises.
const LEAN: f32 = 0.35;

/// How many times over the screen may be covered by clouds: the sum of their
/// areas over the screen's.
fn budget(tier: Tier) -> f32 {
    match tier {
        Tier::Ultra => 2.5,
        _ => 1.8,
    }
}

/// Bits of an instance's third sheet byte; the shader's `FX_*`.
const IS_LARGE: u8 = 1;
const MIRROR: u8 = 2;
const STANDS: u8 = 4;
const LOOPS: u8 = 8;
/// A sheet played slower than this many pictures a second blends each into the
/// next, which reads two at every pixel. The rest go from one to the next at
/// once, as film does (a whole `frame`, which the shader reads once).
const BLEND_BELOW: f32 = 29.0;

/// A cloud as the GPU reads it (`FxIn` in the shader).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Instance {
    at: [f32; 4],
    turn: [f32; 4],
    shown: Shown,
    tint: [u8; 4],
    play: [f32; 4],
    sheet: [u8; 4],
    _pad: u32,
}

#[derive(Clone, Copy, Debug)]
struct Cloud {
    p: Particle,
    sheet: usize,
    born: f32,
    dies: f32,
    /// A looping one's: where it was first asked for, and when last.
    place: Place,
    asked: f32,
}

/// A looping sheet's place: the sheet and the cell of [`SAME`] tiles on the
/// ground. Its height may change, as a burning tree's top does.
type Place = (usize, [i32; 2]);

fn place(sheet: usize, pos: Vec3) -> Place {
    (sheet, [pos.x, pos.z].map(|v| (v / SAME).round() as i32))
}

/// The sheets on the GPU, and what draws them.
struct Gpu {
    group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    /// [`FRAMES`] for each sheet.
    boxes: Vec<Shown>,
    bytes: u64,
}

/// What a frame's clouds came to, for the dev knob `GC_FX_STATS=1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Tally {
    pub alive: usize,
    /// Those that would be drawn with no limit on their number.
    pub shown: usize,
    pub drawn: usize,
    /// Times over the screen they would cover, and do once thinned.
    pub wanted: f32,
    pub covered: f32,
}

/// Reads the pack of the sheets (see [`effects::Effects`]), or nothing if it
/// is not to be had any more.
pub type ReadSheets = Box<dyn FnMut() -> Option<Box<dyn AsRef<[u8]>>>>;

#[derive(Default)]
pub(crate) struct BattleFx {
    /// Where the sheets are read, until High or Ultra first puts them on the
    /// GPU. They are not held after that.
    pack: Option<(ReadSheets, wgpu::BindGroupLayout)>,
    gpu: Option<Gpu>,
    tier: Option<Tier>,
    pending: Vec<Particle>,
    live: Vec<Cloud>,
    /// Where the looping ones among `live` play.
    playing: HashMap<Place, usize>,
    /// The share of dust and smoke drawn, easing toward what fits.
    thin: Option<f32>,
    drawn: u32,
    /// When the last frame was laid out, by the wall clock.
    laid: Option<std::time::Instant>,
    pub tally: Tally,
}

/// The camera as the clouds need it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Eye {
    pub at: Vec3,
    pub view_proj: Mat4,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    crate::particles::smoothstep(a, b, x)
}

/// Where a particle has got to `t` seconds from its start (the same sums as
/// `fx_displacement` in particles.wgsl, and its drift on the wind).
fn travelled(p: &Particle, t: f32) -> Vec3 {
    let k = p.drag.max(0.02);
    let e = (1.0 - (-k * t).exp()) / k;
    let mut d = p.vel * e + Vec3::Y * ((p.lift - p.gravity) * (t - e) / k);
    if p.flags & flags::WIND != 0 {
        let w = WIND * (0.45 * t * smoothstep(0.0, 1.5, t));
        d += Vec3::new(w.x, 0.0, w.y);
    }
    d
}

/// Below what share kept (1 with room for all) this cloud goes. The dust
/// goes first, each puff at its own share, then the sparks over big fires and
/// the columns of smoke. Some of the fires follow only when they alone are
/// more than the screen has room for, a town alight close by. Bursts, blood,
/// water and glass (`None`) always stay.
fn goes_below(sheet: usize, seed: u8) -> Option<f32> {
    let chance = f32::from(seed) / 256.0;
    match SHEETS[sheet].kind {
        Kind::Fire if Shape::EmberSheet.sheet() == Some(sheet) => Some(0.55),
        Kind::Fire => Some(0.1 + 0.2 * chance),
        Kind::Smoke if SHEETS[sheet].loops => Some(0.15 + 0.4 * chance),
        Kind::Smoke => Some(0.55 + 0.45 * chance),
        _ => None,
    }
}
/// The least share kept, at which more than half the fires still burn.
const LEAST: f32 = 0.12;

/// How much of the way to go in `dt` seconds toward something new: most of it
/// in a fifth of a second.
fn ease(dt: f32) -> f32 {
    1.0 - (-6.0 * dt.max(0.0)).exp()
}

impl BattleFx {
    /// Read the sheets with `read` when High or Ultra is first drawn.
    pub fn set_pack(
        &mut self,
        device: &wgpu::Device,
        world_layout: &wgpu::BindGroupLayout,
        read: ReadSheets,
    ) -> Result<(), String> {
        if !(device.features()).contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
            return Err("the GPU does not read BC7".into());
        }
        self.pack = Some((read, world_layout.clone()));
        Ok(())
    }

    /// Queue a sheet's particle for the next frame.
    pub fn spawn(&mut self, p: &Particle) {
        if self.gpu.is_some() && self.pending.len() < MOST_ALIVE {
            self.pending.push(*p);
        }
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.live.clear();
        self.playing.clear();
        self.drawn = 0;
    }

    /// Whether the sheets are there to be drawn at the present tier.
    pub fn ready(&self) -> bool {
        self.gpu.is_some() && self.tier.is_some_and(|t| t != Tier::Standard)
    }

    pub fn bytes(&self) -> u64 {
        self.gpu.as_ref().map_or(0, |g| g.bytes)
    }

    /// Put `pack`'s sheets on the GPU.
    fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        hdr: crate::Hdr,
        world_layout: &wgpu::BindGroupLayout,
        pack: &effects::Effects<'_>,
    ) -> Gpu {
        let mut up = crate::upload::Uploader::new(device, queue);
        let mut array = |label, blocks: &[gc_assets::model::Block], side: u32, large: bool| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: effects::layers(large) as u32,
                },
                mip_level_count: effects::mips_of(side),
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bc7RgbaUnorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let mips = effects::mips_of(side);
            crate::detail::upload_bc7_layers(&mut up, &texture, blocks, side, mips);
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let small = array("battle effects, 1K", pack.small, SMALL, false);
        let large = array("battle effects, 2K", pack.large, LARGE, true);
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("battle effects"),
            entries: &[
                texture(0),
                texture(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("battle effects"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("battle effects"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&small),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&large),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("battle effects"),
            bind_group_layouts: &[Some(world_layout), Some(&layout)],
            immediate_size: 0,
        });
        Gpu {
            group,
            pipeline: pipeline(device, &layout, hdr),
            instances: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("battle effects"),
                size: (MOST * size_of::<Instance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            boxes: pack.boxes.to_vec(),
            bytes: (size_of_val(pack.small) + size_of_val(pack.large)) as u64,
        }
    }

    /// Get ready to draw at `tier`.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        hdr: crate::Hdr,
        tier: Tier,
    ) {
        self.tier = Some(tier);
        if tier == Tier::Standard {
            self.clear();
            return;
        }
        let Some((mut read, world_layout)) = self.pack.take() else {
            return;
        };
        let Some(bytes) = read() else { return };
        match effects::Effects::parse((*bytes).as_ref()) {
            Ok(sheets) => {
                self.gpu = Some(Self::upload(device, queue, hdr, &world_layout, &sheets));
            }
            Err(e) => logln!("grubcraft: effect sheets off: {e}"),
        }
    }

    /// Move the clouds on to effects time `now` and lay out those `eye` sees.
    pub fn frame(&mut self, queue: &wgpu::Queue, now: f32, eye: Eye) {
        self.take_in(now);
        let Some(gpu) = &self.gpu else { return };
        let thin = self.thin.unwrap_or(1.0);
        let (instances, tally) = lay_out(&self.live, &gpu.boxes, now, eye, thin);
        // Ease toward what fits, so nothing comes and goes in a blink.
        // (Not too far in one slow frame, or it would swing to and fro.)
        // By what this share came to, not what it was meant to: the fires
        // that always stay take their part of the budget first.
        let room = budget(self.tier.unwrap_or(Tier::High)) / tally.covered.max(1e-3);
        let places = MOST as f32 * 0.9 / tally.shown.max(1) as f32;
        let fits = (thin * room.min(places)).clamp(LEAST, 1.0);
        let dt = self.laid.replace(std::time::Instant::now());
        let dt = dt.map_or(0.0, |t| t.elapsed().as_secs_f32());
        self.thin = Some(thin + (fits - thin) * ease(dt).min(0.15));
        self.drawn = instances.len() as u32;
        self.tally = tally;
        report(&self.tally, thin);
        if !instances.is_empty() {
            queue.write_buffer(&gpu.instances, 0, bytemuck::cast_slice(&instances));
        }
    }

    /// Let the dead go and start (or keep alive) what was asked for.
    fn take_in(&mut self, now: f32) {
        let before = self.live.len();
        self.live.retain(|c| c.dies > now);
        if self.live.len() != before {
            self.playing = (self.live.iter().enumerate())
                .filter(|(_, c)| SHEETS[c.sheet].loops)
                .map(|(i, c)| (c.place, i))
                .collect();
        }
        for p in std::mem::take(&mut self.pending) {
            let Some(sheet) = p.shape.sheet() else {
                continue;
            };
            let loops = SHEETS[sheet].loops;
            let born = now - p.age;
            // A looping one goes on for its life (a moment) after the last
            // time it was asked for, then fades.
            let dies = born + p.life + if loops { GOES } else { 0.0 };
            let at = place(sheet, p.pos);
            if loops {
                if let Some(&i) = self.playing.get(&at) {
                    let c: &mut Cloud = &mut self.live[i];
                    c.born = c.born.min(born);
                    c.dies = c.dies.max(dies);
                    // Toward what is asked for now: a fire grows, a tree
                    // burns down.
                    let k = ease(now - c.asked);
                    c.asked = now;
                    c.p.pos += (p.pos - c.p.pos) * k;
                    c.p.size[0] += (p.size[0] - c.p.size[0]) * k;
                    c.p.light += (p.light - c.p.light) * k;
                    for (old, new) in c.p.color.iter_mut().zip(p.color) {
                        let step = (f32::from(new) - f32::from(*old)) * k;
                        // At least one step of 255, or it would stop short.
                        let step = if step.abs() < 1.0 {
                            step.signum() * step.abs().ceil()
                        } else {
                            step
                        };
                        *old = (f32::from(*old) + step) as u8;
                    }
                    continue;
                }
                self.playing.insert(at, self.live.len());
            } else {
                // The last quarter is for blasts, blood and the like.
                let most = match SHEETS[sheet].kind {
                    Kind::Smoke => MOST_ALIVE * 3 / 4,
                    _ => MOST_ALIVE,
                };
                if dies <= now || self.live.len() >= most {
                    continue;
                }
            }
            self.live.push(Cloud {
                p,
                sheet,
                born,
                dies,
                place: at,
                asked: now,
            });
        }
    }

    /// Draw them, over the finished world; the draw calls made.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let Some(gpu) = self.gpu.as_ref().filter(|_| self.drawn > 0 && self.ready()) else {
            return 0;
        };
        pass.set_pipeline(&gpu.pipeline);
        pass.set_bind_group(1, &gpu.group, &[]);
        pass.set_vertex_buffer(0, gpu.instances.slice(..));
        pass.draw(0..4, 0..self.drawn);
        1
    }
}

/// `GC_FX_STATS=1` (a dev knob): how many clouds there are and how much of the
/// screen they cover, every 10 frames.
fn report(tally: &Tally, thin: f32) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static FRAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !*ON.get_or_init(|| std::env::var("GC_FX_STATS").is_ok_and(|v| v == "1")) {
        return;
    }
    if FRAME
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .is_multiple_of(10)
    {
        eprintln!("effects: {tally:?}, share kept {thin:.2}");
    }
}

/// The instances of `live` at effects time `now` that `eye` sees, furthest
/// first, with the dust and smoke cut to the share `thin`.
fn lay_out(
    live: &[Cloud],
    boxes: &[Shown],
    now: f32,
    eye: Eye,
    thin: f32,
) -> (Vec<Instance>, Tally) {
    let planes = crate::unit_planes(crate::frustum_planes(eye.view_proj));
    // How much of the screen's half height and width a tile takes at one
    // tile's distance.
    let (tall, wide) = (
        eye.view_proj.row(1).truncate().length(),
        eye.view_proj.row(0).truncate().length(),
    );
    let mut out: Vec<(f32, Instance)> = Vec::new();
    let mut tally = Tally {
        alive: live.len(),
        ..Tally::default()
    };
    for c in live {
        let (sheet, p) = (&SHEETS[c.sheet], &c.p);
        let age = now - c.born;
        let u = (age / p.life).clamp(0.0, 1.0);
        let half = if sheet.loops {
            p.size[0]
        } else {
            p.size[0] + (p.size[1] - p.size[0]) * u.sqrt()
        };
        let at = p.pos + travelled(p, age);
        let stands = sheet.foot < 0.4;
        let middle = at + Vec3::Y * if stands { half * 0.7 } else { 0.0 };
        if (planes.iter()).any(|n| n.truncate().dot(middle) + n.w < -half * 1.6) {
            continue;
        }
        let (frame, pace, shows) = if sheet.loops {
            let phase = f32::from(p.seed) / 4.0;
            let shows = smoothstep(0.0, COMES, age) * smoothstep(0.0, GOES, c.dies - now);
            let frame = (now * sheet.fps + phase).rem_euclid(FRAMES as f32);
            (frame, sheet.fps, shows)
        } else {
            (u * (FRAMES as f32 - 1.0), FRAMES as f32 / p.life, 1.0)
        };
        let blends = pace < BLEND_BELOW;
        let frame = if blends { frame } else { frame.floor() };
        let i = (frame as usize).min(FRAMES - 1);
        let next = if !blends {
            i
        } else if sheet.loops {
            (i + 1) % FRAMES
        } else {
            (i + 1).min(FRAMES - 1)
        };
        let of = |i: usize| boxes[c.sheet * FRAMES + i];
        let Some(shown) = join(of(i), of(next)) else {
            continue;
        };
        let dist = eye.at.distance(middle).max(0.1);
        // Not from inside: one round the eye would fill the screen.
        let clear = smoothstep(0.8, 2.0, dist / half);
        let alpha = f32::from(p.color[3]) / 255.0 * shows * clear;
        // Smaller than a pixel or so is nothing.
        if alpha < 0.01 || half * tall / dist < 0.0015 {
            continue;
        }
        let share = f32::from(shown[2] - shown[0]) * f32::from(shown[3] - shown[1]) / 65025.0;
        let area = (half * tall / dist).min(1.0) * (half * wide / dist).min(1.0) * share;
        tally.wanted += area;
        // It fades over a part of the range, so none goes in a blink.
        let kept = goes_below(c.sheet, p.seed)
            .map_or(1.0, |least| ((thin - least) * 12.0 + 1.0).clamp(0.0, 1.0));
        if alpha * kept < 0.01 {
            continue;
        }
        tally.covered += area;
        let turn = if stands {
            let lean = if sheet.loops { WIND * LEAN } else { Vec2::ZERO };
            [1.0, 0.0, lean.x, lean.y]
        } else {
            let angle = if p.flags & flags::STRETCH != 0 {
                // It flies to the picture's right.
                let fwd = (at - eye.at).normalize_or(Vec3::NEG_Z);
                let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
                p.vel.dot(right.cross(fwd)).atan2(p.vel.dot(right))
            } else {
                f32::from(p.seed) * 0.0246 + f32::from(p.spin) * 0.25 * age
            };
            [angle.cos(), angle.sin(), 0.0, 0.0]
        };
        let mut bits = 0;
        for (on, bit) in [
            (sheet.large, IS_LARGE),
            (p.seed & 1 == 1 && p.flags & flags::STRETCH == 0, MIRROR),
            (stands, STANDS),
            (sheet.loops, LOOPS),
        ] {
            bits |= if on { bit } else { 0 };
        }
        // Dust hugs the feet of those who raise it; the rest stands well
        // clear of what it burns or bursts on.
        let pull = half * if sheet.kind == Kind::Smoke { 0.35 } else { 0.6 };
        let [r, g, b, _] = p.color;
        out.push((
            dist,
            Instance {
                at: at.extend(half).to_array(),
                turn,
                shown,
                tint: [r, g, b, (alpha * kept * 255.0) as u8],
                play: [frame, sheet.foot, pull, p.light],
                sheet: [
                    effects::first_layer(c.sheet) as u8,
                    sheet.kind as u8,
                    bits,
                    0,
                ],
                _pad: 0,
            },
        ));
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    tally.shown = out.len();
    let extra = out.len().saturating_sub(MOST);
    out.drain(..extra);
    tally.drawn = out.len();
    (out.into_iter().map(|(_, i)| i).collect(), tally)
}

/// The box round two boxes, or none when both are empty.
fn join(a: Shown, b: Shown) -> Option<Shown> {
    match (a[2] > a[0], b[2] > b[0]) {
        (false, false) => None,
        (true, false) => Some(a),
        (false, true) => Some(b),
        (true, true) => Some([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]),
    }
}

/// The High and Ultra world shader with the clouds behind it.
pub(crate) fn source() -> String {
    crate::rock::world_source_for(true)
        + "\n"
        + &crate::real::text("battle_fx.wgsl", include_str!("../shaders/battle_fx.wgsl"))
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    hdr: crate::Hdr,
) -> wgpu::RenderPipeline {
    let shader = crate::shader::module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("battle_fx.wgsl"),
            source: wgpu::ShaderSource::Wgsl(source().into()),
        },
    );
    // Premultiplied: what covers and what shines in one pass, so that they
    // sort together.
    let premultiplied = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("battle effects"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_battle_fx"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4, 3 => Unorm8x4,
                    4 => Float32x4, 5 => Uint8x4
                ],
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: crate::DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: hdr.multisample(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_battle_fx"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: hdr.format,
                blend: Some(wgpu::BlendState {
                    color: premultiplied,
                    alpha: super::MARKS,
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl crate::Renderer {
    /// Tell the renderer how to `read` the battle effects' picture sheets, for
    /// the realistic look. It does so once, when High or Ultra is first drawn,
    /// and lets go of what it read once that is on the GPU. Without them (or on a GPU that cannot read them) the
    /// effects stay the small particles, as `GC_FX_SHEETS=0` (a dev knob)
    /// has them, to compare the two.
    pub fn set_effect_sheets(&mut self, read: ReadSheets) -> Result<(), String> {
        let off = std::env::var("GC_FX_SHEETS").is_ok_and(|v| v == "0");
        if off || !crate::real::on() {
            return Ok(());
        }
        self.particles.set_sheets(&self.device, read)
    }

    /// Whether the effects are drawn from sheets now (High and Ultra).
    pub fn effect_sheets(&self) -> bool {
        self.particles.sheets_ready()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eye() -> Eye {
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        let at = Vec3::new(0.0, 20.0, 20.0);
        let view = look_at_mat4(at, Vec3::ZERO, Vec3::Y);
        Eye {
            at,
            view_proj: perspective(0.7, 1.6, 0.1, 500.0) * view,
        }
    }

    fn fx(particles: &[Particle], now: f32) -> BattleFx {
        let mut fx = BattleFx {
            pending: particles.to_vec(),
            ..Default::default()
        };
        fx.take_in(now);
        fx
    }

    const WHOLE: [Shown; SHEETS.len() * FRAMES] = [[0, 0, 255, 255]; SHEETS.len() * FRAMES];

    #[test]
    fn the_shader_validates_and_reaches_metal() {
        let src = source();
        let module = naga::front::wgsl::parse_str(&src)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::back::msl::write_string(
            &module,
            &info,
            &naga::back::msl::Options {
                lang_version: (2, 1),
                fake_missing_bindings: true,
                ..Default::default()
            },
            &Default::default(),
        )
        .expect("translates to Metal");
    }

    #[test]
    fn a_fire_asked_for_every_frame_is_one_picture_that_ends() {
        let fire = Particle {
            shape: Shape::FireSmall,
            life: 0.2,
            ..Particle::default()
        };
        let mut fx = fx(&[fire], 0.0);
        for k in 1..100 {
            fx.pending.push(fire);
            fx.take_in(k as f32 * 0.05);
        }
        assert_eq!(fx.live.len(), 1);
        assert_eq!(fx.live[0].born, 0.0);
        fx.take_in(5.0 + 0.2 + GOES);
        assert!(fx.live.is_empty() && fx.playing.is_empty());
    }

    #[test]
    fn clouds_are_drawn_from_the_back_and_only_in_view() {
        let puff = |z: f32| Particle {
            pos: Vec3::new(0.0, 0.0, z),
            shape: Shape::SmokePuff,
            size: [1.0, 1.0],
            ..Particle::default()
        };
        let fx = fx(&[puff(2.0), puff(-5.0), puff(80.0), puff(0.0)], 0.0);
        let (drawn, tally) = lay_out(&fx.live, &WHOLE, 0.5, eye(), 1.0);
        let z: Vec<f32> = drawn.iter().map(|i| i.at[2]).collect();
        assert_eq!(z, [-5.0, 0.0, 2.0]);
        assert!(tally.covered > 0.0 && tally.covered == tally.wanted);
    }

    /// A screen too full loses dust before columns of smoke, and no fire.
    #[test]
    fn dust_goes_first_and_fire_stays() {
        let of = |shape, n: usize| -> Vec<Particle> {
            (0..n)
                .map(|i| Particle {
                    pos: Vec3::new(i as f32 * 0.05 - 3.0, 0.0, 0.0),
                    shape,
                    size: [1.5, 1.5],
                    life: 3.0,
                    seed: (i * 4) as u8,
                    ..Particle::default()
                })
                .collect()
        };
        let left = |shape, thin| {
            let fx = fx(&of(shape, 64), 0.0);
            let all = fx.live.len();
            let (drawn, _) = lay_out(&fx.live, &WHOLE, 1.0, eye(), thin);
            drawn.len() as f32 / all as f32
        };
        assert_eq!(left(Shape::DustCharge, 1.0), 1.0);
        let dust = left(Shape::DustCharge, 0.7);
        assert!(dust > 0.3 && dust < 0.7, "{dust}");
        assert_eq!(left(Shape::SmokeColumn, 0.7), 1.0);
        assert_eq!(left(Shape::DustCharge, 0.4), 0.0);
        let smoke = left(Shape::SmokeColumn, 0.4);
        assert!(smoke > 0.3 && smoke < 0.9, "{smoke}");
        assert_eq!(left(Shape::FireSmall, 0.4), 1.0);
        assert!(left(Shape::FireSmall, LEAST) > 0.5);
        assert_eq!(left(Shape::BurstFirepot, LEAST), 1.0);
    }
}
