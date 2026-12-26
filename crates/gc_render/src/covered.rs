//! What opaque interface hides of the world (`Renderer::set_covered`): a few
//! rectangles, drawn first in the world pass at the nearest depth so that
//! nothing under them is shaded, and left out of the composite.

use glam::{Mat4, Vec4};

use crate::{DEPTH_FORMAT, Hdr};

/// The most rectangles taken; more are left uncovered.
pub(crate) const MAX_RECTS: usize = 8;

/// How much smaller than what it hides a rectangle is at each side that is
/// not the screen's own edge, as a share of the screen each way: the shake
/// moves the picture by up to 0.7% and zooms it by up to 1.4% about its
/// middle.
const MARGIN: f32 = 0.014;
/// And in pixels: the tilt-shift blur reads up to nine past what it draws
/// (`TILT_RADIUS` in post.wgsl), and smoothing one more.
const MARGIN_TEXELS: f32 = 10.0;

/// A run of whole pixels: left, top, right, bottom.
pub(crate) type Pixels = [u32; 4];

/// `rects` (left, top, right and bottom as shares of the screen) in the whole
/// pixels of an image of `size` that nothing which shows can read. Those with
/// none are left out.
pub(crate) fn hidden(rects: &[[f32; 4]], size: (u32, u32), out: &mut Vec<Pixels>) {
    out.clear();
    let sides = [size.0, size.1];
    for r in rects.iter().take(MAX_RECTS) {
        let near = |axis: usize| {
            let side = sides[axis] as f32;
            let at = r[axis] * side;
            if at <= 0.0 {
                0
            } else {
                (at + side * MARGIN + MARGIN_TEXELS).ceil() as u32
            }
        };
        let far = |axis: usize| {
            let side = sides[axis] as f32;
            let at = r[axis + 2] * side;
            // (Half a pixel for the rounding of a share.)
            if at >= side - 0.5 {
                sides[axis]
            } else {
                (at - side * MARGIN - MARGIN_TEXELS).max(0.0) as u32
            }
        };
        let p = [near(0), near(1), far(0), far(1)];
        if p[0] < p[2] && p[1] < p[3] {
            out.push(p);
        }
    }
}

/// The part of an image of `size` outside `hidden`, as rectangles that do
/// not overlap: rows between two edges, cut at what hides them.
pub(crate) fn shown(hidden: &[Pixels], size: (u32, u32), out: &mut Vec<Pixels>) {
    out.clear();
    let mut top = 0;
    while top < size.1 {
        // The next row where some rectangle starts or ends.
        let foot = (hidden.iter())
            .flat_map(|r| [r[1], r[3]])
            .filter(|&y| y > top)
            .fold(size.1, u32::min);
        let mut left = 0;
        while left < size.0 {
            let across = |r: &&Pixels| r[1] <= top && r[3] > top;
            // Past every rectangle that hides `left`.
            if let Some(r) = (hidden.iter())
                .filter(across)
                .find(|r| r[0] <= left && r[2] > left)
            {
                left = r[2];
                continue;
            }
            let right = (hidden.iter())
                .filter(across)
                .map(|r| r[0])
                .filter(|&x| x > left)
                .fold(size.0, u32::min);
            out.push([left, top, right, foot]);
            left = right;
        }
        top = foot;
    }
}

/// The part of `view_proj`'s view behind `r`, in the pixels of an image of
/// `size`: five planes of unit normals facing in, those at the screen's own
/// edges open, since what is past the screen is not seen either.
pub(crate) fn wedge(view_proj: Mat4, r: Pixels, size: (u32, u32)) -> [Vec4; 5] {
    const OPEN: Vec4 = Vec4::new(0.0, 0.0, 0.0, f32::MAX);
    let [x, y, near, w] = [0, 1, 2, 3].map(|i| view_proj.row(i));
    let at = |v: u32, side: u32| v as f32 / side as f32 * 2.0 - 1.0;
    let plane = |edge: bool, p: Vec4| {
        let len = p.truncate().length();
        if edge || len <= 0.0 { OPEN } else { p / len }
    };
    [
        plane(r[0] == 0, x - w * at(r[0], size.0)),
        plane(r[1] == 0, w * -at(r[1], size.1) - y),
        plane(r[2] == size.0, w * at(r[2], size.0) - x),
        plane(r[3] == size.1, y + w * at(r[3], size.1)),
        plane(false, near),
    ]
}

/// The pass's pipeline and the rectangles it draws.
pub(crate) struct Mask {
    pipeline: wgpu::RenderPipeline,
    rects: wgpu::Buffer,
    count: u32,
}

impl Mask {
    pub fn new(device: &wgpu::Device, hdr: Hdr) -> Mask {
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("covered"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shaders/covered.wgsl").into()),
            },
        );
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("covered"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_covered"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<[f32; 4]>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: hdr.multisample(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_covered"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let rects = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("covered"),
            size: (MAX_RECTS * size_of::<[f32; 4]>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Mask {
            pipeline,
            rects,
            count: 0,
        }
    }

    /// Take `hidden`, in the pixels of a world drawn at `size`.
    pub fn set(&mut self, queue: &wgpu::Queue, hidden: &[Pixels], size: (u32, u32)) {
        self.count = hidden.len() as u32;
        if hidden.is_empty() {
            return;
        }
        let mut clip = [[0f32; 4]; MAX_RECTS];
        for (c, r) in clip.iter_mut().zip(hidden) {
            let x = |v: u32| v as f32 / size.0 as f32 * 2.0 - 1.0;
            let y = |v: u32| 1.0 - v as f32 / size.1 as f32 * 2.0;
            *c = [x(r[0]), y(r[1]), x(r[2]), y(r[3])];
        }
        queue.write_buffer(&self.rects, 0, bytemuck::cast_slice(&clip[..hidden.len()]));
    }

    /// Draw them; how many draw calls it took.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        if self.count == 0 {
            return 0;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.rects.slice(..));
        pass.draw(0..4, 0..self.count);
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (1280, 720);

    fn pixels(rects: &[[f32; 4]]) -> Vec<Pixels> {
        let mut out = Vec::new();
        hidden(rects, SIZE, &mut out);
        out
    }

    #[test]
    fn a_rectangle_shrinks_but_for_the_screens_own_edges() {
        // In the lower left corner, and one with nothing left of it.
        let r = pixels(&[[0.0, 0.75, 0.25, 1.01], [0.5, 0.5, 0.51, 0.51]]);
        assert_eq!(r.len(), 1);
        let [l, t, right, b] = r[0];
        assert_eq!((l, b), (0, 720));
        assert!((560..=562).contains(&t), "{t}");
        assert!((291..=293).contains(&right), "{right}");
        // The whole screen, and nonsense.
        assert_eq!(pixels(&[[0.0, 0.0, 1.0, 1.0]]), [[0, 0, 1280, 720]]);
        assert!(pixels(&[[f32::NAN; 4], [1.0, 1.0, 0.0, 0.0]]).is_empty());
    }

    #[test]
    fn only_what_is_wholly_under_the_interface_is_in_its_wedge() {
        use glam::Vec3;
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        let eye = Vec3::new(20.0, 30.0, 40.0);
        let view_proj = perspective(0.8, 16.0 / 9.0, 0.5, 300.0)
            * look_at_mat4(eye, Vec3::new(20.0, 0.0, 20.0), Vec3::Y);
        for r in [
            [0, 500, 200, 720],
            [950, 560, 1280, 720],
            [400, 300, 700, 500],
        ] {
            let w = wedge(view_proj, r, SIZE);
            let mut found = 0;
            for i in 0..4000 {
                let f = |k: u32| (i as f32 * 0.618_034 * k as f32).fract();
                let centre = Vec3::new(f(1) * 60.0 - 10.0, f(3) * 6.0, f(7) * 60.0 - 10.0);
                let radius = f(11) * 1.5;
                if !w.iter().all(|p| p.truncate().dot(centre) + p.w >= radius) {
                    continue;
                }
                found += 1;
                for k in 0..200 {
                    let (a, z) = (k as f32 * 2.4, (k as f32 + 0.5) / 100.0 - 1.0);
                    let ring = (1.0 - z * z).sqrt();
                    let on = centre + radius * Vec3::new(ring * a.cos(), z, ring * a.sin());
                    let c = view_proj * on.extend(1.0);
                    assert!(c.w > 0.0);
                    let x = (c.x / c.w + 1.0) / 2.0 * SIZE.0 as f32;
                    let y = (1.0 - c.y / c.w) / 2.0 * SIZE.1 as f32;
                    // Past the screen's edge is as good as under it.
                    let (x, y) = (x.clamp(0.0, 1280.0), y.clamp(0.0, 720.0));
                    let under = |v: f32, a: u32, b: u32| v >= a as f32 - 0.1 && v <= b as f32 + 0.1;
                    assert!(
                        under(x, r[0], r[2]) && under(y, r[1], r[3]),
                        "{x}, {y} of {r:?}"
                    );
                }
            }
            assert!(found > 5, "{r:?} hides something: {found}");
        }
    }

    #[test]
    fn what_shows_and_what_is_hidden_fill_the_screen_once() {
        for rects in [
            vec![],
            vec![
                [0, 500, 200, 720],
                [300, 560, 800, 720],
                [950, 560, 1280, 720],
            ],
            // Overlapping, one inside another, and the whole screen.
            vec![
                [0, 500, 400, 720],
                [300, 450, 800, 600],
                [320, 460, 330, 470],
            ],
            vec![[0, 0, 1280, 720]],
        ] {
            let mut open = Vec::new();
            shown(&rects, SIZE, &mut open);
            let inside = |all: &[Pixels], x: u32, y: u32| {
                (all.iter())
                    .filter(|r| (r[0]..r[2]).contains(&x) && (r[1]..r[3]).contains(&y))
                    .count()
            };
            for y in (0..SIZE.1).step_by(5) {
                for x in (0..SIZE.0).step_by(5) {
                    let want = usize::from(inside(&rects, x, y) == 0);
                    assert_eq!(inside(&open, x, y), want, "{x}, {y} of {rects:?}");
                }
            }
        }
    }
}
