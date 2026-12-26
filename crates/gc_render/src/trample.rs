//! The ground's memory of a fight (docs/31-surface-detail.md, "Graphics stage
//! 5"): trampled earth, blood, scorch and snow tracks as one RGBA8 map that
//! follows the camera, for High and Ultra.
//!
//! The map is toroidal: a world tile `p` lives at texel `fract(p / WINDOW)`
//! whatever the camera does, so moving the window only has to clear the
//! rows and columns that come into it, never copy anything. A window of
//! [`WINDOW`] tiles holds 8 texels a tile on High and 16 on Ultra (a 1,024
//! and a 2,048 texel square, 4 and 16 MB).
//!
//! - R compression: how deep the earth is trodden and rutted (the shader
//!   tilts the normal by its slope, mixes bare soil in, and lays snow back
//!   to soil over it),
//! - G blood: dark staining of the soil (a red wet look only with Full
//!   blood),
//! - B scorch: char,
//! - A freshness: wet, glossy ruts and blood that has not dried; fades in
//!   about forty seconds.
//!
//! The game records stamps from the things the viewer sees (`Effects::stamp`)
//! and hands them over with [`crate::Renderer::stamp_ground`]; one instanced
//! pass draws them into the map, and only on a frame that has any. A decay
//! pass runs every fourth frame while anything is left in the map (in 8 bits
//! a slow fade cannot be a multiply, so each texel loses one step with the
//! probability that makes the average rate right: [`decay_bytes`]). What
//! leaves the window is not lost: a CPU mirror at a texel a tile ([`Ledger`])
//! keeps the same sums, and a tile that scrolls out comes back as a
//! [`Resolved`] mark for the game to fold into its per-tile scar map.

use bytemuck::{Pod, Zeroable};

/// Tiles a side of the window the map covers.
pub const WINDOW: u32 = 128;
/// Texels a tile on High and on Ultra.
pub const TEXELS_HIGH: u32 = 8;
pub const TEXELS_ULTRA: u32 = 16;
/// The window follows the camera's focus in steps of this many tiles, and
/// moves once the focus is more than `SAFE` tiles from its middle: often and
/// in small steps (never more than a step or two at a time), so the edge
/// where the marks fade never jumps far and what scrolls out is resolved a
/// few columns at a time.
const SNAP: i32 = 8;
const SAFE: f32 = SNAP as f32;
/// The tiles at the window's edge the shader fades the marks over (so the
/// edge is not a line, and a camera in the middle always has them whole).
#[cfg(test)]
pub const EDGE: f32 = 12.0;
/// The most stamp quads one frame draws (a stamp near the seam is drawn up
/// to four times).
pub const MAX_INSTANCES: usize = 8192;
/// The most stamps handed over in one frame; the rest are dropped.
pub const MAX_STAMPS_PER_FRAME: usize = 2048;
/// The decay pass runs on every this many frames.
pub const DECAY_EVERY: u32 = 4;
/// Each channel's loss a second (0 to 1 a second): ruts heal in about six
/// minutes, blood stains last fifteen, char twenty-five, wet in forty
/// seconds.
pub const DECAY_RATES: [f32; 4] = [1.0 / 360.0, 1.0 / 900.0, 1.0 / 1500.0, 1.0 / 40.0];
/// How long after the last stamp the map is worth decaying: past the
/// slowest fade it is all zero and is cleared instead.
pub const SETTLE_SECONDS: f32 = 1650.0;
/// A tile that leaves the window with at least this much of compression or
/// scorch in it is handed back to be resolved.
const RESOLVE_MIN: f32 = 0.12;

/// What a stamp is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StampKind {
    /// A foot coming down on the march: a long, light rut along the way.
    Foot,
    /// A fight's scuffing: heavier, rounder, a little wet.
    Churn,
    /// Blood (or ichor) on the soil.
    Blood,
    /// Char under a fire or a collapse.
    Scorch,
}

impl StampKind {
    /// How much of each channel a stamp at full strength adds (R, G, B, A;
    /// A is a maximum, not a sum), 0 to 1.
    pub fn weights(self) -> [f32; 4] {
        match self {
            StampKind::Foot => [0.14, 0.0, 0.0, 0.55],
            StampKind::Churn => [0.2, 0.0, 0.0, 0.9],
            StampKind::Blood => [0.0, 0.32, 0.0, 1.0],
            StampKind::Scorch => [0.04, 0.0, 0.45, 0.0],
        }
    }

    /// The stamp's half extents along and across its heading, in tiles, for
    /// a `size` (its radius).
    pub fn extents(self, size: f32) -> [f32; 2] {
        match self {
            StampKind::Foot => [size * 1.6, size * 0.7],
            StampKind::Churn => [size * 1.1, size],
            StampKind::Blood => [size, size * 0.8],
            StampKind::Scorch => [size, size],
        }
    }
}

/// One thing that marked the ground, in tiles on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    pub kind: StampKind,
    pub pos: [f32; 2],
    /// Its heading on the ground (any length; a zero one is east).
    pub dir: [f32; 2],
    /// Its radius in tiles.
    pub size: f32,
    /// 0 to 1: how hard it marked.
    pub strength: f32,
}

/// A tile that scrolled out of the window with something in it, for the
/// game to carry into its per-tile scars (0 to 1 each).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    pub tile: [i32; 2],
    pub worn: f32,
    pub scorch: f32,
}

/// One stamp quad on the GPU, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Instance {
    /// Centre, in tiles, wrapped into `0..WINDOW`.
    pub at: [f32; 2],
    /// Half extent along the heading, and across it, as vectors in tiles.
    pub along: [f32; 2],
    pub across: [f32; 2],
    /// R, G, B, A weights, unorm.
    pub weights: [u8; 4],
    pub seed: f32,
}

/// What the stamp adds at `d`, its distance from the middle in its own
/// quad's space (0 centre to 1 edge): the shader's falloff.
#[cfg(test)]
pub fn falloff(d: f32) -> f32 {
    let t = (1.0 - d).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The bytes one decay pass takes off each channel, as a probability a
/// texel loses one step (above 1, the whole steps first), after `dt`
/// seconds.
pub fn decay_bytes(dt: f32) -> [f32; 4] {
    DECAY_RATES.map(|r| r * dt * 255.0)
}

/// The window's corner (whole tiles, a multiple of `SNAP`) that holds a camera
/// looking at `focus`, or `None` while `origin` still does.
pub fn window_for(focus: [f32; 2], origin: Option<[i32; 2]>) -> Option<[i32; 2]> {
    let half = WINDOW as f32 * 0.5;
    if let Some(o) = origin
        && (0..2).all(|k| (focus[k] - (o[k] as f32 + half)).abs() <= SAFE)
    {
        return None;
    }
    let snap = |v: f32| ((v - half) / SNAP as f32).round() as i32 * SNAP;
    Some([snap(focus[0]), snap(focus[1])])
}

/// The texel column (or row) a world tile coordinate `t` lies on, `per`
/// texels a tile: the toroidal address.
#[cfg(test)]
pub fn texel_of(t: f32, per: u32) -> u32 {
    let side = (WINDOW * per) as f32;
    ((t * per as f32).rem_euclid(side)) as u32 % (WINDOW * per)
}

/// The texel rectangles (x, y, w, h) that must be cleared when the window's
/// corner moves from `from` to `to` (whole tiles), `per` texels a tile: the
/// columns and rows whose tiles leave, which are the ones that come in on
/// the far side. At most four, since each axis splits at the seam.
pub fn clear_rects(from: [i32; 2], to: [i32; 2], per: u32) -> Vec<[u32; 4]> {
    let side = WINDOW * per;
    let w = WINDOW as i32;
    let mut out = Vec::new();
    let strip = |from: i32, to: i32| -> Vec<(u32, u32)> {
        // The tile columns [lo, hi) leave; as texel spans, split at the seam.
        let moved = to - from;
        if moved == 0 {
            return Vec::new();
        }
        if moved.abs() >= w {
            return vec![(0, side)];
        }
        let (lo, hi) = if moved > 0 {
            (from, to)
        } else {
            (to + w, from + w)
        };
        let start = (lo.rem_euclid(w)) as u32 * per;
        let len = (hi - lo) as u32 * per;
        if start + len <= side {
            vec![(start, len)]
        } else {
            vec![(start, side - start), (0, start + len - side)]
        }
    };
    for (x, len) in strip(from[0], to[0]) {
        out.push([x, 0, len, side]);
    }
    for (y, len) in strip(from[1], to[1]) {
        out.push([0, y, side, len]);
    }
    out
}

/// The stamp quads for a stamp: its own, and one more across each seam it
/// straddles (so the part past the window's far edge wraps to its near).
pub(crate) fn instances(stamp: &Stamp, seed: f32) -> Vec<Instance> {
    let [la, lc] = stamp.kind.extents(stamp.size.max(0.02));
    let dir = {
        let d = glam::Vec2::from(stamp.dir);
        if d.length_squared() > 1e-8 {
            d.normalize()
        } else {
            glam::Vec2::X
        }
    };
    let perp = glam::Vec2::new(-dir.y, dir.x);
    let along = dir * la;
    let across = perp * lc;
    // The quad's reach on each axis.
    let reach = glam::Vec2::new(
        along.x.abs() + across.x.abs(),
        along.y.abs() + across.y.abs(),
    );
    let strength = stamp.strength.clamp(0.0, 1.0);
    let w = stamp.kind.weights();
    let weights = [
        (w[0] * strength * 255.0).round() as u8,
        (w[1] * strength * 255.0).round() as u8,
        (w[2] * strength * 255.0).round() as u8,
        (w[3] * 255.0).round() as u8,
    ];
    let side = WINDOW as f32;
    let wrapped = glam::Vec2::new(stamp.pos[0].rem_euclid(side), stamp.pos[1].rem_euclid(side));
    let mut out = Vec::with_capacity(4);
    let offsets = |c: f32, r: f32| -> [Option<f32>; 3] {
        [
            Some(0.0),
            (c - r < 0.0).then_some(side),
            (c + r > side).then_some(-side),
        ]
    };
    for ox in offsets(wrapped.x, reach.x).into_iter().flatten() {
        for oz in offsets(wrapped.y, reach.y).into_iter().flatten() {
            out.push(Instance {
                at: [wrapped.x + ox, wrapped.y + oz],
                along: along.into(),
                across: across.into(),
                weights,
                seed,
            });
        }
    }
    out
}

/// A CPU mirror of the map at a texel a tile: the same sums, decayed by the
/// same rates, kept so that what scrolls out of the window can be handed on.
pub struct Ledger {
    /// R, G, B per tile, as the toroidal window: index `(z mod W) * W + (x mod W)`.
    tiles: Vec<[f32; 3]>,
}

impl Default for Ledger {
    fn default() -> Self {
        Ledger {
            tiles: vec![[0.0; 3]; (WINDOW * WINDOW) as usize],
        }
    }
}

impl Ledger {
    fn index(tile: [i32; 2]) -> usize {
        let w = WINDOW as i32;
        (tile[1].rem_euclid(w) * w + tile[0].rem_euclid(w)) as usize
    }

    /// Add a stamp's mark to the tile it falls on (its whole area counted
    /// at its middle: the ledger is a tile a texel, not a picture).
    pub fn add(&mut self, stamp: &Stamp) {
        let [la, lc] = stamp.kind.extents(stamp.size.max(0.02));
        let area = (std::f32::consts::PI * la * lc * 0.5).min(1.0);
        let w = stamp.kind.weights();
        let s = stamp.strength.clamp(0.0, 1.0) * area;
        let tile = [stamp.pos[0].floor() as i32, stamp.pos[1].floor() as i32];
        let t = &mut self.tiles[Self::index(tile)];
        for k in 0..3 {
            t[k] = (t[k] + w[k] * s).min(1.0);
        }
    }

    /// Age the whole mirror by `dt` seconds.
    pub fn decay(&mut self, dt: f32) {
        for t in &mut self.tiles {
            for k in 0..3 {
                t[k] = (t[k] - DECAY_RATES[k] * dt).max(0.0);
            }
        }
    }

    /// The window's corner moves from `from` to `to`: the tiles that leave
    /// are emptied and, if they hold enough, handed back.
    pub fn scroll(&mut self, from: [i32; 2], to: [i32; 2]) -> Vec<Resolved> {
        let w = WINDOW as i32;
        let mut out = Vec::new();
        let leave = |tile: [i32; 2], ledger: &mut Ledger, out: &mut Vec<Resolved>| {
            let t = &mut ledger.tiles[Self::index(tile)];
            if t[0] >= RESOLVE_MIN || t[2] >= RESOLVE_MIN {
                out.push(Resolved {
                    tile,
                    worn: t[0],
                    scorch: t[2],
                });
            }
            *t = [0.0; 3];
        };
        let (dx, dz) = (to[0] - from[0], to[1] - from[1]);
        if dx.abs() >= w || dz.abs() >= w {
            for z in 0..w {
                for x in 0..w {
                    leave([from[0] + x, from[1] + z], self, &mut out);
                }
            }
            return out;
        }
        // Columns leaving, over the whole of the old window.
        let columns: Vec<i32> = match dx {
            0 => Vec::new(),
            d if d > 0 => (from[0]..to[0]).collect(),
            _ => ((to[0] + w)..(from[0] + w)).collect(),
        };
        for &x in &columns {
            for z in 0..w {
                leave([x, from[1] + z], self, &mut out);
            }
        }
        // Then rows, less the columns already taken.
        let rows: Vec<i32> = match dz {
            0 => Vec::new(),
            d if d > 0 => (from[1]..to[1]).collect(),
            _ => ((to[1] + w)..(from[1] + w)).collect(),
        };
        for &z in &rows {
            for x in 0..w {
                let tile_x = from[0] + x;
                if !columns.iter().any(|c| (c - tile_x).rem_euclid(w) == 0) {
                    leave([tile_x, z], self, &mut out);
                }
            }
        }
        out
    }

    /// Whether the mirror holds anything.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.tiles.iter().all(|t| t.iter().all(|&v| v <= 0.0))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    /// The window's corner in tiles, its side in tiles, and this pass's
    /// number (the decay's hash takes it, so no pass repeats another).
    origin: [f32; 2],
    span: f32,
    pass_no: u32,
    /// Bytes to take off each channel this pass (as a chance, above one the
    /// whole steps and then the chance of one more).
    decay: [f32; 4],
}

/// When the decay pass is due: every `DECAY_EVERY` frames, with the seconds
/// since the last, counted only while the map may hold something (an empty
/// map has nothing to age, and the first stamps after a quiet spell must not
/// be aged by the quiet).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pace {
    dt: f32,
    frames: u32,
}

impl Pace {
    /// A frame of `dt` seconds passes; true when a decay pass is due.
    fn tick(&mut self, dt: f32, live: bool) -> bool {
        if !live {
            *self = Pace::default();
            return false;
        }
        self.frames += 1;
        self.dt += dt;
        self.frames >= DECAY_EVERY
    }

    /// A frame that is not drawn: its seconds wait for the next pass.
    fn idle(&mut self, dt: f32, live: bool) {
        if live {
            self.dt += dt;
        }
    }

    /// The seconds the due pass covers; the count starts again.
    fn take(&mut self) -> f32 {
        let dt = self.dt;
        *self = Pace::default();
        dt
    }
}

/// The map and its passes.
pub(crate) struct Trample {
    pub view: wgpu::TextureView,
    texture: wgpu::Texture,
    stamp_pipeline: wgpu::RenderPipeline,
    decay_pipeline: wgpu::RenderPipeline,
    clear_pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    /// Texels a tile, and a side.
    pub per: u32,
    side: u32,
    /// The window's corner, whole tiles; `None` until the first frame.
    pub origin: Option<[i32; 2]>,
    /// This frame's quads, the clears to do first, and what scrolled out.
    queued: Vec<Instance>,
    clears: Vec<[u32; 4]>,
    resolved: Vec<Resolved>,
    ledger: Ledger,
    /// Wall seconds and frames since the last decay pass, and seconds since
    /// anything was stamped.
    pace: Pace,
    quiet: f32,
    /// The map may hold something.
    live: bool,
    passes: u32,
    seeds: u32,
}

impl Trample {
    pub fn new(device: &wgpu::Device, per: u32) -> Trample {
        let side = WINDOW * per;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ground marks"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground marks uniform"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground mark stamps"),
            size: (MAX_INSTANCES * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ground marks"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground marks"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("trample.wgsl"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shaders/trample.wgsl").into()),
            },
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ground marks"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |label: &str,
                    vs: &str,
                    fs: &str,
                    blend: Option<wgpu::BlendState>,
                    buffers: &[Option<wgpu::VertexBufferLayout>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let one = |op| wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: op,
        };
        // Sums in R, G and B, the freshest in A.
        let add = wgpu::BlendState {
            color: one(wgpu::BlendOperation::Add),
            alpha: one(wgpu::BlendOperation::Max),
        };
        let subtract = wgpu::BlendState {
            color: one(wgpu::BlendOperation::ReverseSubtract),
            alpha: one(wgpu::BlendOperation::ReverseSubtract),
        };
        let stamp_pipeline = make(
            "ground mark stamps",
            "vs_stamp",
            "fs_stamp",
            Some(add),
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Unorm8x4, 4 => Float32],
            })],
        );
        let decay_pipeline = make(
            "ground mark decay",
            "vs_full",
            "fs_decay",
            Some(subtract),
            &[],
        );
        let clear_pipeline = make("ground mark clear", "vs_full", "fs_clear", None, &[]);
        Trample {
            view,
            texture,
            stamp_pipeline,
            decay_pipeline,
            clear_pipeline,
            uniform,
            bind_group,
            instances,
            per,
            side,
            origin: None,
            queued: Vec::new(),
            clears: vec![[0, 0, side, side]],
            resolved: Vec::new(),
            ledger: Ledger::default(),
            pace: Pace::default(),
            quiet: 0.0,
            live: false,
            passes: 0,
            seeds: 1,
        }
    }

    /// GPU bytes of the map and the stamp buffer.
    pub fn bytes(&self) -> u64 {
        u64::from(self.side) * u64::from(self.side) * 4
            + (MAX_INSTANCES * size_of::<Instance>()) as u64
    }

    /// Whether `tile` lies in the window.
    fn holds(&self, tile: [f32; 2]) -> bool {
        self.origin.is_some_and(|o| {
            (0..2).all(|k| tile[k] >= o[k] as f32 && tile[k] < (o[k] + WINDOW as i32) as f32)
        })
    }

    /// Move the window to follow `focus`: what scrolls out is resolved and
    /// what comes in is cleared.
    pub fn follow(&mut self, focus: [f32; 2]) {
        let Some(to) = window_for(focus, self.origin) else {
            return;
        };
        if let Some(from) = self.origin {
            let rects = clear_rects(from, to, self.per);
            self.clears.extend(rects);
            let out = self.ledger.scroll(from, to);
            self.resolved.extend(out);
        }
        self.origin = Some(to);
    }

    /// Take the stamps of a frame: those in the window go to the map and the
    /// ledger, the rest are resolved on the spot.
    pub fn add(&mut self, stamps: &[Stamp]) {
        for s in stamps.iter().take(MAX_STAMPS_PER_FRAME) {
            if !s.pos[0].is_finite() || !s.pos[1].is_finite() || !s.size.is_finite() {
                continue;
            }
            if self.holds(s.pos) {
                self.seeds = self
                    .seeds
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let seed = (self.seeds >> 8) as f32 / 16_777_216.0;
                let quads = instances(s, seed);
                if self.queued.len() + quads.len() <= MAX_INSTANCES {
                    self.queued.extend(quads);
                    self.ledger.add(s);
                    self.quiet = 0.0;
                    self.live = true;
                }
            } else if matches!(
                s.kind,
                StampKind::Foot | StampKind::Churn | StampKind::Scorch
            ) {
                let w = s.kind.weights();
                let k = s.strength.clamp(0.0, 1.0);
                if w[0] * k >= 0.02 || w[2] * k >= 0.02 {
                    self.resolved.push(Resolved {
                        tile: [s.pos[0].floor() as i32, s.pos[1].floor() as i32],
                        worn: w[0] * k,
                        scorch: w[2] * k,
                    });
                }
            }
        }
    }

    /// Forget everything: a new map. The window is placed again at the next
    /// frame and the whole texture cleared.
    pub fn reset(&mut self) {
        self.origin = None;
        self.queued.clear();
        self.clears = vec![[0, 0, self.side, self.side]];
        self.resolved.clear();
        self.ledger = Ledger::default();
        self.pace = Pace::default();
        self.quiet = 0.0;
        self.live = false;
    }

    /// A frame of `dt` seconds with the map not drawn (the governor has shed
    /// it): the time still counts towards the next decay pass.
    pub fn idle(&mut self, dt: f32) {
        self.pace.idle(dt, self.live);
        if self.live {
            self.quiet += dt;
        }
    }

    /// Everything the map holds, for a map that is being replaced: the tiles
    /// resolved so far and every tile of the ledger that holds enough.
    pub fn drain(&mut self) -> Vec<Resolved> {
        let mut out = std::mem::take(&mut self.resolved);
        if let Some(o) = self.origin {
            out.extend(self.ledger.scroll(o, [o[0] + 2 * WINDOW as i32, o[1]]));
        }
        self.queued.clear();
        out
    }

    /// Hand over the tiles resolved since the last call.
    pub fn take_resolved(&mut self) -> Vec<Resolved> {
        std::mem::take(&mut self.resolved)
    }

    /// Draw the frame's clears, decay and stamps, in that order, in one
    /// pass; nothing when there is nothing to do. `dt` is the frame's wall
    /// seconds.
    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        dt: f32,
        timer: Option<&mut crate::timing::GpuTimer>,
    ) -> bool {
        let decay_now = self.pace.tick(dt, self.live);
        if self.live {
            self.quiet += dt;
        }
        if self.clears.is_empty() && self.queued.is_empty() && !decay_now {
            return false;
        }
        let Some(origin) = self.origin else {
            self.queued.clear();
            return false;
        };
        // After the slowest fade nothing is left: clear instead of decaying.
        let settled = self.live && self.quiet >= SETTLE_SECONDS;
        if settled {
            self.live = false;
            self.ledger = Ledger::default();
            self.clears.push([0, 0, self.side, self.side]);
        }
        let mut decay = [0.0; 4];
        if decay_now {
            let dt = self.pace.take();
            if !settled {
                decay = decay_bytes(dt);
                self.ledger.decay(dt);
            }
        }
        self.passes = self.passes.wrapping_add(1);
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&Uniform {
                origin: [origin[0] as f32, origin[1] as f32],
                span: WINDOW as f32,
                pass_no: self.passes,
                decay,
            }),
        );
        let count = self.queued.len();
        if count > 0 {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.queued));
        }
        let timestamps = timer.and_then(|t| t.render_pass("marks"));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ground marks"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: timestamps,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind_group, &[]);
        if !self.clears.is_empty() {
            pass.set_pipeline(&self.clear_pipeline);
            for [x, y, w, h] in self.clears.drain(..) {
                pass.set_scissor_rect(x, y, w.min(self.side - x), h.min(self.side - y));
                pass.draw(0..4, 0..1);
            }
            pass.set_scissor_rect(0, 0, self.side, self.side);
        }
        if decay.iter().any(|&d| d > 0.0) {
            pass.set_pipeline(&self.decay_pipeline);
            pass.draw(0..4, 0..1);
        }
        if count > 0 {
            pass.set_pipeline(&self.stamp_pipeline);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..count as u32);
        }
        drop(pass);
        self.queued.clear();
        true
    }

    /// The map's texture.
    #[allow(dead_code)]
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foot(pos: [f32; 2]) -> Stamp {
        Stamp {
            kind: StampKind::Foot,
            pos,
            dir: [1.0, 0.0],
            size: 0.3,
            strength: 1.0,
        }
    }

    #[test]
    fn a_stamp_is_full_at_its_middle_and_gone_at_its_edge() {
        assert_eq!(falloff(0.0), 1.0);
        assert_eq!(falloff(1.0), 0.0);
        assert!(falloff(0.3) > falloff(0.6) && falloff(0.6) > falloff(0.9));
        assert_eq!(falloff(1.5), 0.0);
    }

    #[test]
    fn stamp_weights_follow_the_kind() {
        let f = StampKind::Foot.weights();
        let c = StampKind::Churn.weights();
        // A fight churns deeper than a march and a scorch is char, not rut.
        assert!(c[0] > f[0]);
        assert_eq!(StampKind::Blood.weights()[0], 0.0);
        assert!(StampKind::Blood.weights()[1] > 0.0);
        assert!(StampKind::Scorch.weights()[2] > 0.0);
        // A foot is a long rut along its heading.
        let e = StampKind::Foot.extents(1.0);
        assert!(e[0] > e[1]);
    }

    #[test]
    fn the_instance_carries_the_weights_scaled_by_strength() {
        let mut s = foot([10.0, 10.0]);
        s.strength = 0.5;
        let q = instances(&s, 0.3);
        assert_eq!(q.len(), 1);
        let want = (StampKind::Foot.weights()[0] * 0.5 * 255.0).round() as u8;
        assert_eq!(q[0].weights[0], want);
        // Freshness is a maximum, not scaled by strength.
        assert_eq!(q[0].weights[3], (0.55f32 * 255.0).round() as u8);
        assert_eq!(size_of::<Instance>(), 32);
    }

    #[test]
    fn a_stamp_at_the_seam_is_drawn_on_both_sides() {
        // Near the window's far edge: a copy wraps to the near one.
        let q = instances(&foot([127.9, 60.0]), 0.0);
        assert_eq!(q.len(), 2);
        assert!(q.iter().any(|i| i.at[0] < 0.0));
        // And in the corner, all four.
        let q = instances(&foot([0.1, 0.1]), 0.0);
        assert_eq!(q.len(), 4);
        // Mid-window: one.
        assert_eq!(instances(&foot([64.0, 64.0]), 0.0).len(), 1);
        // A tile far outside wraps to its place in the torus.
        let q = instances(&foot([128.0 * 5.0 + 20.0, -128.0 * 2.0 + 30.0]), 0.0);
        assert!((q[0].at[0] - 20.0).abs() < 1e-3 && (q[0].at[1] - 30.0).abs() < 1e-3);
    }

    #[test]
    fn the_window_follows_the_camera_in_steps() {
        let first = window_for([200.0, 100.0], None).unwrap();
        assert_eq!(first, [136, 40]);
        assert!(first[0] % SNAP == 0 && first[1] % SNAP == 0);
        // Inside the safe zone: no move.
        assert_eq!(window_for([200.0 + 6.0, 100.0 - 3.0], Some(first)), None);
        // Past it: re-centred, on the grid.
        let next = window_for([200.0 + 10.0, 100.0], Some(first)).unwrap();
        assert_eq!(next[0] % SNAP, 0);
        assert!((next[0] as f32 + 64.0 - 210.0).abs() <= SNAP as f32 / 2.0 + 0.1);
    }

    #[test]
    fn the_window_never_jumps_far_while_the_camera_walks() {
        // Walk the focus a long way, a frame's step at a time: every move of
        // the corner is one or two steps, so the fade at the edge (and what
        // is resolved into the scars) shifts a few columns at once, never a
        // quarter of the window.
        let mut origin = window_for([0.0, 0.0], None);
        let mut at = origin.unwrap();
        let mut moves = 0;
        let mut x = 0.0f32;
        while x < 400.0 {
            x += 0.25;
            if let Some(to) = window_for([x, 0.0], Some(at)) {
                assert!((to[0] - at[0]).abs() <= 2 * SNAP, "{at:?} -> {to:?} at {x}");
                at = to;
                origin = Some(at);
                moves += 1;
            }
            // The focus is always well inside, away from the faded edge.
            let mid = at[0] as f32 + WINDOW as f32 * 0.5;
            assert!((x - mid).abs() <= SAFE + 0.01, "{x} {mid}");
        }
        assert!(moves > 20 && origin.is_some());
    }

    #[test]
    fn a_tile_has_the_same_texel_wherever_the_window_is() {
        // The toroidal address depends on the tile, not the corner.
        for per in [8, 16] {
            assert_eq!(texel_of(3.5, per), texel_of(3.5 + WINDOW as f32, per));
            assert_eq!(texel_of(3.5, per), texel_of(3.5 - 3.0 * WINDOW as f32, per));
            assert_eq!(texel_of(0.0, per), 0);
            assert_eq!(texel_of(WINDOW as f32 - 0.01, per), WINDOW * per - 1);
        }
    }

    #[test]
    fn scrolling_clears_the_columns_that_leave_and_splits_at_the_seam() {
        let per = 8;
        let side = WINDOW * per;
        // East by 8 tiles from a corner at 0: the first 8 columns leave.
        assert_eq!(
            clear_rects([0, 0], [8, 0], per),
            vec![[0, 0, 8 * per, side]]
        );
        // From a corner at 120, columns 120..128 leave: the last 8, no split.
        assert_eq!(
            clear_rects([120, 0], [128, 0], per),
            vec![[120 * per, 0, 8 * per, side]]
        );
        // From 124 to 132: 124..132 leave, across the seam at 128: two spans.
        let r = clear_rects([124, 0], [132, 0], per);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], [124 * per, 0, 4 * per, side]);
        assert_eq!(r[1], [0, 0, 4 * per, side]);
        // West by 8 from 0 to -8: the tiles that come in are -8..0, which are
        // the columns 120..128; they are the ones that were on the far side.
        assert_eq!(
            clear_rects([0, 0], [-8, 0], per),
            vec![[120 * per, 0, 8 * per, side]]
        );
        // A jump of a whole window or more clears everything.
        assert_eq!(clear_rects([0, 0], [200, 0], per), vec![[0, 0, side, side]]);
        // Both axes: two rectangles.
        assert_eq!(clear_rects([0, 0], [8, 8], per).len(), 2);
        assert!(clear_rects([8, 8], [8, 8], per).is_empty());
    }

    #[test]
    fn the_cleared_texels_are_exactly_those_of_the_tiles_that_leave() {
        // For any move, the tiles that leave map onto the cleared texels, and
        // no tile that stays does.
        let per = 8u32;
        for (from, to) in [
            ([0, 0], [8, 0]),
            ([120, 5], [96, 5]),
            ([-16, 40], [-8, 48]),
            ([100, 100], [124, 92]),
        ] {
            let rects = clear_rects(from, to, per);
            let cleared = |tx: u32, tz: u32| {
                rects
                    .iter()
                    .any(|r| tx >= r[0] && tx < r[0] + r[2] && tz >= r[1] && tz < r[1] + r[3])
            };
            let w = WINDOW as i32;
            for dz in 0..w {
                for dx in 0..w {
                    let tile = [from[0] + dx, from[1] + dz];
                    let stays = (0..2).all(|k| tile[k] >= to[k] && tile[k] < to[k] + w);
                    let (tx, tz) = (
                        texel_of(tile[0] as f32 + 0.5, per),
                        texel_of(tile[1] as f32 + 0.5, per),
                    );
                    assert_eq!(cleared(tx, tz), !stays, "{from:?} -> {to:?} tile {tile:?}");
                }
            }
        }
    }

    #[test]
    fn decay_takes_a_steady_rate_out_of_eight_bits() {
        // A rut heals in 360 s: at 60 fps with a pass every 4th frame the
        // bytes a pass is a small fraction of one, taken as a chance.
        let d = decay_bytes(4.0 / 60.0);
        assert!(d[0] > 0.0 && d[0] < 0.1, "{d:?}");
        // The expected loss over the whole fade is the whole byte range.
        let passes = 360.0 / (4.0 / 60.0);
        assert!((d[0] * passes - 255.0).abs() < 1.0);
        // Freshness fades faster than blood, blood than char.
        const {
            assert!(
                DECAY_RATES[3] > DECAY_RATES[0]
                    && DECAY_RATES[0] > DECAY_RATES[1]
                    && DECAY_RATES[1] > DECAY_RATES[2]
            );
        }
        // A stalled frame is not lost: more time, more bytes.
        assert!(decay_bytes(1.0)[0] > decay_bytes(0.1)[0]);
        // Stochastic rounding: floor(p + h) averages p for h uniform.
        let p = 0.3f32;
        let mean = (0..1000)
            .map(|i| (p + i as f32 / 1000.0).floor())
            .sum::<f32>()
            / 1000.0;
        assert!((mean - p).abs() < 0.01);
    }

    #[test]
    fn the_ledger_keeps_the_sums_and_decays_them() {
        let mut l = Ledger::default();
        let s = Stamp {
            kind: StampKind::Churn,
            pos: [10.5, 10.5],
            dir: [1.0, 0.0],
            size: 0.6,
            strength: 1.0,
        };
        for _ in 0..3 {
            l.add(&s);
        }
        let r = l.tiles[Ledger::index([10, 10])][0];
        assert!(r > 0.3 && r <= 1.0, "{r}");
        l.decay(100.0);
        let after = l.tiles[Ledger::index([10, 10])][0];
        assert!(after < r && after > 0.0);
        l.decay(1.0e5);
        assert!(l.is_empty());
    }

    #[test]
    fn a_tile_that_scrolls_out_is_handed_on_once_and_emptied() {
        let mut l = Ledger::default();
        let churn = |pos| Stamp {
            kind: StampKind::Churn,
            pos,
            dir: [1.0, 0.0],
            size: 0.8,
            strength: 1.0,
        };
        // Window at 0; a churned tile at the west edge, one in the middle.
        for _ in 0..2 {
            l.add(&churn([2.5, 40.5]));
            l.add(&churn([64.5, 40.5]));
        }
        let out = l.scroll([0, 0], [8, 0]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].tile, [2, 40]);
        assert!(out[0].worn > 0.3);
        // The same column's texel now belongs to tile 130, empty.
        assert_eq!(l.tiles[Ledger::index([130, 40])], [0.0; 3]);
        // The middle one stayed.
        assert!(l.tiles[Ledger::index([64, 40])][0] > 0.3);
        // A second scroll over the same columns hands nothing on.
        assert!(l.scroll([8, 0], [16, 0]).iter().all(|r| r.tile != [2, 40]));
    }

    #[test]
    fn a_scroll_that_moves_both_axes_hands_each_tile_on_once() {
        let mut l = Ledger::default();
        for tile in [[1.5, 1.5], [100.5, 3.5], [3.5, 100.5], [100.5, 100.5]] {
            for _ in 0..2 {
                l.add(&Stamp {
                    kind: StampKind::Scorch,
                    pos: tile,
                    dir: [1.0, 0.0],
                    size: 0.9,
                    strength: 1.0,
                });
            }
        }
        let out = l.scroll([0, 0], [8, 8]);
        // The corner tile, the one in the first rows and the one in the first
        // columns leave; the far corner stays.
        let mut tiles: Vec<[i32; 2]> = out.iter().map(|r| r.tile).collect();
        tiles.sort_unstable();
        assert_eq!(tiles, vec![[1, 1], [3, 100], [100, 3]]);
        assert!(out.iter().all(|r| r.scorch >= RESOLVE_MIN));
    }

    #[test]
    fn a_jump_across_the_map_resolves_the_whole_window() {
        let mut l = Ledger::default();
        for _ in 0..2 {
            l.add(&Stamp {
                kind: StampKind::Churn,
                pos: [60.5, 60.5],
                dir: [1.0, 0.0],
                size: 0.8,
                strength: 1.0,
            });
        }
        let out = l.scroll([0, 0], [500, 0]);
        assert_eq!(out.len(), 1);
        assert!(l.is_empty());
    }

    #[test]
    fn the_shader_agrees_with_the_falloff() {
        let src = include_str!("shaders/trample.wgsl");
        for text in ["1.0 - d", "t * t * (3.0 - 2.0 * t)", "floor("] {
            assert!(src.contains(text), "{text}");
        }
        assert!(src.contains(&format!("const WINDOW: f32 = {:.1};", WINDOW as f32)));
        let world = include_str!("shaders/world.wgsl");
        assert!(world.contains(&format!("const MARKS_WINDOW: f32 = {:.1};", WINDOW as f32)));
        assert!(world.contains(&format!("const MARKS_EDGE: f32 = {EDGE:.1};")));
    }

    #[test]
    fn the_decay_clock_ignores_an_empty_map() {
        let mut p = Pace::default();
        // A long quiet spell with nothing in the map counts for nothing.
        for _ in 0..100_000 {
            assert!(!p.tick(1.0 / 60.0, false));
        }
        assert_eq!(p, Pace::default());
        // The first stamps arrive: the pass is due only after its own frames,
        // and covers their seconds, not the quiet.
        let dt = 1.0 / 60.0;
        for _ in 1..DECAY_EVERY {
            assert!(!p.tick(dt, true));
        }
        assert!(p.tick(dt, true));
        let t = p.take();
        assert!((t - dt * DECAY_EVERY as f32).abs() < 1e-6, "{t}");
        assert_eq!(p, Pace::default());
        // A frame not drawn (the marks shed) still ages what is there.
        let mut q = Pace::default();
        q.idle(5.0, true);
        q.idle(5.0, false);
        for _ in 0..DECAY_EVERY {
            q.tick(dt, true);
        }
        assert!((q.take() - (5.0 + dt * DECAY_EVERY as f32)).abs() < 1e-4);
        // Going quiet again (the map settled) starts over.
        p.tick(dt, true);
        assert!(!p.tick(dt, false));
        assert_eq!(p, Pace::default());
    }

    /// The shader's `pcg4d` and the texel's draw, in Rust.
    fn decay_draw(x: u32, y: u32, pass: u32) -> [f32; 4] {
        let mut v = [x, y, pass, 0x9e37_79b9u32];
        for c in &mut v {
            *c = c.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        }
        let step = |v: &mut [u32; 4]| {
            v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
            v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
            v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
            v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
        };
        step(&mut v);
        for c in &mut v {
            *c ^= *c >> 16;
        }
        step(&mut v);
        v.map(|c| (c >> 8) as f32 / 16_777_216.0)
    }

    #[test]
    fn the_decay_draws_leave_no_stripes_over_many_passes() {
        // A texel that loses a step with chance p each pass, for ten times
        // the 251 passes the old seed repeated after: every texel's total is
        // near the binomial one, and neither the rows nor the columns fade
        // at rates of their own (the old hash gave a row each its own rate).
        let (n, passes) = (64usize, 2510u32);
        let p = 0.047f32;
        let mut lost = vec![0u32; n * n];
        for pass in 0..passes {
            for y in 0..n {
                for x in 0..n {
                    if (p + decay_draw(x as u32, y as u32, pass)[0]).floor() >= 1.0 {
                        lost[y * n + x] += 1;
                    }
                }
            }
        }
        let mean = passes as f32 * p;
        let sd = (passes as f32 * p * (1.0 - p)).sqrt();
        let all = lost.iter().sum::<u32>() as f32 / (n * n) as f32;
        assert!((all - mean).abs() < 0.5, "{all} vs {mean}");
        let row_means: Vec<f32> = (0..n)
            .map(|y| lost[y * n..(y + 1) * n].iter().sum::<u32>() as f32 / n as f32)
            .collect();
        let col_means: Vec<f32> = (0..n)
            .map(|x| (0..n).map(|y| lost[y * n + x]).sum::<u32>() as f32 / n as f32)
            .collect();
        let spread = |m: &[f32]| {
            let a = m.iter().sum::<f32>() / m.len() as f32;
            (m.iter().map(|v| (v - a) * (v - a)).sum::<f32>() / m.len() as f32).sqrt()
        };
        // The mean of 64 texels varies by sd / 8; allow half as much again.
        let allowed = sd / (n as f32).sqrt() * 1.5;
        assert!(
            spread(&row_means) < allowed,
            "{} {allowed}",
            spread(&row_means)
        );
        assert!(
            spread(&col_means) < allowed,
            "{} {allowed}",
            spread(&col_means)
        );
        // And a single texel is not far off either.
        assert!(lost.iter().all(|&l| (l as f32 - mean).abs() < 6.0 * sd));
    }

    /// The shader's clip, in Rust: where the fragment `d` tiles from a stamp
    /// quad's middle at `at` lies in a window at `origin`, tiles from its
    /// corner.
    fn window_rel(at: [f32; 2], origin: [f32; 2], d: [f32; 2]) -> [f32; 2] {
        let w = WINDOW as f32;
        [0, 1].map(|k| ((at[k] - origin[k]) % w + w) % w + d[k])
    }

    #[test]
    fn a_stamp_at_the_windows_edge_does_not_ghost_on_the_far_side() {
        let w = WINDOW as f32;
        let inside = |r: [f32; 2]| r.iter().all(|&v| (0.0..w).contains(&v));
        // A big collapse at the far edge of a window whose corner is at 0:
        // the quad reaches 4.4 tiles past it, and none of that may be drawn
        // (it would land on tiles 0 to 4, the window's near edge).
        let mut s = foot([127.5, 60.0]);
        s.kind = StampKind::Churn;
        s.size = 4.0;
        let quads = instances(&s, 0.1);
        assert_eq!(quads.len(), 2);
        let mut kept_far = 0;
        let mut kept_near = 0;
        for q in &quads {
            let grid = |i: i32| i as f32 / 8.0;
            for (cx, cz) in (-8..=8).flat_map(|i| (-8..=8).map(move |j| (grid(i), grid(j)))) {
                let d = [
                    q.along[0] * cx + q.across[0] * cz,
                    q.along[1] * cx + q.across[1] * cz,
                ];
                let r = window_rel(q.at, [0.0, 0.0], d);
                // A corner is drawn if it is on the texture and in the window.
                let on_texture = inside([q.at[0] + d[0], q.at[1] + d[1]]);
                if on_texture && inside(r) {
                    if q.at[0] < w * 0.5 {
                        kept_near += 1;
                    } else {
                        kept_far += 1;
                    }
                }
            }
        }
        // The corners reaching past the edge are out, whichever copy draws them.
        assert_eq!(kept_near, 0, "ghost on the near edge");
        assert!(kept_far > 0 && kept_far < 17 * 17);
        // A stamp mid-window is whole; one across the seam of a window that
        // is not at 0 is whole too (the seam is not the window's edge).
        assert!(inside(window_rel([60.0, 60.0], [0.0, 0.0], [2.0, -2.0])));
        let origin = [-40.0, 0.0];
        let at = [(90.0f32).rem_euclid(w), 60.0];
        assert!(inside(window_rel(at, origin, [1.0, 1.0])));
        assert!(!inside(window_rel(
            [87.9 + w, 60.0],
            [-40.0, 0.0],
            [3.0, 0.0]
        )));
    }

    #[test]
    fn the_shader_clips_to_the_window_and_hashes_on_integers() {
        let src = include_str!("shaders/trample.wgsl");
        assert!(src.contains("discard;"));
        assert!(src.contains("marks.origin"));
        assert!(src.contains("pcg4d"));
        assert!(src.contains("pass_no: u32"));
        // No sine hash in the decay.
        let decay = &src[src.find("fn fs_decay").unwrap()..src.find("fn fs_clear").unwrap()];
        assert!(!decay.contains("sin("));
        // The Rust mirror above agrees with the constants.
        for text in [
            "1664525u",
            "1013904223u",
            ">> vec4<u32>(16u)",
            "0x9e3779b9u",
            "16777216.0",
        ] {
            assert!(src.contains(text), "{text}");
        }
    }
}
