//! The table the ground's noise is read from (`read_noise` in world.wgsl).
//!
//! The ground works its colours out from a dozen and more noises a pixel, and
//! most of what one costs is finding a number for each of the four corners
//! round the place. Those numbers never change, so they are drawn once, by
//! the function that works them out (`vnoise`), and read four at a time.

/// Corners a side: `CORNERS` in the shaders.
const SIDE: u32 = 4096;
/// How many of them lie before the map's own: `CORNERS_BEFORE`.
const BEFORE: u32 = 768;
/// Half floats: a corner is within 1/2048 of what `vnoise` has, less than it
/// takes to move a colour on the screen by a step.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// The table's bytes on the GPU.
pub(crate) const BYTES: u64 = SIDE as u64 * SIDE as u64 * 2;

/// The table's constants for the world shader's text.
pub(crate) fn head() -> String {
    format!("const CORNERS: f32 = {SIDE}.0;\nconst CORNERS_BEFORE: f32 = {BEFORE}.0;\n")
}

/// How the table is read: over and over past its edges, and plainly (the
/// ground's own sampler looks along slopes too, and with it the software
/// renderer gathers the wrong corners).
pub(crate) fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("noise corners"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        ..Default::default()
    })
}

/// The table, drawn with the world shader's own module.
pub(crate) fn corners(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    world: &wgpu::ShaderModule,
) -> wgpu::TextureView {
    let view = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("noise corners"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("noise corners"),
        bind_group_layouts: &[],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("noise corners"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: world,
            entry_point: Some("vs_sky"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: world,
            entry_point: Some("fs_corners"),
            compilation_options: Default::default(),
            targets: &[Some(FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("noise corners"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }
    queue.submit([encoder.finish()]);
    view
}

#[cfg(test)]
mod tests {
    use super::{BEFORE, SIDE};
    use crate::beyond::LAND_BEYOND;

    /// Everywhere the ground is drawn on the widest map, noise read from the
    /// table is `vnoise`'s own.
    #[test]
    fn the_table_covers_the_noise_read_from_it() {
        const WIDEST_MAP: f32 = 768.0;
        // How far offsets and warps push a lookup, in corners.
        const ASIDE: f32 = 64.0;
        let text = [
            include_str!("shaders/world.wgsl"),
            include_str!("shaders/world_ultra.wgsl"),
            include_str!("shaders/real.wgsl"),
            include_str!("shaders/lands.wgsl"),
        ]
        .concat();
        let mut read = 0;
        for call in ["read_noise(xz * ", "read_noise(p * ", "read_nz(p * "] {
            for at in text.split(call).skip(1) {
                let end = at.find(|c: char| c != '.' && !c.is_ascii_digit()).unwrap();
                let finer: f32 = at[..end].parse().unwrap();
                // (The clouds' `p` is far coarser than a tile already.)
                if call == "read_noise(p * " && finer > 1.0 {
                    continue;
                }
                let (before, after) = (LAND_BEYOND as f32, WIDEST_MAP + LAND_BEYOND as f32);
                assert!(before * finer + ASIDE <= BEFORE as f32, "{call}{finer}");
                assert!(
                    after * finer + ASIDE <= (SIDE - BEFORE) as f32,
                    "{call}{finer}"
                );
                read += 1;
            }
        }
        assert!(read > 40, "found {read}");
    }
}
