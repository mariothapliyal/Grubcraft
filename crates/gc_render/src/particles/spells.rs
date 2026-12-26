//! The shapes of the hero abilities and faction powers in the realistic look
//! (`shaders/spells.wgsl`): [`Sigil`]s lie on the ground, draped over it at
//! their true size, so a player sees how far an ability reaches; [`Ribbon`]s
//! hang in the air between two places: a sword's cut, a beam, a chain, a
//! pillar of light. Fire, dust and sparks round them are ordinary particles.
//!
//! The caller hands over the whole list every frame ([`crate::Renderer::set_spells`]),
//! so nothing here lives on by itself. Standard draws none.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use wgpu::util::DeviceExt;

use crate::Tier;

/// The most of each drawn in a frame; the first of the list stay.
pub const MAX_SIGILS: usize = 256;
pub const MAX_RIBBONS: usize = 512;
/// Squares along a sigil's side and pieces along a ribbon: the shader's
/// `SIGIL_GRID` and `RIBBON_STEPS`.
const SIGIL_GRID: u32 = 28;
const RIBBON_STEPS: u32 = 20;
/// Pieces round the edge of a [`Mark::Field`]: the shader's `FIELD_STEPS`.
/// Only its edge is laid out, for it may span half the screen.
const FIELD_STEPS: u32 = 96;

/// What a sigil shows. The order is the shader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Mark {
    /// A wave running outward: its front is at `grow` of the radius.
    Wave,
    /// A written circle with a five-pointed star, drawn on as `grow` rises.
    Seal,
    /// A rising sun: a ring of fire with broad rays turning inside it.
    Sun,
    /// Cracks in the earth, glowing in their depth.
    Cracks,
    /// Living veins creeping outward to `grow` of the radius.
    Veins,
    /// A pit lined with teeth, open as far as `grow`.
    Maw,
    /// Thin standing rings of sound with a shimmer of all colours.
    Harmonic,
    /// A turning pool of ghostly smoke.
    Ghost,
    /// A coin with a square hole and ruled lines of debts round it.
    Ledger,
    /// A burnt streak along the length, white-hot when young.
    Streak,
    /// Round a regiment: a rim that burns or shines, its own look by
    /// `style` (see [`Rim`]).
    Rim,
    /// A living gut along the length, swallowing toward `dir`: what swells
    /// in it shines as `heart` (black for one that lies dry).
    Gut,
    /// The edge of a field of power, `grow` tiles outside the footprint it is
    /// laid round (`half` reaches to the edge): a plucked string, trembling
    /// between beads of glass, lit on the side it powers. Full `strength`
    /// makes it broader too. `dir` is the part of it drawn, from where to
    /// where, as [`Sigil::field_edge`] counts (on past 1, if it must).
    Field,
}

/// How a [`Mark::Rim`] looks: the order is the shader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Rim {
    /// Flames licking outward.
    Fire,
    /// Chevrons running to the front.
    March,
    /// Light running round and round.
    Current,
    /// Ghostly mist.
    Mist,
    /// Ripples of sound.
    Sound,
    /// Wet patches that seethe.
    Seethe,
}

/// A shape on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sigil {
    pub at: Vec2,
    /// Half its width and half its length in tiles; the length is along
    /// `dir`.
    pub half: Vec2,
    pub dir: Vec2,
    pub mark: Mark,
    pub rim: Rim,
    /// sRGB: the body, and the hottest or brightest part.
    pub color: [u8; 3],
    pub heart: [u8; 3],
    /// Seconds since it began.
    pub age: f32,
    /// See the marks, 0 to 1.
    pub grow: f32,
    /// How strongly it shows, 0 to 1.
    pub strength: f32,
    /// Varies the pattern.
    pub seed: u8,
}

/// What a ribbon shows. The order is the shader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Band {
    /// A sword's cut: a brush stroke of ink with a burning edge, drawn from
    /// `from` to `to` as `grow` rises.
    Slash,
    /// A straight beam with a white heart, split in colours at its rim.
    Beam,
    /// A thin trembling thread with beads of light running along it.
    Thread,
    /// A shaft of light standing at `from`, dying away toward `to`.
    Pillar,
    /// Iron links.
    Chain,
    /// Smoke drawn from `from` to `to`.
    Wisp,
}

/// A band in the air, turned to face the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ribbon {
    pub from: Vec3,
    pub to: Vec3,
    /// How far its middle is pushed off the straight line.
    pub bend: Vec3,
    /// Half its width in tiles.
    pub half: f32,
    pub band: Band,
    pub color: [u8; 3],
    pub heart: [u8; 3],
    pub age: f32,
    pub grow: f32,
    pub strength: f32,
    pub seed: u8,
}

impl Sigil {
    /// The place `along` (0 to 1) round the edge of a field that reaches `reach`
    /// tiles past a footprint `foot` tiles either way from its middle, seen from
    /// there: `sp_field_corner` in the shader.
    pub fn field_edge(foot: Vec2, reach: f32, along: f32) -> Vec2 {
        let bend = reach * std::f32::consts::FRAC_PI_2;
        let mut left = along * (4.0 * (foot.x + foot.y) + bend * 4.0);
        // Straight along a side, then round its corner, four times over.
        let (mut out, mut side) = (Vec2::X, Vec2::new(foot.y, foot.x));
        for _ in 0..3 {
            if left <= side.x * 2.0 + bend {
                break;
            }
            left -= side.x * 2.0 + bend;
            (out, side) = (out.perp(), Vec2::new(side.y, side.x));
        }
        let up = out.perp();
        let (sin, cos) = ((left - side.x * 2.0).max(0.0) / reach).sin_cos();
        out * side.y + up * (left.min(side.x * 2.0) - side.x) + (out * cos + up * sin) * reach
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0) as u8
}

/// A sigil as the GPU reads it (`SigilIn` in the shader).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct SigilInstance {
    at: [f32; 4],
    look: [f32; 4],
    color: [u8; 4],
    heart: [u8; 4],
    kind: [u8; 4],
}

impl From<&Sigil> for SigilInstance {
    fn from(s: &Sigil) -> SigilInstance {
        let dir = match s.mark {
            Mark::Field => s.dir,
            _ => s.dir.normalize_or(Vec2::Y),
        };
        let [r, g, b] = s.color;
        SigilInstance {
            at: [s.at.x, s.at.y, s.half.x, s.half.y],
            look: [dir.x, dir.y, s.age, s.grow],
            color: [r, g, b, byte(s.strength)],
            heart: [s.heart[0], s.heart[1], s.heart[2], 0],
            kind: [s.mark as u8, s.rim as u8, s.seed, 0],
        }
    }
}

/// A ribbon as the GPU reads it (`RibbonIn` in the shader).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct RibbonInstance {
    from: [f32; 4],
    to: [f32; 4],
    bend: [f32; 4],
    color: [u8; 4],
    heart: [u8; 4],
    kind: [u8; 4],
}

impl From<&Ribbon> for RibbonInstance {
    fn from(r: &Ribbon) -> RibbonInstance {
        RibbonInstance {
            from: r.from.extend(r.half).to_array(),
            to: r.to.extend(r.age).to_array(),
            bend: r.bend.extend(r.grow).to_array(),
            color: [r.color[0], r.color[1], r.color[2], byte(r.strength)],
            heart: [r.heart[0], r.heart[1], r.heart[2], 0],
            kind: [r.band as u8, r.seed, 0, 0],
        }
    }
}

/// One of the two shapes: its pipeline, its instances and how many there are.
struct Kind {
    pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    /// The corners by turns, where they are shared.
    grid: Option<wgpu::Buffer>,
    corners: u32,
    count: u32,
    /// How many of them, the last ones, are fields' edges, which have corners
    /// of their own after the others' in `grid`.
    fields: u32,
}

#[derive(Default)]
pub(super) struct Spells {
    gpu: Option<[Kind; 2]>,
    on: bool,
    /// What the frame sends, kept for its room.
    sigils: Vec<SigilInstance>,
    ribbons: Vec<RibbonInstance>,
}

impl Spells {
    /// Get ready to draw at `tier`.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        world_layout: &wgpu::BindGroupLayout,
        hdr: crate::Hdr,
        tier: Tier,
    ) {
        self.on = tier != Tier::Standard && crate::real::on();
        if self.on && self.gpu.is_none() {
            self.gpu = Some(make(device, world_layout, hdr));
        }
    }

    pub fn ready(&self) -> bool {
        self.on && self.gpu.is_some()
    }

    pub fn set(&mut self, queue: &wgpu::Queue, sigils: &[Sigil], ribbons: &[Ribbon]) {
        let Some([ground, air]) = &mut self.gpu else {
            return;
        };
        (ground.count, air.count) = (0, 0);
        if !self.on {
            return;
        }
        self.sigils.clear();
        let kept = &sigils[..sigils.len().min(MAX_SIGILS)];
        let field = |s: &&Sigil| s.mark == Mark::Field;
        (self.sigils).extend(kept.iter().filter(|s| !field(s)).map(SigilInstance::from));
        ground.fields = (kept.len() - self.sigils.len()) as u32;
        (self.sigils).extend(kept.iter().filter(field).map(SigilInstance::from));
        self.ribbons.clear();
        (self.ribbons).extend(ribbons.iter().take(MAX_RIBBONS).map(RibbonInstance::from));
        (ground.count, air.count) = (self.sigils.len() as u32, self.ribbons.len() as u32);
        if ground.count > 0 {
            queue.write_buffer(&ground.instances, 0, bytemuck::cast_slice(&self.sigils));
        }
        if air.count > 0 {
            queue.write_buffer(&air.instances, 0, bytemuck::cast_slice(&self.ribbons));
        }
    }

    /// Draw them, over the finished world and under the clouds; the draw
    /// calls made. (Bind group 0 is the world's.)
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let Some(kinds) = self.gpu.as_ref().filter(|_| self.on) else {
            return 0;
        };
        let mut calls = 0;
        for kind in kinds.iter().filter(|k| k.count > 0) {
            pass.set_pipeline(&kind.pipeline);
            pass.set_vertex_buffer(0, kind.instances.slice(..));
            match &kind.grid {
                Some(grid) => {
                    pass.set_index_buffer(grid.slice(..), wgpu::IndexFormat::Uint16);
                    let plain = kind.count - kind.fields;
                    let edge = kind.corners..kind.corners + FIELD_STEPS * 12;
                    for (corners, which) in [(0..kind.corners, 0..plain), (edge, plain..kind.count)]
                    {
                        if !which.is_empty() {
                            pass.draw_indexed(corners, 0, which);
                            calls += 1;
                        }
                    }
                }
                None => {
                    pass.draw(0..kind.corners, 0..kind.count);
                    calls += 1;
                }
            }
        }
        calls
    }
}

/// The High and Ultra world shader with the spells behind it.
pub(crate) fn source() -> String {
    format!(
        "{}\nconst SIGIL_GRID: u32 = {SIGIL_GRID}u;\nconst RIBBON_STEPS: u32 = {RIBBON_STEPS}u;\nconst FIELD_STEPS: u32 = {FIELD_STEPS}u;\n{}",
        crate::rock::world_source_for(true),
        crate::real::text("spells.wgsl", include_str!("../shaders/spells.wgsl"))
    )
}

fn make(device: &wgpu::Device, world_layout: &wgpu::BindGroupLayout, hdr: crate::Hdr) -> [Kind; 2] {
    let shader = crate::shader::module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("spells.wgsl"),
            source: wgpu::ShaderSource::Wgsl(source().into()),
        },
    );
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("spells"),
        bind_group_layouts: &[Some(world_layout)],
        immediate_size: 0,
    });
    let sigil = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4, 3 => Unorm8x4, 4 => Uint8x4
    ];
    let ribbon = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Unorm8x4, 4 => Unorm8x4, 5 => Uint8x4
    ];
    let kind = |label, entries: [&str; 2], attributes: &[wgpu::VertexAttribute], stride, most| {
        // Premultiplied: ink that covers and light that adds, in one pass.
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(entries[0]),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: stride,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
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
                entry_point: Some(entries[1]),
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
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: stride * most as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        (pipeline, instances)
    };
    let (ground, sigils) = kind(
        "spells on the ground",
        ["vs_sigil", "fs_sigil"],
        &sigil,
        size_of::<SigilInstance>() as u64,
        MAX_SIGILS,
    );
    let (air, ribbons) = kind(
        "spells in the air",
        ["vs_ribbon", "fs_ribbon"],
        &ribbon,
        size_of::<RibbonInstance>() as u64,
        MAX_RIBBONS,
    );
    // The grid's corners are shared, so each is worked out once.
    let squares = |wide: u32, long: u32| {
        let row = wide as u16 + 1;
        (0..long as u16)
            .flat_map(move |z| (0..wide as u16).map(move |x| z * row + x))
            .flat_map(move |c| [c, c + 1, c + row, c + row, c + 1, c + row + 1])
    };
    let grid: Vec<u16> = squares(SIGIL_GRID, SIGIL_GRID)
        .chain(squares(2, FIELD_STEPS))
        .collect();
    let grid = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("spells' grid"),
        contents: bytemuck::cast_slice(&grid),
        usage: wgpu::BufferUsages::INDEX,
    });
    [
        Kind {
            pipeline: ground,
            instances: sigils,
            grid: Some(grid),
            corners: SIGIL_GRID * SIGIL_GRID * 6,
            count: 0,
            fields: 0,
        },
        Kind {
            pipeline: air,
            instances: ribbons,
            grid: None,
            corners: RIBBON_STEPS * 6,
            count: 0,
            fields: 0,
        },
    ]
}

impl crate::Renderer {
    /// The shapes of the abilities and powers at work this frame, in place of
    /// the last frame's: the first [`MAX_SIGILS`] and [`MAX_RIBBONS`].
    pub fn set_spells(&mut self, sigils: &[Sigil], ribbons: &[Ribbon]) {
        self.particles.spells.set(&self.queue, sigils, ribbons);
    }

    /// Whether [`Renderer::set_spells`](crate::Renderer::set_spells) shows
    /// anything: High and Ultra in the realistic look.
    pub fn spells_ready(&self) -> bool {
        self.particles.spells.ready()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fields_edge_runs_all_round_it_at_its_reach() {
        let (foot, reach) = (Vec2::new(2.0, 1.5), 6.0);
        let round = 4.0 * 3.5 + std::f32::consts::TAU * reach;
        let at = |i: usize| Sigil::field_edge(foot, reach, i as f32 / 400.0);
        for i in 0..400 {
            let out = (at(i).abs() - foot).max(Vec2::ZERO).length();
            assert!((out - reach).abs() < 1e-3, "{i}: {out}");
            let step = at(i).distance(at(i + 1));
            assert!((step / (round / 400.0) - 1.0).abs() < 0.01, "{i}: {step}");
        }
    }

    #[test]
    fn the_layouts_are_the_shaders() {
        assert_eq!(size_of::<SigilInstance>(), 44);
        assert_eq!(size_of::<RibbonInstance>(), 60);
        let text = source();
        for (name, value) in [
            ("MARK_RIM", Mark::Rim as u32),
            ("MARK_FIELD", Mark::Field as u32),
            ("BAND_WISP", Band::Wisp as u32),
        ] {
            let line = format!("const {name}: u32 = {value}u;");
            assert!(text.contains(&line), "{line}");
        }
    }
}
