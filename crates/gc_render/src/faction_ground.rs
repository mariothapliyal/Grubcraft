//! The ground of each faction's land in the realistic look on Ultra: the
//! Clans' yards and fields, the Brood's growth, the Concord's ash and the
//! Choir's crystal, from textures (`assets/revamp/faction-ground/faction-ground.pak`,
//! [`FACTION_LAYERS`] kits) in place of world.wgsl's painted `faction_land`.
//!
//! The kits go behind the Ultra ground's in the same two texture arrays
//! (layers [`FIRST`] and up), so nothing new is bound. [`hook`] puts
//! `shaders/faction_ground.wgsl` into the Ultra world shader. It keeps the
//! ground cheap:
//!
//! - the ground under a land that covers it whole is not worked out;
//! - the land itself never moves, so the kept ground holds it. What glows
//!   and pulses is worked out where the ground is lit (`fg_glow`);
//! - nothing here lights anything: the ground is still lit once a pixel, by
//!   `light_ground`.

use std::fmt::Write as _;
use std::sync::RwLock;

use gc_assets::ground::{EXTRA_LAYERS, FACTION_LAYERS, Ground, GroundMaterial, LAYERS};

/// The first of the factions' layers in the Ultra ground's arrays.
pub(crate) const FIRST: usize = LAYERS + EXTRA_LAYERS;

static PACK: RwLock<Option<Ground<'static>>> = RwLock::new(None);

/// The factions' ground textures, embedded by the game. Set it before
/// `Renderer::set_ground_pack`, which makes the arrays they go in.
pub fn set_faction_ground(pack: Option<Ground<'static>>) {
    *PACK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = pack;
}

/// The textures, where the look draws them. `GC_FACTION_GROUND=0` (a dev knob)
/// leaves them out, to compare.
pub(crate) fn pack() -> Option<Ground<'static>> {
    if !crate::real::on() || std::env::var("GC_FACTION_GROUND").is_ok_and(|v| v == "0") {
        return None;
    }
    *PACK
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The kits, as the pack names them; the shader's `FG_` and the name in
/// capitals is a kit's layer.
const KITS: [&str; FACTION_LAYERS] = [
    "clans_yard",
    "clans_paving",
    "clans_plot",
    "brood_flesh",
    "brood_resin",
    "brood_edge",
    "concord_ash",
    "concord_slabs",
    "concord_bones",
    "choir_frost",
    "choir_plates",
    "choir_shards",
];

/// What is replaced in the Ultra world shader, each once.
const SWAPS: [(&str, &str); 3] = [
    // The ground under a land that hides it.
    (
        "    if rock < 1.0 {\n        let grassy",
        "    if rock < 1.0 && !fg_covered(xz) {\n        let grassy",
    ),
    (
        "        let l = faction_land(xz, land.r, land.b * 255.0 / 4.0, pixel);\n",
        "        let l = fg_land(xz, land.r, land.b * 255.0 / 4.0, dpx.xz, dpy.xz, pixel);\n",
    ),
    (
        "        var emit = m.glow;\n",
        "        var emit = m.glow + fg_glow(xz, pixel);\n",
    ),
];

/// `world` (the whole Ultra world shader, with the table of `materials` in
/// front) with the factions' ground in it, where `materials` has theirs.
pub(crate) fn hook(world: String, materials: &[GroundMaterial]) -> Result<String, String> {
    let own = materials.get(FIRST..).unwrap_or_default();
    if own.is_empty() {
        return Ok(world);
    }
    let mut out = world;
    for kit in KITS {
        let at = own.iter().position(|m| m.name_str() == kit);
        let layer = FIRST + at.ok_or_else(|| format!("the factions' ground has no {kit}"))?;
        let _ = write!(
            out,
            "\nconst FG_{}: i32 = {layer};",
            kit.to_ascii_uppercase()
        );
    }
    for (from, to) in SWAPS {
        let count = out.matches(from).count();
        if count != 1 {
            return Err(format!(
                "the world shader has {count} of what the factions' ground replaces: {from}"
            ));
        }
        out = out.replacen(from, to, 1);
    }
    let own = crate::real::text(
        "faction_ground.wgsl",
        include_str!("shaders/faction_ground.wgsl"),
    )
    .replace("\r\n", "\n");
    Ok(format!("{out}\n{own}"))
}

#[cfg(test)]
mod tests {
    use bytemuck::Zeroable;

    use super::*;

    #[test]
    fn the_hooked_shader_is_valid() {
        let mut materials = vec![GroundMaterial::zeroed(); FIRST + FACTION_LAYERS];
        for (m, kit) in materials[FIRST..].iter_mut().zip(KITS) {
            m.name = GroundMaterial::name_bytes(kit);
        }
        // `world_source` ends in `hook`.
        let source = crate::ground_ultra::world_source(&materials, crate::Tier::Ultra)
            .expect("the swaps are found");
        assert!(source.contains("fn fg_land("));
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn without_the_pack_the_shader_is_as_it_was() {
        let text = "anything".to_string();
        let materials = vec![GroundMaterial::zeroed(); FIRST];
        assert_eq!(hook(text.clone(), &materials), Ok(text));
    }
}
