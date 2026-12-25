//! The revamp's trees, bushes, grass and rocks: models with maps of their own
//! (a pack in the soldiers' format, `gc_assets::model`), drawn in place of the
//! vertex-coloured scenery of the same names. The game numbers them after the
//! scenery pack's models, and they share its instances, batches, wind and
//! falls (scenery.rs). See `shaders/plants.wgsl`.
//!
//! Only with the realistic look (real.rs), so only High's text of the world
//! shader is used.

use gc_assets::material::{CUTOFF, CUTOUT, SHADED};
use gc_assets::model::{LODS, ModelVertex, Models, POSITION_SCALE};
use gc_assets::scenery::SWAY_MAX;

use crate::Target;
use crate::scenery::{Bound, SceneryInstance};
use crate::soldiers::Materials;

/// One model's place in the buffers.
struct PlantModel {
    vertices_at: u64,
    lods: [[u32; 2]; LODS],
    /// Whether any of it moves in the wind.
    sways: bool,
    /// Whether any of its maps has leaves cut out of it.
    cutout: bool,
    bound: Bound,
}

pub(crate) struct Plants {
    /// For the models with leaves cut out of their maps, and for the rest.
    leaves: wgpu::RenderPipeline,
    /// Their depth alone, drawn first: a wood is many leaves deep, and with
    /// it only the one in front is lit.
    leaves_depth: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    leaves_shadow: wgpu::RenderPipeline,
    /// For a camera among the men.
    leaves_shadow_quick: wgpu::RenderPipeline,
    solid_shadow: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    models: Vec<PlantModel>,
    pub bytes: u64,
}

pub(crate) fn shader_source() -> String {
    // Ultra's shadows are in it; without them, High's text.
    let world =
        crate::rock::world_source_ultra().unwrap_or_else(|_| crate::rock::world_source_for(true));
    format!(
        "{world}\n{}\nconst PLANT_SCALE: f32 = {POSITION_SCALE:?};\nconst PLANT_CUTOFF: f32 = {CUTOFF:?};\n{}",
        crate::scenery::own_source(true),
        crate::real::text("plants.wgsl", include_str!("shaders/plants.wgsl"))
    )
}

/// `v` as the shader takes it: how freely it moves as modelled in `team`,
/// and in its colour the light that reaches it, with the wind weight of
/// `scenery.wgsl` (a share of `SWAY_MAX`) for a model whose top moves `sway`
/// tiles. A material that is not shaded holds still, in full light.
fn prepared(mut v: ModelVertex, shaded: bool, sway: f32) -> ModelVertex {
    if !shaded {
        v.color = [255, 255, 255, 0];
    }
    v.team = v.color[3];
    v.color[3] = (f32::from(v.color[3]) * (sway / SWAY_MAX).min(1.0)).round() as u8;
    v
}

impl Plants {
    /// Upload `m`, whose `n`th model's top moves `sways[n]` tiles in a gust,
    /// its maps' sides `halved` times.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world_layout: &wgpu::BindGroupLayout,
        hdr: crate::Hdr,
        m: &Models<'_>,
        sways: &[f32],
        halved: u8,
    ) -> Result<Plants, String> {
        if !device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        {
            return Err("this GPU has no BC7 textures".into());
        }
        let mut up = crate::upload::Uploader::new(device, queue);
        let materials = Materials::upload(&mut up, m, true, halved)?;
        let mut vertices = m.vertices.to_vec();
        let mut models = Vec::with_capacity(m.models.len());
        for (r, &sway) in m.models.iter().zip(sways) {
            let range = r.first_vertex as usize..(r.first_vertex + r.vertex_count) as usize;
            let own = &mut vertices[range];
            let mut cutout = false;
            for v in own.iter_mut() {
                let n = r.painted_with(v);
                if n == 0 || r.first_material != 0 {
                    return Err(format!("{} is not painted with maps", r.name()));
                }
                let flags = m.material(n - 1).flags;
                cutout |= flags & CUTOUT != 0;
                *v = prepared(*v, flags & SHADED != 0, sway);
            }
            models.push(PlantModel {
                vertices_at: u64::from(r.first_vertex) * size_of::<ModelVertex>() as u64,
                lods: r.lods,
                sways: own.iter().any(|v| v.color[3] > 0),
                cutout,
                bound: Bound::of(own.iter().map(|v| v.pos), POSITION_SCALE),
            });
        }
        let vertices = up.buffer(
            "plant vertices",
            bytemuck::cast_slice(&vertices),
            wgpu::BufferUsages::VERTEX,
        );
        let indices = up.buffer(
            "plant indices",
            bytemuck::cast_slice(m.indices),
            wgpu::BufferUsages::INDEX,
        );
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plant maps"),
            entries: &Materials::layout_entries(),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("plant maps"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plant maps"),
            layout: &group_layout,
            entries: &materials.entries(&sampler),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("plants"),
            bind_group_layouts: &[Some(world_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let source = shader_source();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plants.wgsl"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let make = |label, fs, target| pipeline(device, &layout, &shader, label, fs, target);
        let color = |label, fs| make(label, Some(fs), Target::Color(hdr, fs));
        let cut = "fs_plant_shadow";
        Ok(Plants {
            leaves: color("plants, leaves", "fs_plant_leaves"),
            solid: color("plants, solid", "fs_plant_solid"),
            leaves_depth: color("plants, leaves' depth", cut),
            leaves_shadow: make("plants, leaves' shadow", Some(cut), Target::Shadow),
            leaves_shadow_quick: make(
                "plants, leaves' shadow, quick",
                Some("fs_plant_shadow_quick"),
                Target::Shadow,
            ),
            solid_shadow: make("plants, solid shadow", None, Target::Shadow),
            group,
            bytes: vertices.size()
                + indices.size()
                + (size_of_val(m.textures) as u64 >> (2 * halved)),
            vertices,
            indices,
            models,
        })
    }

    pub fn len(&self) -> usize {
        self.models.len()
    }

    pub fn sways(&self, model: usize) -> bool {
        self.models[model].sways
    }

    pub fn leafy(&self, model: usize) -> bool {
        self.models[model].cutout
    }

    pub fn bound(&self, model: usize) -> Bound {
        self.models[model].bound
    }

    /// Draw `runs` (a model, its level of detail, and its first instance and
    /// the one past its last), the solid ones first: they hide some leaves.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        shadow: bool,
        quick: bool,
        instances: &wgpu::Buffer,
        runs: impl Iterator<Item = (usize, usize, u32, u32)> + Clone,
    ) -> (u32, u32, u64) {
        let (mut calls, mut drawn, mut tris) = (0, 0, 0);
        let leaves_shadow = if quick {
            &self.leaves_shadow_quick
        } else {
            &self.leaves_shadow
        };
        let steps: &[_] = if shadow {
            &[(false, &self.solid_shadow), (true, leaves_shadow)]
        } else {
            &[
                (false, &self.solid),
                (true, &self.leaves_depth),
                (true, &self.leaves),
            ]
        };
        for &(cutout, pipeline) in steps {
            let mut begun = false;
            for (model, lod, first, end) in runs.clone() {
                let m = &self.models[model];
                if m.cutout != cutout {
                    continue;
                }
                if !begun {
                    begun = true;
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(1, &self.group, &[]);
                    pass.set_vertex_buffer(1, instances.slice(..));
                    pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
                }
                pass.set_vertex_buffer(0, self.vertices.slice(m.vertices_at..));
                let [at, len] = m.lods[lod];
                pass.draw_indexed(at..at + len, 0, first..end);
                calls += 1;
                drawn += end - first;
                tris += u64::from(len / 3) * u64::from(end - first);
            }
        }
        (calls, drawn, tris)
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    fs: Option<&str>,
    target: Target<'_>,
) -> wgpu::RenderPipeline {
    let vertices = wgpu::VertexBufferLayout {
        array_stride: size_of::<ModelVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            (wgpu::VertexFormat::Sint16x4, 0, 0),
            (wgpu::VertexFormat::Uint8x2, 6, 1),
            (wgpu::VertexFormat::Snorm8x4, 16, 2),
            (wgpu::VertexFormat::Snorm8x4, 20, 3),
            (wgpu::VertexFormat::Unorm8x4, 24, 4),
            (wgpu::VertexFormat::Unorm16x2, 28, 5),
        ]
        .map(|(format, offset, shader_location)| wgpu::VertexAttribute {
            format,
            offset,
            shader_location,
        }),
    };
    let instances = wgpu::VertexBufferLayout {
        array_stride: size_of::<SceneryInstance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            6 => Float32x2, 7 => Float32x2, 8 => Float32, 9 => Unorm8x4, 10 => Uint32
        ],
    };
    let (mut targets, _) = target.color();
    let mut depth = target.depth_state();
    if let (Target::Color(..), [Some(color)]) = (target, &mut targets) {
        match fs {
            Some("fs_plant_shadow") => color.write_mask = wgpu::ColorWrites::empty(),
            Some("fs_plant_leaves") => {
                depth.depth_write_enabled = Some(false);
                depth.depth_compare = Some(wgpu::CompareFunction::Equal);
            }
            _ => {}
        }
    }
    let targets = match target {
        Target::Color(..) => &targets[..],
        Target::Shadow => &[],
    };
    let leaves = fs.is_some_and(|f| f != "fs_plant_solid");
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(
                if matches!(target, Target::Shadow) || fs == Some("fs_plant_shadow") {
                    "vs_plant_shadow"
                } else {
                    "vs_plant"
                },
            ),
            compilation_options: Default::default(),
            buffers: &[Some(vertices), Some(instances)],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Leaves show from both sides; the sun sees a rock's back too,
            // as it does the other scenery's.
            cull_mode: (!leaves && fs.is_some()).then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(depth),
        multisample: target.multisample(),
        fragment: fs.map(|fs| wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertex_keeps_its_own_sway_and_takes_its_models() {
        assert_eq!(size_of::<ModelVertex>(), 32);
        let mut v: ModelVertex = bytemuck::Zeroable::zeroed();
        v.color = [10, 20, 30, 255];
        let tree = prepared(v, true, 0.12);
        assert_eq!((tree.team, tree.color), (255, [10, 20, 30, 122]));
        // A rock's alpha is no sway, and its colour no shade.
        let rock = prepared(v, false, 0.12);
        assert_eq!((rock.team, rock.color), (0, [255, 255, 255, 0]));
    }
}
