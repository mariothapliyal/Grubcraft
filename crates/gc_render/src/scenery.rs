//! Scenery models on the GPU: trees, bushes, grass and rocks, drawn by the
//! thousand. Unlike soldiers they are never skinned: each model is stored
//! once in vertex colours (no textures), and every instance is placed,
//! turned, scaled and tinted in the vertex shader, which also sets it on
//! the ground and sways it in the wind (`vs_scenery` in
//! `shaders/scenery.wgsl`). One instanced draw per model and level of
//! detail; the shadow pass draws the casters at a coarse level.
//!
//! The caller (`gc_game::scenery`) decides what stands where and which level
//! of detail each instance gets, and hands the renderer a frame's instances
//! sorted into batches with [`crate::Renderer::set_scenery_frame`].

use bytemuck::{Pod, Zeroable};
use gc_assets::scenery::{LODS, POSITION_SCALE, SWAY_MAX, Scenery, SceneryVertex};

use crate::Target;

/// Fixed capacity of the scenery instance buffer; never reallocated.
pub const MAX_SCENERY_INSTANCES: usize = 65_536;

/// What surface detail a piece of scenery's shader paints over its baked
/// vertex colours (`SceneryInstance::kind`; the same numbers are in
/// scenery.wgsl).
pub mod surface_kind {
    /// Nothing: bones, gathering spots, banners.
    pub const NONE: u32 = 0;
    /// Trees with broadleaf bark (and leaves): oaks, birch, willow.
    pub const BROADLEAF: u32 = 1;
    /// Trees with conifer bark (and needles), and dead wood.
    pub const CONIFER: u32 = 2;
    /// Bushes and grass: leaf and blade mottling.
    pub const FOLIAGE: u32 = 3;
    /// Rocks, from the same Rock035 as the cliffs.
    pub const STONE: u32 = 4;
    /// Rocks with moss on their tops.
    pub const MOSSY_STONE: u32 = 5;
}

/// One piece of scenery to draw. 28 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SceneryInstance {
    /// Base on the map, in tiles; the shader sets it on the ground there.
    pub pos: [f32; 2],
    /// Unit vector the model's front (+Z as baked) turns to.
    pub facing: [f32; 2],
    /// Size relative to the model as baked.
    pub scale: f32,
    /// Colour multiplier in sRGB (128 is unchanged, 255 about double), and
    /// in `a` the instance's wind phase (0 to 255 for one full cycle), so
    /// neighbours don't sway in step.
    pub tint: [u8; 4],
    /// Which surface detail to paint: one of [`surface_kind`] in the low
    /// byte, and in the next how far the model is tipped over about its
    /// base toward the way it faces (0 upright, 255 lying down), for a
    /// tree coming down.
    pub kind: u32,
}

/// A run of instances drawn with one model at one level of detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneryBatch {
    pub model: u16,
    /// Level of detail: 0 is full, up to `gc_assets::scenery::LODS - 1`.
    pub lod: u8,
    /// Whether the run casts shadows (trees and big rocks; not grass).
    pub shadow: bool,
    /// Whether the camera may see the run. Casters that only the sun sees
    /// are drawn into the shadow map alone.
    pub on_screen: bool,
    /// Whether its instances may move from frame to frame, even with
    /// nothing in the wind (a felled tree, a stump that appears): such runs
    /// are drawn into the sun's map every frame, not kept.
    pub moves: bool,
    pub first: u32,
    pub count: u32,
}

/// World shader: the shared part (`Globals`, terrain height, lighting, fog of
/// war) followed by the scenery entry points, on the Standard world shader
/// (`high` false) or on the High and Ultra one.
pub(crate) fn shader_source_for(high: bool) -> String {
    format!(
        "{}\n{}",
        crate::rock::world_source_for(high),
        own_source(high)
    )
}

/// The scenery's own part of it, which the plants' shader has too.
pub(crate) fn own_source(high: bool) -> String {
    format!(
        "const SWAY_MAX: f32 = {:?};\nconst POSITION_SCALE: f32 = {:?};\n{}",
        SWAY_MAX,
        POSITION_SCALE,
        crate::variant::select(
            &crate::real::text("scenery.wgsl", include_str!("shaders/scenery.wgsl")),
            high
        )
    )
}

/// Where a model's meshes lie in the shared buffers.
#[derive(Clone, Copy)]
struct ModelGpu {
    /// Where its vertices start in the shared buffer, in bytes.
    vertices_at: u64,
    /// First index and index count of each level.
    lods: [[u32; 2]; LODS],
    /// Whether any of it moves in the wind; a model that holds still casts
    /// into the kept shadow map (`Renderer::shadow_still`).
    sways: bool,
}

/// The finest level the sun's pass draws a caster at.
const SHADOW_LOD: usize = 2;

/// Which of the frame's scenery a draw covers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Everything on screen, into the world pass.
    World,
    /// Every caster, into the sun's map, while the kept map is not used.
    Shadow,
    /// The casters that hold still (rocks, and anything else with no
    /// vertex in the wind), into the sun's kept map.
    StillShadow,
    /// The casters that sway, into the sun's map each frame.
    MovingShadow,
}

struct ModelsGpu {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    models: Vec<ModelGpu>,
}

/// One draw: a run of instances of one model at one level.
#[derive(Clone, Copy)]
struct Draw {
    model: usize,
    lod: usize,
    shadow: bool,
    on_screen: bool,
    /// A caster with nothing in the wind, which goes in the kept map.
    still: bool,
    /// A leafy plant whose shadow is drawn from its coarsest level.
    plain_shadow: bool,
    first: u32,
    end: u32,
}

pub(crate) struct SceneryGpu {
    pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    models: Option<ModelsGpu>,
    draws: Vec<Draw>,
    /// Instances left out this frame for want of room.
    dropped: u32,
    /// What the still casters are this frame (model, level and instances,
    /// draw by draw), with room for the next frame's, and a count of the
    /// times they changed: the kept shadow map is drawn again when it does.
    still: Vec<u8>,
    still_next: Vec<u8>,
    still_version: u64,
    /// The realistic look's own models, numbered after `models`' (plants.rs).
    plants: Option<crate::plants::Plants>,
}

/// A scenery pipeline made from `shader` (the Standard module or the Ultra
/// one): the entry `vs` and the target's fragment.
fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    vs: &str,
    target: Target<'_>,
) -> wgpu::RenderPipeline {
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: size_of::<SceneryVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Sint16x4, 1 => Snorm8x4, 2 => Unorm8x4],
    };
    let instance_layout = wgpu::VertexBufferLayout {
        array_stride: size_of::<SceneryInstance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            3 => Float32x2, 4 => Float32x2, 5 => Float32, 6 => Unorm8x4, 7 => Uint32
        ],
    };
    let (targets, fs) = target.color();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout), Some(instance_layout)],
        },
        // Leaves and blades may be single planes.
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(target.depth_state()),
        multisample: target.multisample(),
        fragment: fs.map(|fs| wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The world pass's scenery pipeline made from another module (the Ultra
/// one: see scenery_ultra.rs).
pub(crate) fn color_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    hdr: crate::Hdr,
) -> wgpu::RenderPipeline {
    make_pipeline(
        device,
        layout,
        shader,
        label,
        "vs_scenery",
        Target::Color(hdr, "fs_scenery"),
    )
}

pub(crate) fn make(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    hdr: crate::Hdr,
    high: bool,
) -> SceneryGpu {
    let source = shader_source_for(high);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scenery.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline =
        |label, vs, target: Target<'_>| make_pipeline(device, layout, &shader, label, vs, target);
    SceneryGpu {
        pipeline: pipeline("scenery", "vs_scenery", Target::Color(hdr, "fs_scenery")),
        shadow_pipeline: pipeline("scenery shadow", "vs_scenery_depth", Target::Shadow),
        instances: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scenery instances"),
            size: (MAX_SCENERY_INSTANCES * size_of::<SceneryInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        models: None,
        draws: Vec::new(),
        dropped: 0,
        still: Vec::new(),
        still_next: Vec::new(),
        still_version: 0,
        plants: None,
    }
}

impl SceneryGpu {
    /// The fixed instance buffer's size, for the static GPU memory total.
    pub fn instance_bytes(&self) -> u64 {
        self.instances.size()
    }

    /// Bytes of the model buffers, once uploaded.
    pub fn model_bytes(&self) -> u64 {
        self.models
            .as_ref()
            .map_or(0, |m| m.vertices.size() + m.indices.size())
            + self.plants.as_ref().map_or(0, |p| p.bytes)
    }

    /// Models of the scenery pack itself, before the plants'.
    fn own_models(&self) -> usize {
        self.models.as_ref().map_or(0, |m| m.models.len())
    }

    pub fn set_plants(&mut self, plants: crate::plants::Plants) {
        self.plants = Some(plants);
        self.draws.clear();
        self.still_version += 1;
    }

    /// Instances left undrawn this frame for want of room.
    pub fn dropped(&self) -> u32 {
        self.dropped
    }

    /// Upload every model's vertices and indices once.
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scenery: &Scenery<'_>,
    ) -> Result<(), String> {
        let limit = device.limits().max_buffer_size;
        for (what, bytes) in [
            ("vertices", size_of_val(scenery.vertices) as u64),
            ("indices", size_of_val(scenery.indices) as u64),
        ] {
            if bytes > limit {
                return Err(format!(
                    "scenery {what} ({bytes} bytes) exceed this GPU's {limit}"
                ));
            }
        }
        let mut up = crate::upload::Uploader::new(device, queue);
        self.models = Some(ModelsGpu {
            vertices: up.buffer(
                "scenery vertices",
                bytemuck::cast_slice(scenery.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: up.buffer(
                "scenery indices",
                bytemuck::cast_slice(scenery.indices),
                wgpu::BufferUsages::INDEX,
            ),
            models: scenery
                .models
                .iter()
                .map(|r| ModelGpu {
                    vertices_at: u64::from(r.first_vertex) * size_of::<SceneryVertex>() as u64,
                    lods: r.lods,
                    // The bake scales every vertex's wind weight by it.
                    sways: r.sway > 0.0,
                })
                .collect(),
        });
        self.draws.clear();
        self.still_version += 1;
        Ok(())
    }

    /// Take the frame's instances and batches; the next render draws them.
    /// Without models uploaded, nothing is drawn (and nothing counted).
    /// `plain_shadows` has the leafy plants in view cast their coarsest
    /// level's shadow too, for the lighter presets.
    pub fn set_frame(
        &mut self,
        queue: &wgpu::Queue,
        instances: &[SceneryInstance],
        batches: &[SceneryBatch],
        plain_shadows: bool,
    ) {
        self.draws.clear();
        self.dropped = 0;
        let Some(models) = &self.models else {
            return;
        };
        let count = instances.len().min(MAX_SCENERY_INSTANCES);
        self.dropped = (instances.len() - count) as u32;
        if count > 0 {
            queue.write_buffer(
                &self.instances,
                0,
                bytemuck::cast_slice(&instances[..count]),
            );
        }
        for b in batches {
            let end = b.first.saturating_add(b.count).min(count as u32);
            let model = usize::from(b.model);
            let (sways, leafy) = match (models.models.get(model), &self.plants) {
                (Some(m), _) => (m.sways, false),
                (None, Some(p)) if model - models.models.len() < p.len() => {
                    let plant = model - models.models.len();
                    (p.sways(plant), p.leafy(plant))
                }
                _ => continue,
            };
            if b.first >= end {
                continue;
            }
            self.draws.push(Draw {
                model,
                lod: usize::from(b.lod).min(LODS - 1),
                shadow: b.shadow,
                on_screen: b.on_screen,
                still: b.shadow && !b.moves && !sways,
                plain_shadow: leafy && (plain_shadows || !b.on_screen),
                first: b.first,
                end,
            });
        }
        // Where in the instance buffer a still caster sits does not change
        // its shadow, so only what is drawn goes in.
        let next = &mut self.still_next;
        next.clear();
        for d in self.draws.iter().filter(|d| d.still) {
            for n in [d.model, d.shadow_lod(), (d.end - d.first) as usize] {
                next.extend_from_slice(&(n as u32).to_le_bytes());
            }
            next.extend_from_slice(bytemuck::cast_slice(
                &instances[d.first as usize..d.end as usize],
            ));
        }
        if self.still_next != self.still {
            std::mem::swap(&mut self.still, &mut self.still_next);
            self.still_version += 1;
        }
    }

    /// Goes up whenever the still casters change.
    pub fn still_version(&self) -> u64 {
        self.still_version
    }

    /// Draw `part` of the frame's scenery into the world pass or the shadow
    /// map, whose bind group 0 the caller has set. The sun only needs a
    /// silhouette, so it draws no level finer than `SHADOW_LOD`, and only
    /// the batches that cast shadows. Returns draw calls, instances and triangles drawn.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        part: Part,
        ultra: Option<&wgpu::RenderPipeline>,
    ) -> (u32, u32, u64) {
        let (mut calls, mut drawn, mut tris) = (0, 0, 0);
        let Some(models) = self.models.as_ref().filter(|_| !self.draws.is_empty()) else {
            return (calls, drawn, tris);
        };
        let shadow = part != Part::World;
        pass.set_pipeline(if shadow {
            &self.shadow_pipeline
        } else {
            ultra.unwrap_or(&self.pipeline)
        });
        pass.set_vertex_buffer(1, self.instances.slice(..));
        pass.set_index_buffer(models.indices.slice(..), wgpu::IndexFormat::Uint16);
        let wanted = |d: &&Draw| match part {
            Part::World => d.on_screen,
            Part::Shadow => d.shadow,
            Part::StillShadow => d.still,
            Part::MovingShadow => d.shadow && !d.still,
        };
        let mut bound = None;
        let own = self.own_models();
        for d in self.draws.iter().filter(wanted).filter(|d| d.model < own) {
            let model = &models.models[d.model];
            // Bound from its first vertex, never with a base vertex
            // (`SoldiersGpu::draw` says why).
            if bound != Some(d.model) {
                pass.set_vertex_buffer(0, models.vertices.slice(model.vertices_at..));
                bound = Some(d.model);
            }
            let lod = if shadow { d.shadow_lod() } else { d.lod };
            let [first, len] = model.lods[lod];
            pass.draw_indexed(first..first + len, 0, d.first..d.end);
            calls += 1;
            drawn += d.end - d.first;
            tris += u64::from(len / 3) * u64::from(d.end - d.first);
        }
        if let Some(plants) = &self.plants {
            let runs = (self.draws.iter().filter(wanted))
                .filter(|d| d.model >= own)
                .map(|d| {
                    let lod = if shadow { d.shadow_lod() } else { d.lod };
                    (d.model - own, lod, d.first, d.end)
                });
            let (c, d, t) = plants.draw(pass, shadow, &self.instances, runs);
            (calls, drawn, tris) = (calls + c, drawn + d, tris + t);
        }
        (calls, drawn, tris)
    }
}

impl Draw {
    /// The level the sun's pass draws these casters at: no finer than
    /// `SHADOW_LOD`, which on screen is the level its silhouette needs (a
    /// coarser caster shades the surface drawn finer: a rock's lit face
    /// went dark). Off screen and at least that far, the coarsest: only
    /// its shadow shows, and far off, where it is small. Nearer casters
    /// keep their level off screen, so the big shadows near the camera do
    /// not change as their casters come into view. A leafy plant's coarsest
    /// level is pictures of itself, whose shadow on the ground looks like the
    /// model's, so one off screen casts that at any distance. On screen it
    /// would leave the crowns pale and flat: their depth is the shade the
    /// leaves cast on each other. The lighter presets take that for the
    /// price, a wood being most of the sun's work.
    fn shadow_lod(&self) -> usize {
        if self.plain_shadow || (!self.on_screen && self.lod >= SHADOW_LOD) {
            LODS - 1
        } else {
            self.lod.max(SHADOW_LOD)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_shadow_is_cast_by_the_coarsest_level() {
        let draw = |plain_shadow, on_screen, lod| Draw {
            model: 0,
            lod,
            shadow: true,
            on_screen,
            still: false,
            plain_shadow,
            first: 0,
            end: 1,
        };
        for lod in 0..LODS {
            assert_eq!(draw(true, true, lod).shadow_lod(), LODS - 1);
            assert_eq!(draw(true, false, lod).shadow_lod(), LODS - 1);
            assert_eq!(draw(false, true, lod).shadow_lod(), lod.max(SHADOW_LOD));
        }
        assert_eq!(draw(false, false, 0).shadow_lod(), SHADOW_LOD);
    }

    #[test]
    fn scenery_layouts_are_stable() {
        // The vertex attribute offsets in `make` and the shader's inputs
        // depend on these.
        assert_eq!(size_of::<SceneryInstance>(), 28);
        assert_eq!(size_of::<SceneryVertex>(), 16);
    }

    #[test]
    fn the_scenery_shader_has_its_entry_points() {
        let source = shader_source_for(true);
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let names: Vec<&str> = module
            .entry_points
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        for want in ["vs_scenery", "vs_scenery_depth", "fs_scenery"] {
            assert!(names.contains(&want), "no entry point {want}");
        }
    }
}
