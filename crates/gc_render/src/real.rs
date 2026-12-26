//! The realistic look: natural colours in place of the painted palette, and
//! light and a grade to go with them (`shaders/real.wgsl`). It draws the same
//! ground, scenery and lands as the painted look, so what the ground tells a
//! player stays; only how it looks moves. High and Ultra only.
//!
//! The game turns it on ([`set_realistic`]) when it was built with the art the
//! look is made for; `GC_REAL=1` or `0` has the last word. `GC_SHADERS=DIR` (a dev
//! knob) reads the shader files from DIR in place of the built-in ones, so a
//! look can be tuned without a rebuild.

use std::sync::OnceLock;

use crate::Look;

static ON: OnceLock<bool> = OnceLock::new();

/// Draw the realistic look, or the painted one, unless `GC_REAL` says
/// otherwise. Before anything is drawn or asked: only the first call counts,
/// and without one it is the painted look.
pub fn set_realistic(on: bool) {
    let _ = ON.set(match std::env::var("GC_REAL").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => on,
    });
}

pub(crate) fn on() -> bool {
    *ON.get_or_init(|| std::env::var("GC_REAL").is_ok_and(|v| v == "1"))
}

/// The shader file `name`: `built_in`, or the one in `GC_SHADERS`.
pub(crate) fn text(name: &str, built_in: &'static str) -> String {
    std::env::var_os("GC_SHADERS")
        .and_then(|dir| std::fs::read_to_string(std::path::Path::new(&dir).join(name)).ok())
        .unwrap_or_else(|| built_in.to_string())
}

/// What goes in front of the world shader.
pub(crate) fn head() -> String {
    format!(
        "const REAL: bool = {};\nconst WATER_SURFACE: bool = {};\n{}",
        on(),
        on(),
        text("real.wgsl", include_str!("shaders/real.wgsl"))
    )
}

/// `look` as the realistic look lights and grades it: more sun against less
/// sky, so shade has weight; air that gives distance; less colour, more
/// contrast. `GC_LOOK=SUN,SKY,FOG,EXPOSURE,CONTRAST,SATURATION` (a dev knob)
/// tries other factors.
pub(crate) fn look(look: Look) -> Look {
    if !on() {
        return look;
    }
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
