//! The world's pipelines made from the world shader's other text.
//!
//! The world shader has two texts (`variant.rs`): Standard's, which is what
//! it was before the High and Ultra looks, and High and Ultra's, which has
//! them. The renderer's own pipelines are made from the text of the tier the
//! game starts at (`RendererOptions::first_tier`); the set here is made from
//! the other one, the first time a tier wants it, and kept. A game that never
//! leaves Balanced never compiles the High looks, and one that starts on High
//! does not compile the Standard text unless the governor (or the player)
//! brings the tier down. Only the pipelines whose fragment or vertex shader
//! reaches code that differs between the texts are here: the terrain and the
//! kept ground's two, the boxes, the scenery, the soldiers, the particles and
//! the sky. Everything else (the shadow passes, the contact quads, the
//! skinning) compiles to the same code from either text.

use crate::ground_ultra::Layouts;
use crate::particles::ParticlesGpu;
use crate::soldiers::{SoldierPipelines, SoldiersGpu};
use crate::{
    CHUNK_INSTANCE_BYTES, Hdr, Target, make_block_pipeline, make_pipeline, make_sky_pipeline, rock,
};

pub(crate) struct OtherLooks {
    pub terrain: wgpu::RenderPipeline,
    /// The ground a pixel once, where that is on (ground_once.rs).
    pub once: Option<wgpu::RenderPipeline>,
    /// The kept ground's two pipelines (storing, reading), where it is on.
    pub kept: Option<(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    pub block: wgpu::RenderPipeline,
    pub scenery: wgpu::RenderPipeline,
    /// The soldiers in vertex colours and the textured ones, skinned and
    /// kept.
    pub soldiers: SoldierPipelines,
    pub particles: wgpu::RenderPipeline,
    pub sky: wgpu::RenderPipeline,
}

impl OtherLooks {
    /// The pipelines of the text for High and Ultra (`high`) or Standard.
    /// A shader or pipeline a backend refuses is an `Err` (the caller then
    /// keeps drawing with the first text's), not a black window.
    pub fn new(
        device: &wgpu::Device,
        high: bool,
        hdr: Hdr,
        layouts: &Layouts,
        soldiers: &SoldiersGpu,
        particles: &ParticlesGpu,
    ) -> Result<OtherLooks, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = |label, source: String| {
            crate::shader::module(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some(label),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                },
            )
        };
        let world = module("world.wgsl, other text", rock::world_source_for(high));
        let terrain_pipeline = |layout: &wgpu::PipelineLayout, fs: &str| {
            make_pipeline(
                device,
                layout,
                &world,
                "terrain, other text",
                "vs_terrain",
                Target::Color(hdr, fs),
                wgpu::VertexBufferLayout {
                    array_stride: CHUNK_INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x2, 1 => Uint32],
                },
            )
        };
        let terrain = terrain_pipeline(&layouts.world, "fs_terrain");
        let once = (layouts.once.as_ref())
            .map(|once| crate::ground_once::shade(device, once, &world, hdr));
        let kept = layouts
            .keep
            .as_ref()
            .zip(layouts.kept.as_ref())
            .map(|(keep, kept)| {
                (
                    terrain_pipeline(keep, "fs_terrain_keep"),
                    terrain_pipeline(kept, "fs_terrain_kept"),
                )
            });
        let block = make_block_pipeline(
            device,
            &layouts.world,
            &world,
            Target::Color(hdr, "fs_block"),
            "vs_block",
        );
        let scenery_module = module(
            "scenery.wgsl, other text",
            crate::scenery::shader_source_for(high),
        );
        let scenery = crate::scenery::color_pipeline(
            device,
            &layouts.world,
            &scenery_module,
            "scenery, other text",
            hdr,
        );
        let soldier_pipelines = soldiers.other_pipelines(device, &world, hdr);
        let particles = particles.other_pipeline(device, hdr, high);
        let sky = make_sky_pipeline(device, &layouts.world, &world, hdr);
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(format!("the world's other shader text failed: {e}"));
        }
        Ok(OtherLooks {
            terrain,
            once,
            kept,
            block,
            scenery,
            soldiers: soldier_pipelines,
            particles,
            sky,
        })
    }
}
