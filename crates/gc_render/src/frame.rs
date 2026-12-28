//! One frame, pass by pass.

use glam::{Mat4, Vec3};

use crate::chunks::{TerrainGpu, TerrainPass, chunk_instance, chunk_level, level_indices};
use crate::cull::{aabb_visible, frustum_planes, unit_planes};
use crate::look::rgba;
use crate::scenery::Part;
use crate::soldiers::Which;
use crate::{
    BASE_LIGHTS, BoxInstance, CHUNK_INSTANCE_BYTES, CHUNK_QUADS, CHUNK_TILES, Cinema, FrameOutcome,
    FrameParams, GUT_BANKS, Globals, MAX_BOX_INSTANCES, MAX_SOLDIER_INSTANCES, NearShadow,
    RELIEF_MAX, RenderStats, Renderer, SoldierBatch, SoldierInstance, TERRAIN_LEVELS, beyond,
    covered, ground_cut, kept_ground, lights, post, screen, settle, shadows, soldiers,
    srgb_to_linear, temporal,
};

/// Ultra's sun in the air: how strong it is at 1 on a look's `shafts` (an
/// artistic multiplier on the physical amount, which at these air densities
/// is too faint to see), and how far along the view ray it is looked for.
const SHAFT_SCATTER: f32 = 1.0;
const SHAFT_REACH: f32 = 100.0;

/// The near shadow map is not drawn with the sun lower than this (its
/// height as a share of its length): the square's fit would be a long sliver.
const NEAR_SUN_LOW: f32 = 0.03;

/// The colour a frame with nothing drawn shows, in sRGB.
const SKY: [f32; 3] = [0.62, 0.66, 0.70];

/// The most a world colour may be before the samples are averaged, in the
/// HDR scale (sunlit white paint is about 1.7).
const WORLD_CEILING: f32 = 24.0;

/// The most the river map's rise can hold: a byte of half height units over
/// 128 (see [`Renderer::set_river_water`]) is 255/128 of a tile, and a half
/// float rounds a little: a hair over two tiles bounds both.
const MAX_RIVER_RISE: f32 = 2.01;

/// What the kept shadow map of what holds still was drawn for
/// (`Renderer::shadow_still`): everything the terrain, still scenery and
/// settled figures' shadow shaders read that can change. A new input to them
/// goes here too.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct StillKey {
    /// The sun's view and projection, bit for bit.
    sun: [u32; 16],
    /// `Renderer::land_changes`.
    land: u64,
    /// `RiverMarks::sun_version`: river rises inside the sun's chunks.
    river: u64,
    /// The water line, which scenery standing in water is set on.
    water: u32,
    /// `Renderer::chunk_changes`.
    chunks: u64,
    /// `SceneryGpu::still_version`.
    scenery: u64,
    /// `SoldiersGpu::still_casters`: the figures that stand still and are in
    /// the kept map.
    figures: u64,
}

/// A pass that draws only into the depth map `view` (the sun's), named
/// `label`.
fn depth_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<f32>,
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl Renderer {
    /// The sun's view and projection, and the size of one shadow texel in
    /// tiles, for a camera seen through `view_proj`; none with shadows off.
    pub(super) fn sun_view(&self, view_proj: Mat4, terrain: &TerrainGpu) -> Option<(Mat4, f32)> {
        self.options.shadows.then(|| {
            shadows::sun_view_proj(
                view_proj,
                self.look.sun_dir(),
                terrain.tiles as f32,
                terrain.max_height + RELIEF_MAX,
                self.shadow_range,
                self.shadow_texture.width(),
            )
        })
    }

    /// Ultra's near shadow map: its view and projection and its texel's size
    /// in tiles, for a camera looking along its view at what is `air.zoom`
    /// tiles away (see [`shadows::near_centre`]), standing the square on the
    /// ground there.
    fn near_view(
        &self,
        frame: &FrameParams,
        terrain: &TerrainGpu,
        sun: Vec3,
    ) -> Option<(Mat4, f32)> {
        let inv = frame.view_proj.inverse();
        let forward = inv.project_point3(Vec3::new(0.0, 0.0, 1.0))
            - inv.project_point3(Vec3::new(0.0, 0.0, 0.0));
        if !forward.is_finite() {
            return None;
        }
        let side = shadows::near_side(self.air.zoom);
        let centre = shadows::near_centre(
            frame.camera_pos,
            forward,
            self.air.zoom,
            side,
            self.air.ride,
        );
        let ground = terrain.ground_height(centre);
        Some(shadows::near_view_proj(
            centre,
            ground,
            side,
            sun,
            terrain.tiles as f32,
            terrain.max_height + RELIEF_MAX,
        ))
    }

    /// A frame left undrawn still hands the GPU the uploads queued since the
    /// last one (particles, instances, lights, the fog and land maps): wgpu
    /// keeps each in its own staging buffer until a submit. A Mac skips
    /// every frame while the window is hidden (covered, minimised or in
    /// another Space), and the game asks for frames as fast as it can, so
    /// without this the uploads piled up by hundreds of MB a second (7 to
    /// 9 GB seen in November 2026).
    fn skip(&self) -> FrameOutcome {
        self.queue.submit([]);
        FrameOutcome::Skipped
    }

    /// Draw a frame: the terrain, `soldiers` drawn by `batches` (each names
    /// a model and a run of `soldiers`), and `boxes`.
    pub fn render(
        &mut self,
        frame: &FrameParams,
        boxes: &[BoxInstance],
        soldiers: &[SoldierInstance],
        batches: &[SoldierBatch],
    ) -> FrameOutcome {
        // The effects clock runs with the frame clock; a long stall (a
        // dragged window, a breakpoint) does not age particles by more than
        // a few frames. Particles are written even when the frame is skipped,
        // so a backlog does not arrive all at once.
        let dt = self
            .last_frame_time
            .map_or(0.0, |t| (frame.time_seconds - t).clamp(0.0, 0.25));
        self.last_frame_time = Some(frame.time_seconds);
        self.fx_time += dt * self.fx_speed;
        self.particles
            .flush(&self.device, &self.queue, self.fx_time);
        self.particles
            .look(&self.queue, frame.view_proj, frame.camera_pos);

        let Some(terrain) = self.terrain.as_ref().filter(|_| !self.hidden) else {
            return self.skip();
        };
        let mut reconfigure = false;
        let asked = std::time::Instant::now();
        self.waited = std::time::Duration::ZERO;
        let surface_texture = match &mut self.surface {
            screen::Screen::Image(t) => screen::Drawn::Image(t.clone()),
            screen::Screen::Window(surface) => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t) => screen::Drawn::Window(t),
                wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                    // Draw this one, reconfigure for the next. A scaled-down
                    // surface is "suboptimal" on some platforms by design.
                    reconfigure = self.options.render_scale >= 1.0;
                    screen::Drawn::Window(t)
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    surface.configure(&self.device, &self.config);
                    return self.skip();
                }
                wgpu::CurrentSurfaceTexture::Timeout
                | wgpu::CurrentSurfaceTexture::Occluded
                | wgpu::CurrentSurfaceTexture::Validation => return self.skip(),
            },
        };
        self.waited = asked.elapsed();

        let look = self.look;
        let sun = look.sun_dir();
        let fog_color = look.hdr(look.fog);
        let haze = look.hdr(look.haze);
        let shadows = self.options.shadows;
        let (sun_view_proj, texel) = self
            .sun_view(frame.view_proj, terrain)
            .unwrap_or((Mat4::IDENTITY, 0.0));
        // Ultra's shadows: which of the three looks are on (the governor
        // sheds shafts, then the near map, then the hardening edges), and the
        // near map's fit.
        let looks = self
            .quality
            .shadow_looks(self.ultra.is_some() && self.options.ultra_shadows && shadows);
        let night = sun.y < NEAR_SUN_LOW;
        let near_fit = (looks.near
            && !night
            && self.near_shadow.is_some()
            && self.air.zoom <= shadows::NEAR_REACH)
            .then(|| self.near_view(frame, terrain, sun))
            .flatten();
        self.near_drawn = near_fit.is_some();
        let mut near_uniform = NearShadow {
            view_proj: near_fit.map_or(Mat4::IDENTITY, |n| n.0).to_cols_array_2d(),
            near: [
                near_fit.map_or(0.0, |n| n.1 * 1.5),
                f32::from(u8::from(near_fit.is_some())),
                near_fit.map_or(0.0, |n| n.1),
                shadows::depth_range(sun, terrain.tiles as f32, terrain.max_height + RELIEF_MAX),
            ],
            soft: [
                // (Clarity keeps the old fixed softness.)
                f32::from(u8::from(looks.contact_hardening)),
                look.sun_size.clamp(0.0, 0.5),
                texel,
                // A dev mark (`GC_SHADOW_NEAR_MARK=1`): the near map's square
                // drawn 20% darker, to see its edge and blend band.
                f32::from(u8::from(self.near_mark)),
            ],
            shaft: [
                // (A ride keeps its screen-space shafts instead: the marched
                // ones look away from the sun with the near map's shadows
                // on the trunks beside the eye, and take the glow.)
                if looks.shafts && !night && !self.air.ride {
                    SHAFT_SCATTER * look.shafts.clamp(0.0, 2.0)
                } else {
                    0.0
                },
                SHAFT_REACH,
                0.0,
                0.0,
            ],
        };
        let (drawn_view, noise) = {
            let size = self.world_size();
            match &mut self.temporal {
                Some(t) => {
                    let map = self.maps;
                    let begun = t.begin(&self.queue, frame.view_proj, frame.camera_pos, map, size);
                    self.post_targets.now = t.now();
                    begun
                }
                None => (frame.view_proj, 0.0),
            }
        };
        near_uniform.shaft[2] = noise;
        let lit = &self.lights[..self.lights.len().min(self.light_cap())];
        let (lights_base, lights_extra) = lights::pack(lit);
        let (light_area, light_cells) = lights::cells(lit);
        self.trample_gate = self.quality.trample_gate();
        let mut globals = Globals {
            view_proj: drawn_view.to_cols_array_2d(),
            camera_pos: frame.camera_pos.extend(self.air.rain).to_array(),
            sun_dir: sun.extend(look.moonlit()).to_array(),
            map: [
                terrain.samples_per_tile as f32,
                terrain.max_height,
                CHUNK_TILES as f32,
                CHUNK_QUADS as f32,
            ],
            fog: [fog_color[0], fog_color[1], fog_color[2], look.fog_density],
            misc: [
                terrain.water_level,
                frame.time_seconds,
                self.fx_time,
                look.wet.clamp(0.0, 1.0),
            ],
            sun_view_proj: sun_view_proj.to_cols_array_2d(),
            shadow: [
                texel * 1.5,
                if shadows { 1.0 } else { 0.0 },
                shadows::SHADOW_FADE,
                // Textures are read as finely as the gathered picture shows
                // them, not as the smaller one drawn would.
                if self.temporal.is_some() {
                    self.world_size().1 as f32 / self.config.height.max(1) as f32
                } else {
                    1.0
                },
            ],
            inv_view_proj: drawn_view.inverse().to_cols_array_2d(),
            sun_color: rgba(look.sun_color, look.foliage_glow),
            sky_ambient: rgba(look.sky_ambient, look.rim),
            ground_ambient: rgba(look.ground_ambient, look.cloud_shadows),
            haze: rgba(haze, look.dry.clamp(0.0, 1.0)),
            // How the air thins with height, the ground occlusion, and how
            // thick the air is at the camera (it only changes per frame).
            air: [
                look.fog_falloff,
                look.ground_occlusion,
                (-look.fog_falloff * frame.camera_pos.y).exp(),
                look.autumn.clamp(0.0, 1.0),
            ],
            sky_top: rgba(look.hdr(look.sky_top), look.ice.clamp(0.0, 1.0)),
            sky_horizon: rgba(look.hdr(look.sky_horizon), look.flash),
            light_meta: [
                // The first BASE_LIGHTS; the rest are in `lights_extra`.
                self.lights.len().min(self.light_cap()).min(BASE_LIGHTS) as f32,
                look.snow.clamp(0.0, 1.0),
                look.stars.clamp(0.0, 1.0),
                look.cloud.clamp(0.0, 1.0),
            ],
            lights: lights_base,
            quality: {
                // z, w: where the contact field's square is.
                let mut lanes = self.quality.lanes();
                // With no square yet the field is far off the map, so nothing is read.
                let [cx, cz] = self.contact.origin.unwrap_or([-1.0e6; 2]);
                lanes[2] = cx;
                lanes[3] = cz;
                lanes
            },
            wind: [
                self.wind[0],
                self.wind[1],
                (self.wind[0] * self.wind[0] + self.wind[1] * self.wind[1]).sqrt(),
                self.contact_reach,
            ],
            // x: how far a flood or the melt has raised the water over the
            // map's line (zero in a dry summer), for the water's silt.
            // y: the highest the water stands anywhere: the line, the
            // tiles' own levels over it and the rivers' greatest rise.
            ext: [
                (terrain.water_level - terrain.map_water_level).max(0.0),
                terrain.water_level
                    + terrain.water_base_top
                    + if terrain.rivered { MAX_RIVER_RISE } else { 0.0 },
                // z: 1 for Ultra's relief from the textures' heights, 0 for
                // the dev switch's off (`RendererOptions::ultra_relief`).
                // The governor's second step switches it off too.
                f32::from(u8::from(
                    self.options.ultra_relief && self.quality.shed_lane() < 1.5,
                )),
                // w: the world image's height over 720 lines, which the
                // relief's zone measures a pixel's footprint by.
                self.world_size().1 as f32 / 720.0,
            ],
            // z: the mist, none under Clarity (a bank hides what stands in it).
            fx: [
                self.quality.shed_lane(),
                // y: the ceiling on a world colour before the multisamples are
                // averaged.
                WORLD_CEILING,
                if self.quality.clarity {
                    0.0
                } else {
                    self.air.mist
                },
                // w: how many lights there are in all, for the text that has
                // room for Ultra's forty.
                self.lights.len().min(self.light_cap()) as f32,
            ],
            lights_extra,
            marks: {
                let [ox, oz] = self
                    .trample
                    .as_ref()
                    .and_then(|t| t.origin)
                    .map_or([-1.0e6; 2], |o| [o[0] as f32, o[1] as f32]);
                [
                    ox,
                    oz,
                    self.trample_gate,
                    f32::from(u8::from(self.full_blood)),
                ]
            },
            light_area,
            light_cells,
            gut: if self.quality.clarity {
                [[0.0; 4]; GUT_BANKS]
            } else {
                self.gut_fog
            },
        };
        // Ultra's marched shafts (in the world pass) take the place of the
        // strategy camera's screen-space ones (the composite's); a ride has
        // no marched ones, so it keeps its own.
        let cinema = Cinema {
            shafts: if near_uniform.shaft[0] > 0.0 {
                0.0
            } else {
                self.cinema.shafts
            },
            // Gathering softens a little; this gives it back.
            sharpen: if self.temporal.is_some() {
                self.cinema.sharpen.max(temporal::SHARPEN)
            } else {
                self.cinema.sharpen
            },
            ..self.cinema
        };
        self.post.write_grade(
            &self.queue,
            &look,
            frame.time_seconds,
            &cinema,
            // (Gathered frames are the screen's size.)
            if self.temporal.is_some() {
                1.0
            } else {
                self.world_scale * self.world_share
            },
            &self.quality,
            self.options.filmic && self.filmic_tuned,
            self.world_size().1,
            &self.air,
            // How the wind runs across the screen: its part along the camera's
            // right (the view's first row, on the ground plane).
            {
                let right = glam::Vec2::new(frame.view_proj.x_axis.x, frame.view_proj.z_axis.x)
                    .normalize_or_zero();
                right.dot(glam::Vec2::from(self.wind)) * 0.12
            },
            &post::project_distortions(
                if self.options.haze {
                    &self.distortions
                } else {
                    &[]
                },
                frame.view_proj,
                self.world_size().0 as f32 / self.world_size().1.max(1) as f32,
            ),
        );
        // With nothing to draw the frame is a bare clear: no uploads and no
        // depth buffer, to measure the floor cost of presenting.
        let bare = !self.options.draw_terrain && !self.options.draw_blocks;
        if !bare {
            self.queue
                .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
            if shadows {
                // The shadow pass draws the world from the sun.
                globals.view_proj = globals.sun_view_proj;
                self.queue
                    .write_buffer(&self.shadow_globals, 0, bytemuck::bytes_of(&globals));
                self.queue
                    .write_buffer(&self.near_uniform, 0, bytemuck::bytes_of(&near_uniform));
                if let Some((near_view_proj, _)) = near_fit {
                    globals.view_proj = near_view_proj.to_cols_array_2d();
                    self.queue
                        .write_buffer(&self.near_globals, 0, bytemuck::bytes_of(&globals));
                }
            }
        }

        // Pick each chunk's level of detail from its distance to the eye,
        // then frustum-cull on the CPU and upload only the visible chunks:
        // those the camera sees, then those the sun sees.
        let planes = frustum_planes(frame.view_proj);
        let sun_planes = frustum_planes(sun_view_proj);
        let near_planes = near_fit.map(|n| frustum_planes(n.0));
        if shadows && !bare && self.options.draw_blocks {
            let near = near_planes.map(unit_planes);
            let eye = frame.camera_pos;
            self.scenery.cast(
                &self.queue,
                &unit_planes(sun_planes),
                near.as_ref(),
                |at| terrain.ground_range(at.into()),
                terrain.max_height + RELIEF_MAX,
                (self.air.ride).then(|| glam::Vec2::new(eye.x, eye.z)),
            );
        }
        // The map's chunks, and those of the land past its edge round them.
        let margin = beyond::chunks(terrain.chunks_per_side);
        let n = terrain.chunks_per_side + 2 * margin;
        let size = CHUNK_TILES as f32;
        let place = |c: u32| c as i32 - margin as i32;
        for cz in 0..n {
            for cx in 0..n {
                self.chunk_levels[(cz * n + cx) as usize] = chunk_level(
                    frame.camera_pos,
                    [cx, cz].map(place),
                    terrain.max_height + RELIEF_MAX,
                ) as u8;
            }
        }
        // The camera's chunks fill the instance buffer's first half, the
        // sun's the second.
        self.visible_chunks.clear();
        self.sun_chunks.clear();
        self.near_chunks.clear();
        for cz in 0..n {
            for cx in 0..n {
                let min = Vec3::new(place(cx) as f32 * size, 0.0, place(cz) as f32 * size);
                let max = Vec3::new(min.x + size, terrain.max_height + RELIEF_MAX, min.z + size);
                let camera_sees = aabb_visible(&planes, min, max);
                let sun_sees = shadows && aabb_visible(&sun_planes, min, max);
                let near_sees = near_planes
                    .as_ref()
                    .is_some_and(|planes| aabb_visible(planes, min, max));
                if camera_sees || sun_sees || near_sees {
                    let level = self.chunk_levels[(cz * n + cx) as usize] as usize;
                    let [_, _, word] = chunk_instance(&self.chunk_levels, n, [cx, cz]);
                    // (One west or north of the map wraps round; the shader
                    // reads the number as signed.)
                    let chunk = [cx, cz].map(|c| place(c) as u32);
                    let instance = [chunk[0], chunk[1], word];
                    // Up close, ground with a ditch in it has a mesh of its own.
                    let (level, instance) = if level == 0 && self.cuts.has(chunk) {
                        let [x, z, word] = instance;
                        (TERRAIN_LEVELS, [x, z, word | ground_cut::FINE << 10])
                    } else {
                        (level, instance)
                    };
                    if camera_sees {
                        self.visible_chunks.levels[level].push(instance);
                    }
                    if sun_sees {
                        self.sun_chunks.levels[level].push(instance);
                    }
                    if near_sees {
                        self.near_chunks.levels[level].push(instance);
                    }
                }
            }
        }
        debug_assert!(self.visible_chunks.len() <= self.chunk_instance_capacity as usize);
        let sun_chunks_at = u64::from(self.chunk_instance_capacity) * CHUNK_INSTANCE_BYTES;
        let near_chunks_at = 2 * sun_chunks_at;
        for (chunks, mut at) in [
            (&self.visible_chunks, 0),
            (&self.sun_chunks, sun_chunks_at),
            (&self.near_chunks, near_chunks_at),
        ] {
            for instances in &chunks.levels {
                if !instances.is_empty() {
                    self.queue.write_buffer(
                        &self.chunk_instances,
                        at,
                        bytemuck::cast_slice(instances),
                    );
                    at += instances.len() as u64 * CHUNK_INSTANCE_BYTES;
                }
            }
        }
        if let Some(grass) = self.ultra.as_mut().map(|u| &mut u.now.grass) {
            grass.look(
                &self.queue,
                frame.view_proj,
                frame.camera_pos,
                terrain.tiles as f32,
                (0.0, terrain.max_height),
                self.quality.spend.blades,
            );
        }
        if let Some(w) = &mut self.water {
            w.look(
                &self.queue,
                frame.view_proj,
                frame.camera_pos,
                terrain.water_level,
            );
        }
        if !self.options.draw_terrain {
            self.visible_chunks.clear();
            self.sun_chunks.clear();
            self.near_chunks.clear();
        }
        let mut dropped = 0;
        let boxes = if self.options.draw_blocks {
            dropped += boxes.len().saturating_sub(MAX_BOX_INSTANCES);
            &boxes[..boxes.len().min(MAX_BOX_INSTANCES)]
        } else {
            &[]
        };
        if !boxes.is_empty() {
            self.queue
                .write_buffer(&self.box_instances, 0, bytemuck::cast_slice(boxes));
        }
        let soldiers = match &self.soldiers.models {
            Some(_) if self.options.draw_blocks => {
                dropped += soldiers.len().saturating_sub(MAX_SOLDIER_INSTANCES);
                &soldiers[..soldiers.len().min(MAX_SOLDIER_INSTANCES)]
            }
            _ => &[],
        };
        // Which soldiers are drawn at which level of detail, and where the
        // skinning pass puts their vertices.
        dropped += self
            .soldiers
            .prepare(&self.device, &self.queue, soldiers, batches, !bare);
        let (mut soldiers_drawn, mut triangles, mut scenery_drawn) = (0, 0, 0);

        // The overlay draws in the composite pass, which a bare frame skips.
        let overlay_visible = !bare && self.overlay.count > 0;
        let ui_visible = !bare && self.ui.count > 0;
        // A UI that is not drawn hides nothing.
        // (A photograph shows the world under the interface too.)
        let photo = self.photo_wanted && !bare;
        let covered = if ui_visible && !photo {
            &self.covered[..]
        } else {
            &[]
        };
        let mut hidden = Vec::new();
        covered::hidden(covered, self.world_size(), &mut hidden);
        self.mask.set(&self.queue, &hidden, self.world_size());
        // The UI's quads are in screen pixels already, so it has no scale.
        for (globals, scale, visible) in [
            (&self.overlay.globals, self.overlay.scale, overlay_visible),
            (&self.ui.globals, 1.0, ui_visible),
        ] {
            if visible {
                let screen = [
                    self.config.width as f32,
                    self.config.height as f32,
                    scale,
                    0.0,
                ];
                self.queue
                    .write_buffer(globals, 0, bytemuck::bytes_of(&screen));
            }
        }

        // What the kept shadow map would hold: the sun's square, the ground
        // under it, the chunks it is drawn with and the still scenery on it.
        if self.sun_chunks != self.sun_chunks_before {
            self.chunk_changes += 1;
            self.sun_chunks_before.clone_from(&self.sun_chunks);
        }
        self.river_marks.look(
            &self.sun_chunks.levels,
            &self.visible_chunks.levels,
            terrain.chunks_per_side,
        );
        let still_key = StillKey {
            sun: sun_view_proj.to_cols_array().map(f32::to_bits),
            land: self.land_changes,
            river: self.river_marks.sun_version,
            water: terrain.water_level.to_bits(),
            chunks: self.chunk_changes,
            scenery: self.scenery.still_version(),
            figures: self.soldiers.still_casters,
        };
        let still = self.still.plan(still_key, shadows && !bare);
        let redraw_still = still == settle::Use::Keep;
        let use_still = still != settle::Use::None;

        // What the ground at each pixel was worked out from: while it holds,
        // the ground is stored once and read back after.
        let ground_use = match &mut self.kept_ground {
            Some(k) => {
                k.marks
                    .look(&self.visible_chunks.levels, terrain.chunks_per_side);
                let key = kept_ground::GroundKey {
                    view: frame.view_proj.to_cols_array().map(f32::to_bits),
                    camera: frame.camera_pos.to_array().map(f32::to_bits),
                    land: self.land_changes,
                    river: self.river_marks.ground_version,
                    water: terrain.water_level.to_bits(),
                    // The tier, and the extras the governor has shed (they are in
                    // what is stored).
                    tier: self.quality.tier as u8 | (self.quality.shed_lane() as u8) << 4,
                    weather: [
                        kept_ground::weather_step(globals.haze[3], 256.0),
                        kept_ground::weather_step(globals.misc[3], 256.0),
                        kept_ground::weather_step(globals.light_meta[1], 1024.0),
                        kept_ground::weather_step(globals.air[3], 64.0),
                    ],
                };
                let drawn = !bare && self.options.draw_terrain && !self.visible_chunks.is_empty();
                k.plan(key, drawn)
            }
            None => settle::Use::None,
        };

        let view = surface_texture
            .texture()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // Taken out for the frame, so the passes below can write to it.
        let mut timer = if self.timing { self.timer.take() } else { None };
        if let Some(t) = &mut timer {
            t.begin();
        }
        self.weather.draw(
            &self.queue,
            &mut encoder,
            &look,
            frame.time_seconds,
            self.wind,
            timer.as_mut(),
        );
        let mut draw_calls = 0;
        let draw_boxes = |pass: &mut wgpu::RenderPass<'_>, pipeline| {
            if boxes.is_empty() {
                return 0;
            }
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, self.box_instances.slice(..));
            pass.draw(0..30, 0..boxes.len() as u32);
            1
        };
        // One instanced draw per level of detail that has chunks; each
        // level's chunks sit together in the instance buffer, finest first.
        // The camera's ground is drawn as `ground_use` says.
        let draw_terrain = |pass: &mut wgpu::RenderPass<'_>, which: TerrainPass| {
            let (pipeline, chunks, at) = if which == TerrainPass::Sun {
                (
                    &self.terrain_shadow_pipeline,
                    &self.sun_chunks,
                    sun_chunks_at,
                )
            } else if which == TerrainPass::Near {
                (
                    &self.terrain_shadow_pipeline,
                    &self.near_chunks,
                    near_chunks_at,
                )
            } else if let Some((pipeline, images)) = self.kept_ground.as_ref().and_then(|k| {
                k.pass(
                    ground_use,
                    self.ultra.as_ref().and_then(|u| u.now.kept.as_ref()),
                )
            }) {
                pass.set_bind_group(1, images, &[]);
                (pipeline, &self.visible_chunks, 0)
            } else {
                let plain = self
                    .ultra
                    .as_ref()
                    .map_or(&self.terrain_pipeline, |u| &u.now.terrain);
                (plain, &self.visible_chunks, 0)
            };
            if chunks.is_empty() {
                return 0;
            }
            pass.set_pipeline(pipeline);
            pass.set_index_buffer(self.chunk_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.set_vertex_buffer(0, self.chunk_instances.slice(at..));
            let mut first = 0;
            let mut calls = 0;
            for (level, instances) in chunks.levels.iter().enumerate() {
                let count = instances.len() as u32;
                if level == TERRAIN_LEVELS {
                    calls += self.cuts.draw(pass, instances, first);
                } else if count > 0 {
                    pass.draw_indexed(level_indices(level), 0, first..first + count);
                    calls += 1;
                }
                first += count;
            }
            calls
        };
        // Pose the soldiers once for both passes below.
        if !bare {
            self.soldiers
                .skin(&mut encoder, &terrain.bind_group, timer.as_mut());
        }
        // The contact field, when the scenery or the camera's square changed.
        if !bare {
            self.contact.draw(&mut encoder, timer.as_mut());
            // The ground's marks: its stamps, its decay and the clears that
            // follow the camera, only on a frame that has any.
            if let Some(marks) = &mut self.trample {
                if self.trample_gate > 0.0 {
                    marks.draw(&mut encoder, &self.queue, dt, timer.as_mut());
                } else {
                    // Shed: the map is not drawn, but it ages (so what it
                    // held does not come back at full strength).
                    marks.idle(dt);
                }
            }
        }
        if shadows && !bare && !use_still {
            let mut pass = depth_pass(
                &mut encoder,
                "sun shadow",
                &self.shadow_map,
                wgpu::LoadOp::Clear(1.0),
                timer.as_mut().and_then(|t| t.render_pass("shadow")),
            );
            pass.set_bind_group(0, &terrain.shadow_bind_group, &[]);
            draw_calls += draw_terrain(&mut pass, TerrainPass::Sun);
            if self.options.draw_blocks {
                draw_calls += self.scenery.draw(&mut pass, Part::Shadow, None).0;
            }
            draw_calls += self.soldiers.draw(&mut pass, true, Which::All).0;
            draw_calls += draw_boxes(&mut pass, &self.block_shadow_pipeline);
        }
        // The figures that stand still are in the kept map once they have
        // held; until then they are drawn with what moves.
        let in_kept = still_key.figures != 0;
        if shadows && !bare && use_still {
            // What holds still, when it has changed; then a copy of it with
            // what moves drawn over. Depth keeps the nearest caster whatever
            // the order, so the map is the one a single pass draws.
            if redraw_still {
                let mut pass = depth_pass(
                    &mut encoder,
                    "sun shadow of what holds still",
                    &self.shadow_still_view,
                    wgpu::LoadOp::Clear(1.0),
                    timer.as_mut().and_then(|t| t.render_pass("shadow still")),
                );
                pass.set_bind_group(0, &terrain.shadow_bind_group, &[]);
                draw_calls += draw_terrain(&mut pass, TerrainPass::Sun);
                if self.options.draw_blocks {
                    draw_calls += self.scenery.draw(&mut pass, Part::StillShadow, None).0;
                }
                if in_kept {
                    draw_calls += self.soldiers.draw(&mut pass, true, Which::Kept).0;
                }
            }
            // (Untimed: a copy is no pass. 8 MB, a fraction of a
            // millisecond on a real GPU.)
            encoder.copy_texture_to_texture(
                self.shadow_still.as_image_copy(),
                self.shadow_texture.as_image_copy(),
                self.shadow_texture.size(),
            );
            let mut pass = depth_pass(
                &mut encoder,
                "sun shadow",
                &self.shadow_map,
                wgpu::LoadOp::Load,
                timer.as_mut().and_then(|t| t.render_pass("shadow")),
            );
            pass.set_bind_group(0, &terrain.shadow_bind_group, &[]);
            if self.options.draw_blocks {
                draw_calls += self.scenery.draw(&mut pass, Part::MovingShadow, None).0;
            }
            let moving = if in_kept { Which::Skinned } else { Which::All };
            draw_calls += self.soldiers.draw(&mut pass, true, moving).0;
            draw_calls += draw_boxes(&mut pass, &self.block_shadow_pipeline);
        }
        if shadows
            && !bare
            && self.near_drawn
            && let Some(near) = &self.near_shadow
        {
            // Ultra's near map: everything that casts, from the sun, over a
            // small square, every frame (the far map's kept copy does not
            // hold what moves, and its texels are too large for this square).
            let mut pass = depth_pass(
                &mut encoder,
                "sun shadow near",
                &near.view,
                wgpu::LoadOp::Clear(1.0),
                timer.as_mut().and_then(|t| t.render_pass("shadow near")),
            );
            pass.set_bind_group(0, &terrain.near_bind_group, &[]);
            draw_calls += draw_terrain(&mut pass, TerrainPass::Near);
            if self.options.draw_blocks {
                draw_calls += self.scenery.draw(&mut pass, Part::NearShadow, None).0;
            }
            draw_calls += self.soldiers.draw(&mut pass, true, Which::All).0;
            draw_calls += draw_boxes(&mut pass, &self.block_shadow_pipeline);
        }
        if ground_use == settle::Use::Keep
            && let Some(k) = &self.kept_ground
        {
            k.clear(&mut encoder);
        }
        if !bare {
            // Multisampled, then averaged down into the HDR image, which is
            // all that is kept; or straight into the HDR image.
            let hdr = &self.post_targets.hdr;
            let (view, resolve_target, store) = match &self.world_targets.color {
                Some(multisampled) => (multisampled, Some(hdr), wgpu::StoreOp::Discard),
                None => (hdr, None, wgpu::StoreOp::Store),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(fog_color[0]),
                            g: f64::from(fog_color[1]),
                            b: f64::from(fog_color[2]),
                            a: 1.0,
                        }),
                        store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.world_targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: if self.temporal.is_some() {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timer.as_mut().and_then(|t| t.render_pass("world")),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut split = |pass: &mut wgpu::RenderPass<'_>, name| {
                if let Some(t) = &mut timer {
                    t.split(pass, name);
                }
            };
            // Nothing under the interface's opaque parts is shaded.
            draw_calls += self.mask.draw(&mut pass);
            pass.set_bind_group(0, &terrain.bind_group, &[]);
            // Everything opaque that stands on the ground first, the ground
            // after: its costly pixels behind trees, soldiers and buildings
            // then fail the depth test before they are shaded. (Apple's
            // GPUs sort this out themselves; others do not.)
            let (calls, scenery_instances, scenery_tris) = if self.options.draw_blocks {
                self.scenery.draw(
                    &mut pass,
                    Part::World,
                    self.ultra.as_ref().map(|u| &u.now.scenery),
                )
            } else {
                (0, 0, 0)
            };
            draw_calls += calls;
            scenery_drawn = scenery_instances;
            split(&mut pass, "world/scenery");
            let (calls, drawn, tris) = self.soldiers.draw(&mut pass, false, Which::All);
            draw_calls += calls;
            soldiers_drawn = drawn;
            triangles = tris + scenery_tris;
            split(&mut pass, "world/soldiers");
            if self.options.draw_terrain
                && let Some(grass) = self.ultra.as_ref().map(|u| &u.now.grass)
            {
                let (calls, tris) = grass.draw(&mut pass);
                draw_calls += calls;
                triangles += tris;
            }
            draw_calls += draw_terrain(&mut pass, TerrainPass::Camera);
            split(&mut pass, "world/terrain");
            draw_calls += draw_boxes(&mut pass, &self.block_pipeline);
            // Patches in place of shadow at the feet; among grass, which has
            // the real one, they only blot it.
            if self.quality.spend.blades == 0 || self.ultra.is_none() {
                draw_calls += self.soldiers.draw_contacts(&mut pass);
            }
            // The water over its bed and all that stands in it.
            if self.options.draw_terrain
                && let Some(w) = &self.water
            {
                let (calls, tris) = w.draw(&mut pass);
                draw_calls += calls;
                triangles += tris;
            }
            split(&mut pass, "world/water");
            // The sky last, at the far plane: only pixels nothing covered.
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);
            draw_calls += 1;
            split(&mut pass, "world/boxes+sky");
            // Particles over the finished world and sky.
            draw_calls += self.particles.draw(&mut pass);
            split(&mut pass, "world/particles");
            drop(pass);
            if let Some(t) = &self.temporal {
                let depth = &self.world_targets.depth;
                if let Some(mut pass) = t.motion_pass(&mut encoder, depth, timer.as_mut()) {
                    draw_calls += self.soldiers.draw_motion(&mut pass);
                }
                t.gather(&mut encoder, timer.as_mut());
                draw_calls += 1;
            }
            draw_calls += self
                .post
                .glow(&mut encoder, &self.post_targets, timer.as_mut());
        }
        let size = (self.config.width, self.config.height);
        let scroll = (self.scroll.as_ref()).filter(|s| s.prepare(&self.queue, size));
        let photo = photo.then(|| {
            let mut config = screen::image_config(size.0, size.1);
            config.format = self.config.format;
            let picture = screen::image(&self.device, &config);
            let target = picture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("photograph"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.post.composite);
            pass.set_bind_group(0, self.post_targets.composite_group(), &[]);
            pass.draw(0..3, 0..1);
            draw_calls += 1;
            picture
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("screen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // A bare frame shows the sky colour; others cover
                        // every pixel.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: srgb_to_linear(SKY[0]),
                            g: srgb_to_linear(SKY[1]),
                            b: srgb_to_linear(SKY[2]),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timer.as_mut().and_then(|t| t.render_pass("screen")),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if !bare {
                // Nor is the world composed under them.
                let size = (self.config.width, self.config.height);
                let (mut hidden, mut shown) = (Vec::new(), Vec::new());
                covered::hidden(covered, size, &mut hidden);
                covered::shown(&hidden, size, &mut shown);
                pass.set_pipeline(&self.post.composite);
                pass.set_bind_group(0, self.post_targets.composite_group(), &[]);
                for [left, top, right, foot] in shown {
                    pass.set_scissor_rect(left, top, right - left, foot - top);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                }
                pass.set_scissor_rect(0, 0, size.0, size.1);
            }
            if let Some(s) = scroll {
                s.draw(&mut pass);
                draw_calls += 1;
            }
            if ui_visible {
                pass.set_pipeline(&self.ui.pipeline);
                pass.set_bind_group(0, &self.ui.bind_group, &[]);
                pass.set_bind_group(1, self.ui.live_group(), &[]);
                pass.set_vertex_buffer(0, self.ui.instances.slice(..));
                pass.draw(0..4, 0..self.ui.count);
                draw_calls += 1;
            }
            if overlay_visible {
                pass.set_pipeline(&self.overlay.pipeline);
                pass.set_bind_group(0, &self.overlay.bind_group, &[]);
                pass.set_vertex_buffer(0, self.overlay.instances.slice(..));
                pass.draw(0..4, 0..self.overlay.count);
                draw_calls += 1;
            }
        }
        if let Some(t) = &mut timer {
            t.resolve(&mut encoder);
        }
        let submitted = self.queue.submit([encoder.finish()]);
        // A window makes the game wait for the GPU; an image does not, and
        // frames would pile up by the thousand, with gigabytes held for them.
        if let screen::Drawn::Image(_) = &surface_texture
            && let Some(before) = self.image_frame.replace(submitted)
        {
            let wait = wgpu::PollType::Wait {
                submission_index: Some(before),
                timeout: Some(std::time::Duration::from_secs(60)),
            };
            let asked = std::time::Instant::now();
            if let Err(e) = self.device.poll(wait) {
                gc_platform::logln!("waiting for the GPU: {e}");
            }
            self.waited += asked.elapsed();
        }
        if let Some(picture) = photo {
            self.photo_wanted = false;
            self.photo = screen::photograph(&self.device, &self.queue, &picture);
        }
        screen::shoot(&self.device, &self.queue, surface_texture.texture());
        if let screen::Drawn::Window(t) = surface_texture {
            let asked = std::time::Instant::now();
            self.queue.present(t);
            self.waited += asked.elapsed();
        }
        if let Some(mut t) = timer {
            t.after_submit(&self.device);
            self.timer = Some(t);
        }
        if reconfigure {
            self.surface.configure(&self.device, &self.config);
        }

        let (figure_vertices, kept_figures) = if bare {
            (0, 0)
        } else {
            self.soldiers.drawn_vertices()
        };
        let (kept_meshes, kept_bytes) =
            (self.soldiers.models.as_ref()).map_or((0, 0), soldiers::ModelGpu::kept);
        self.stats = RenderStats {
            draw_calls,
            chunks_drawn: self.visible_chunks.len() as u32,
            chunks_total: n * n,
            boxes_drawn: boxes.len() as u32,
            soldiers_drawn,
            scenery_drawn,
            triangles,
            dropped: dropped as u32 + self.scenery.dropped(),
            posed_vertices: if bare {
                0
            } else {
                self.soldiers.posed_vertices()
            },
            figure_vertices,
            kept_figures,
            kept_meshes: kept_meshes as u32,
            kept_bytes,
            figure_bytes: self.soldiers.uploaded_bytes(),
        };
        FrameOutcome::Presented
    }
}
