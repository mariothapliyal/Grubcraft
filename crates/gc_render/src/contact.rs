//! The contact and canopy occlusion field (docs/31-surface-detail.md,
//! "Living ground"): where trees, rocks, bushes and buildings shut the sky
//! out of the ground and of the feet of what stands on it, as one R8 map of
//! 2 texels a tile over a square of `TILES` tiles round the camera. The game
//! lists the occluders near the camera (`Scenery::occluders`); one instanced
//! pass of soft discs and rounded boxes draws them, and only when the list
//! has changed (a tree felled, a building raised) or the camera has left the
//! middle of the square. The ground and the models read it in `shade` and
//! `shade_material` (world.wgsl) as a multiply on the ambient light alone,
//! capped at `CAP`, off in the standard tier.

use bytemuck::{Pod, Zeroable};

/// Tiles a side of the square the field covers.
pub const TILES: u32 = 256;
/// Texels a tile.
pub const TEXELS_PER_TILE: u32 = 2;
/// Texels a side.
pub const SIDE: u32 = TILES * TEXELS_PER_TILE;
/// The most occluders one fill takes (past it the nearest to the middle
/// would be better kept; the game orders them that way).
pub const MAX_OCCLUDERS: usize = 65536;
/// The most of the ambient light the field takes away (the shader's
/// `CONTACT_CAP`).
#[cfg(test)]
const CAP: f32 = 0.5;
/// How far from the square's middle the camera's focus may wander before the
/// square moves, in tiles, and the steps the square moves in. The square's
/// own edge fades over `EDGE` tiles (`contact_open` in world.wgsl), so ground
/// as far as `TILES / 2 - EDGE - SAFE` (64) from the focus holds the whole
/// field in any direction: past the strategy view's half-width at its
/// default zoom, and the fade beyond it is slow enough not to pop as the
/// square snaps.
const SAFE: f32 = 40.0;
/// The tiles the square's edge fades over (the shader's `CONTACT_EDGE`).
#[cfg(test)]
const EDGE: f32 = 24.0;
const SNAP: f32 = 16.0;
/// The frames a changed scenery waits before the field is filled again.
const REFILL_EVERY: u32 = 20;

/// One occluder: a shape on the ground, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Occluder {
    /// Centre on the map, in tiles.
    pub at: [f32; 2],
    /// Half extents, tiles: the quad is drawn this big and the shape falls
    /// to nothing at its edge.
    pub half: [f32; 2],
    /// x: strength 0 to 1 (how much of the sky it shuts out at its
    /// strongest), y: how round (1 a disc, small a box), z: how soft its
    /// edge is (1 fades from the middle, 0 is hard), w spare.
    pub params: [f32; 4],
}

impl Occluder {
    /// A soft disc: a tree's crown, a bush, a rock.
    pub fn disc(at: [f32; 2], radius: f32, strength: f32, soft: f32) -> Occluder {
        Occluder {
            at,
            half: [radius, radius],
            params: [strength, 1.0, soft, 0.0],
        }
    }

    /// A rounded box: a building's footprint (`x`, `z` its north-west
    /// corner, `w` by `d` tiles) and `margin` tiles round it.
    pub fn footprint(x: f32, z: f32, w: f32, d: f32, margin: f32, strength: f32) -> Occluder {
        Occluder {
            at: [x + w * 0.5, z + d * 0.5],
            half: [w * 0.5 + margin, d * 0.5 + margin],
            params: [strength, 0.45, 1.0, 0.0],
        }
    }
}

/// How much of the sky a shape shuts out at `p`, in its quad's own space (-1
/// to 1 across): `splat` in contact.wgsl. A rounded box whose corner radius
/// is `params.y` of the half extent (1 a disc), at full strength inside and
/// falling to nothing at its edge over `params.z` of that radius.
#[cfg(test)]
pub fn splat(p: [f32; 2], params: [f32; 4]) -> f32 {
    let rr = params[1].clamp(0.02, 1.0);
    let q = [p[0].abs() - (1.0 - rr), p[1].abs() - (1.0 - rr)];
    let outside = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt();
    let d = outside + q[0].max(q[1]).min(0.0);
    let w = params[2].max(0.02) * rr;
    let t = ((d - (rr - w)) / w).clamp(0.0, 1.0);
    params[0] * (1.0 - t * t * (3.0 - 2.0 * t))
}

/// What the map holds where shapes `s` (each a `splat`) overlap: the sky left
/// open is the product of what each leaves.
#[cfg(test)]
pub fn open_sky(s: impl IntoIterator<Item = f32>) -> f32 {
    s.into_iter().fold(1.0, |open, s| open * (1.0 - s))
}

/// Where the square should be for a camera looking at `focus`, or `None`
/// while the current one (`origin`) still holds it well inside.
pub fn window_for(focus: [f32; 2], origin: Option<[f32; 2]>) -> Option<[f32; 2]> {
    let half = TILES as f32 * 0.5;
    if let Some(o) = origin {
        let inside = (0..2).all(|k| (focus[k] - (o[k] + half)).abs() <= SAFE);
        if inside {
            return None;
        }
    }
    Some([
        ((focus[0] - half) / SNAP).round() * SNAP,
        ((focus[1] - half) / SNAP).round() * SNAP,
    ])
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FieldUniform {
    origin: [f32; 2],
    span: f32,
    pad: f32,
}

pub(crate) struct Contact {
    pub view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    instances: wgpu::Buffer,
    count: u32,
    /// The square's corner, tiles, and what it was last filled from; `None`
    /// until a fill.
    pub origin: Option<[f32; 2]>,
    version: u64,
    /// Frames since the last fill (`wants` calls).
    waited: u32,
    /// Filled and not yet drawn.
    dirty: bool,
}

impl Contact {
    pub fn new(device: &wgpu::Device) -> Contact {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("contact field"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("contact field uniform"),
            size: size_of::<FieldUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("contact occluders"),
            size: (MAX_OCCLUDERS * size_of::<Occluder>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("contact field"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("contact field"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("contact.wgsl"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shaders/contact.wgsl").into()),
            },
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("contact field"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // The map holds the sky left open: each shape multiplies it.
        let multiply = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::Src,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("contact field"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_contact_field"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Occluder>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_contact_field"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::R8Unorm,
                    blend: Some(wgpu::BlendState {
                        color: multiply,
                        alpha: multiply,
                    }),
                    write_mask: wgpu::ColorWrites::RED,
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
        });
        Contact {
            view,
            pipeline,
            bind_group,
            uniform,
            instances,
            count: 0,
            origin: None,
            version: u64::MAX,
            waited: 0,
            dirty: false,
        }
    }

    /// Forget what the square holds (the map changed).
    pub fn invalidate(&mut self) {
        self.origin = None;
        self.version = u64::MAX;
        self.dirty = false;
    }

    /// The corner the square should be refilled for, if it should: it holds
    /// nothing yet, the scenery's `version` has moved, or `focus` is near
    /// its edge.
    ///
    /// A new `version` waits for `REFILL_EVERY` calls (frames) since the last
    /// fill, so a forest fire or a woodcutters' economy that moves it every
    /// tick costs one fill in twenty frames, not one every frame; the shade
    /// of a felled tree lingering a third of a second is not seen.
    pub fn wants(&mut self, focus: [f32; 2], version: u64) -> Option<[f32; 2]> {
        self.waited = self.waited.saturating_add(1);
        if self.origin.is_none() || (version != self.version && self.waited >= REFILL_EVERY) {
            return window_for(focus, None);
        }
        window_for(focus, self.origin)
    }

    /// Take the occluders of the square at `origin` (as many as fit).
    pub fn fill(&mut self, queue: &wgpu::Queue, origin: [f32; 2], version: u64, list: &[Occluder]) {
        let list = &list[..list.len().min(MAX_OCCLUDERS)];
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(list));
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&FieldUniform {
                origin,
                span: TILES as f32,
                pad: 0.0,
            }),
        );
        self.count = list.len() as u32;
        self.origin = Some(origin);
        self.version = version;
        self.waited = 0;
        self.dirty = true;
    }

    /// Draw the square again if it was refilled since the last time.
    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        timer: Option<&mut crate::timing::GpuTimer>,
    ) -> bool {
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        let timestamps = timer.and_then(|t| t.render_pass("contact"));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("contact field"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: timestamps,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if self.count > 0 {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..self.count);
        }
        true
    }

    /// GPU bytes the field's map and instances take.
    pub fn bytes(&self) -> u64 {
        u64::from(SIDE) * u64::from(SIDE) + (MAX_OCCLUDERS * size_of::<Occluder>()) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_is_full_in_the_middle_and_gone_at_its_edge() {
        let disc = Occluder::disc([0.0; 2], 2.0, 0.4, 1.0).params;
        assert!((splat([0.0, 0.0], disc) - 0.4).abs() < 1e-6);
        assert_eq!(splat([1.0, 0.0], disc), 0.0);
        assert_eq!(splat([0.8, 0.8], disc), 0.0, "past the circle");
        // It falls steadily out from the middle.
        let ring = |r: f32| splat([r, 0.0], disc);
        assert!(ring(0.2) > ring(0.5) && ring(0.5) > ring(0.8) && ring(0.8) > ring(0.99));
    }

    #[test]
    fn a_hard_disc_holds_its_strength_up_to_the_edge() {
        let hard = [0.3, 1.0, 0.02, 0.0];
        assert!((splat([0.9, 0.0], hard) - 0.3).abs() < 1e-6);
        assert_eq!(splat([1.0, 0.0], hard), 0.0);
    }

    #[test]
    fn a_footprint_is_a_box_with_rounded_corners() {
        let f = Occluder::footprint(10.0, 20.0, 4.0, 2.0, 1.0, 0.45);
        assert_eq!(f.at, [12.0, 21.0]);
        assert_eq!(f.half, [3.0, 2.0]);
        let flat = |p: [f32; 2]| splat(p, f.params);
        // The middle of the building and of each side are full or near it.
        assert!((flat([0.0, 0.0]) - 0.45).abs() < 1e-6);
        assert!(flat([0.5, 0.0]) > 0.449);
        // Its corner is rounded off: less than its sides.
        assert!(flat([0.9, 0.9]) < flat([0.9, 0.0]));
        assert_eq!(flat([1.0, 1.0]), 0.0);
    }

    #[test]
    fn overlapping_shapes_multiply_the_sky_that_is_left() {
        assert_eq!(open_sky([]), 1.0);
        assert!((open_sky([0.5]) - 0.5).abs() < 1e-6);
        assert!((open_sky([0.5, 0.5]) - 0.25).abs() < 1e-6);
        assert!((open_sky([0.3, 0.0, 0.2]) - 0.56).abs() < 1e-6);
    }

    #[test]
    fn the_square_follows_the_camera_in_steps_and_not_every_frame() {
        let first = window_for([100.0, 100.0], None).unwrap();
        assert_eq!(first, [-32.0, -32.0]);
        // Within the safe distance of the square's middle: no move.
        assert_eq!(window_for([100.0 + 30.0, 100.0 - 30.0], Some(first)), None);
        // Past it: a new one, on the grid of steps, centred on the camera.
        let next = window_for([100.0 + 50.0, 100.0], Some(first)).unwrap();
        assert_eq!(next[0] % 16.0, 0.0);
        assert!((next[0] + 128.0 - 150.0).abs() <= 8.0, "{next:?}");
    }

    #[test]
    fn the_whole_field_reaches_past_the_strategy_views_half_width() {
        // From the focus, in any direction, the field holds at full strength
        // for at least this far, however far the camera wandered.
        let whole = TILES as f32 * 0.5 - EDGE - SAFE;
        assert!(whole >= 64.0, "{whole}");
    }

    #[test]
    fn the_world_shader_reads_the_same_square_and_cap() {
        let world = include_str!("shaders/world.wgsl");
        assert!(world.contains(&format!("const CONTACT_TILES: f32 = {:.1};", TILES as f32)));
        assert!(world.contains(&format!("const CONTACT_CAP: f32 = {CAP:.1};")));
        assert!(world.contains(&format!("const CONTACT_EDGE: f32 = {EDGE:.1};")));
    }

    #[test]
    fn the_shader_agrees_with_the_function() {
        // The same smooth edge and the same rounded-box distance.
        let src = include_str!("shaders/contact.wgsl");
        for text in [
            "clamp(params.y, 0.02, 1.0)",
            "max(params.z, 0.02) * rr",
            "smoothstep(rr - w, rr, d)",
        ] {
            assert!(src.contains(text), "{text}");
        }
    }
}
