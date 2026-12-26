//! The Ultra detail over buildings and soldiers on the GPU: the 512 px
//! classes of `assets/detail-ultra.pak` as one BC7 array with an anisotropic
//! sampler, the soldier materials' class maps as an R8 array, and a textured
//! pipeline (`fs_soldier_textured_ultra`, `shaders/soldier_ultra.wgsl`) built
//! from the world shader's text with the Ultra entry point after it, in a
//! module of its own. All of it is made only when the Graphics preset is
//! Ultra (and the GPU reads BC7), so Battery, Balanced and High keep their
//! memory, their load time and their shaders as they were. See
//! docs/31-surface-detail.md, "Ultra textures, stage 4".

use gc_assets::detail::{CLASSES, ClassParams, Detail};

use crate::detail::upload_bc7_layers;
use crate::soldiers::{
    INSTANCE_ATTRIBUTES, MODEL_ATTRIBUTES, Parts, draw_group, kept_vertex_buffers,
    models_layout_entries,
};
use crate::upload::Uploader;
use crate::{Hdr, Target, rock};

/// The Ultra entry's text with LF line ends (a Windows checkout may turn the
/// file's into CRLF).
fn ultra() -> &'static str {
    static LF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LF.get_or_init(|| {
        let built_in = include_str!("shaders/soldier_ultra.wgsl");
        crate::real::text("soldier_ultra.wgsl", built_in).replace("\r\n", "\n")
    })
}

/// Anisotropy of the Ultra detail sampler: close walls and arms are seen at a
/// slant, and 512 px detail blurs at the Standard sampler's 2.
const ANISOTROPY: u16 = 8;

/// WGSL functions for the pack's class table (`ud_depth` and the like): a
/// switch on the class number, not constant arrays, which Metal does not take
/// as program-wide constants.
fn class_table(params: &[ClassParams]) -> String {
    let mut out = String::new();
    let mut each = |name: &str, value: &dyn Fn(&ClassParams) -> f32, default: &str| {
        out.push_str(&format!(
            "fn {name}(cls: u32) -> f32 {{\n    switch cls {{\n"
        ));
        for (k, p) in params.iter().enumerate() {
            out.push_str(&format!(
                "        case {}u: {{ return {:?}; }}\n",
                k + 1,
                value(p)
            ));
        }
        out.push_str(&format!(
            "        default: {{ return {default}; }}\n    }}\n}}\n"
        ));
    };
    each("ud_depth", &|p| p.depth, "0.0");
    each("ud_rows", &|p| p.rows, "0.0");
    each("ud_phase", &|p| p.phase, "0.0");
    each("ud_jitter", &|p| p.jitter, "0.0");
    each("ud_var", &|p| p.vary, "0.0");
    each("ud_normal", &|p| p.normal, "1.0");
    each("ud_unit_tiles", &|p| p.unit_tiles, "0.0");
    // The least a unit's class repeats across its atlas: the shader's footprint
    // fade with it is the widest one, made before the class map is read.
    let least = params
        .iter()
        .map(|p| p.unit_tiles)
        .filter(|&t| t > 0.0)
        .fold(f32::INFINITY, f32::min);
    let least = if least.is_finite() { least } else { 1.0 };
    out.push_str(&format!("const UD_UNIT_MIN_TILES: f32 = {least:?};\n"));
    out
}

/// The module's source: the High and Ultra text of the world shader (with its
/// constants; the entry reads `kernel`, which only that text has), the
/// pack's class table, then the Ultra entry.
pub(crate) fn shader_source(params: &[ClassParams]) -> Result<String, String> {
    if params.len() != CLASSES {
        return Err(format!("{} class parameters, not {CLASSES}", params.len()));
    }
    let text = format!(
        "{}\n{}{}",
        rock::world_source_ultra()?,
        class_table(params),
        ultra()
    );
    Ok(rock::at_tier(&text, crate::Tier::Ultra))
}

/// The Ultra detail's textures, the group layout and the textured pipeline.
pub(crate) struct UltraSoldiers {
    pub pipeline: wgpu::RenderPipeline,
    /// The same from kept meshes.
    pub kept: wgpu::RenderPipeline,
    pub layout: wgpu::BindGroupLayout,
    detail: wgpu::TextureView,
    units: wgpu::TextureView,
    sampler: wgpu::Sampler,
    pub bytes: u64,
}

impl UltraSoldiers {
    /// Upload `detail` and build the pipeline, when the GPU takes BC7 and
    /// enough array layers; otherwise an error (Ultra then draws the Standard
    /// detail).
    pub fn new(
        up: &mut Uploader<'_>,
        detail: &Detail<'_>,
        world_layout: &wgpu::BindGroupLayout,
        hdr: Hdr,
    ) -> Result<UltraSoldiers, String> {
        let device = up.device;
        if !device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        {
            return Err("the GPU does not read BC7".into());
        }
        let layers = detail.layers();
        let maps = detail.unit_maps().max(1);
        let limit = device.limits().max_texture_array_layers as usize;
        if layers > limit || maps > limit {
            return Err("too few texture array layers".into());
        }
        if detail.layers_per_class != 2 {
            return Err(format!(
                "{} layers a class, the shader reads 2",
                detail.layers_per_class
            ));
        }
        let (side, mips) = (detail.side, detail.mips());
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ultra surface detail"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: layers as u32,
            },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bc7RgbaUnorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        upload_bc7_layers(up, &texture, detail.textures, side, mips);
        let view = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        // The class maps: a layer a soldier material, nearest-read by the
        // shader; one empty layer where the pack has none.
        let unit_side = if detail.unit_maps() == 0 {
            1
        } else {
            detail.unit_side
        };
        let units = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ultra unit class maps"),
            size: wgpu::Extent3d {
                width: unit_side,
                height: unit_side,
                depth_or_array_layers: maps as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let per_map = (unit_side * unit_side) as usize;
        for layer in 0..maps {
            let bytes: &[u8] = if detail.unit_maps() == 0 {
                &[0]
            } else {
                &detail.unit_classes[layer * per_map..(layer + 1) * per_map]
            };
            up.texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &units,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(unit_side),
                    rows_per_image: Some(unit_side),
                },
                wgpu::Extent3d {
                    width: unit_side,
                    height: unit_side,
                    depth_or_array_layers: 1,
                },
            );
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ultra surface detail"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        let source = shader_source(detail.params)?;
        // A shader or pipeline a backend refuses would otherwise only reach
        // the uncaptured-error handler and leave the textured models undrawn:
        // with the scope it is an `Err`, and Ultra keeps the Standard detail.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut entries = models_layout_entries().to_vec();
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 17,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Uint,
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("soldier models, Ultra"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("soldiers, Ultra"),
            bind_group_layouts: &[Some(world_layout), Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world.wgsl, Ultra soldier detail"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let target = Target::Color(hdr, "fs_soldier_textured_ultra");
        let (targets, fs) = target.color();
        let make = |label, vs, buffers: &[_]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(target.depth_state()),
                multisample: target.multisample(),
                fragment: fs.map(|fs| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make(
            "textured soldiers, Ultra",
            "vs_soldier_textured",
            &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<gc_assets::model::ModelVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &MODEL_ATTRIBUTES,
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: crate::soldiers::INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &INSTANCE_ATTRIBUTES,
                }),
            ],
        );
        let kept = make(
            "kept textured soldiers, Ultra",
            "vs_still_textured",
            &kept_vertex_buffers(),
        );
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(format!("the Ultra soldier shader or pipeline failed: {e}"));
        }
        let bytes = size_of_val(detail.textures) as u64 + (per_map * maps) as u64;
        Ok(UltraSoldiers {
            pipeline,
            kept,
            layout,
            detail: view(&texture),
            units: view(&units),
            sampler,
            bytes,
        })
    }

    /// The world pass's group for these models: theirs, this detail, and the
    /// class maps.
    pub fn bind_group(&self, device: &wgpu::Device, m: &Parts<'_>) -> wgpu::BindGroup {
        draw_group(
            device,
            &self.layout,
            m,
            &self.detail,
            &self.sampler,
            Some(&self.units),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Vec<ClassParams> {
        (0..CLASSES)
            .map(|k| ClassParams {
                depth: 0.01 * (k + 1) as f32,
                rows: if k == 1 { 32.0 } else { 0.0 },
                jitter: if k == 1 { 1.0 / 21.0 } else { 0.0 },
                vary: 0.2,
                normal: 1.0,
                unit_tiles: 12.0,
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn the_class_table_has_a_case_for_every_class() {
        let t = class_table(&params());
        assert_eq!(t.matches("case 15u:").count(), 7);
        assert_eq!(t.matches("case 1u:").count(), 7);
        assert!(t.contains("fn ud_unit_tiles("));
        // The unit gate is the least of the classes' unit repeats.
        let least = params()
            .iter()
            .map(|p| p.unit_tiles)
            .filter(|&t| t > 0.0)
            .fold(f32::INFINITY, f32::min);
        assert!(t.contains(&format!("const UD_UNIT_MIN_TILES: f32 = {least:?};")));
    }

    #[test]
    fn the_ultra_text_has_lf_line_ends_whatever_the_checkout() {
        assert!(!ultra().contains('\r'));
    }

    #[test]
    fn the_standard_world_shader_knows_nothing_of_the_ultra_soldier() {
        for high in [false, true] {
            assert!(!rock::world_source_for(high).contains("fs_soldier_textured_ultra"));
        }
        assert!(!include_str!("shaders/world.wgsl").contains("unit_classes"));
    }

    #[test]
    fn the_ultra_soldier_shader_validates_with_its_entry_points() {
        let source = shader_source(&params()).expect("builds");
        let module = naga::front::wgsl::parse_str(&source).expect("parses");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("validates");
        for entry in ["fs_soldier_textured_ultra", "vs_soldier_textured"] {
            assert!(
                module.entry_points.iter().any(|e| e.name == entry),
                "no {entry}"
            );
        }
    }
}
