//! The look's light and grade ([`look`]) and its colours, which go in front of
//! the world shader (`shaders/real.wgsl`). `GC_SHADERS=DIR` (a dev knob) reads
//! the shader files from DIR in place of the built-in ones, so a look can be
//! tuned without a rebuild.

use std::sync::OnceLock;

use crate::Look;

/// The shader file `name`: `built_in`, or the one in `GC_SHADERS`.
pub(crate) fn text(name: &str, built_in: &'static str) -> String {
    std::env::var_os("GC_SHADERS")
        .and_then(|dir| std::fs::read_to_string(std::path::Path::new(&dir).join(name)).ok())
        .unwrap_or_else(|| built_in.to_string())
}

/// The colours that go in front of the world shader.
pub(crate) fn head() -> String {
    text("real.wgsl", include_str!("shaders/real.wgsl"))
}

/// `look` as it is lit and graded: more sun against less sky, so shade has
/// weight; air that gives distance; less colour, more contrast.
/// `GC_LOOK=SUN,SKY,FOG,EXPOSURE,CONTRAST,SATURATION` (a dev knob) tries other
/// factors.
pub(crate) fn look(look: Look) -> Look {
    static K: OnceLock<[f32; 6]> = OnceLock::new();
    let [sun, sky, fog, exposure, contrast, saturation] = *K.get_or_init(|| {
        let mut k = [1.6, 1.35, 0.9, 1.0, 1.05, 0.95];
        if let Ok(v) = std::env::var("GC_LOOK") {
            for (k, v) in k.iter_mut().zip(v.split(',')) {
                *k = v.parse().unwrap_or(*k);
            }
        }
        k
    });
    Look {
        sun_color: look.sun_color.map(|c| c * sun),
        sky_ambient: look.sky_ambient.map(|c| c * sky),
        ground_ambient: look.ground_ambient.map(|c| c * sky),
        fog_density: look.fog_density * fog,
        exposure: look.exposure * exposure,
        contrast: look.contrast * contrast,
        saturation: look.saturation * saturation,
        ..look
    }
}
