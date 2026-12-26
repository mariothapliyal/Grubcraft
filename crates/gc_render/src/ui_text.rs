//! The UI pass: menus and the HUD as one instanced draw. Glyphs from
//! `gc_type`'s faces are rasterised the first time they are wanted, at the
//! size they will be on screen, into a one-byte atlas. Pictures come from
//! the two textures of [`crate::ui_pictures`].

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use gc_type::GlyphCode;

mod skin;

use crate::UiQuad;
use crate::ui_pictures::{PORTRAIT_SIDE, Pictures};
use skin::Skin;

/// The atlas's side in texels to start with, and the most it grows to when
/// one frame's text does not fit.
const ATLAS: u32 = 1024;
const MAX_ATLAS: u32 = 4096;
/// Glyph pens are placed to this many parts of a screen pixel across.
const SUBPIXELS: i32 = 4;
const SOLID: u32 = u32::MAX;
/// The quad codes for the live picture, for the first of its parts and for
/// cell 0 of the portraits (`gc_ui::draw::LIVE_PICTURE`, `LIVE_PART` and
/// `PORTRAIT`), and how many parts the picture is cut into each way.
const LIVE: u32 = 0x001F_FFFF;
const LIVE_PART: u32 = 0x001F_FF00;
const PARTS: u32 = 4;
const PORTRAIT: u32 = 0x001F_0000;
/// What an instance draws, as `ui.wgsl` reads it.
const RECT: u32 = 0;
const GLYPH: u32 = 1;
const PICTURE_CELL: u32 = 2;
const LIVE_CELL: u32 = 3;
const PART_CELL: u32 = 4;

/// One instance as `ui.wgsl` reads it, in screen pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Instance {
    pos: [f32; 2],
    size: [f32; 2],
    uv: [u16; 2],
    glyph: u32,
    color: [u8; 4],
    /// For a look quad: its picture's size and corner in texels or its
    /// parameter, then screen pixels to a UI pixel in 64ths.
    more: [u16; 4],
}

/// One glyph's pixels, as one number: its [`GlyphCode`] with the pen's
/// quarter of a pixel in place of its eighth, then its screen pixels to the
/// em, in quarters.
fn key(code: GlyphCode, sub: u8, quarters: u16) -> u64 {
    let code = GlyphCode {
        eighth: sub,
        ..code
    };
    u64::from(code.pack()) | u64::from(quarters) << 32
}

/// Hashes the atlas's keys, a few thousand a frame. They are the game's own
/// numbers, so nobody can pick ones that collide.
#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u64(&mut self, v: u64) {
        let h = (self.0 ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = h ^ h >> 32;
    }
}

/// Where a glyph's pixels are, and where they go from its pen on the
/// baseline. A blank glyph has no width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Slot {
    at: [u16; 2],
    size: [u16; 2],
    offset: [i32; 2],
}

/// The top-left texel of cell `n` of a portrait atlas `columns` across.
fn cell_at(n: u32, columns: u32) -> [u16; 2] {
    let columns = columns.max(1);
    [n % columns, n / columns].map(|c| (c * PORTRAIT_SIDE).min(u32::from(u16::MAX)) as u16)
}

/// The atlas had no room.
#[derive(Debug)]
struct Full;

/// Glyphs packed in rows, left to right.
struct Atlas {
    side: u32,
    texels: Vec<u8>,
    slots: HashMap<u64, Slot, BuildHasherDefault<KeyHasher>>,
    x: u32,
    y: u32,
    row: u32,
    /// The rows written since the last upload: first and past the last.
    dirty: Option<(u32, u32)>,
    /// Cells across the portrait atlas.
    columns: u32,
    /// The skin's parts.
    parts: Vec<[u16; 5]>,
}

impl Atlas {
    fn new(side: u32) -> Atlas {
        Atlas {
            side,
            texels: vec![0; (side * side) as usize],
            slots: HashMap::default(),
            x: 0,
            y: 0,
            row: 0,
            dirty: None,
            columns: 1,
            parts: skin::parts(),
        }
    }

    /// Forget every glyph; new ones overwrite the old pixels.
    fn clear(&mut self) {
        self.slots.clear();
        (self.x, self.y, self.row) = (0, 0, 0);
    }

    /// The glyph of `code` at `quarters` of a pixel to the em, with its pen
    /// `sub` of [`SUBPIXELS`] past a whole pixel.
    fn slot(&mut self, code: GlyphCode, sub: u8, quarters: u16) -> Result<Slot, Full> {
        let key = key(code, sub, quarters);
        if let Some(&slot) = self.slots.get(&key) {
            return Ok(slot);
        }
        let px = f32::from(quarters) / 4.0;
        let shift = f32::from(sub) / SUBPIXELS as f32;
        let slot = match gc_type::rasterize(code.face, code.ch, px, shift) {
            Some(b) => self.place(&b)?,
            None => Slot::default(),
        };
        self.slots.insert(key, slot);
        Ok(slot)
    }

    fn place(&mut self, b: &gc_type::Bitmap) -> Result<Slot, Full> {
        if self.x + b.width > self.side {
            (self.x, self.y, self.row) = (0, self.y + self.row, 0);
        }
        if b.width > self.side || self.y + b.height > self.side {
            return Err(Full);
        }
        let (side, width) = (self.side as usize, b.width as usize);
        for (row, pixels) in b.coverage.chunks_exact(width).enumerate() {
            let start = (self.y as usize + row) * side + self.x as usize;
            self.texels[start..start + width].copy_from_slice(pixels);
        }
        let slot = Slot {
            at: [self.x as u16, self.y as u16],
            size: [b.width as u16, b.height as u16],
            offset: [b.left, b.top],
        };
        let (from, to) = self.dirty.unwrap_or((self.y, self.y));
        self.dirty = Some((from.min(self.y), to.max(self.y + b.height)));
        self.x += b.width;
        self.row = self.row.max(b.height);
        Ok(slot)
    }

    /// One quad as an instance at `scale` screen pixels to a UI pixel.
    /// `None` for one with nothing to draw.
    fn instance(&mut self, q: &UiQuad, scale: f32) -> Result<Option<Instance>, Full> {
        // Nothing here is negative, so a cast rounds down.
        let round = |v: f32| (v + 0.5) as i32;
        let pos = q.pos.map(f32::from);
        let picture = q.glyph == LIVE || (PORTRAIT..LIVE).contains(&q.glyph);
        let look = skin::look(q.glyph, &self.parts);
        if q.glyph == SOLID || picture || look.is_some() {
            // Edges on whole pixels, and at least one across: a thin line
            // must not fall between two of them below 100%.
            let from = pos.map(|v| round(v * scale));
            let to = [0, 1].map(|i| round((pos[i] + f32::from(q.size[i])) * scale));
            if let Some((kind, at, [a, b, c])) = look {
                return Ok(Some(Instance {
                    pos: from.map(|v| v as f32),
                    size: [0, 1].map(|i| (to[i] - from[i]).max(1) as f32),
                    uv: at,
                    glyph: kind,
                    color: q.color,
                    more: [a, b, c, round(scale * 64.0) as u16],
                }));
            }
            return Ok(Some(Instance {
                pos: from.map(|v| v as f32),
                size: [0, 1].map(|i| (to[i] - from[i]).max(1) as f32),
                uv: match q.glyph {
                    SOLID | LIVE => [0; 2],
                    LIVE_PART.. => {
                        let part = q.glyph - LIVE_PART;
                        [part % PARTS, part / PARTS].map(|c| c as u16)
                    }
                    _ => cell_at(q.glyph - PORTRAIT, self.columns),
                },
                glyph: match q.glyph {
                    SOLID => RECT,
                    LIVE => LIVE_CELL,
                    LIVE_PART.. => PART_CELL,
                    _ => PICTURE_CELL,
                },
                color: q.color,
                more: [0; 4],
            }));
        }
        let Some(code) = GlyphCode::unpack(q.glyph) else {
            return Ok(None);
        };
        // The pen goes to a quarter of a screen pixel across and a whole one
        // down, so strokes stay sharp at any UI scale.
        let pen = pos[0] + f32::from(code.eighth) * gc_type::STEP;
        let pen = round(pen * scale * SUBPIXELS as f32);
        let baseline = round((pos[1] + gc_type::baseline(code.face, code.size)) * scale);
        let quarters = round(f32::from(code.size) * scale * 4.0).clamp(1, 4096) as u16;
        let slot = self.slot(code, pen.rem_euclid(SUBPIXELS) as u8, quarters)?;
        Ok((slot.size[0] > 0).then(|| Instance {
            pos: [
                (pen.div_euclid(SUBPIXELS) + slot.offset[0]) as f32,
                (baseline + slot.offset[1]) as f32,
            ],
            size: slot.size.map(f32::from),
            uv: slot.at,
            glyph: GLYPH,
            color: q.color,
            more: [0; 4],
        }))
    }

    /// The instances for a frame's quads. A full atlas is cleared and filled
    /// again with what this frame needs, and grown if even that is too much.
    fn build(&mut self, quads: &[UiQuad], scale: f32, out: &mut Vec<Instance>) {
        let mut cleared = false;
        loop {
            out.clear();
            let mut full = false;
            for q in quads {
                match self.instance(q, scale) {
                    Ok(Some(i)) => out.push(i),
                    Ok(None) => {}
                    Err(Full) => full = true,
                }
                if full && (!cleared || self.side < MAX_ATLAS) {
                    break;
                }
            }
            if !full {
                return;
            }
            if !cleared {
                self.clear();
                cleared = true;
            } else if self.side < MAX_ATLAS {
                let columns = self.columns;
                *self = Atlas::new(self.side * 2);
                self.columns = columns;
            } else {
                // At the largest size, draw what fitted.
                return;
            }
        }
    }
}

/// The GPU side of the UI pass.
pub(crate) struct UiPass {
    pub(crate) pipeline: wgpu::RenderPipeline,
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) globals: wgpu::Buffer,
    pub(crate) instances: wgpu::Buffer,
    pub(crate) count: u32,
    layout: wgpu::BindGroupLayout,
    texture: wgpu::Texture,
    atlas: Atlas,
    scratch: Vec<Instance>,
    pictures: Pictures,
    skin: Skin,
}

fn atlas_texture(device: &wgpu::Device, side: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ui glyphs"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    texture: &wgpu::Texture,
    pictures: &Pictures,
    skin: &Skin,
) -> wgpu::BindGroup {
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let portraits = (pictures.portraits).create_view(&wgpu::TextureViewDescriptor::default());
    let [frames, icons, grain] = [&skin.skin, &skin.icons, &skin.grain]
        .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ui"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&portraits),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&pictures.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&frames),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&icons),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&grain),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Sampler(&skin.sampler),
            },
        ],
    })
}

impl UiPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        capacity: usize,
    ) -> UiPass {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui quads"),
            size: (capacity * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let picture = |binding, filterable| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let filtering = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(16),
                    },
                    count: None,
                },
                picture(1, false),
                picture(2, true),
                filtering(3),
                picture(4, true),
                picture(5, true),
                picture(6, true),
                filtering(7),
            ],
        });
        let texture = atlas_texture(device, ATLAS);
        let pictures = Pictures::new(device);
        let skin = Skin::blank(device);
        let bind_group = bind(device, &layout, &globals, &texture, &pictures, &skin);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui"),
            bind_group_layouts: &[Some(&layout), Some(&pictures.live_layout)],
            immediate_size: 0,
        });
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("ui.wgsl"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ui.wgsl").into()),
            },
        );
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_quad"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Uint16x2, 3 => Uint32, 4 => Unorm8x4,
                        5 => Uint16x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull_mode: None,
                ..Default::default()
            },
            // Drawn over the finished frame, in the screen pass.
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_quad"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        UiPass {
            pipeline,
            bind_group,
            globals,
            instances,
            count: 0,
            layout,
            texture,
            atlas: Atlas::new(ATLAS),
            scratch: Vec::new(),
            pictures,
            skin,
        }
    }

    fn rebind(&mut self, device: &wgpu::Device) {
        self.bind_group = bind(
            device,
            &self.layout,
            &self.globals,
            &self.texture,
            &self.pictures,
            &self.skin,
        );
    }

    pub(crate) fn gpu_bytes(&self) -> u64 {
        u64::from(self.texture.width()) * u64::from(self.texture.height())
            + self.pictures.gpu_bytes()
            + self.skin.gpu_bytes()
            + self.globals.size()
            + self.instances.size()
    }

    /// The live picture's bind group, the pass's second.
    pub(crate) fn live_group(&self) -> &wgpu::BindGroup {
        &self.pictures.live_group
    }

    pub(crate) fn set_live(&mut self, queue: &wgpu::Queue, id: u64, rgba: &[u8]) {
        self.pictures.set_live(queue, id, rgba);
    }

    pub(crate) fn set_portraits(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        rgba: &[u8],
    ) {
        self.pictures.set_portraits(device, queue, size, rgba);
        self.atlas.columns = size.0 / PORTRAIT_SIDE;
        self.rebind(device);
    }

    /// Take a frame's quads, to be drawn at `scale` screen pixels to a UI
    /// pixel: rasterise what is new and upload it all.
    pub(crate) fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        quads: &[UiQuad],
        scale: f32,
    ) {
        if !self.skin.loaded && !quads.is_empty() {
            self.skin = Skin::new(device, queue);
            self.rebind(device);
        }
        self.atlas.build(quads, scale, &mut self.scratch);
        self.count = self.scratch.len() as u32;
        if self.count > 0 {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.scratch));
        }
        let side = self.atlas.side;
        if side != self.texture.width() {
            self.texture = atlas_texture(device, side);
            self.rebind(device);
            self.atlas.dirty = Some((0, side));
        }
        let Some((from, to)) = self.atlas.dirty.take() else {
            return;
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: from,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &self.atlas.texels[(from * side) as usize..(to * side) as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side),
                rows_per_image: Some(to - from),
            },
            wgpu::Extent3d {
                width: side,
                height: to - from,
                depth_or_array_layers: 1,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_type::Face;

    fn glyph(ch: char, x: u16) -> UiQuad {
        UiQuad {
            pos: [x, 10],
            size: [7, 16],
            glyph: GlyphCode {
                face: Face::Body,
                size: 15,
                ch,
                eighth: 0,
            }
            .pack(),
            color: [255; 4],
        }
    }

    #[test]
    fn the_same_glyph_twice_is_one_entry() {
        let mut atlas = Atlas::new(256);
        let mut out = Vec::new();
        atlas.build(&[glyph('a', 0), glyph('a', 20)], 1.0, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(atlas.slots.len(), 1);
        assert_eq!(out[0].uv, out[1].uv);
        assert!((out[1].pos[0] - out[0].pos[0] - 20.0).abs() < 1e-3);
        // Another screen size is another entry, with more pixels.
        let small = out[0].size;
        atlas.build(&[glyph('a', 0)], 2.0, &mut out);
        assert_eq!(atlas.slots.len(), 2);
        assert!(out[0].size[1] > small[1]);
    }

    #[test]
    fn glyphs_land_on_whole_pixels_at_any_scale() {
        let mut atlas = Atlas::new(512);
        let mut out = Vec::new();
        let quads: Vec<UiQuad> = ('a'..='j').zip(0..).map(|(c, i)| glyph(c, i * 7)).collect();
        for scale in [0.75, 0.9, 1.0, 1.15, 1.25, 1.5, 2.0] {
            atlas.build(&quads, scale, &mut out);
            assert_eq!(out.len(), quads.len());
            for i in &out {
                assert!(i.pos.iter().all(|v| v.fract().abs() < 1e-3), "{scale}");
            }
        }
    }

    #[test]
    fn a_full_atlas_is_cleared_and_filled_again() {
        // Room for a handful of glyphs only.
        let mut atlas = Atlas::new(32);
        let mut out = Vec::new();
        for (i, c) in ('A'..='Z').enumerate() {
            atlas.build(&[glyph(c, 0)], 1.0, &mut out);
            assert_eq!(out.len(), 1, "{c}");
            assert!(atlas.slots.len() <= i + 1);
        }
        assert!(atlas.slots.len() < 26, "it has been cleared on the way");
        assert_eq!(atlas.side, 32, "one glyph never needs a larger atlas");
        // A frame that needs more than it holds makes it grow.
        let many: Vec<UiQuad> = ('A'..='Z').map(|c| glyph(c, 0)).collect();
        atlas.build(&many, 1.0, &mut out);
        assert_eq!(out.len(), 26);
        assert!(atlas.side > 32);
    }

    #[test]
    fn rectangles_are_scaled_and_blanks_left_out() {
        let mut atlas = Atlas::new(64);
        let mut out = Vec::new();
        let rect = UiQuad {
            pos: [4, 8],
            size: [10, 20],
            glyph: SOLID,
            color: [1; 4],
        };
        atlas.build(&[rect, glyph('\u{a0}', 0)], 1.5, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].pos, [6.0, 12.0]);
        assert_eq!(out[0].size, [15.0, 30.0]);
    }

    #[test]
    fn pictures_take_their_cell_and_stay_inside_the_atlas() {
        let mut atlas = Atlas::new(64);
        atlas.columns = 10;
        let mut out = Vec::new();
        let quad = |glyph| UiQuad {
            pos: [10, 10],
            size: [40, 40],
            glyph,
            color: [255; 4],
        };
        atlas.build(
            &[
                quad(LIVE),
                quad(PORTRAIT),
                quad(PORTRAIT + 23),
                quad(LIVE_PART + 6),
            ],
            2.0,
            &mut out,
        );
        let kinds: Vec<u32> = out.iter().map(|i| i.glyph).collect();
        assert_eq!(kinds, [LIVE_CELL, PICTURE_CELL, PICTURE_CELL, PART_CELL]);
        assert_eq!(out[3].uv, [2, 1], "the third of the second row");
        assert_eq!(out[1].size, [80.0, 80.0], "scaled like the rest");
        assert_eq!(out[1].uv, [0, 0]);
        assert_eq!(out[2].uv, [3 * 96, 2 * 96]);
        assert!(atlas.slots.is_empty(), "no glyph was made for them");
    }

    #[test]
    fn thin_lines_show_at_every_place_and_scale() {
        let mut atlas = Atlas::new(64);
        let mut out = Vec::new();
        for scale in [0.75, 0.9, 1.0, 1.15, 1.25, 1.5, 2.0] {
            for x in 0..40 {
                // A line, and what stands against its right edge.
                let line = |x, w| UiQuad {
                    pos: [x, 3],
                    size: [w, 9],
                    glyph: SOLID,
                    color: [1; 4],
                };
                atlas.build(&[line(x, 2), line(x + 2, 7)], scale, &mut out);
                assert!(out[0].size[0] >= 1.0 && out[0].pos[0].fract() == 0.0);
                assert_eq!(out[0].pos[0] + out[0].size[0], out[1].pos[0], "{scale} {x}");
                atlas.build(&[line(x, 1)], scale, &mut out);
                assert!(out[0].size[0] >= 1.0, "{scale} {x}");
            }
        }
    }
}
