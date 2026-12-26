//! The ground, each pixel of it worked out once.
//!
//! A graphics chip shades two pixels by two at a time, for every triangle
//! that touches them, and at the usual zoom the ground's triangles are a
//! handful of pixels wide: drawn as triangles, its costly shader runs about
//! 1.7 times for each pixel that shows, and twice further out. So the
//! triangles only say how far off the ground is and how it leans, drawn before
//! the world; in the world's pass one triangle over the whole screen writes that
//! distance wherever nothing stands before it, marking the pixels in the
//! stencil, and another works the ground out at the marked ones
//! (`fs_terrain_once` in world.wgsl), from the two: the same ground at
//! the same places, and the same picture.
//!
//! Chunks with a ditch cut in them (`ground_cut`) are drawn as triangles, as
//! is all of the ground where the kept ground or multisampling is on, or the
//! chip has no stencil beside 32 bits of depth. `GC_GROUND_ONCE=0` turns it
//! off, to compare.

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec3, Mat4, Vec3};

use crate::{DEPTH_FORMAT, Hdr};

/// The world's depth with the stencil the marks go in.
pub(crate) const STENCILED: wgpu::TextureFormat = wgpu::TextureFormat::Depth32FloatStencil8;
/// How the ground leans, for `fs_terrain_under`.
const LEAN: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// What the ground's triangles are drawn into.
pub(crate) const UNDER: Hdr = Hdr {
    format: LEAN,
    samples: 1,
    depth: DEPTH_FORMAT,
};
pub(crate) const FEATURE: wgpu::Features = wgpu::Features::DEPTH32FLOAT_STENCIL8;

/// The mark's value in the stencil.
pub(crate) const MARK: u32 = 1;

pub(crate) fn wanted(device: &wgpu::Device) -> bool {
    device.features().contains(FEATURE)
        && std::env::var("GC_GROUND_ONCE").map_or(true, |v| v != "0")
}

/// `Rays` in world.wgsl: how to get from a pixel and its depth to the place.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Rays {
    /// From the eye to one tile ahead at the picture's top left corner, and
    /// how that changes a pixel to the right and a pixel down.
    corner: [f32; 4],
    right: [f32; 4],
    down: [f32; 4],
    /// A depth of `z` is `depth[0] / (1 - z + depth[1])` tiles ahead.
    depth: [f32; 4],
}

impl Rays {
    /// For a picture of `size` seen through `view_proj` from `eye`.
    fn new(view_proj: Mat4, eye: Vec3, (width, height): (u32, u32)) -> Rays {
        let row = |i: usize| view_proj.row(i).as_dvec4();
        let [x, y, z, w] = [0, 1, 2, 3].map(row);
        // The clip place of `eye + v` is x·v, y·v and w·v (all three are
        // nothing at the eye itself), so `v` for an x and y of the picture is
        // this times (x, y, 1), a tile ahead.
        let back = DMat3::from_cols(x.truncate(), y.truncate(), w.truncate())
            .transpose()
            .inverse();
        let (wide, high) = (f64::from(width), f64::from(height));
        let right = back * DVec3::new(2.0 / wide, 0.0, 0.0);
        let down = back * DVec3::new(0.0, -2.0 / high, 0.0);
        let corner = back * DVec3::new(-1.0, 1.0, 1.0);
        // z = far + near / w.
        let far = z.truncate().dot(w.truncate()) / w.truncate().length_squared();
        let near = z.dot(eye.as_dvec3().extend(1.0));
        let vector = |v: DVec3| v.as_vec3().extend(0.0).to_array();
        Rays {
            corner: vector(corner),
            right: vector(right),
            down: vector(down),
            depth: [-near as f32, (far - 1.0) as f32, 0.0, 0.0],
        }
    }
}

pub(crate) struct GroundOnce {
    layout: wgpu::BindGroupLayout,
    /// What `fs_terrain_once` is drawn with: the world's group, then this
    /// one's.
    pub shade_layout: wgpu::PipelineLayout,
    rays: wgpu::Buffer,
    images: Option<Images>,
    /// Draws the ground's triangles into the images.
    pub under: wgpu::RenderPipeline,
    mark: wgpu::RenderPipeline,
    /// The renderer's own text's.
    pub shade: wgpu::RenderPipeline,
}

struct Images {
    depth: wgpu::TextureView,
    lean: wgpu::TextureView,
    group: wgpu::BindGroup,
    size: (u32, u32),
}

impl GroundOnce {
    pub fn new(
        device: &wgpu::Device,
        world: &wgpu::BindGroupLayout,
        text: &wgpu::ShaderModule,
        under: wgpu::RenderPipeline,
        hdr: Hdr,
    ) -> GroundOnce {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ground once"),
            entries: &[
                entry(
                    4,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    5,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    6,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let shade_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ground once"),
            bind_group_layouts: &[Some(world), Some(&layout)],
            immediate_size: 0,
        });
        let mark = whole_screen(
            device,
            &shade_layout,
            text,
            "ground's marks",
            "fs_terrain_mark",
            hdr,
            wgpu::ColorWrites::empty(),
            wgpu::DepthStencilState {
                format: hdr.depth,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: stencil(
                    wgpu::CompareFunction::Always,
                    wgpu::StencilOperation::Replace,
                ),
                bias: Default::default(),
            },
        );
        GroundOnce {
            shade: shade(device, &shade_layout, text, hdr),
            layout,
            shade_layout,
            rays: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ground once"),
                size: size_of::<Rays>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            images: None,
            under,
            mark,
        }
    }

    /// Make the images for a world drawn `size`.
    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        let image = |label, format| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let depth = image("ground's depth", DEPTH_FORMAT);
        let lean = image("ground's lean", LEAN);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground once"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&depth),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.rays.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&lean),
                },
            ],
        });
        self.images = Some(Images {
            depth,
            lean,
            group,
            size,
        });
    }

    pub fn bytes(&self) -> u64 {
        (self.images.as_ref()).map_or(0, |i| u64::from(i.size.0) * u64::from(i.size.1) * 8)
    }

    /// The frame is seen through `view_proj` from `eye`.
    pub fn look(&self, queue: &wgpu::Queue, view_proj: Mat4, eye: Vec3) {
        if let Some(i) = &self.images {
            let rays = Rays::new(view_proj, eye, i.size);
            queue.write_buffer(&self.rays, 0, bytemuck::bytes_of(&rays));
        }
    }

    /// The pass the ground's triangles are drawn in, by `under`, before the
    /// world.
    pub fn under_pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> Option<wgpu::RenderPass<'e>> {
        let i = self.images.as_ref()?;
        Some(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ground's depth"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &i.lean,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &i.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        }))
    }

    /// The ground in the world's pass, over what stands on it, by `shade`.
    /// Leaves the world's own group bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, shade: &wgpu::RenderPipeline) -> u32 {
        let Some(i) = &self.images else {
            return 0;
        };
        pass.set_bind_group(1, &i.group, &[]);
        pass.set_stencil_reference(MARK);
        for pipeline in [&self.mark, shade] {
            pass.set_pipeline(pipeline);
            pass.draw(0..3, 0..1);
        }
        2
    }
}

fn stencil(compare: wgpu::CompareFunction, pass_op: wgpu::StencilOperation) -> wgpu::StencilState {
    let face = wgpu::StencilFaceState {
        compare,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op,
    };
    wgpu::StencilState {
        front: face,
        back: face,
        read_mask: !0,
        write_mask: !0,
    }
}

/// The pipeline that works the ground out where it is marked, from a world
/// shader's `text`.
pub(crate) fn shade(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    text: &wgpu::ShaderModule,
    hdr: Hdr,
) -> wgpu::RenderPipeline {
    whole_screen(
        device,
        layout,
        text,
        "ground once",
        "fs_terrain_once",
        hdr,
        wgpu::ColorWrites::ALL,
        wgpu::DepthStencilState {
            format: hdr.depth,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: stencil(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Keep),
            bias: Default::default(),
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn whole_screen(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    text: &wgpu::ShaderModule,
    label: &str,
    fs: &str,
    hdr: Hdr,
    write_mask: wgpu::ColorWrites,
    depth_stencil: wgpu::DepthStencilState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: text,
            entry_point: Some("vs_terrain_once"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: Some(depth_stencil),
        multisample: hdr.multisample(),
        fragment: Some(wgpu::FragmentState {
            module: text,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: hdr.format,
                blend: None,
                write_mask,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec4, camera::rh::proj::directx::perspective, camera::rh::view::look_at_mat4};

    /// A pixel's depth leads back to the place that was drawn there.
    #[test]
    fn rays_lead_back_to_the_ground() {
        let eye = Vec3::new(140.0, 90.0, 310.0);
        let size = (1716, 1018);
        let jitter = Mat4::from_translation(Vec3::new(3e-4, -2e-4, 0.0));
        let view_proj = jitter
            * perspective(0.61, 1716.0 / 1018.0, 1.0, 630.0)
            * look_at_mat4(eye, Vec3::new(150.0, 3.0, 240.0), Vec3::Y);
        let r = Rays::new(view_proj, eye, size);
        for at in [
            [150.0, 3.0, 240.0],
            [120.0, 1.5, 200.0],
            [171.0, 0.0, 262.0],
        ] {
            let at = Vec3::from(at);
            let clip = view_proj * at.extend(1.0);
            let ndc = clip / clip.w;
            let px = (ndc.x * 0.5 + 0.5) * size.0 as f32;
            let py = (0.5 - ndc.y * 0.5) * size.1 as f32;
            let w = r.depth[0] / (1.0 - ndc.z + r.depth[1]);
            let v = |a: [f32; 4]| Vec4::from(a).truncate();
            let found = eye + (v(r.corner) + v(r.right) * px + v(r.down) * py) * w;
            assert!(found.distance(at) < 0.01, "{at} came back as {found}");
        }
    }
}
