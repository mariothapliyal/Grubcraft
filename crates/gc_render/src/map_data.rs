//! The map as the graphics chip reads it: the ground, its water, the fog, the
//! factions' land and the scars.

use gc_platform::logln;

use crate::chunks::{ChunkList, TerrainGpu, reaches};
use crate::{
    BakedTerrain, CHUNK_INSTANCE_BYTES, CHUNK_TILES, ChannelWater, GroundCut, Renderer, WaterTile,
    WorldViews, baked, beyond, calm, ground_cut, kept_ground, rock, water,
};

/// The ground's slope at each of the `size` x `size` `heights` (row by row,
/// 0 to 65,535 for 0 to `max_height` tiles), as half floats: the height one
/// sample before less the one after, in tiles, across (x) and down (z), the
/// edge sample standing in for those past the edge. Sampled with bilinear
/// filtering it is exactly what the terrain shader got from four bilinear
/// heights for its normal (bilinear filtering and a whole-sample step
/// commute), from one sample instead of sixteen.
pub(super) fn ground_slopes(heights: &[u16], size: u32, max_height: f32) -> Vec<[u16; 2]> {
    let n = size as usize;
    let scale = max_height / 65535.0;
    let h = |x: usize, z: usize| f32::from(heights[z * n + x]) * scale;
    let mut out = Vec::with_capacity(n * n);
    for z in 0..n {
        let (up, down) = (z.saturating_sub(1), (z + 1).min(n - 1));
        for x in 0..n {
            let (left, right) = (x.saturating_sub(1), (x + 1).min(n - 1));
            out.push([
                gc_assets::model::f16_bits(h(left, z) - h(right, z)),
                gc_assets::model::f16_bits(h(x, up) - h(x, down)),
            ]);
        }
    }
    out
}

/// Each tile's own water level over the map's `line`, in tiles, from
/// [`crate::Terrain::water_levels`]; empty when every tile's is the line (or the
/// levels are not one a tile).
pub(super) fn water_base(levels: &[f32], line: f32, tiles: u32) -> Vec<f32> {
    if levels.len() != (tiles * tiles) as usize {
        return Vec::new();
    }
    let base: Vec<f32> = levels.iter().map(|&l| (l - line).max(0.0)).collect();
    if base.iter().all(|&b| b == 0.0) {
        return Vec::new();
    }
    base
}

/// The river map's `n` texels for an `Rg16Float` texture, little-endian
/// half floats: red each tile's own level over the line (`base`) with the
/// rivers' `rise` there, green the level alone (for the falls' white water,
/// so a swollen river's sloping rise doesn't froth).
pub(super) fn river_texels(
    n: usize,
    base: impl Fn(usize) -> f32,
    rise: impl Fn(usize) -> f32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let b = base(i);
        out.extend_from_slice(&half(b + rise(i)).to_le_bytes());
        out.extend_from_slice(&half(b).to_le_bytes());
    }
    out
}

/// IEEE half float bits of `v`. Rounds to nearest; too small is zero, too
/// large the largest.
pub(super) fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x7f_ffff;
    if v.is_nan() {
        return 0x7e00;
    }
    if exp >= 31 {
        return sign | 0x7bff;
    }
    if exp <= 0 {
        return sign;
    }
    // Round to nearest: a carry out of the mantissa bumps the exponent,
    // which is still the right half float (or the largest, at the top).
    let rounded = (((exp as u32) << 10) | (mantissa >> 13)) + ((mantissa >> 12) & 1);
    sign | rounded.min(0x7bff) as u16
}

/// A one texel stand-in for the ground marks map where there is none.
pub(super) fn trample_blank_view(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ground marks, blank"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &[0, 0, 0, 0],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Renderer {
    /// Make the water's surface, once.
    pub(super) fn refresh_water(&mut self) {
        if self.water.is_some() {
            return;
        }
        match water::Water::new(
            &self.device,
            &self.queue,
            &self.bind_group_layout,
            self.hdr_target,
        ) {
            Ok(mut w) => {
                if let Some(ground) = &self.water_ground {
                    w.set_map(&self.device, &self.queue, ground);
                    w.catch_up(&self.water_said);
                }
                self.water = Some(w);
            }
            Err(e) => logln!("grubcraft: no water: {e}"),
        }
    }

    /// How far each river tile's water runs below its level, a byte a tile as
    /// [`Renderer::set_river_water`]'s are; `None` for none.
    pub fn set_river_low(&mut self, values: Option<&[u8]>) {
        self.water_said.low = values.map(<[u8]>::to_vec);
        if let Some(w) = &mut self.water {
            w.set_low(values);
        }
    }

    /// The ice on each tile's water and the holes in it; `None` for none.
    pub fn set_water_tiles(&mut self, tiles: Option<&[WaterTile]>) {
        self.water_said.tiles = tiles.map(<[WaterTile]>::to_vec);
        if let Some(w) = &mut self.water {
            w.set_tiles(tiles);
        }
    }

    /// The dug channels that hold water now. Cheap when nothing changed.
    pub fn set_channels(&mut self, channels: &[ChannelWater]) {
        if self.water_said.channels == channels {
            return;
        }
        self.water_said.channels = channels.to_vec();
        if let Some(w) = &mut self.water {
            w.set_channels(channels);
        }
    }

    /// Whether the water of [`Renderer::set_channels`] is drawn.
    pub fn draws_channels(&self) -> bool {
        self.water.is_some()
    }

    /// The ditches the ground is cut away for, all of them each time: the
    /// middle lines of the channels dug now. Cheap when nothing changed.
    pub fn set_ground_cuts(&mut self, cuts: &[GroundCut]) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        if (self.cuts).set(&self.device, &self.queue, cuts, terrain.chunks_per_side) {
            self.cuts.clear_grass(&mut terrain.ecology, terrain.tiles);
            Self::write_tile_map(
                &self.queue,
                &terrain.ecology_map,
                terrain.tiles,
                4,
                bytemuck::cast_slice(&terrain.ecology),
            );
            self.land_changes += 1;
        }
    }

    /// Draw this ground from now on. What there was to work out about it is
    /// done ([`BakedTerrain::new`], off this thread on a loading screen):
    /// this only uploads it.
    pub fn set_terrain(&mut self, t: BakedTerrain) {
        let tiles = t.tiles;
        self.water_ground = Some(t.water);
        self.water_said = Default::default();
        self.river_marks.reset();
        self.river_scratch.clear();
        self.cuts = ground_cut::Cuts::default();
        if let (Some(w), Some(ground)) = (&mut self.water, &self.water_ground) {
            w.set_map(&self.device, &self.queue, ground);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("heightmap"),
            size: wgpu::Extent3d {
                width: t.size,
                height: t.size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&t.heights),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(t.size * 2),
                rows_per_image: Some(t.size),
            },
            wgpu::Extent3d {
                width: t.size,
                height: t.size,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.land_changes += 1;
        self.maps += 1;
        // A new map is a new match: nothing of the last one's stays kept.
        if let Some(models) = &mut self.soldiers.models {
            models.forget_still();
        }
        // The ground's slope at each height sample, for its normal (see
        // `ground_slopes`).
        let slope_map = self.tile_map("ground slope", wgpu::TextureFormat::Rg16Float, t.size);
        Self::write_tile_map(
            &self.queue,
            &slope_map,
            t.size,
            4,
            bytemuck::cast_slice(&t.slopes),
        );
        let slope_view = slope_map.create_view(&wgpu::TextureViewDescriptor::default());
        let tint_extent = wgpu::Extent3d {
            width: t.tint.side,
            height: t.tint.side,
            depth_or_array_layers: 1,
        };
        let tint_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ground tint"),
            size: tint_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tint_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&t.tint.texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(t.tint.side * 4),
                rows_per_image: Some(t.tint.side),
            },
            tint_extent,
        );
        let tint_view = tint_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mask = |label, m: &baked::Square<u8>| {
            rock::upload_mask(&self.device, &self.queue, label, m.side, &m.texels)
        };
        let cliff_view = mask("cliff mask", &t.cliff);
        let occlusion_view = mask("ground occlusion", &t.occlusion);
        // All clear until `set_fog` says otherwise.
        let fog_map = self.tile_map("fog of war", wgpu::TextureFormat::Rg8Unorm, tiles);
        let calm = calm::Calm::new(tiles, &t.look.texels);
        Self::write_tile_map(
            &self.queue,
            &fog_map,
            tiles,
            2,
            bytemuck::cast_slice(&calm.texels),
        );
        let fog_view = fog_map.create_view(&wgpu::TextureViewDescriptor::default());
        // Bare ground (all zero, as a new texture is) until `set_land`.
        let land_map = self.tile_map("faction land", wgpu::TextureFormat::Rgba8Unorm, tiles);
        let land_view = land_map.create_view(&wgpu::TextureViewDescriptor::default());
        let scar_map = self.tile_map("ground scars", wgpu::TextureFormat::Rgba8Unorm, tiles);
        let scar_view = scar_map.create_view(&wgpu::TextureViewDescriptor::default());
        // Each tile's water at its own level, the rivers not raised until
        // `set_river_water`.
        let river_map = self.tile_map("river water", wgpu::TextureFormat::Rg16Float, tiles);
        if !t.river.is_empty() {
            Self::write_tile_map(&self.queue, &river_map, tiles, 4, &t.river);
        }
        let river_view = river_map.create_view(&wgpu::TextureViewDescriptor::default());
        let water_data = self.tile_map("water data", wgpu::TextureFormat::Rgba8Unorm, tiles);
        Self::write_tile_map(
            &self.queue,
            &water_data,
            tiles,
            4,
            bytemuck::cast_slice(&t.water_data),
        );
        let water_data_view = water_data.create_view(&wgpu::TextureViewDescriptor::default());
        let ecology_map = self.tile_map("ground ecology", wgpu::TextureFormat::Rgba8Unorm, tiles);
        Self::write_tile_map(
            &self.queue,
            &ecology_map,
            tiles,
            4,
            bytemuck::cast_slice(&t.ecology),
        );
        let ecology_view = ecology_map.create_view(&wgpu::TextureViewDescriptor::default());
        // The contact field is the renderer's, not the map's, but its
        // contents are the old map's.
        self.contact.invalidate();
        if let Some(marks) = &mut self.trample {
            marks.reset();
        }
        let look_map = self.tile_map("ground look", wgpu::TextureFormat::Rgba8Unorm, t.look.side);
        Self::write_tile_map(
            &self.queue,
            &look_map,
            t.look.side,
            4,
            bytemuck::cast_slice(&t.look.texels),
        );
        let look_view = look_map.create_view(&wgpu::TextureViewDescriptor::default());
        let views = WorldViews {
            heightmap: view,
            fog: fog_view,
            tint: tint_view,
            cliff: cliff_view,
            occlusion: occlusion_view,
            land: land_view,
            scar: scar_view,
            look: look_view,
            river: river_view,
            slope: slope_view,
            water_data: water_data_view,
            ecology: ecology_view,
            contact: self.contact.view.clone(),
            trample: self.trample_view(),
        };
        let shadow_bind_group = self.world_bind_group(
            &views,
            &self.shadow_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        let near_bind_group = self.world_bind_group(
            &views,
            &self.near_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        let near_map = self
            .near_shadow
            .as_ref()
            .map_or(&self.no_shadow_map, |n| &n.view);
        let bind_group = self.world_bind_group(&views, &self.globals, &self.shadow_map, near_map);

        let chunks_per_side = tiles.div_ceil(CHUNK_TILES);
        // With the land past the edge.
        let chunks_across = chunks_per_side + 2 * beyond::chunks(chunks_per_side);
        let chunk_count = chunks_across * chunks_across;
        self.static_gpu_bytes -= self.chunk_instances.size();
        // The camera's visible chunks, then the sun's, then the near map's.
        self.chunk_instances = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk instances"),
            size: u64::from(chunk_count) * 3 * CHUNK_INSTANCE_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.static_gpu_bytes += self.chunk_instances.size();
        self.chunk_instance_capacity = chunk_count;
        self.visible_chunks = ChunkList::with_capacity(chunk_count as usize);
        self.sun_chunks = ChunkList::with_capacity(chunk_count as usize);
        self.near_chunks = ChunkList::with_capacity(chunk_count as usize);
        self.chunk_levels = vec![0; chunk_count as usize];
        self.terrain_gpu_bytes = t.heights.len() as u64 * (2 + 4)
            + (t.tint.texels.len() + t.look.texels.len()) as u64 * 4
            + u64::from(tiles * tiles) * (1 + 4 + 4 + 4 + 4)
            + (t.cliff.texels.len() + t.occlusion.texels.len()) as u64;
        self.terrain = Some(TerrainGpu {
            bind_group,
            shadow_bind_group,
            near_bind_group,
            reaches: reaches(
                t.heights.as_ref(),
                t.size as usize,
                t.samples_per_tile as usize,
            ),
            heights: t.heights,
            ecology_map,
            ecology: t.ecology,
            heights_side: t.size,
            chunk_floors: t.chunk_floors,
            views,
            tiles,
            chunks_per_side,
            max_height: t.max_height,
            samples_per_tile: t.samples_per_tile,
            water_level: t.water_level,
            map_water_level: t.water_level,
            fog_map,
            calm,
            fogged: false,
            land_map,
            landed: false,
            scar_map,
            scarred: false,
            river_map,
            water_base_top: t.water_base.iter().copied().fold(0.0, f32::max),
            water_base: t.water_base,
            rivered: false,
        });
    }

    /// A texture with a texel for each map tile, to be filled by
    /// `write_tile_map`.
    fn tile_map(&self, label: &str, format: wgpu::TextureFormat, tiles: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: tiles,
                height: tiles,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// Fill a sub-rectangle of a `tile_map` of `bytes` a texel from `values`,
    /// row by row.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_tile_rect(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        bytes: u32,
        values: &[u8],
    ) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            values,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * bytes),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Fill a `tile_map` of `bytes` a texel from `values`, row by row.
    pub(super) fn write_tile_map(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        tiles: u32,
        bytes: u32,
        values: &[u8],
    ) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            values,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(tiles * bytes),
                rows_per_image: Some(tiles),
            },
            wgpu::Extent3d {
                width: tiles,
                height: tiles,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Where the water stands, in tiles: the map's water line, raised by
    /// a flood (docs/32-changing-land.md, "Fords that flood"). Does
    /// nothing before `set_terrain`.
    pub fn set_water_level(&mut self, level: f32) {
        if let Some(terrain) = &mut self.terrain {
            terrain.water_level = level;
        }
    }

    /// Draw the ground as fog of war has it: one byte per map tile, row by
    /// row from the north-west corner, 255 for ground in view, down to 0 for
    /// ground never seen (about 140 is seen before but not now). The edges
    /// are blurred over about a tile. `None` is no fog at all, as after
    /// `set_terrain`; it costs nothing when the ground is already clear.
    /// Cheap enough to call several times a second. Does nothing before
    /// `set_terrain`, or when `values` is not `tiles × tiles` long.
    pub fn set_fog(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize;
        match values {
            Some(v) if v.len() == n => {}
            None if terrain.fogged => {}
            _ => return,
        }
        terrain.calm.set_fog(values);
        terrain.write_fog(&self.queue);
        terrain.fogged = values.is_some();
    }

    /// Draw the factions' lands over the ground: four bytes per map tile (red,
    /// green, blue, alpha), row by row from the north-west corner. Red is
    /// how much of the tile the land covers (0 bare, 255 fully), green is
    /// whose it is (one of the `LAND_*` kinds, in the low three bits) and what
    /// yard lies there (the next three), blue is its distance from the nearest
    /// source in quarter tiles (the pulses run along it), alpha is how much of
    /// the yard it is. Edges are blurred over about a tile. `None` is bare ground
    /// again, as after `set_terrain`; it costs nothing when the ground is
    /// already bare. Does nothing before `set_terrain`, or when `values` is
    /// not `tiles × tiles × 4` long.
    pub fn set_land(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize * 4;
        match values {
            Some(v) if v.len() == n => {
                Self::write_tile_map(&self.queue, &terrain.land_map, tiles, 4, v);
            }
            None if terrain.landed => {
                Self::write_tile_map(&self.queue, &terrain.land_map, tiles, 4, &vec![0; n]);
            }
            _ => return,
        }
        terrain.landed = values.is_some();
        if let Some(k) = &mut self.kept_ground {
            k.marks
                .sent(kept_ground::MarkMap::Lands, values, tiles, CHUNK_TILES);
        }
    }

    /// Mark the ground: four bytes per map tile (red, green, blue, alpha),
    /// row by row from the north-west corner. Red is how much of the tile is
    /// felled ground (turned earth where trees stood, 0 to 255), green how
    /// much is scorched, blue how worn it is by marching and fighting, alpha
    /// is spare. Marks blur over about a tile. `None` is unmarked ground, as
    /// after `set_terrain`; it costs nothing when the ground is already
    /// unmarked. Does nothing before `set_terrain`, or when `values` is not
    /// `tiles × tiles × 4` long.
    pub fn set_scars(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize * 4;
        match values {
            Some(v) if v.len() == n => {
                Self::write_tile_map(&self.queue, &terrain.scar_map, tiles, 4, v);
            }
            None if terrain.scarred => {
                Self::write_tile_map(&self.queue, &terrain.scar_map, tiles, 4, &vec![0; n]);
            }
            _ => return,
        }
        let marks: &[[u8; 4]] = values.map_or(&[], bytemuck::cast_slice);
        terrain.calm.set(calm::MARKS, marks);
        terrain.write_fog(&self.queue);
        terrain.scarred = values.is_some();
        if let Some(k) = &mut self.kept_ground {
            k.marks
                .sent(kept_ground::MarkMap::Scars, values, tiles, CHUNK_TILES);
        }
    }

    /// Raise the rivers' water over its level: one byte per map tile, row
    /// by row from the north-west corner, the rise in half height units (a
    /// tile is 256), so 255 is about two tiles. It is eased between tiles.
    /// `None` is every river at its level again, as after `set_terrain`; it
    /// costs nothing when they already are. Does nothing before
    /// `set_terrain`, or when `values` is not `tiles × tiles` long.
    pub fn set_river_water(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize;
        match values {
            Some(v) if v.len() == n => {}
            None if terrain.rivered => {}
            _ => return,
        }
        match (values, &mut self.water_said.rise) {
            (Some(v), Some(dst)) => {
                dst.clear();
                dst.extend_from_slice(v);
            }
            (Some(v), None) => self.water_said.rise = Some(v.to_vec()),
            (None, dst) => *dst = None,
        }
        if let Some(w) = &mut self.water {
            w.set_rise(values);
        }
        if let Some(rect) = self.river_marks.sent(values, tiles, CHUNK_TILES) {
            let side = tiles as usize;
            let width = rect.max_x - rect.min_x + 1;
            let height = rect.max_y - rect.min_y + 1;
            self.river_scratch.clear();
            self.river_scratch.reserve((width * height) as usize);
            for y in rect.min_y..=rect.max_y {
                let row = y as usize * side;
                for x in rect.min_x..=rect.max_x {
                    let i = row + x as usize;
                    let b = terrain.water_base.get(i).copied().unwrap_or(0.0);
                    let r = values.map_or(0.0, |v| f32::from(v[i]) / 128.0);
                    self.river_scratch.push([half(b + r), half(b)]);
                }
            }
            Self::write_tile_rect(
                &self.queue,
                &terrain.river_map,
                rect.min_x,
                rect.min_y,
                width,
                height,
                4,
                bytemuck::cast_slice(&self.river_scratch),
            );
        }
        terrain.rivered = values.is_some();
    }
}
