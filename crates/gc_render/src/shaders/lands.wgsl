// The realistic look's ground for the habitats that world.wgsl paints in
// flat, bright colours (weather.rs puts this in, as it does weather.wgsl).
// The rest of them keep `habitat_ground_painted`.

// Plates of dried crust round `p`: how far in tiles of the grain the nearest
// gap between two is (x), and a number for the plate (y).
fn ld_plates(p: vec2<f32>) -> vec2<f32> {
    let cell = floor(p);
    var near = vec2<f32>(64.0);
    var plate = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = cell + vec2<f32>(f32(i), f32(j));
            let id = hash2(c);
            let mid = c + 0.15 + 0.7 * vec2<f32>(id, fract(id * 57.31));
            let d = dot(p - mid, p - mid);
            if d < near.x {
                near = vec2<f32>(d, near.x);
                plate = id;
            } else if d < near.y {
                near.y = d;
            }
        }
    }
    return vec2<f32>(sqrt(near.y) - sqrt(near.x), plate);
}

// Pale bone dust: grey and buff in drifts, never one clean sheet.
fn ld_bone(xz: vec2<f32>) -> vec3<f32> {
    let drift = smoothstep(0.3, 0.7, read_noise(xz * 0.21 + 40.0) * 0.6 + read_noise(xz * 0.83 + 7.0) * 0.4);
    return mix(vec3<f32>(0.205, 0.172, 0.124), vec3<f32>(0.355, 0.322, 0.258), drift);
}

fn habitat_ground(pattern: u32, xz: vec2<f32>, px: f32) -> Habitat {
    var r = Habitat(vec3<f32>(0.0), 0.0, 0.0);
    let fine = 1.0 - smoothstep(0.08, 0.2, px);
    switch pattern {
        case GROUND_HEATHER: {
            // Cushions of dark wood and leaf, in flower on their crowns, with
            // the turf between them.
            let moor = smoothstep(0.38, 0.66, fbm(xz * 0.35 + vec2<f32>(4.0, 13.0)));
            let cushion = smoothstep(0.30, 0.72, read_noise(xz * 1.35 + 3.0) * 0.6 + read_noise(xz * 3.7 + 11.0) * 0.4);
            let flower = cushion * smoothstep(0.35, 0.65, read_noise(xz * 0.47 + 21.0));
            var c = mix(vec3<f32>(0.026, 0.023, 0.013), vec3<f32>(0.062, 0.050, 0.030), cushion);
            c = mix(c, vec3<f32>(0.125, 0.058, 0.098), flower * 0.8);
            r.albedo = c * mix(1.0, 0.65 + 0.7 * nz(xz * 7.0), fine);
            r.k = moor * mix(0.45, 0.92, cushion);
        }
        case GROUND_GRAVEL: {
            // Broken stone lying in spreads and runs, the ground showing
            // between them: never one pale sheet that ends at a line.
            let lie = smoothstep(0.34, 0.62, read_noise(xz * 0.43 + 17.0) * 0.55 + read_noise(xz * 1.7 + 5.0) * 0.45);
            let tone = read_noise(xz * 0.19 + 23.0);
            var c = mix(vec3<f32>(0.094, 0.084, 0.070), vec3<f32>(0.186, 0.172, 0.150), tone);
            c = c * (0.62 + 0.76 * nz(xz * 3.1)) * mix(1.0, 0.6, step(0.68, nz(xz * 7.0)) * fine);
            r.albedo = c;
            r.k = lie * 0.85;
        }
        case GROUND_CRUST: {
            // Dried mud in plates, their edges lifted pale and the gaps
            // between dark, and dust lying over some of it.
            let bent = xz + (vec2<f32>(read_noise(xz * 0.9), read_noise(xz * 0.9 + 31.0)) - 0.5) * 0.9;
            let big = ld_plates(bent * 0.62);
            let dust = smoothstep(0.45, 0.7, read_noise(xz * 0.17 + 13.0) * 0.7 + read_noise(xz * 0.9 + 2.0) * 0.3);
            var c = ld_bone(xz) * (0.72 + 0.4 * big.y);
            // (A gap is never thinner than a pixel, and fades instead.)
            let wide = max(0.05, px * 0.62);
            var gap = (1.0 - smoothstep(wide * 0.35, wide, big.x)) * min(0.05 / wide, 1.0);
            if fine > 0.0 {
                let small = ld_plates(bent * 1.9 + 5.0);
                gap = max(gap, (1.0 - smoothstep(0.03, 0.09, small.x)) * 0.6 * fine);
                c *= mix(1.0, 0.86 + 0.28 * small.y, fine);
            }
            c = mix(c, vec3<f32>(0.052, 0.040, 0.027), gap * (1.0 - 0.8 * dust));
            r.albedo = c;
            r.k = 0.9;
        }
        case GROUND_RIPPLE: {
            // Bone dust combed by the wind, in fields that come and go.
            let bend = read_noise(xz * 0.31) * 3.6 + read_noise(xz * 0.93 + 5.0) * 1.1;
            let rip = 0.5 + 0.5 * sin(dot(xz, vec2<f32>(0.8, 0.6)) * 6.2 + bend * 2.4);
            let combed = smoothstep(0.35, 0.65, read_noise(xz * 0.14 + 9.0)) * fine;
            r.albedo = ld_bone(xz) * mix(1.0, 0.76 + 0.4 * rip, combed);
            r.k = 0.86;
        }
        case GROUND_BONE: {
            // Dust full of splinters.
            let chip = step(0.72, nz(xz * 5.3)) * fine;
            r.albedo = ld_bone(xz) * (0.78 + 0.34 * nz(xz * 2.5)) * mix(1.0, 1.45, chip);
            r.k = 0.8;
        }
        case GROUND_STRAW: {
            let m = smoothstep(0.35, 0.6, fbm(xz * 0.3 + vec2<f32>(9.0, 5.0)));
            r.albedo = vec3<f32>(0.168, 0.136, 0.066) * (0.72 + 0.56 * nz(xz * 1.5));
            r.k = m * 0.6;
        }
        case GROUND_MOSS: {
            r.albedo = vec3<f32>(0.036, 0.060, 0.016) * (0.7 + 0.6 * nz(xz * 1.9));
            r.k = smoothstep(0.4, 0.65, fbm(xz * 0.5 + vec2<f32>(5.0, 21.0))) * 0.6;
        }
        default: {
            r = habitat_ground_painted(pattern, xz, px);
        }
    }
    return r;
}
