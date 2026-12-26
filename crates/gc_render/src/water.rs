//! The water's own surface, for the realistic look on High and Ultra
//! (`shaders/water.wgsl`; docs/31-surface-detail.md, "Water, stage 2").
//!
//! The ground is drawn as a dry bed, and a mesh of the water is laid over it
//! in the same pass, in two draws: one dims what lies under it, one adds the
//! water's own light, mirror, foam and ice. The CPU keeps the map cut into
//! blocks and says which of them hold water and are in view.

use std::time::Instant;

use glam::{Mat4, Vec3};

use crate::water_data::chamfer;
use crate::{DEPTH_FORMAT, Hdr, Terrain, half, water_waves};

/// A block's side, tiles.
const BLOCK: u32 = 4;
/// The quads along a block's side near the eye, then farther off, and the
/// distances (tiles) they hold to. The waves that lift the mesh are gone by
/// the first (the shader's 60), so the edges of the two meet.
const QUADS: [(f32, u32); 3] = [(62.0, 16), (140.0, 8), (f32::MAX, 4)];
/// How far the shore map's distances reach either way, tiles.
const SHORE_SPAN: f32 = 4.0;
/// Texels of the shore map a tile.
const SHORE_FINE: u32 = 2;
/// How far a wave may lift the water, for what is worth drawing.
const LIFT: f32 = 0.1;
/// How far under the ground a full channel's water lies (the models' sheet:
/// plans/bank-and-channel-layout.md).
const CHANNEL_DOWN: f32 = 0.12;
/// How far down its bed lies.
const CHANNEL_BED: f32 = 0.5;
/// How much of a flood's silt stays in water that has stopped rising and
/// falling, the seconds the rest takes to settle (to a third), and how often
/// that is worked out.
const SILT_LEFT: f32 = 0.25;
const SILT_SETTLES: f32 = 30.0;
const SILT_EVERY: f32 = 0.5;
/// A change of level that stirs a tile's silt right up, tiles.
const SILT_STIRS: f32 = 0.06;

/// A block as the shader reads it: its corner, its side, its quads a side.
type Block = [f32; 4];

/// A stretch of a dug channel, and how full of water it is (0 dry to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelWater {
    /// The tile, x east and z south.
    pub tile: [u32; 2],
    /// Its share of water.
    pub full: f32,
    /// Whether that is frozen over.
    pub iced: bool,
}

/// The state of a tile's water, as the simulation's rules have it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterTile {
    /// How thick ice covers it, 255 thick enough to stand on.
    pub ice: u8,
    /// 255 where that ice has been broken through.
    pub hole: u8,
}

/// What the game last said of a map's water, kept so that a surface made
/// later (a player raises the quality in the middle of a match) starts there.
#[derive(Default)]
pub(crate) struct WaterSaid {
    pub rise: Option<Vec<u8>>,
    pub low: Option<Vec<u8>>,
    pub tiles: Option<Vec<WaterTile>>,
    pub channels: Vec<ChannelWater>,
}

/// The drawn water: its pipelines and pictures, and the map's while there is
/// one.
pub(crate) struct Water {
    layout: wgpu::BindGroupLayout,
    through: wgpu::RenderPipeline,
    top: wgpu::RenderPipeline,
    waves: wgpu::TextureView,
    sampler: wgpu::Sampler,
    map: Option<WaterMap>,
    /// How many blocks this frame has of each of [`QUADS`].
    drawn: [u32; QUADS.len()],
    pub bytes: u64,
}

/// One map's water.
struct WaterMap {
    tiles: u32,
    group: wgpu::BindGroup,
    level_map: wgpu::Texture,
    state_map: wgpu::Texture,
    blocks: wgpu::Buffer,
    /// Each tile's level over the map's line, spread over its shore.
    own: Vec<f32>,
    /// How far the rivers raise it and lower it now.
    rise: Vec<f32>,
    low: Vec<f32>,
    /// How silted each risen tile is, and when that was last worked out.
    silt: Vec<f32>,
    settled: Instant,
    /// Whether the GPU's levels, and its state of each tile, wait for the
    /// next look to be sent.
    stale: (bool, bool),
    /// The ice and its holes.
    ice: Vec<WaterTile>,
    /// The channels' water, over the line, where there is any.
    channels: Vec<Option<f32>>,
    /// 255 for a tile a channel's water may reach, whose bed is lower, and
    /// whether ice covers it.
    dug: Vec<(u8, bool)>,
    /// The ground at each tile's middle, over the line.
    ground: Vec<f32>,
    /// The lowest ground of each block, and the highest water over the line.
    floors: Vec<f32>,
    tops: Vec<f32>,
    /// Whether a block has no water but a channel's.
    channel_only: Vec<bool>,
}

/// What the water needs of a map's ground, worked out where the map is baked.
pub(crate) struct WaterGround {
    tiles: u32,
    own: Vec<f32>,
    ground: Vec<f32>,
    /// The shore map's texels.
    shore: Vec<u8>,
    floors: Vec<f32>,
}

impl WaterGround {
    /// `t`'s, `tiles` a side, its tiles' own levels over the line `base`.
    pub fn new(t: &Terrain<'_>, tiles: u32, base: &[f32]) -> WaterGround {
        let side = tiles as usize;
        let spt = t.samples_per_tile as f32;
        let height = |x: f32, z: f32| crate::water_data::bilinear_height(t, x * spt, z * spt);
        let ground: Vec<f32> = (0..side * side)
            .map(|i| height((i % side) as f32 + 0.5, (i / side) as f32 + 0.5))
            .collect();
        let own = spread_levels(base, &ground, t.water_level, side);

        // How far the water's edge is, finer than a tile, from where the
        // surface meets the ground.
        let fine = side * SHORE_FINE as usize;
        let wet: Vec<bool> = (0..fine * fine)
            .map(|i| {
                let c = |v: usize| (v as f32 + 0.5) / SHORE_FINE as f32;
                let (x, z) = (c(i % fine), c(i / fine));
                t.water_level + own[z as usize * side + x as usize] > height(x, z)
            })
            .collect();
        let dry: Vec<bool> = wet.iter().map(|w| !w).collect();
        let (out, ashore) = (chamfer(&dry, fine), chamfer(&wet, fine));
        let mut away: Vec<f32> = (0..fine * fine)
            .map(|i| {
                // The edge lies half way between a wet texel and a dry one.
                let d = if wet[i] {
                    out[i].min(1 << 20) as f32 / 3.0 - 0.5
                } else {
                    0.5 - ashore[i].min(1 << 20) as f32 / 3.0
                };
                (d / SHORE_FINE as f32).clamp(-SHORE_SPAN, SHORE_SPAN)
            })
            .collect();
        for _ in 0..3 {
            away = smoothed(&away, fine);
        }
        let shore = away
            .iter()
            .map(|d| ((0.5 + 0.5 * d / SHORE_SPAN) * 255.0 + 0.5) as u8)
            .collect();

        let across = tiles.div_ceil(BLOCK);
        // The lowest height sample of each block, its edges' among them.
        let floors = (0..across * across)
            .map(|i| {
                let from = |c: u32| c * BLOCK * t.samples_per_tile;
                let to = |c: u32| (from(c + 1) + 1).min(t.size);
                let (bx, bz) = (i % across, i / across);
                let mut low = u16::MAX;
                for z in from(bz)..to(bz) {
                    let row = (z * t.size) as usize;
                    let row = &t.heights[row + from(bx) as usize..row + to(bx) as usize];
                    low = row.iter().fold(low, |a, &b| a.min(b));
                }
                f32::from(low) * t.max_height / 65535.0
            })
            .collect();
        WaterGround {
            tiles,
            own,
            ground: ground.iter().map(|g| g - t.water_level).collect(),
            shore,
            floors,
        }
    }
}

/// What goes behind the Ultra world shader.
pub(crate) fn source() -> Result<String, String> {
    Ok(format!(
        "{}\nconst SHORE_SPAN: f32 = {SHORE_SPAN:?};\nconst CHANNEL_BED: f32 = {CHANNEL_BED:?};\n{}",
        crate::rock::world_source_ultra()?,
        crate::real::text("water.wgsl", include_str!("shaders/water.wgsl")).replace("\r\n", "\n")
    ))
}

fn picture(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    mips: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// Fill copy `mip` of the square `texture`, `side` texels a side there.
fn fill(queue: &wgpu::Queue, texture: &wgpu::Texture, mip: u32, side: u32, bytes: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: mip,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes.len() as u32 / side),
            rows_per_image: Some(side),
        },
        wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
    );
}

impl Water {
    /// Its pipelines and waves. `world` is the world shader's bind group.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &wgpu::BindGroupLayout,
        hdr: Hdr,
    ) -> Result<Water, String> {
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("water.wgsl"),
                source: wgpu::ShaderSource::Wgsl(source()?.into()),
            },
        );
        let image = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water"),
            entries: &[
                image(0),
                image(1),
                image(2),
                image(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water"),
            bind_group_layouts: &[Some(world), Some(&layout)],
            immediate_size: 0,
        });
        let part = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        let keep = part(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One);
        let pipeline = |label, fs, color| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_water"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Block>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    // The bed under it has written its own.
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: hdr.multisample(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr.format,
                        blend: Some(wgpu::BlendState { color, alpha: keep }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let through = pipeline(
            "water, what is under it",
            "fs_water_through",
            part(wgpu::BlendFactor::Zero, wgpu::BlendFactor::Src),
        );
        let top = pipeline(
            "water",
            "fs_water",
            part(wgpu::BlendFactor::One, wgpu::BlendFactor::OneMinusSrcAlpha),
        );
        let side = water_waves::SIDE as u32;
        let waves = picture(
            device,
            "waves",
            side,
            water_waves::MIPS,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let mut bytes = 0;
        for (mip, texels) in water_waves::copies().iter().enumerate() {
            let mip = mip as u32;
            fill(
                queue,
                &waves,
                mip,
                side >> mip,
                bytemuck::cast_slice(texels),
            );
            bytes += texels.len() as u64 * 4;
        }
        Ok(Water {
            layout,
            through,
            top,
            waves: waves.create_view(&Default::default()),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("waves"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..Default::default()
            }),
            map: None,
            drawn: [0; QUADS.len()],
            bytes,
        })
    }

    /// Take on a new map's ground.
    pub fn set_map(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, t: &WaterGround) {
        let tiles = t.tiles;
        let n = t.own.len();
        let fine = tiles * SHORE_FINE;
        let level_map = picture(
            device,
            "water level",
            tiles,
            1,
            wgpu::TextureFormat::Rg16Float,
        );
        let state_map = picture(
            device,
            "water state",
            tiles,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let shore_map = picture(
            device,
            "shore distance",
            fine,
            1,
            wgpu::TextureFormat::R8Unorm,
        );
        fill(queue, &shore_map, 0, fine, &t.shore);
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (level_view, shore_view, state_view) =
            (view(&level_map), view(&shore_map), view(&state_map));
        let image = |binding, v| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(v),
        };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water"),
            layout: &self.layout,
            entries: &[
                image(0, &level_view),
                image(1, &shore_view),
                image(2, &state_view),
                image(3, &self.waves),
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let across = tiles.div_ceil(BLOCK);
        if let Some(old) = &self.map {
            self.bytes -= old.bytes();
        }
        let mut map = WaterMap {
            tiles,
            group,
            level_map,
            state_map,
            blocks: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("water blocks"),
                // (With the land past the map's edge.)
                size: u64::from(across + 2 * crate::beyond::reach(tiles).div_ceil(BLOCK)).pow(2)
                    * size_of::<Block>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            own: t.own.clone(),
            rise: vec![0.0; n],
            low: vec![0.0; n],
            silt: vec![0.0; n],
            settled: Instant::now(),
            stale: (false, false),
            ice: vec![WaterTile::default(); n],
            channels: vec![None; n],
            dug: vec![(0, false); n],
            ground: t.ground.clone(),
            floors: t.floors.clone(),
            tops: Vec::new(),
            channel_only: Vec::new(),
        };
        map.upload_levels(queue);
        self.bytes += map.bytes();
        self.map = Some(map);
    }

    /// All that the game `said` of the map's water, over a new surface.
    pub fn catch_up(&mut self, said: &WaterSaid) {
        if said.rise.is_some() {
            self.set_rise(said.rise.as_deref());
        }
        if said.low.is_some() {
            self.set_low(said.low.as_deref());
        }
        if said.tiles.is_some() {
            self.set_tiles(said.tiles.as_deref());
        }
        if !said.channels.is_empty() {
            self.set_channels(&said.channels);
        }
    }

    /// How far the rivers raise each tile's water: as
    /// [`Renderer::set_river_water`](crate::Renderer::set_river_water) takes it.
    pub fn set_rise(&mut self, values: Option<&[u8]>) {
        if let Some(m) = &mut self.map {
            let before = m.rise.clone();
            take(&mut m.rise, values);
            m.settle();
            for ((silt, &was), &now) in m.silt.iter_mut().zip(&before).zip(&m.rise) {
                *silt = (*silt + (now - was).abs() / SILT_STIRS).min(1.0);
            }
            m.stale.0 = true;
            m.stale.1 = true;
        }
    }

    /// How far the rivers run below their level, the same way.
    pub fn set_low(&mut self, values: Option<&[u8]>) {
        if let Some(m) = &mut self.map {
            take(&mut m.low, values);
            m.stale.0 = true;
        }
    }

    /// The ice and the holes in it, one a tile; `None` for none.
    pub fn set_tiles(&mut self, tiles: Option<&[WaterTile]>) {
        let Some(m) = &mut self.map else { return };
        match tiles {
            Some(t) if t.len() == m.ice.len() => m.ice.copy_from_slice(t),
            Some(_) => return,
            None => m.ice.fill(WaterTile::default()),
        }
        m.stale.1 = true;
    }

    /// The dug channels that hold water. It lies in the ditch the ground is
    /// cut to, so nothing shows until `Renderer::set_ground_cuts` has cut it.
    pub fn set_channels(&mut self, channels: &[ChannelWater]) {
        let Some(m) = &mut self.map else { return };
        m.channels.fill(None);
        m.dug.fill((0, false));
        let side = i64::from(m.tiles);
        for c in channels.iter().filter(|c| c.full > 0.0) {
            let [x, z] = c.tile.map(i64::from);
            if x >= side || z >= side {
                continue;
            }
            // From the bed (half a tile down) up to the brim.
            let level = m.ground[(z * side + x) as usize] - CHANNEL_BED
                + (CHANNEL_BED - CHANNEL_DOWN) * c.full.min(1.0);
            // The tiles beside it take its level too, for the ditch may reach
            // over their edge and the water lies flat to its sides; where two
            // channels meet, the higher. A lower tile takes it no higher than
            // its own brim would be, and a river's keeps the river's.
            for (dx, dz) in (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (dx, dz))) {
                let (x, z) = (x + dx, z + dz);
                if !(0..side).contains(&x) || !(0..side).contains(&z) {
                    continue;
                }
                let i = (z * side + x) as usize;
                let own = (dx, dz) == (0, 0);
                if !own && m.own[i] > m.ground[i] {
                    continue;
                }
                let level = if own {
                    level
                } else {
                    level.min(m.ground[i] - CHANNEL_DOWN)
                };
                m.channels[i] = Some(m.channels[i].map_or(level, |l| l.max(level)));
                m.dug[i] = (255, m.dug[i].1 || c.iced);
            }
        }
        m.stale.0 = true;
        m.stale.1 = true;
    }

    /// Pick this frame's blocks: those with water over their lowest ground
    /// that `view_proj` sees from `eye`. `line` is the map's water line now.
    pub fn look(&mut self, queue: &wgpu::Queue, view_proj: Mat4, eye: Vec3, line: f32) {
        self.drawn = [0; QUADS.len()];
        let Some(m) = &mut self.map else { return };
        m.stale.1 |= m.settled.elapsed().as_secs_f32() > SILT_EVERY && m.settle();
        let (levels, state) = std::mem::take(&mut m.stale);
        if levels {
            m.upload_levels(queue);
        }
        if state {
            m.upload_state(queue);
        }
        let planes = crate::frustum_planes(view_proj);
        let across = m.tiles.div_ceil(BLOCK) as usize;
        let mut lists: [Vec<Block>; QUADS.len()] = Default::default();
        for (i, (&floor, &top)) in m.floors.iter().zip(&m.tops).enumerate() {
            let top = line + top + LIFT;
            if top <= floor {
                continue;
            }
            // The block, and its images past the map's edge.
            let from = [i % across, i / across].map(|c| (c as u32 * BLOCK) as f32);
            for (_, [x, z]) in crate::images(from, BLOCK as f32, m.tiles as f32) {
                let min = Vec3::new(x, floor, z);
                let max = Vec3::new(x + BLOCK as f32, top, z + BLOCK as f32);
                if !crate::aabb_visible(&planes, min, max) {
                    continue;
                }
                let near = eye.distance(eye.clamp(min, max));
                // (Still water between two banks needs no fine mesh.)
                let k = QUADS
                    .iter()
                    .position(|&(to, _)| near < to && !m.channel_only[i])
                    .unwrap_or(QUADS.len() - 1);
                lists[k].push([x, z, BLOCK as f32, QUADS[k].1 as f32]);
            }
        }
        let mut all = Vec::with_capacity(lists.iter().map(Vec::len).sum());
        for (list, drawn) in lists.iter().zip(&mut self.drawn) {
            *drawn = list.len() as u32;
            all.extend_from_slice(list);
        }
        if !all.is_empty() {
            queue.write_buffer(&m.blocks, 0, bytemuck::cast_slice(&all));
        }
    }

    /// Lay the water over the ground drawn into `pass`, the world's bind
    /// group set, returning the draw calls and the triangles.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        let Some(m) = &self.map else { return (0, 0) };
        let (mut calls, mut triangles) = (0, 0);
        if self.drawn == [0; QUADS.len()] {
            return (0, 0);
        }
        pass.set_bind_group(1, &m.group, &[]);
        pass.set_vertex_buffer(0, m.blocks.slice(..));
        for pipeline in [&self.through, &self.top] {
            pass.set_pipeline(pipeline);
            let mut first = 0;
            for (&(_, quads), &count) in QUADS.iter().zip(&self.drawn) {
                if count > 0 {
                    pass.draw(0..quads * quads * 6, first..first + count);
                    calls += 1;
                    triangles += u64::from(quads * quads * 2 * count);
                }
                first += count;
            }
        }
        (calls, triangles)
    }
}

impl WaterMap {
    fn bytes(&self) -> u64 {
        let tiles = u64::from(self.tiles) * u64::from(self.tiles);
        tiles * (4 + 4 + u64::from(SHORE_FINE * SHORE_FINE)) + self.blocks.size()
    }

    /// Let the silt sink for the time gone by; whether any had to.
    fn settle(&mut self) -> bool {
        let keep = (-self.settled.elapsed().as_secs_f32() / SILT_SETTLES).exp();
        self.settled = Instant::now();
        let mut moved = false;
        for silt in self.silt.iter_mut().filter(|s| **s > SILT_LEFT) {
            *silt = SILT_LEFT + (*silt - SILT_LEFT) * keep;
            if *silt < SILT_LEFT + 0.01 {
                *silt = SILT_LEFT;
            }
            moved = true;
        }
        moved
    }

    fn upload_state(&self, queue: &wgpu::Queue) {
        let texels: Vec<[u8; 4]> = (self.ice.iter().zip(&self.silt))
            .zip(&self.dug)
            .map(|((t, silt), &(dug, iced))| {
                let ice = if iced { 255 } else { t.ice };
                [ice, t.hole, (silt * 255.0) as u8, dug]
            })
            .collect();
        fill(
            queue,
            &self.state_map,
            0,
            self.tiles,
            bytemuck::cast_slice(&texels),
        );
    }

    /// Hand the GPU every tile's level, and note how high each block's goes.
    fn upload_levels(&mut self, queue: &wgpu::Queue) {
        let side = self.tiles as usize;
        let mut now: Vec<f32> = (0..self.own.len())
            .map(|i| self.own[i] + self.rise[i] - self.low[i])
            .collect();
        let river: Vec<bool> = now.iter().zip(&self.ground).map(|(l, g)| l > g).collect();
        for (now, channel) in now.iter_mut().zip(&self.channels) {
            *now = channel.map_or(*now, |c| c.max(*now));
        }
        let texels: Vec<[u16; 2]> = now
            .iter()
            .zip(&self.own)
            .map(|(&now, &own)| [half(now), half(own)])
            .collect();
        fill(
            queue,
            &self.level_map,
            0,
            self.tiles,
            bytemuck::cast_slice(&texels),
        );
        let across = side.div_ceil(BLOCK as usize);
        self.tops.clear();
        self.tops.resize(across * across, f32::MIN);
        self.channel_only.clear();
        self.channel_only.resize(across * across, true);
        // The level is eased between tiles, so a block's edges take the next
        // block's tiles into account.
        for (i, &level) in now.iter().enumerate() {
            // (The floors don't know a channel's bed, dug lower.)
            let channel = self.channels[i].is_some();
            let level = level + if channel { CHANNEL_BED } else { 0.0 };
            let near = |c: usize| {
                let b = BLOCK as usize;
                [c.saturating_sub(1) / b, (c + 1).min(side - 1) / b]
            };
            for bz in near(i / side) {
                for bx in near(i % side) {
                    let block = bz * across + bx;
                    self.tops[block] = self.tops[block].max(level);
                    self.channel_only[block] &= !river[i];
                }
            }
        }
    }
}

/// `values`, in half height units (128 a tile), into `to`; none for flat.
fn take(to: &mut [f32], values: Option<&[u8]>) {
    match values {
        Some(v) if v.len() == to.len() => {
            for (to, &v) in to.iter_mut().zip(v) {
                *to = f32::from(v) / 128.0;
            }
        }
        _ => to.fill(0.0),
    }
}

/// The levels `base` (over the `line`) carried on to the dry tiles beside
/// them that stand higher, so that the surface runs flat into its bank in
/// place of tipping down to the next tile's.
fn spread_levels(base: &[f32], ground: &[f32], line: f32, side: usize) -> Vec<f32> {
    let mut now = if base.is_empty() {
        return vec![0.0; ground.len()];
    } else {
        base.to_vec()
    };
    for _ in 0..2 {
        let before = now.clone();
        for (i, to) in now.iter_mut().enumerate() {
            if before[i] > 0.0 {
                continue;
            }
            let (x, z) = (i % side, i / side);
            let around = (z.saturating_sub(1)..=(z + 1).min(side - 1))
                .flat_map(|z| (x.saturating_sub(1)..=(x + 1).min(side - 1)).map(move |x| (x, z)));
            let level = around
                .map(|(x, z)| before[z * side + x])
                .fold(0.0, f32::max);
            if ground[i] >= line + level {
                *to = level;
            }
        }
    }
    now
}

/// Each value eased with its neighbours'.
fn smoothed(v: &[f32], side: usize) -> Vec<f32> {
    let along = |v: &[f32], step: usize, place: &dyn Fn(usize) -> usize| -> Vec<f32> {
        (0..v.len())
            .map(|i| {
                let c = place(i);
                let before = if c > 0 { v[i - step] } else { v[i] };
                let after = if c + 1 < side { v[i + step] } else { v[i] };
                0.25 * before + 0.5 * v[i] + 0.25 * after
            })
            .collect()
    };
    let rows = along(v, 1, &|i| i % side);
    along(&rows, side, &|i| i / side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_runs_on_into_a_bank_and_not_over_low_ground() {
        // A stream 2 over the line in the middle column: the ground is higher
        // to its left, lower to its right.
        let side = 5;
        let base: Vec<f32> = (0..25)
            .map(|i| if i % side == 2 { 2.0 } else { 0.0 })
            .collect();
        let ground: Vec<f32> = (0..25)
            .map(|i| [4.0, 3.5, 2.5, 1.5, 1.5][i % side])
            .collect();
        let spread = spread_levels(&base, &ground, 1.0, side);
        assert_eq!(spread[..side], [2.0, 2.0, 2.0, 0.0, 0.0]);
        assert_eq!(spread_levels(&[], &ground, 1.0, side), vec![0.0; 25]);
    }
}
