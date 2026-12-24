// The realistic look's colours (real.rs). `REAL` is written in front.

fn real_fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var a = 0.5;
    var t = 0.0;
    for (var i = 0; i < 4; i++) {
        t += a * vnoise(p);
        p = vec2<f32>(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6) + 7.3;
        a *= 0.5;
    }
    return t / 0.9375;
}

// Open grass: lush in the wet, olive, and straw on the dry rises, in patches
// from tens of tiles down to a few. The painted `grass` (the land's own, the
// habitat's, the season's) leans on it, so lands still differ.
fn real_grass(grass: vec3<f32>, moist: f32, xz: vec2<f32>) -> vec3<f32> {
    let small = real_fbm(xz / 6.0 + 5.0);
    let d = real_fbm(xz / 95.0) * 0.5 + real_fbm(xz / 23.0 + 11.0) * 0.32 + small * 0.18 - (moist - 0.4) * 0.22;
    var c = mix(vec3<f32>(0.040, 0.066, 0.016), vec3<f32>(0.092, 0.108, 0.028), smoothstep(0.36, 0.56, d));
    c = mix(c, vec3<f32>(0.175, 0.150, 0.066), smoothstep(0.52, 0.70, d) * 0.75);
    let painted = grass / vec3<f32>(0.133, 0.218, 0.036);
    let lean = clamp(mix(vec3<f32>(luma(painted)), painted, 0.7), vec3<f32>(0.5), vec3<f32>(1.9));
    // Tufts: light tips over dark roots, so a lawn has a nap from any height.
    let tuft = vnoise(xz * 1.7 + 3.0) * 0.30 + vnoise(xz * 4.6) * 0.42 + vnoise(xz * 11.0 + 9.0) * 0.28;
    return c * mix(vec3<f32>(1.0), lean, 0.45) * (0.74 + 0.52 * small) * mix(0.62, 1.34, smoothstep(0.25, 0.75, tuft)) * 1.12;
}

// Earth, sand and dirt: less red, darker.
fn real_earth(c: vec3<f32>) -> vec3<f32> {
    return mix(vec3<f32>(luma(c)) * vec3<f32>(1.12, 1.0, 0.80), c, 0.45) * 0.62;
}

// How bare the lawn is: trodden scraps and patches of earth.
fn real_bare(xz: vec2<f32>) -> f32 {
    let big = real_fbm(xz / 17.0 + 31.0);
    let rag = real_fbm(xz / 3.1) - 0.5;
    let fine = real_fbm(xz / 0.9) - 0.5;
    return smoothstep(0.60, 0.80, big + rag * 0.5 + fine * 0.35);
}

// Leaves, needles, bushes and blades: olive in place of the painted green.
fn real_leaf(c: vec3<f32>, leaf: f32) -> vec3<f32> {
    let l = luma(c);
    let natural = mix(vec3<f32>(l) * vec3<f32>(1.02, 1.05, 0.42), c, 0.28) * 0.62;
    return mix(mix(vec3<f32>(l), c, 0.7) * 0.8, natural, leaf);
}
