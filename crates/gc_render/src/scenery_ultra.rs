//! The Ultra scenery shader: `scenery.wgsl` with the bark of the Ultra kits
//! (three 1,024 px kits in the Ultra ground arrays, layers 17 to 19: an oak,
//! a pine and a moss-grown bark, chosen by where each tree stands), the
//! furrows' cavity, a moss band on the lower trunk, a trunk foot and a
//! smooth fade at the kits' own reach (35 tiles). Foliage keeps its one plane
//! and its Standard textures, and the stones their Standard detail with the
//! hue of the rock kit their land names (in the foot section, at every
//! distance). It is made only with the Ultra ground (see
//! ground_ultra.rs), as a pipeline of its own, so Battery, Balanced and High
//! keep the Standard scenery shader as it was. See docs/31-surface-detail.md,
//! "Ultra textures, stage 3", and `shaders/scenery_ultra.wgsl`.

use gc_assets::ground::GroundMaterial;
use gc_assets::scenery::{POSITION_SCALE, SWAY_MAX};

/// The Ultra scenery text with LF line ends: a Windows checkout may turn the
/// files' line ends into CRLF, and the splice anchors and section markers
/// span lines, so everything matches on LF text.
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn ultra() -> &'static str {
    static LF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LF.get_or_init(|| lf(include_str!("shaders/scenery_ultra.wgsl")))
}

/// The scenery text the Ultra pieces splice into: the High and Ultra cut of
/// scenery.wgsl (`variant.rs`), with LF line ends.
fn standard() -> &'static str {
    static LF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LF.get_or_init(|| crate::variant::select(include_str!("shaders/scenery.wgsl"), true))
}

/// A piece of `fs_scenery` the Ultra shader replaces: from the line that
/// starts it up to (not including) the line that follows it.
struct Splice {
    section: &'static str,
    from: &'static str,
    to: &'static str,
}

/// In the order they occur in scenery.wgsl; each text occurs once (a test
/// checks), so a change to scenery.wgsl that moves one fails there.
const SPLICES: [Splice; 2] = [
    // The tree's bark: the Ultra kit, with the furrows, moss and the fade.
    Splice {
        section: "bark",
        from: "            if leaf < 0.98 {\n                var b: Surface;\n",
        to: "            albedo = albedo * ratio;\n",
    },
    // The foot of a rock, and now of a trunk.
    Splice {
        section: "foot",
        from: "    // Where a rock meets the ground, soil has gathered against it and it is\n",
        to: "    // The season, near and far alike (conifers keep their needles).\n",
    },
];

/// The text of a section of scenery_ultra.wgsl: from the line after
/// `// ==== name` to the next such line.
fn section(name: &str) -> &'static str {
    let marker = format!("// ==== {name}\n");
    let text = ultra();
    let start = text
        .find(&marker)
        .unwrap_or_else(|| panic!("scenery_ultra.wgsl has no section {name}"))
        + marker.len();
    let end = text[start..]
        .find("// ==== ")
        .map_or(text.len(), |at| start + at);
    &text[start..end]
}

/// `scenery` with each splice's piece replaced by its section.
fn splice(scenery: &str) -> Result<String, String> {
    let mut out = String::with_capacity(scenery.len() + ultra().len());
    let mut at = 0;
    for s in &SPLICES {
        let count = scenery.matches(s.from).count();
        if count != 1 {
            return Err(format!(
                "scenery.wgsl has {count} of the text the {} splice starts at",
                s.section
            ));
        }
        let rest = &scenery[at..];
        let from = rest
            .find(s.from)
            .ok_or_else(|| format!("the {} splice is out of order", s.section))?;
        let to = rest[from..]
            .find(s.to)
            .ok_or_else(|| format!("the {} splice never ends", s.section))?;
        out.push_str(&rest[..from]);
        out.push_str(section(s.section));
        at += from + to;
    }
    out.push_str(&scenery[at..]);
    Ok(out)
}

/// The scenery shader for Ultra: the Standard world shader, the pack's
/// material table and the Ultra bark functions in front of the scenery
/// entry points with the Ultra pieces in them.
pub(crate) fn shader_source(materials: &[GroundMaterial]) -> Result<String, String> {
    Ok(format!(
        "{}\nconst SWAY_MAX: f32 = {:?};\nconst POSITION_SCALE: f32 = {:?};\n{}{}{}{}",
        crate::rock::world_source_for(true),
        SWAY_MAX,
        POSITION_SCALE,
        crate::ground_ultra::material_table(materials),
        crate::ground_ultra::functions(),
        section("functions"),
        splice(standard())?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_assets::Pack;
    use gc_assets::ground::{EXTRA_LAYERS, Ground, LAYERS};

    /// The materials of the committed packs, the ground's then the scenery's.
    fn materials() -> Vec<GroundMaterial> {
        static GROUND: &gc_assets::Aligned<[u8]> =
            &gc_assets::Aligned(*include_bytes!("../../../assets/terrain-ultra.pak"));
        static SCENERY: &gc_assets::Aligned<[u8]> =
            &gc_assets::Aligned(*include_bytes!("../../../assets/scenery-ultra.pak"));
        let mut all = Ground::from_pack(&Pack::parse(&GROUND.0).unwrap())
            .unwrap()
            .materials
            .to_vec();
        all.extend_from_slice(
            Ground::extra_from_pack(&Pack::parse(&SCENERY.0).unwrap())
                .unwrap()
                .materials,
        );
        all
    }

    #[test]
    fn the_splices_each_find_their_text_once_and_in_order() {
        let source = splice(standard()).expect("every splice applies");
        assert!(source.contains("bark_surface(layer, in.local + bark_offset"));
        assert!(!source.contains("var b: Surface;"));
        assert!(source.contains("UB_FOOT"));
        assert!(!source.contains("triplanar(1, BARK_CONIFER_MEAN"));
    }

    #[test]
    fn the_splices_apply_to_a_crlf_checkout_too() {
        // A Windows checkout may turn the shaders' line ends into CRLF; the
        // loader turns them back before anything is matched.
        let crlf = |t: &str| t.replace("\r\n", "\n").replace('\n', "\r\n");
        let scenery = crate::variant::select(&crlf(include_str!("shaders/scenery.wgsl")), true);
        assert_eq!(scenery, standard());
        assert_eq!(
            lf(&crlf(include_str!("shaders/scenery_ultra.wgsl"))),
            ultra()
        );
        assert!(
            splice(&scenery)
                .expect("every splice applies")
                .contains("bark_surface(layer, in.local + bark_offset")
        );
    }

    #[test]
    fn the_ultra_text_has_lf_line_ends_whatever_the_checkout() {
        assert!(!ultra().contains('\r'));
        assert!(!standard().contains('\r'));
        assert!(section("functions").ends_with('\n'));
    }

    #[test]
    fn the_standard_scenery_knows_nothing_of_ultra() {
        let standard = crate::scenery::shader_source_for(false);
        assert!(!standard.contains("bark_surface"));
        assert!(!standard.contains("UB_OAK"));
        assert!(!standard.contains("gm_mean"));
    }

    #[test]
    fn the_ultra_scenery_validates_and_has_every_entry_point() {
        let source = shader_source(&materials()).expect("builds");
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        for name in ["vs_scenery", "fs_scenery", "vs_scenery_depth"] {
            assert!(
                module.entry_points.iter().any(|e| e.name == name),
                "{name} is an entry point"
            );
        }
    }

    /// The bark layers the shader names are the pack's, by name.
    #[test]
    fn the_bark_layers_are_the_ones_the_shader_names() {
        let all = materials();
        assert_eq!(all.len(), LAYERS + EXTRA_LAYERS);
        for (name, layer) in [
            ("oak", "UB_OAK"),
            ("pine", "UB_PINE"),
            ("mossbark", "UB_MOSS"),
        ] {
            let line = ultra()
                .lines()
                .find(|l| l.starts_with(&format!("const {layer}:")))
                .unwrap_or_else(|| panic!("{layer}"));
            let n: usize = line
                .trim_end_matches(';')
                .rsplit(' ')
                .next()
                .and_then(|t| t.parse().ok())
                .expect("a layer number");
            assert_eq!(all[n].name_str(), name, "{layer}");
        }
    }

    /// Bark is read with four reads and nothing more: a colour and a normal
    /// lookup on each of two planes (the height and the occlusion ride in
    /// them).
    #[test]
    fn bark_reads_four_times() {
        let text = section("functions");
        assert_eq!(
            text.matches("textureSampleGrad(").count(),
            2,
            "one tap, two reads"
        );
        assert_eq!(text.matches("= bark_tap(layer").count(), 2, "two planes");
        assert!(!text.contains("textureSampleLevel"));
    }
}
