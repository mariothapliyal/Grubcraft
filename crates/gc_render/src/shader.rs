//! Making shader modules without the counters wgpu writes into the loops of
//! shaders it does not trust.

use std::borrow::Cow;

/// A module of the game's own shader text, without the counter wgpu puts in
/// every loop in case it never ends: they took an M4 a millisecond of every
/// Ultra frame, and every loop in the text ends (they count to a constant,
/// clear a bit at a time or halve a range). A new one must too. The checks
/// that keep lookups by number inside their textures and buffers stay: they
/// cost nothing that could be measured. `GC_SHADER_CHECKS=1` (a dev knob) puts
/// the counters back, to measure or to find a loop that does not end.
pub(crate) fn module(
    device: &wgpu::Device,
    label: &str,
    text: impl Into<Cow<'static, str>>,
) -> wgpu::ShaderModule {
    let desc = wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(text.into()),
    };
    let checks = wgpu::ShaderRuntimeChecks {
        force_loop_bounding: std::env::var_os("GC_SHADER_CHECKS").is_some(),
        ..wgpu::ShaderRuntimeChecks::checked()
    };
    // SAFETY: the text is compiled into the game (or a developer's own,
    // through GC_SHADERS), and every loop in it ends.
    unsafe { device.create_shader_module_trusted(desc, checks) }
}
