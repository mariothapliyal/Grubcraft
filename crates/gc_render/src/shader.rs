//! Making shader modules without the checks wgpu writes into shaders it does
//! not trust.

/// A module of the game's own shader text, without the counter wgpu puts in
/// every loop and the clamp it puts round every lookup by number: they cost
/// each pixel time, and the text needs neither. Every loop in it ends (they
/// count to a constant, clear a bit at a time or halve a range), and what
/// numbers a texel or a buffer's element is held inside it by the text itself
/// or made by the renderer. `GC_SHADER_CHECKS=1` (a dev knob) puts them back,
/// to find a fault in new text or to measure what they cost.
pub(crate) fn module(
    device: &wgpu::Device,
    desc: wgpu::ShaderModuleDescriptor<'_>,
) -> wgpu::ShaderModule {
    let checks = match std::env::var("GC_SHADER_CHECKS").as_deref() {
        Ok("1") => wgpu::ShaderRuntimeChecks::checked(),
        // Those of the lookups alone, to measure.
        Ok("bounds") => wgpu::ShaderRuntimeChecks {
            bounds_checks: true,
            ..wgpu::ShaderRuntimeChecks::unchecked()
        },
        _ => wgpu::ShaderRuntimeChecks::unchecked(),
    };
    // SAFETY: the text is compiled into the game (or a developer's own,
    // through GC_SHADERS), and does what the comment above says.
    unsafe { device.create_shader_module_trusted(desc, checks) }
}
