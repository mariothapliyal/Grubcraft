//! The table the ground's noise is read from (`read_noise` in world.wgsl).
//!
//! The ground works its colours out from a dozen and more noises a pixel, and
//! most of what one costs is finding a number for each of the four corners
//! round the place. Those numbers never change, so they are drawn once, by
//! the function that works them out (`vnoise`), and read four at a time.

/// Corners a side: `CORNERS` in world.wgsl.
const SIDE: u32 = 4096;
/// Half floats: a corner is within 1/4096 of what `vnoise` has, less than it
/// takes to move a colour on the screen by a step.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// The table's bytes on the GPU.
pub(crate) const BYTES: u64 = SIDE as u64 * SIDE as u64 * 2;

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
    /// The shaders count the table's corners themselves.
    #[test]
    fn the_shader_knows_the_tables_size() {
        let world = include_str!("shaders/world.wgsl");
        assert!(world.contains(&format!("const CORNERS: f32 = {:.1};", super::SIDE as f32)));
    }

    /// The finest noise read from the table (4.6 corners a tile) stays inside
    /// it on the widest map, so it is `vnoise`'s own there.
    #[test]
    fn the_widest_map_fits_the_table() {
        let world = include_str!("shaders/world.wgsl");
        let before = 512.0;
        assert!(world.contains(&format!("const CORNERS_BEFORE: f32 = {before:.1};")));
        assert!(768.0 * 4.6 + 32.0 < super::SIDE as f32 - before);
    }
}
