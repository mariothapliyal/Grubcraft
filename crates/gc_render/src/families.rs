//! The models a match shows and no others: each family of them (a building
//! with its pieces, a unit; `gc_assets::families`) is read from the art files
//! when something of it is first wanted, by threads of its own, and drawn
//! once it is on the GPU. A frame that has a figure of a family not there yet
//! waits for it, so nothing is ever left out; the game asks ahead
//! ([`crate::Renderer::want_models`]) so that no frame has to.
//!
//! All the models together are some 2.3 GB. Where four factions start close
//! together a match soon holds about 1.4 GB of them.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use gc_assets::detail::{blocks_per_layer, mips_of};
use gc_assets::material::{GLASS, HALF_GLOW, MaterialRecord};
use gc_assets::model::{BLOCK_SIDE, Block, LAYERS_PER_MATERIAL, LODS, ModelTables};
use gc_platform::logln;
use gc_platform::tagged_alloc::Tag;

use crate::soldiers::{Level, VERTEX_BYTES, level_vertices};

/// Where the models come from.
pub trait Families: Send + Sync {
    /// Each family's models, by their numbers among all there are.
    fn models(&self) -> &[Vec<usize>];
    /// What to call it in the log.
    fn name(&self, family: usize) -> &str;
    /// The number of the file it is in: those of one file are read quicker
    /// together.
    fn file(&self, family: usize) -> usize;
    /// Read `families`, all of one file: of each its models in the order
    /// [`Families::models`] has them, and the one material they wear, if any.
    fn load(&self, families: &[usize]) -> Vec<Result<ModelTables, String>>;
}

/// The most texels a side a family's maps are drawn with; bigger ones leave
/// their largest mips behind.
const MOST_SIDE: u32 = 2048;
/// Threads that read families ahead of when they are drawn.
const READERS: usize = 2;
/// The most families a thread reads together.
const TOGETHER: usize = 6;
/// How long to wait before each new try at a family that could not be read.
const AGAIN: [Duration; 2] = [Duration::from_millis(20), Duration::from_millis(200)];
/// How many families may wait, read, to be taken in: a frame takes one, and
/// each is held twice until then.
const WAITING: usize = 4;
/// The most bytes a frame copies to the GPU of what was read ahead (or one
/// mip, if that is bigger), so that no frame is longer for it. `GC_ART_FRAME`
/// (a dev knob) is another number of MB.
pub(crate) fn a_frame() -> u64 {
    static BYTES: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| {
        let set = std::env::var("GC_ART_FRAME").ok();
        set.and_then(|v| v.parse().ok()).unwrap_or(4u64).max(1) << 20
    })
}
/// Rows of texels copied from a buffer must be a multiple of this long.
const ROW: usize = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;

/// Whether maps like `r`'s can be drawn, or why not.
pub fn drawable(r: &MaterialRecord) -> Result<(), String> {
    // No pack has one yet; its half-size layer needs an array of its own.
    if r.flags & HALF_GLOW != 0 {
        return Err("a glow layer of half size is not drawn yet".into());
    }
    Ok(())
}

/// A family's maps, bound.
pub(crate) struct Maps {
    pub group: wgpu::BindGroup,
    pub bytes: u64,
}

/// A family's meshes: the vertices of each level of its models, as stored in
/// the pack, then the indices. The skinning pass reads the vertices, and the
/// world pass, for colour and texture coordinates. (Each family has a buffer
/// of its own. In one buffer for all of them, every time it grew the GPU made
/// a new one of hundreds of MB, clear, beside the old, and the frame waited.)
pub(crate) struct Shape {
    pub buffer: wgpu::Buffer,
    /// The bytes of vertices.
    vertices: u64,
    /// Where the indices start.
    indices: u64,
    /// The vertices for the skinning passes, with the part of a pass that is
    /// this family's (see [`Turns`]).
    pub group: wgpu::BindGroup,
}

impl Shape {
    /// The vertices from the level's first on, which its indices count from.
    pub fn level(&self, level: Level) -> wgpu::BufferSlice<'_> {
        (self.buffer).slice(u64::from(level.first) * VERTEX_BYTES..self.vertices)
    }

    /// All the family's indices.
    pub fn indices(&self) -> wgpu::BufferSlice<'_> {
        self.buffer.slice(self.indices..)
    }
}

/// The skinning passes run once for each family there is something of to
/// pose: which of the pass's threads those are (`turn` in world.wgsl), at a
/// dynamic offset each.
pub(crate) struct Turns {
    pub buffer: wgpu::Buffer,
    step: usize,
    bytes: Vec<u8>,
}

/// Bytes of one turn.
const TURN_BYTES: u64 = size_of::<[u32; 2]>() as u64;

impl Turns {
    /// For `most` of them a frame.
    pub fn new(device: &wgpu::Device, most: usize) -> Turns {
        let step = device.limits().min_uniform_buffer_offset_alignment.max(16) as usize;
        Turns {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("skinning turns"),
                size: (most.max(1) * step) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            step,
            bytes: Vec::new(),
        }
    }

    /// The frame's `turns`, the first and one past the last thread of each.
    pub fn write(&mut self, queue: &wgpu::Queue, turns: impl Iterator<Item = [u32; 2]>) {
        self.bytes.clear();
        for turn in turns {
            let at = self.bytes.len();
            self.bytes.extend_from_slice(bytemuck::bytes_of(&turn));
            self.bytes.resize(at + self.step, 0);
        }
        if !self.bytes.is_empty() {
            queue.write_buffer(&self.buffer, 0, &self.bytes);
        }
    }

    /// The offset of the frame's `n`th turn.
    pub fn at(&self, n: usize) -> u32 {
        (n * self.step) as u32
    }
}

/// The skinning passes' third group: a family's vertices, and its turn.
pub(crate) fn shape_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty, has_dynamic_offset| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset,
            min_binding_size: None,
        },
        count: None,
    };
    let vertices = wgpu::BufferBindingType::Storage { read_only: true };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("a family's vertices"),
        entries: &[
            entry(4, vertices, false),
            entry(5, wgpu::BufferBindingType::Uniform, true),
        ],
    })
}

/// One mip of one layer among the staged bytes.
struct MipCopy {
    at: u64,
    bytes: u64,
    row: u32,
    mip: u32,
    layer: u32,
    side: u32,
}

/// A family laid out for the GPU, its bytes in a buffer to copy from.
pub(crate) struct Ready {
    staged: wgpu::Buffer,
    /// Its meshes, whose bytes start at `from` there and are in place up to
    /// `done`.
    pub shape: Shape,
    from: u64,
    done: u64,
    texture: Option<wgpu::Texture>,
    /// The mips still to be copied to it, the last first.
    mips: Vec<MipCopy>,
    pub maps: Option<Maps>,
    /// Its models' levels, counted from its own first vertex and index.
    pub levels: Vec<[Level; LODS]>,
}

impl Ready {
    /// Whether all of it is copied.
    pub fn copied(&self) -> bool {
        self.mips.is_empty() && self.done == self.shape.buffer.size()
    }

    /// Copy it to where it is drawn from, a mip at a time and then the meshes
    /// in pieces, while there are bytes `left`, which this takes from.
    pub fn copy(&mut self, encoder: &mut wgpu::CommandEncoder, left: &mut u64) {
        self.copy_maps(encoder, left);
        let to = &self.shape.buffer;
        let rest = to.size() - self.done;
        let bytes = rest
            .min(*left)
            .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        if bytes > 0 && self.mips.is_empty() {
            encoder.copy_buffer_to_buffer(
                &self.staged,
                self.from + self.done,
                to,
                self.done,
                bytes,
            );
            self.done += bytes;
            *left = left.saturating_sub(bytes);
        }
    }

    fn copy_maps(&mut self, encoder: &mut wgpu::CommandEncoder, left: &mut u64) {
        let Some(texture) = &self.texture else { return };
        while *left > 0 {
            let Some(c) = self.mips.pop() else { return };
            *left = left.saturating_sub(c.bytes);
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.staged,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: c.at,
                        bytes_per_row: Some(c.row),
                        rows_per_image: None,
                    },
                },
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: c.mip,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: c.layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: c.side,
                    height: c.side,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

/// What it takes to make a [`Ready`], on any thread.
pub(crate) struct Maker {
    device: wgpu::Device,
    layout: wgpu::BindGroupLayout,
    /// Of a family's vertices, and the buffer of the turns beside them.
    shapes: wgpu::BindGroupLayout,
    turns: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// What `maps_are` of world.wgsl holds for a material without glass, and
    /// with.
    kinds: [wgpu::Buffer; 2],
    pub source: Arc<dyn Families>,
    /// Whether the GPU reads the maps (BC7); else the textured models are
    /// drawn in their vertex colours.
    pub textures: bool,
    /// How many times the maps' sides are halved.
    halved: u8,
}

/// The bindings of the textured pipelines' third group, a family's maps: the
/// sampler, the maps seen as sRGB (colour layers) and as linear (the normal
/// layer), and what kind they are.
pub(crate) fn maps_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let maps = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("model maps"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(1, maps),
            entry(2, maps),
            entry(
                3,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

impl Maker {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        turns: &Turns,
        source: Arc<dyn Families>,
        halved: u8,
    ) -> Maker {
        let kinds = [0u32, 1].map(|glass| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("model maps' kind"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&[glass, 0, 0, 0]));
            buffer
        });
        Maker {
            device: device.clone(),
            layout: layout.clone(),
            shapes: shape_layout(device),
            turns: turns.buffer.clone(),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("model maps"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..Default::default()
            }),
            kinds,
            source,
            textures: (device.features()).contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            halved,
        }
    }

    /// Read `families`, all of one file, and lay each out for `done`, as long
    /// as that says to go on. (A frame may wait for them, so something always
    /// comes of each.)
    fn make(&self, families: &[usize], mut done: impl FnMut(Made) -> bool) {
        let wrong = || "reading it went wrong".to_owned();
        let load = |families: &[usize]| {
            let load = || self.source.load(families);
            let read = catch_unwind(AssertUnwindSafe(load)).unwrap_or_default();
            (read.into_iter()).chain(std::iter::repeat_with(|| Err(wrong())))
        };
        for (&family, mut tables) in families.iter().zip(load(families)) {
            for wait in AGAIN {
                if tables.is_err() {
                    std::thread::sleep(wait);
                    tables = load(&[family]).next().unwrap_or_else(|| Err(wrong()));
                }
            }
            let lay = || self.lay_out(&tables?);
            let made = catch_unwind(AssertUnwindSafe(lay)).unwrap_or_else(|_| Err(wrong()));
            if !done((family, made)) {
                return;
            }
        }
    }

    /// Lay out a family.
    fn lay_out(&self, tables: &ModelTables) -> Result<Ready, String> {
        let m = tables.as_models().map_err(|e| e.to_string())?;
        let mut laid = level_vertices(&m);
        // Copies are of whole fours of bytes.
        laid.indices
            .resize(laid.indices.len().next_multiple_of(2), 0);
        let levels = laid.models.iter().flatten();
        if levels.clone().any(|l| l.len > u32::from(u16::MAX)) {
            return Err("a level has more vertices than its indices can name".into());
        }
        let mut stage = Stage::default();
        let vertices = stage.add(bytemuck::cast_slice(&laid.vertices));
        let indices = stage.add(bytemuck::cast_slice(&laid.indices));
        let worn = (m.materials() > 0 && self.textures).then(|| m.material(0));
        let (mut texture, mut mips, mut maps) = (None, Vec::new(), None);
        if let Some(r) = worn {
            let (made, group, bytes) = self.maps(&r)?;
            for layer in 0..DRAWN_LAYERS {
                self.stage_layer(
                    &mut stage,
                    &mut mips,
                    &r,
                    layer,
                    &m.textures[r.layer(layer)],
                );
            }
            mips.reverse();
            texture = Some(made);
            maps = Some(Maps { group, bytes });
        }
        Ok(Ready {
            staged: stage.finish(&self.device)?,
            shape: self.shape(
                size_of_val(&laid.vertices[..]) as u64,
                indices - vertices,
                size_of_val(&laid.indices[..]) as u64,
            )?,
            from: vertices,
            done: 0,
            texture,
            mips,
            maps,
            levels: laid.models,
        })
    }

    /// Room for meshes with `vertices` bytes of those, and `len` of indices
    /// from `indices` on.
    fn shape(&self, vertices: u64, indices: u64, len: u64) -> Result<Shape, String> {
        let (limits, size) = (self.device.limits(), indices + len);
        if vertices > limits.max_storage_buffer_binding_size || size > limits.max_buffer_size {
            return Err(format!("{} MB is more than this GPU binds", size >> 20));
        }
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model meshes"),
            // (A binding may not be empty.)
            size: size.max(VERTEX_BYTES),
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::INDEX
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let part = |binding, buffer, size| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size),
            }),
        };
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("a family's vertices"),
            layout: &self.shapes,
            entries: &[
                part(4, &buffer, vertices.max(VERTEX_BYTES)),
                part(5, &self.turns, TURN_BYTES),
            ],
        });
        Ok(Shape {
            buffer,
            vertices,
            indices,
            group,
        })
    }

    /// Texels a side of the maps `r`'s are drawn with.
    fn side(&self, r: &MaterialRecord) -> u32 {
        r.side.min(MOST_SIDE) >> self.halved
    }

    /// An empty texture for `r`'s maps, its group and its bytes.
    fn maps(&self, r: &MaterialRecord) -> Result<(wgpu::Texture, wgpu::BindGroup, u64), String> {
        drawable(r)?;
        let side = self.side(r);
        let format = wgpu::TextureFormat::Bc7RgbaUnorm;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("model maps"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: DRAWN_LAYERS as u32,
            },
            mip_level_count: mips_of(side),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[format.add_srgb_suffix()],
        });
        let view = |format| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(format),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let (srgb, linear) = (view(format.add_srgb_suffix()), view(format));
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let kind = &self.kinds[usize::from(r.flags & GLASS != 0)];
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("model maps"),
            layout: &self.layout,
            entries: &[
                entry(0, wgpu::BindingResource::Sampler(&self.sampler)),
                entry(1, wgpu::BindingResource::TextureView(&srgb)),
                entry(2, wgpu::BindingResource::TextureView(&linear)),
                entry(3, kind.as_entire_binding()),
            ],
        });
        let bytes = (blocks_per_layer(side) * DRAWN_LAYERS * size_of::<Block>()) as u64;
        Ok((texture, group, bytes))
    }

    /// Stage layer `layer` of `r`, whose blocks with all their mips are
    /// `blocks`.
    fn stage_layer<'a>(
        &self,
        stage: &mut Stage<'a>,
        mips: &mut Vec<MipCopy>,
        r: &MaterialRecord,
        layer: usize,
        blocks: &'a [Block],
    ) {
        let side = self.side(r);
        let mut rest = &blocks[blocks_per_layer(r.side) - blocks_per_layer(side)..];
        for mip in 0..mips_of(side) {
            let side = side >> mip;
            let across = (side / BLOCK_SIDE) as usize;
            let own;
            (own, rest) = rest.split_at(across * across);
            let row = across * size_of::<Block>();
            mips.push(MipCopy {
                at: stage.add_rows(bytemuck::cast_slice(own), row),
                bytes: size_of_val(own) as u64,
                row: row.next_multiple_of(ROW) as u32,
                mip,
                layer: layer as u32,
                side,
            });
        }
    }
}

/// The layers of a material the shaders read: the three every one has, and
/// not its glass, which none does yet.
const DRAWN_LAYERS: usize = LAYERS_PER_MATERIAL;

/// Bytes to go in one buffer, gathered before it is made so that its size is
/// known.
#[derive(Default)]
struct Stage<'a> {
    /// Where each part goes, its bytes, and how long its rows are.
    parts: Vec<(usize, &'a [u8], usize)>,
    size: usize,
}

impl<'a> Stage<'a> {
    fn add(&mut self, bytes: &'a [u8]) -> u64 {
        self.add_rows(bytes, bytes.len())
    }

    /// Add `bytes`, rows of `row` each of which starts at a multiple of
    /// [`ROW`]; where they start.
    fn add_rows(&mut self, bytes: &'a [u8], row: usize) -> u64 {
        let at = self.size.next_multiple_of(ROW);
        let rows = bytes.len().div_ceil(row.max(1));
        self.parts.push((at, bytes, row.max(1)));
        self.size = at + rows * row.next_multiple_of(ROW);
        at as u64
    }

    fn finish(self, device: &wgpu::Device) -> Result<wgpu::Buffer, String> {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("models on their way"),
            size: self.size.next_multiple_of(ROW).max(ROW) as u64,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        {
            let mut to = (buffer.get_mapped_range_mut(..)).map_err(|e| e.to_string())?;
            for (mut at, bytes, row) in self.parts {
                if row % ROW == 0 || bytes.len() <= row {
                    to.slice(at..at + bytes.len()).copy_from_slice(bytes);
                    continue;
                }
                for row in bytes.chunks(row) {
                    to.slice(at..at + row.len()).copy_from_slice(row);
                    at += row.len().next_multiple_of(ROW);
                }
            }
        }
        buffer.unmap();
        Ok(buffer)
    }
}

/// A family on the GPU.
pub(crate) struct Held {
    pub shape: Shape,
    pub maps: Option<Maps>,
}

/// Where a family is.
pub(crate) enum State {
    /// In its file alone.
    Away,
    /// Being read, or to be.
    Asked,
    Held(Held),
    /// It could not be read: nothing draws it in this match.
    Lost,
}

/// A family made, or why it could not be.
pub(crate) type Made = (usize, Result<Ready, String>);

/// What the readers are to read, first to last.
#[derive(Default)]
struct Queue {
    families: VecDeque<usize>,
    closed: bool,
}

impl Queue {
    /// Take the first, if `may` says so, and what else it says of the same
    /// file, to be read together.
    fn take(&mut self, source: &dyn Families, may: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut out = Vec::new();
        let Some(&first) = self.families.front().filter(|&&f| may(f)) else {
            return out;
        };
        self.families.retain(|&f| {
            let taken = out.len() < TOGETHER && may(f) && source.file(f) == source.file(first);
            if taken {
                out.push(f);
            }
            !taken
        });
        out
    }
}

#[derive(Default)]
struct Wanted {
    queue: Mutex<Queue>,
    more: Condvar,
}

impl Wanted {
    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The threads that read families, and what they have made.
pub(crate) struct Loader {
    maker: Arc<Maker>,
    wanted: Arc<Wanted>,
    made: Receiver<Made>,
    send: SyncSender<Made>,
    readers: Vec<JoinHandle<()>>,
}

impl Loader {
    pub fn new(maker: Maker) -> Loader {
        let (send, made) = sync_channel(WAITING);
        Loader {
            maker: Arc::new(maker),
            wanted: Arc::default(),
            made,
            send,
            readers: Vec::new(),
        }
    }

    pub fn source(&self) -> &dyn Families {
        &*self.maker.source
    }

    /// Have `families` read in turn.
    pub fn ask(&mut self, families: impl IntoIterator<Item = usize>) {
        self.wanted.lock().families.extend(families);
        self.wanted.more.notify_all();
        while self.readers.len() < READERS {
            let (maker, wanted) = (self.maker.clone(), self.wanted.clone());
            let send = self.send.clone();
            let read = move || {
                loop {
                    let mut queue = wanted.lock();
                    while queue.families.is_empty() && !queue.closed {
                        queue = (wanted.more.wait(queue)).unwrap_or_else(PoisonError::into_inner);
                    }
                    if queue.closed {
                        return;
                    }
                    let families = queue.take(&*maker.source, |_| true);
                    drop(queue);
                    // (With nobody to send to, the queue is closed too.)
                    maker.make(&families, |made| send.send(made).is_ok());
                }
            };
            match gc_platform::thread::spawn_named(Tag::Render, "art reader", read) {
                Ok(reader) => self.readers.push(reader),
                Err(e) => {
                    // (A frame that wants one reads it itself.)
                    logln!("grubcraft: no thread to read art ahead: {e}");
                    break;
                }
            }
        }
    }

    /// Take back what is still to be read but for what `keep` says. (What is
    /// being read already still comes.)
    pub fn forget(&mut self, keep: impl Fn(usize) -> bool) {
        self.wanted.lock().families.retain(|&f| keep(f));
    }

    /// The next one made since the last call, if there is any.
    pub fn next(&self) -> Option<Made> {
        self.made.try_recv().ok()
    }

    /// Read `families`, which were asked for, before anything else, helping
    /// the readers; all that was made meanwhile.
    pub fn now(&self, mut families: Vec<usize>) -> Vec<Made> {
        {
            let mut queue = self.wanted.lock();
            let own = |f: &usize| families.contains(f);
            let mut first: VecDeque<usize> = queue.families.iter().copied().filter(own).collect();
            queue.families.retain(|f| !own(f));
            first.append(&mut queue.families);
            queue.families = first;
        }
        let mut out = Vec::new();
        while !families.is_empty() {
            let mine = (self.wanted.lock()).take(self.source(), |f| families.contains(&f));
            let from = out.len();
            if mine.is_empty() {
                // The rest are being read.
                let Ok(made) = self.made.recv() else { break };
                out.push(made);
            } else {
                self.maker.make(&mine, |made| {
                    out.push(made);
                    true
                });
            }
            families.retain(|f| out[from..].iter().all(|(made, _)| made != f));
        }
        out
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.wanted.lock().closed = true;
        self.wanted.more.notify_all();
        // They use the GPU, so they are to be done before it goes: with
        // nobody to send to, each stops after the family it is at.
        self.made = sync_channel(0).1;
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Families that say only which file they are in.
    struct Files(Vec<usize>);

    impl Families for Files {
        fn models(&self) -> &[Vec<usize>] {
            &[]
        }
        fn name(&self, _: usize) -> &str {
            ""
        }
        fn file(&self, family: usize) -> usize {
            self.0[family]
        }
        fn load(&self, _: &[usize]) -> Vec<Result<ModelTables, String>> {
            Vec::new()
        }
    }

    fn queue(families: impl IntoIterator<Item = usize>) -> Queue {
        Queue {
            families: families.into_iter().collect(),
            closed: false,
        }
    }

    /// A reader takes the first family asked for, with others of its file,
    /// and leaves the rest in the order they were in.
    #[test]
    fn families_of_one_file_are_read_together() {
        let files = Files(vec![0, 1, 0, 1, 0]);
        let mut q = queue([2, 1, 0, 3, 4]);
        assert_eq!(q.take(&files, |_| true), [2, 0, 4]);
        assert_eq!(q.families, [1, 3]);
        // Nothing, where the first is not one it may.
        assert!(q.take(&files, |f| f == 3).is_empty());
        assert_eq!(q.take(&files, |f| f == 1), [1]);
        assert_eq!(q.take(&files, |_| true), [3]);
        assert!(q.take(&files, |_| true).is_empty());
    }

    #[test]
    fn no_more_are_read_together_than_may_be() {
        let files = Files(vec![0; TOGETHER + 1]);
        let mut q = queue(0..=TOGETHER);
        assert_eq!(q.take(&files, |_| true).len(), TOGETHER);
        assert_eq!(q.families, [TOGETHER]);
    }

    /// Rows start where a copy to a texture may read them from, short as they
    /// may be themselves.
    #[test]
    fn staged_rows_start_at_whole_steps() {
        let bytes = [0u8; 40];
        let mut stage = Stage::default();
        assert_eq!(stage.add(&bytes[..3]), 0);
        assert_eq!(stage.add_rows(&bytes, 16), ROW as u64);
        // Three rows, the last of them half one.
        assert_eq!(stage.size, 4 * ROW);
    }
}
