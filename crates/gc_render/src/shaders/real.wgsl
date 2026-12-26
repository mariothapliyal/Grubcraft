// The realistic look's colours (real.rs). `REAL` is written in front.

// Open grass: lush in the wet, olive, and straw on the dry rises, in patches
// from a hundred tiles down to a few (`patch`, baked a tile: ecology.rs's
// alpha), and tufts: light tips over dark roots, so a lawn has a nap from any
// height. The painted `grass` (the land's own, the habitat's, the season's)
// leans on it, so lands still differ. `eco`: moisture, sun, canopy.
fn real_grass(grass: vec3<f32>, eco: vec4<f32>, xz: vec2<f32>) -> vec3<f32> {
    let d = eco.a * 0.5 + 0.25;
    let rough = read_noise(xz * 1.7 + 3.0);
    let tuft = rough * 0.30 + read_noise(xz * 4.6) * 0.42 + vnoise(xz * 11.0 + 9.0) * 0.28;
    var c = mix(vec3<f32>(0.040, 0.066, 0.016), vec3<f32>(0.092, 0.108, 0.028), smoothstep(0.36, 0.56, d));
    c = mix(c, vec3<f32>(0.175, 0.150, 0.066), smoothstep(0.52, 0.70, d) * 0.75);
    let painted = grass / vec3<f32>(0.133, 0.218, 0.036);
    let lean = clamp(mix(vec3<f32>(luma(painted)), painted, 0.7), vec3<f32>(0.5), vec3<f32>(1.9));
    c = c * mix(vec3<f32>(1.0), lean, 0.45) * (0.78 + 0.44 * read_noise(xz * 0.35 + 5.0)) * mix(0.62, 1.34, smoothstep(0.25, 0.75, tuft)) * 1.12;
    // Bare earth, trodden into scraps, and the litter under trees.
    let bare = smoothstep(0.62, 0.78, read_noise(xz * 0.11 + 31.0) * 0.72 + rough * 0.18 + tuft * 0.14);
    c = mix(c, vec3<f32>(0.076, 0.056, 0.036) * (0.7 + 0.6 * tuft), bare * 0.8);
    // Autumn: the meadow goes russet and gold in drifts, some of it later
    // than the rest.
    if g.air.w > 0.0 {
        let early = smoothstep(0.25, 0.65, read_noise(xz * 0.07 + 17.0));
        let rust = mix(vec3<f32>(0.190, 0.120, 0.030), vec3<f32>(0.160, 0.066, 0.020), smoothstep(0.35, 0.7, read_noise(xz * 0.23 + 2.0)));
        c = mix(c, rust * mix(0.55, 1.25, smoothstep(0.25, 0.75, tuft)), g.air.w * mix(0.30, 0.78, early));
    }
    return mix(c, vec3<f32>(0.050, 0.038, 0.022) * (0.7 + 0.6 * tuft) + c * 0.2, eco.z * 0.65);
}

// Earth, sand and dirt: less red, darker.
fn real_earth(c: vec3<f32>) -> vec3<f32> {
    return mix(vec3<f32>(luma(c)) * vec3<f32>(1.12, 1.0, 0.80), c, 0.45) * 0.62;
}

// Leaves, needles, bushes and blades: olive in place of the painted green.
fn real_leaf(c: vec3<f32>, leaf: f32) -> vec3<f32> {
    let l = luma(c);
    let natural = mix(vec3<f32>(l) * vec3<f32>(1.02, 1.05, 0.42), c, 0.28) * 0.62;
    return mix(mix(vec3<f32>(l), c, 0.7) * 0.8, natural, leaf);
}
