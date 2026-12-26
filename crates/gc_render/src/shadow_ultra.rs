//! Ultra's shadows and the sun's light in the air: the High and Ultra text of
//! the world shader with its `sunlight_taps` and `finish` put behind two
//! that read a second shadow map, filter an edge by how far its blocker is and
//! march a few steps through the air (`shaders/shadow_ultra.wgsl`).
//!
//! It is spliced in only for the Ultra entries (the Ultra ground, scenery and
//! soldiers, which are made when the preset is Ultra), as a rename of the two
//! functions and text after the body, so the text of Standard and of High is
//! the file as it was, byte for byte (a test holds the renames to one place
//! each). With the Ultra looks off the new `sunlight_taps` calls the old one
//! under its new name.

/// The text of the shader's pieces with LF line ends (a Windows checkout may
/// turn the file's into CRLF, and the anchors span lines).
fn ultra() -> &'static str {
    static LF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LF.get_or_init(|| {
        crate::real::text(
            "shadow_ultra.wgsl",
            include_str!("shaders/shadow_ultra.wgsl"),
        )
        .replace("\r\n", "\n")
    })
}

/// The text of a section of shadow_ultra.wgsl: from the line after
/// `// ==== name` to the next such line.
fn section(name: &str) -> &'static str {
    let marker = format!("// ==== {name}\n");
    let text = ultra();
    let start = text
        .find(&marker)
        .unwrap_or_else(|| panic!("shadow_ultra.wgsl has no section {name}"))
        + marker.len();
    let end = text[start..]
        .find("// ==== ")
        .map_or(text.len(), |at| start + at);
    &text[start..end]
}

/// The two lines the Ultra text renames, and what they become.
const RENAMES: [(&str, &str); 2] = [
    (
        "fn sunlight_taps(world: vec3<f32>, n: vec3<f32>, taps: u32) -> f32 {\n",
        "fn sunlight_taps_fixed(world: vec3<f32>, n: vec3<f32>, taps: u32) -> f32 {\n",
    ),
    (
        "fn finish(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {\n",
        "fn finish_air(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {\n",
    ),
];

/// `body` (the High and Ultra cut of world.wgsl, LF line ends) with the
/// Ultra shadows in it.
pub(crate) fn apply(body: &str) -> Result<String, String> {
    let mut out = body.replace("\r\n", "\n");
    for (from, to) in RENAMES {
        let count = out.matches(from).count();
        if count != 1 {
            return Err(format!(
                "world.wgsl has {count} of `{}` (the Ultra shadows rename it)",
                from.trim_end()
            ));
        }
        out = out.replace(from, to);
    }
    out.push('\n');
    out.push_str(section("bindings"));
    out.push_str(section("functions"));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(source: &str) -> naga::Module {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        module
    }

    #[test]
    fn the_renames_each_apply_once_to_the_high_text() {
        let text = apply(&crate::rock::world_body(true)).expect("applies");
        assert!(text.contains("fn sunlight_taps_fixed("));
        assert!(text.contains("fn finish_air("));
        assert!(text.contains("fn sunlight_taps("));
        assert!(text.contains("fn finish("));
        assert_eq!(text.matches("fn sunlight_taps(").count(), 1);
        assert_eq!(text.matches("fn finish(").count(), 1);
    }

    #[test]
    fn standard_and_high_know_nothing_of_it() {
        for high in [false, true] {
            let text = crate::rock::world_source_for(high);
            assert!(!text.contains("shadow_near"), "high {high}");
            assert!(!text.contains("NearShadow"), "high {high}");
            assert!(!text.contains("shaft_light"), "high {high}");
            assert!(!text.contains("sunlight_taps_fixed"), "high {high}");
        }
    }

    #[test]
    fn the_standard_text_has_no_second_finish_to_rename() {
        // The renames find one of each in the High cut; the Standard cut has
        // its own and is never given the Ultra shadows.
        assert!(apply(&crate::rock::world_body(false)).is_ok());
    }

    #[test]
    fn the_ultra_text_has_lf_line_ends_whatever_the_checkout() {
        let crlf = |t: &str| t.replace("\r\n", "\n").replace('\n', "\r\n");
        let body = crate::rock::world_body(true);
        assert_eq!(apply(&crlf(&body)).unwrap(), apply(&body).unwrap());
        assert!(!ultra().contains('\r'));
        assert!(!apply(&body).unwrap().contains('\r'));
    }

    #[test]
    fn the_ultra_world_shader_with_the_shadows_validates() {
        let source = crate::rock::world_head() + &apply(&crate::rock::world_body(true)).unwrap();
        let module = validate(&source);
        for name in ["fs_terrain", "vs_terrain", "fs_block", "fs_soldier"] {
            assert!(
                module.entry_points.iter().any(|e| e.name == name),
                "{name} is an entry point"
            );
        }
    }

    /// The spirals' points are written out in the shader, so that no pixel
    /// works out a sine.
    #[test]
    fn the_spirals_are_the_sunflowers() {
        let points = |name: &str| -> Vec<[f32; 2]> {
            let text = ultra();
            let table = text.split(&format!("const {name} = ")).nth(1);
            let table = table.expect("the table").split(");\n").next().unwrap();
            let point = |l: &str| {
                let l = l.trim().strip_prefix("vec2<f32>(")?;
                let (x, y) = l.trim_end_matches("),").split_once(", ")?;
                Some([x.parse().ok()?, y.parse().ok()?])
            };
            table.lines().filter_map(point).collect()
        };
        let spiral = |n: u8| -> Vec<[f32; 2]> {
            let at = |i: u8| {
                let a = f32::from(i) * 2.399_963_2;
                let far = ((f32::from(i) + 0.5) / f32::from(n)).sqrt();
                [a.cos() * far, a.sin() * far]
            };
            (0..n).map(at).collect()
        };
        let near = |a: &[[f32; 2]], b: &[[f32; 2]]| {
            let pairs = a.as_flattened().iter().zip(b.as_flattened());
            a.len() == b.len() && pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-6)
        };
        let blockers = points("SPIRAL_1_6");
        assert_eq!(blockers[0], [0.0; 2]);
        assert!(near(&blockers[1..], &spiral(6)));
        assert!(near(&points("SPIRAL_12"), &spiral(12)));
    }

    #[test]
    fn the_shaders_blend_and_clamp_as_the_rust_mirrors_do() {
        use crate::shadows::{BLOCKER_REACH, NEAR_BLEND, PENUMBRA_MAX, PENUMBRA_MIN};
        let wgsl = ultra();
        for (name, value) in [
            ("PENUMBRA_MIN", PENUMBRA_MIN),
            ("PENUMBRA_MAX", PENUMBRA_MAX),
            ("BLOCKER_REACH", BLOCKER_REACH),
            ("NEAR_BLEND", NEAR_BLEND),
        ] {
            let want = format!("const {name}: f32 = {value:?};");
            assert!(wgsl.contains(&want), "expected `{want}`");
        }
    }
}
