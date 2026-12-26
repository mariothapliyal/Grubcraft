//! The Ultra ground on the GPU: the biome roster of `assets/terrain-ultra.pak`
//! (13 kits of two BC7 layers, 1,024 px) and the rock and bark kits of
//! `assets/scenery-ultra.pak` (7 more, stage 3, layers 13 to 19) as two texture arrays, an
//! anisotropic sampler, and the terrain pipelines built from a copy of the
//! world shader whose `ground_material` is the Ultra one. All of it is made
//! only when the Graphics preset is Ultra (and the GPU reads BC7), so
//! Battery, Balanced and High keep their memory, their load time and their
//! shader as they were. See docs/31-surface-detail.md, "Ultra textures,
//! stage 1", and `shaders/world_ultra.wgsl`.

use std::thread::JoinHandle;
use std::time::Instant;

use gc_assets::detail::blocks_per_layer;
use gc_assets::ground::{EXTRA_LAYERS, Ground, GroundArray, GroundMaterial, LAYERS, MIPS, SIDE};
use gc_assets::model::Block;
use gc_platform::logln;

use crate::detail::upload_bc7_layers_from;
use crate::upload::Uploader;
use crate::{CHUNK_INSTANCE_BYTES, Hdr, Target, Tier, make_pipeline, rock};

/// The Ultra shader's text with LF line ends. A Windows checkout may turn the
/// file's line ends into CRLF, and the section markers and splice anchors
/// span lines, so everything matches on LF text.
fn ultra() -> &'static str {
    static LF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LF.get_or_init(|| {
        crate::real::text("world_ultra.wgsl", include_str!("shaders/world_ultra.wgsl"))
            .replace("\r\n", "\n")
    })
}

/// Anisotropy of the Ultra ground sampler: first-person views graze the
/// ground at 5 to 10 degrees, which needs a ratio of 6 to 11.
const ANISOTROPY: u16 = 16;

/// A piece of `ground_material` the Ultra shader replaces, from the line
/// that starts it up to (not including) the line that follows it.
struct Splice {
    /// The section of world_ultra.wgsl that takes its place.
    section: &'static str,
    from: &'static str,
    to: &'static str,
}

/// The pieces, in the order they occur in world.wgsl. Each text must occur
/// once (a test checks), so a change to world.wgsl that moves one fails there.
const SPLICES: [Splice; 7] = [
    Splice {
        section: "declare",
        from: "    var nd = n;\n    var wet = 0.0;\n",
        to: "    if rock < 1.0 {\n        let grassy",
    },
    Splice {
        section: "detail",
        from: "        let grassy = grass_in * (1.0 - dry_in) * (1.0 - fringe * 0.7);\n",
        to: "    }\n\n    // Marks on the ground (and none on rock)",
    },
    Splice {
        section: "mud",
        from: "            let mud = habitat_ground(GROUND_MUD, xz, pixel);\n",
        to: "        }\n        let worn = smoothstep(0.25, 0.75, scar.b + ragged) * keep;",
    },
    Splice {
        section: "worn",
        from: "        albedo = mix(albedo, trod * grit, worn * 0.85);\n",
        to: "        albedo = mix(albedo, srgb_to_linear(vec3<f32>(0.27, 0.17, 0.1)) * grit, felled);\n",
    },
    Splice {
        section: "snow",
        from: "        albedo = mix(albedo, SNOW_ALBEDO, cover * 0.92);\n",
        to: "        land_rough = mix(land_rough, 1.0, cover);\n",
    },
    // The terrain rock: the kit chosen by land and altitude, its colour,
    // what collects in its crevices and on its ledges, and the rain.
    Splice {
        section: "rock",
        from: "        let r = rock_surface(world, n, dpx, dpy);\n",
        to: "        m.albedo = mix(albedo, rc, rock);\n",
    },
    Splice {
        section: "rockm",
        from: "        m.rough = mix(1.0, max(r.rough, 0.75), rock);\n",
        to: "        m.ao = mix(1.0, cavity * tall, rock);\n",
    },
];

/// The text of a section of world_ultra.wgsl: from the line after
/// `// ==== name` to the next such line.
fn section(name: &str) -> &'static str {
    let marker = format!("// ==== {name}\n");
    let ultra = ultra();
    let start = ultra
        .find(&marker)
        .unwrap_or_else(|| panic!("world_ultra.wgsl has no section {name}"))
        + marker.len();
    let end = ultra[start..]
        .find("// ==== ")
        .map_or(ultra.len(), |at| start + at);
    &ultra[start..end]
}

/// The Ultra ground's functions (the rock kits among them), for the Ultra
/// scenery shader, whose stones are the same kits.
pub(crate) fn functions() -> &'static str {
    section("functions")
}

/// `world` with each splice's piece replaced by its section; `None` for the
/// one that cannot be found exactly once, in order.
fn splice(world: &str) -> Result<String, String> {
    // A Windows checkout may turn the shader's line ends into CRLF, and the
    // anchors below span lines, so match on LF text.
    let world = &world.replace("\r\n", "\n");
    let mut out = String::with_capacity(world.len() + ultra().len());
    let mut at = 0;
    for s in &SPLICES {
        let rest = &world[at..];
        let count = world.matches(s.from).count();
        if count != 1 {
            return Err(format!(
                "world.wgsl has {count} of the text the {} splice starts at",
                s.section
            ));
        }
        let from = rest
            .find(s.from)
            .ok_or_else(|| format!("the {} splice is out of order", s.section))?;
        let to = rest[from..]
            .find(s.to)
            .ok_or_else(|| format!("the {} splice never ends", s.section))?;
        out.push_str(&rest[..from]);
        out.push_str(section(s.section));
        at += from + to;
    }
    out.push_str(&world[at..]);
    Ok(out)
}

/// WGSL functions for the pack's material table (`gm_mean` and the like):
/// each looks its layer up in a constant array, the last entry being what a
/// layer past the end has. (As switches over the layer they were a branch of
/// thirty-odd ways, some twenty times a pixel.)
pub(crate) fn material_table(materials: &[GroundMaterial]) -> String {
    let mut out = String::new();
    let mut each =
        |name: &str, ty: &str, value: &dyn Fn(&GroundMaterial) -> String, default: &str| {
            let (table, last) = (name.to_ascii_uppercase(), materials.len());
            out.push_str(&format!("const {table} = array<{ty}, {}>(\n", last + 1));
            for m in materials {
                out.push_str(&format!("    {},\n", value(m)));
            }
            out.push_str(&format!(
            "    {default},\n);\nfn {name}(i: u32) -> {ty} {{ return {table}[min(i, {last}u)]; }}\n"
        ));
        };
    each(
        "gm_mean",
        "vec3<f32>",
        &|m| {
            format!(
                "vec3<f32>({:?}, {:?}, {:?})",
                m.mean[0], m.mean[1], m.mean[2]
            )
        },
        "vec3<f32>(0.2)",
    );
    each("gm_chroma", "f32", &|m| format!("{:?}", m.chroma), "0.5");
    each("gm_own", "f32", &|m| format!("{:?}", m.own), "0.0");
    each("gm_tile", "f32", &|m| format!("{:?}", m.tile), "4.0");
    each("gm_normal", "f32", &|m| format!("{:?}", m.normal), "1.0");
    each("gm_k", "f32", &|m| format!("{:?}", m.height_k), "0.5");
    out
}

/// The world shader as `tier` draws the Ultra ground: the Standard source with the Ultra ground in
/// it and the pack's material table written in front.
pub(crate) fn world_source(materials: &[GroundMaterial], tier: Tier) -> Result<String, String> {
    let head = rock::world_head();
    let body = crate::shadow_ultra::apply(&rock::world_body(true))?;
    let whole = format!(
        "{head}{}{}{}{}",
        material_table(materials),
        splice(&body)?,
        section("functions"),
        if crate::real::on() {
            crate::grass::source()
        } else {
            String::new()
        },
    );
    Ok(rock::at_tier(
        &crate::faction_ground::hook(whole, materials)?,
        tier,
    ))
}

/// The arrays and sampler of the Ultra ground, and the pipelines of the tier
/// that is drawn.
pub(crate) struct UltraGround {
    pub color: wgpu::TextureView,
    pub normal: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub bytes: u64,
    materials: Vec<GroundMaterial>,
    pub now: GroundLooks,
    /// The last other tier's, kept because the frame-time governor goes back
    /// and forth and a compile in mid-match is a hitch.
    spare: Option<GroundLooks>,
    /// A tier's, being made beside the game ([`UltraGround::make_ready`]).
    coming: Option<(Tier, JoinHandle<Result<GroundLooks, String>>)>,
}

/// The pipelines that draw with the Ultra ground's arrays. Their shaders have
/// the tier written in, so they draw at no other.
pub(crate) struct GroundLooks {
    tier: Tier,
    pub terrain: wgpu::RenderPipeline,
    /// The ground a pixel once, where that is on (ground_once.rs).
    pub once: Option<wgpu::RenderPipeline>,
    /// The scenery's, with the Ultra bark (see scenery_ultra.rs).
    pub scenery: wgpu::RenderPipeline,
    /// The blades of grass, with the realistic look.
    pub grass: Option<crate::grass::Grass>,
    /// The kept ground's two pipelines, where it is on.
    pub kept: Option<(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
}

/// Pipeline layouts the Ultra pipelines are made with: the world's, and
/// with the kept ground's two images where that is on.
pub(crate) struct Layouts {
    pub world: wgpu::PipelineLayout,
    pub keep: Option<wgpu::PipelineLayout>,
    pub kept: Option<wgpu::PipelineLayout>,
    /// With `GroundOnce`'s, where that is on.
    pub once: Option<wgpu::PipelineLayout>,
}

impl UltraGround {
    /// Upload the ground, the scenery's kits and the factions' ground, and
    /// build the pipelines, when the GPU takes BC7 and enough array layers;
    /// otherwise none (Ultra then draws the Standard ground). The textures'
    /// sides are `halved` times.
    pub fn new(
        up: &mut Uploader<'_>,
        (ground, extra, factions): (&Ground<'_>, &Ground<'_>, Option<&Ground<'_>>),
        layouts: &Layouts,
        hdr: Hdr,
        tier: Tier,
        halved: u8,
    ) -> Result<UltraGround, String> {
        let device = up.device;
        if !device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        {
            return Err("the GPU does not read BC7".into());
        }
        // The factions' ground goes behind the other kits.
        let factions = factions.filter(|_| crate::faction_ground::on());
        let layers = LAYERS + EXTRA_LAYERS + factions.map_or(0, |f| f.materials.len());
        if layers > device.limits().max_texture_array_layers as usize {
            return Err("too few texture array layers".into());
        }
        let (side, mips) = (SIDE >> halved, MIPS - u32::from(halved));
        // Each layer is its mips, the largest first: the ones left out go.
        let whole = blocks_per_layer(SIDE);
        let skip = whole - blocks_per_layer(side);
        let put = |up: &mut Uploader<'_>, texture: &_, blocks: &[Block], first: u32| {
            for (n, layer) in blocks.chunks_exact(whole).enumerate() {
                upload_bc7_layers_from(up, texture, &layer[skip..], side, mips, first + n as u32);
            }
        };
        let mut array = |which: GroundArray, format, label: &str| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: layers as u32,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            put(up, &texture, ground.array(which), 0);
            put(up, &texture, extra.array(which), LAYERS as u32);
            if let Some(f) = factions {
                let first = crate::faction_ground::FIRST as u32;
                put(up, &texture, f.array(which), first);
            }
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let color = array(
            GroundArray::Albedo,
            wgpu::TextureFormat::Bc7RgbaUnormSrgb,
            "ultra ground albedo and height",
        );
        let normal = array(
            GroundArray::Normal,
            wgpu::TextureFormat::Bc7RgbaUnorm,
            "ultra ground normal, roughness and occlusion",
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ultra ground"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        let materials: Vec<GroundMaterial> = ground
            .materials
            .iter()
            .chain(extra.materials)
            .chain(factions.map_or(&[][..], |f| f.materials))
            .copied()
            .collect();
        let now = GroundLooks::new(device, &materials, layouts, hdr, tier)?;
        // Per layer with every mip: 4/3 of a byte a texel (BC7 is one), two arrays.
        let bytes = (size_of_val(ground.textures)
            + size_of_val(extra.textures)
            + factions.map_or(0, |f| size_of_val(f.textures))) as u64
            >> (2 * halved);
        Ok(UltraGround {
            color,
            normal,
            sampler,
            bytes,
            materials,
            now,
            spare: None,
            coming: None,
        })
    }

    /// The tier the pipelines in use draw at.
    pub fn draws_at(&self) -> Tier {
        self.now.tier
    }

    /// Whether the pipelines of `tier` are made, or being made.
    pub fn ready_for(&self, tier: Tier) -> bool {
        self.now.tier == tier
            || self.spare.as_ref().is_some_and(|s| s.tier == tier)
            || self.coming.as_ref().is_some_and(|c| c.0 == tier)
    }

    /// Make `tier`'s pipelines on a thread of their own, for `draw_at` to
    /// take when the governor first goes there: in a frame of a match the
    /// compile is a hitch.
    pub fn make_ready(&mut self, device: &wgpu::Device, layouts: Layouts, hdr: Hdr, tier: Tier) {
        if self.ready_for(tier) {
            return;
        }
        let (device, materials) = (device.clone(), self.materials.clone());
        let made = std::thread::Builder::new()
            .name("ground looks".into())
            .spawn(move || {
                let start = Instant::now();
                let looks = GroundLooks::new(&device, &materials, &layouts, hdr, tier);
                logln!(
                    "grubcraft: the ground's {tier:?} look made ready in {:.0} ms, beside the game",
                    start.elapsed().as_secs_f32() * 1000.0
                );
                looks
            });
        // (Without a thread it is made when it is wanted.)
        self.coming = made.ok().map(|thread| (tier, thread));
    }

    /// Draw at `tier` from here on: with the pipelines made for it before, or
    /// made now.
    pub fn draw_at(
        &mut self,
        device: &wgpu::Device,
        layouts: &Layouts,
        hdr: Hdr,
        tier: Tier,
    ) -> Result<(), String> {
        if self.now.tier == tier {
            return Ok(());
        }
        let next = match self.spare.take() {
            Some(s) if s.tier == tier => s,
            _ => match self.coming.take_if(|c| c.0 == tier) {
                Some((_, thread)) => thread.join().map_err(|_| "its thread died")??,
                None => GroundLooks::new(device, &self.materials, layouts, hdr, tier)?,
            },
        };
        self.spare = Some(std::mem::replace(&mut self.now, next));
        Ok(())
    }
}

impl GroundLooks {
    fn new(
        device: &wgpu::Device,
        materials: &[GroundMaterial],
        layouts: &Layouts,
        hdr: Hdr,
        tier: Tier,
    ) -> Result<GroundLooks, String> {
        let source = world_source(materials, tier)?;
        let scenery_source = crate::scenery_ultra::shader_source(materials, tier)?;
        // A shader or pipeline a backend refuses (its own code generation can
        // fail where naga's validation passed) would otherwise only reach the
        // uncaptured-error handler and leave the terrain undrawn: with the
        // scope it is an `Err`, and Ultra falls back to the Standard ground.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("world.wgsl, Ultra ground"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            },
        );
        let pipeline = |layout: &wgpu::PipelineLayout, fs: &str| {
            make_pipeline(
                device,
                layout,
                &shader,
                "terrain ultra",
                "vs_terrain",
                Target::Color(hdr, fs),
                wgpu::VertexBufferLayout {
                    array_stride: CHUNK_INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x2, 1 => Uint32],
                },
            )
        };
        let terrain = pipeline(&layouts.world, "fs_terrain");
        let once = (layouts.once.as_ref())
            .map(|once| crate::ground_once::shade(device, once, &shader, hdr));
        let grass = crate::real::on()
            .then(|| crate::grass::Grass::new(device, &layouts.world, &shader, hdr));
        let kept = layouts
            .keep
            .as_ref()
            .zip(layouts.kept.as_ref())
            .map(|(keep, kept)| {
                (
                    pipeline(keep, "fs_terrain_keep"),
                    pipeline(kept, "fs_terrain_kept"),
                )
            });
        let scenery_shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("scenery.wgsl, Ultra bark"),
                source: wgpu::ShaderSource::Wgsl(scenery_source.into()),
            },
        );
        let scenery = crate::scenery::color_pipeline(
            device,
            &layouts.world,
            &scenery_shader,
            "scenery ultra",
            hdr,
        );
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(format!(
                "the Ultra ground's shader or pipelines failed: {e}"
            ));
        }
        Ok(GroundLooks {
            tier,
            terrain,
            once,
            scenery,
            grass,
            kept,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_assets::Pack;

    /// The materials of the committed packs: the ground's thirteen, then the
    /// scenery pack's seven (the Ultra shader's table has all twenty).
    fn pack_materials() -> Vec<GroundMaterial> {
        let pack = Pack::parse(gc_art::terrain_ultra()).expect("the pack parses");
        let mut all = Ground::from_pack(&pack)
            .expect("the pack is a ground pack")
            .materials
            .to_vec();
        let extra = Pack::parse(gc_art::scenery_ultra()).expect("the scenery pack parses");
        all.extend_from_slice(
            Ground::extra_from_pack(&extra)
                .expect("the pack is a scenery pack")
                .materials,
        );
        all
    }

    /// The six land colours the shader's `UL_*` constants list, bytes, in
    /// `Land::ALL`'s order (meadow, forest, fen, highland, waste, valley).
    fn shader_land_colours() -> Vec<[u8; 3]> {
        let body = functions();
        ["MEADOW", "FOREST", "FEN", "HIGHLAND", "WASTE", "VALLEY"]
            .map(|name| {
                let line = body
                    .lines()
                    .find(|l| l.starts_with(&format!("const UL_{name}:")))
                    .unwrap_or_else(|| panic!("UL_{name}"));
                let n: Vec<u8> = line
                    .split("vec3<f32>(")
                    .nth(1)
                    .unwrap()
                    .split(')')
                    .next()
                    .unwrap()
                    .split(',')
                    .map(|v| v.trim().parse::<f32>().unwrap() as u8)
                    .collect();
                [n[0], n[1], n[2]]
            })
            .to_vec()
    }

    /// `ur_land_of` as the shader has it: the pair of lands whose line the
    /// tint lies nearest to, and how far along it (group 0 meadow and valley,
    /// 1 forest and fen, 2 highland, 3 waste).
    fn land_groups(t: [f32; 3], colours: &[[u8; 3]]) -> [f32; 4] {
        let c = |i: usize| colours[i].map(|v| f32::from(v) / 255.0);
        let group = |i: usize| match i {
            0 | 5 => 0,
            1 | 2 => 1,
            3 => 2,
            _ => 3,
        };
        let (mut best, mut pick) = (1e9_f32, (0, 0, 0.0_f32));
        for i in 0..5 {
            for j in i + 1..6 {
                let (a, b) = (c(i), c(j));
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
                let s =
                    (dot([t[0] - a[0], t[1] - a[1], t[2] - a[2]], d) / dot(d, d)).clamp(0.0, 1.0);
                let e = [
                    t[0] - a[0] - d[0] * s,
                    t[1] - a[1] - d[1] * s,
                    t[2] - a[2] - d[2] * s,
                ];
                let res = dot(e, e);
                if res < best - 1e-5 {
                    best = res;
                    pick = (i, j, s);
                }
            }
        }
        let mut out = [0.0; 4];
        out[group(pick.0)] += 1.0 - pick.2;
        out[group(pick.1)] += pick.2;
        out
    }

    /// The rock's land reading is held to the lands' own colours: the table in
    /// the shader is `Land::colour`, a pure land reads as itself, and every
    /// blend between two lands (as the tint's bilinear filter makes them, in
    /// bytes) gives its weight (all but a few percent near an end, where the
    /// bytes' rounding lets another line fit) to those two lands and no third:
    /// the waste's border with the meadow is no highland.
    #[test]
    fn the_rock_reads_the_lands_from_their_colours_and_a_border_as_its_two_lands() {
        use gc_map::def::Land;
        let colours = shader_land_colours();
        // The 15 lines of the shader are every pair of the six lands.
        assert_eq!(
            functions().matches("b = ur_fit(b, t, UL_").count(),
            15,
            "a line for every pair of lands"
        );
        let lands: Vec<[u8; 3]> = Land::ALL.iter().map(|l| l.colour()).collect();
        assert_eq!(
            colours, lands,
            "the shader's table is Land::colour, in Land::ALL's order"
        );
        let group = |l: usize| match l {
            0 | 5 => 0,
            1 | 2 => 1,
            3 => 2,
            _ => 3,
        };
        let bytes = |c: [u8; 3]| c.map(f32::from);
        for (i, a) in lands.iter().enumerate() {
            let w = land_groups(bytes(*a).map(|v| v / 255.0), &colours);
            assert!(
                w[group(i)] > 0.99,
                "{:?} reads as itself: {w:?}",
                Land::ALL[i]
            );
            for (j, b) in lands.iter().enumerate().skip(i + 1) {
                for k in 0..=32_u8 {
                    let s = f32::from(k) / 32.0;
                    let (ca, cb) = (bytes(*a), bytes(*b));
                    // Quantised to bytes, as the texture is.
                    let t = [0, 1, 2].map(|n| (ca[n] + (cb[n] - ca[n]) * s).round() / 255.0);
                    let w = land_groups(t, &colours);
                    let ends = if group(i) == group(j) {
                        w[group(i)]
                    } else {
                        w[group(i)] + w[group(j)]
                    };
                    assert!(
                        ends > 0.9,
                        "{:?} to {:?} at {s}: a third land has weight: {w:?}",
                        Land::ALL[i],
                        Land::ALL[j]
                    );
                    if group(i) != group(j) {
                        assert!(
                            (w[group(j)] - s).abs() < 0.1,
                            "{:?} to {:?} at {s}: reads {:?}",
                            Land::ALL[i],
                            Land::ALL[j],
                            w
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_splices_each_find_their_text_once_and_in_order() {
        let source = splice(&rock::world_body(true)).expect("every splice applies");
        // The Ultra pieces are in, the Standard ones they replace are out.
        assert!(source.contains("ug_slot(li.x"));
        assert!(source.contains("rock_surface_ultra(UR_KIT0 + k0, world"));
        assert!(source.contains("ur_land(xz)"));
        assert!(!source.contains("soil * 0.9, smoothstep(0.82, 0.95, n.y)"));
        assert!(!source.contains("let r = rock_surface(world"));
        assert!(!source.contains("trod * grit"));
        assert!(!source.contains("mix(albedo, SNOW_ALBEDO, cover * 0.92)"));
    }

    #[test]
    fn the_splices_apply_to_a_crlf_checkout_too() {
        // Windows checkouts may turn the shader's line ends into CRLF.
        let crlf = rock::world_body(true).replace('\n', "\r\n");
        let source = splice(&crlf).expect("every splice applies");
        assert!(source.contains("ug_slot(li.x"));
    }

    #[test]
    fn the_ultra_text_has_lf_line_ends_whatever_the_checkout() {
        assert!(!ultra().contains('\r'));
        assert!(section("declare").ends_with('\n'));
    }

    #[test]
    fn the_standard_source_knows_nothing_of_ultra() {
        let standard = rock::world_source_for(false);
        assert!(!standard.contains("ug_"));
        assert!(!standard.contains("gm_mean"));
        assert!(!standard.contains("ROCK_LAYER"));
        assert!(!standard.contains("ur_amp"));
    }

    /// The relief (stage 2) is one lane of the globals, `ext.z`, which is
    /// the dev switch: its two entries (the ground's zone and the rock's)
    /// read it, and the amplitude table has a case for each of the 13 layers.
    #[test]
    fn the_relief_runs_only_when_the_switch_lane_says() {
        let text = ultra();
        assert!(text.matches("g.ext.z").count() >= 2);
        let table = text
            .split("fn ur_amp")
            .nth(1)
            .and_then(|t| t.split("\n}\n").next())
            .expect("the amplitude table");
        for layer in 0..12 {
            assert!(table.contains(&format!("case {layer}:")), "layer {layer}");
        }
        assert!(table.contains("default:"), "the rock is the default");
    }

    /// The relief's eye-height window keeps a hero's eye (the ride's is 2.5
    /// tiles over the ground) inside it and the strategy camera at its
    /// closest zoom (14 tiles out at 30 degrees: 7 up, `camera.rs`) outside,
    /// so the commander's view pays nothing at any resolution.
    #[test]
    fn the_eye_window_has_a_hero_in_and_the_strategy_camera_out() {
        let line = ultra()
            .lines()
            .find(|l| l.starts_with("const UR_EYE"))
            .expect("the eye window");
        let nums: Vec<f32> = line
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .filter(|t| t.contains('.') && t.len() > 1)
            .map(|t| t.parse().expect("a number"))
            .collect();
        assert_eq!(nums.len(), 2, "{line}");
        let (full, gone) = (nums[0], nums[1]);
        assert!(full >= 2.5, "a hero's eye is fully inside");
        assert!(gone <= 7.0, "the strategy camera's closest zoom is outside");
    }

    #[test]
    fn the_ultra_source_validates_and_has_every_entry_point() {
        for tier in [Tier::Standard, Tier::High, Tier::Ultra] {
            let source = world_source(&pack_materials(), tier).expect("builds");
            assert!(!source.contains("g.quality.x"), "the tier is written in");
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            for name in [
                "vs_terrain",
                "fs_terrain",
                "fs_terrain_once",
                "fs_terrain_keep",
                "fs_terrain_kept",
            ] {
                assert!(
                    module.entry_points.iter().any(|e| e.name == name),
                    "{name} is an entry point"
                );
            }
        }
    }

    #[test]
    fn the_material_table_has_an_entry_per_layer() {
        let materials = pack_materials();
        assert_eq!(materials.len(), LAYERS + EXTRA_LAYERS);
        let table = material_table(&materials);
        let tiles = table.split("const GM_TILE").nth(1).expect("the table");
        let tiles = tiles.split(");").next().expect("its end");
        let entries: Vec<f32> = (tiles.lines().skip(1))
            .filter_map(|l| l.trim().trim_end_matches(',').parse().ok())
            .collect();
        let theirs = materials.iter().map(|m| m.tile).chain([4.0]);
        assert!(entries.into_iter().eq(theirs));
    }

    /// The layer numbers the shader's priors and the marks use are the
    /// pack's, by name (world_ultra.wgsl, "functions").
    #[test]
    fn the_layers_are_the_ones_the_shader_names() {
        let names = [
            "grass",
            "soil",
            "meadow",
            "forest",
            "litter",
            "mud",
            "gravel",
            "highland",
            "moss",
            "sand",
            "snow",
            "path",
            "rock",
            "slate",
            "strata",
            "sandstone",
            "mossrock",
            "oak",
            "pine",
            "mossbark",
        ];
        let materials = pack_materials();
        for (k, name) in names.iter().enumerate() {
            assert_eq!(materials[k].name_str(), *name, "layer {k}");
        }
        assert_eq!(gc_assets::ground::ROCK, 12);
        // The rock kits the terrain shader picks from start at UR_KIT0.
        assert!(ultra().contains("const UR_KIT0: i32 = 13;"));
    }

    /// The habitat patterns that take their ground from a layer are
    /// patterns that exist, and each says which layer in the shader.
    #[test]
    fn the_habitat_layers_agree_with_the_ground_classes() {
        let classes: Vec<&str> = crate::GROUND_CLASSES.iter().map(|c| c.0).collect();
        for name in [
            "LITTER", "MUD", "DAMP", "GRAVEL", "MOSS", "BOG", "HEATHER", "STRAW", "FLOWERS",
        ] {
            assert!(classes.contains(&name), "{name} is a ground class");
            assert!(
                ultra().contains(&format!("GROUND_{name}")),
                "world_ultra.wgsl handles {name}"
            );
        }
    }
}
