// The Ultra detail over buildings and soldiers (docs/31-surface-detail.md,
// "Ultra textures, stage 4"). This text is put after world.wgsl's, in a module
// of its own (soldiers_ultra.rs writes the class table, `ud_*`, in front of
// it), so what Battery, Balanced and High compile is not touched by any of it.
// Its fragment entry is `fs_soldier_textured_ultra`; the vertex stage is
// world.wgsl's `vs_soldier_textured`.
//
// The pack (`assets/detail-ultra.pak`) holds the fifteen classes at 512 px, in
// the Standard pack's two layers (albedo and cavity, relief), and a class map a
// soldier material, one byte a texel of its atlas.

// The class of every texel of each soldier material's atlas (256 px, no mips):
// the class in the low four bits and how strongly in the high four.
@group(1) @binding(17) var unit_classes: texture_2d_array<u32>;

// The detail fades out between half this many repeats under one pixel (32 of
// the 512 texels, as the Standard pack's 32 of its 256) and all of it.
const UD_FOOTPRINT: f32 = 32.0 / 512.0;
// (`UD_UNIT_MIN_TILES`, written with the class table: how often the least
// repeated class of a unit repeats across its atlas. The footprint fade made
// with it before the class map is read is the widest any class can have, so
// the read is never skipped for a class that would still show.)
// The relief's reach: its pixel footprint (repeats a pixel covers, at 720
// lines) it is full below and gone above, and the eye's distance in tiles.
const UD_RELIEF_PIXEL: vec2<f32> = vec2<f32>(0.004, 0.012);
const UD_RELIEF_EYE: vec2<f32> = vec2<f32>(2.5, 4.0);
// Height taps of the march at a head-on view and at a grazing one (the count
// is rounded up, the last tap is the bottom).
const UD_STEPS: vec2<f32> = vec2<f32>(6.0, 8.0);
// The share of a mix of two classes the taller one takes: how far a class's
// height must lead for it to cover the other (heights are 0 to 1).
const UD_BLEND_DEPTH: f32 = 0.2;
// The relief fades out as the view flattens (cosine to the surface) from the
// second value to the first: a flatter view would shift the detail by many
// texels and the march, with so few taps, would tear into bands.
const UD_GRAZE: vec2<f32> = vec2<f32>(0.3, 0.55);

struct UdSample {
    albedo: vec4<f32>,
    relief: vec4<f32>,
};

fn ud_sample(cls: u32, duv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> UdSample {
    let layer = i32(cls - 1u) * 2;
    return UdSample(
        textureSampleGrad(detail_array, detail_sampler, duv, layer, ddx, ddy),
        textureSampleGrad(detail_array, detail_sampler, duv, layer + 1, ddx, ddy),
    );
}

// A class's height at `duv` from the mip `lod`: one cheap read a march step.
fn ud_height(cls: u32, duv: vec2<f32>, lod: f32) -> f32 {
    return textureSampleLevel(detail_array, detail_sampler, duv, i32(cls - 1u) * 2 + 1, lod).w;
}

// A course's own move along u: a whole number of bricks, from the course's
// number (global, so each repeat's courses differ from the next's), which keeps
// the bond and breaks the repeat. The cut is at a joint (`ud_phase`).
fn ud_course_shift(cls: u32, duv: vec2<f32>) -> f32 {
    let rows = ud_rows(cls);
    let brick = ud_jitter(cls);
    if rows < 0.5 || brick <= 0.0 {
        return 0.0;
    }
    let course = floor((duv.y - ud_phase(cls)) * rows);
    return floor(hash2(vec2<f32>(course, f32(cls) * 7.0)) * (1.0 / brick)) * brick;
}

// The pair of classes' blend by height: the share of the second, starting from
// the face's own share, so a mortar joint or a plank gap fills before a brick
// face does (heights: the first and the second's).
fn ud_height_mix(share: f32, ha: f32, hb: f32) -> f32 {
    let wa = ha + (1.0 - share);
    let wb = hb + share;
    let top = max(wa, wb) - UD_BLEND_DEPTH;
    let ba = max(wa - top, 0.0);
    let bb = max(wb - top, 0.0);
    return bb / max(ba + bb, 1e-4);
}

// Colour variation over several repeats (and a little, smoothly, at the scale
// of one: no cell edge shows), 1 on average, so a wall of one class is not one stamp.
fn ud_vary(cls: u32, duv: vec2<f32>) -> f32 {
    let seed = vec2<f32>(f32(cls) * 13.7, f32(cls) * 5.3);
    let broad = vnoise(duv * 0.29 + seed) * 2.0 - 1.0;
    let each = vnoise(duv * 1.7 + seed * 1.3) * 2.0 - 1.0;
    return 1.0 + ud_var(cls) * (0.7 * broad + 0.3 * each);
}

// Reorientation normal mapping: a detail normal (tangent space, z up) laid on a
// base one, which keeps both's tilt where adding their x and y does not.
fn ud_rnm(base: vec3<f32>, detail: vec3<f32>) -> vec3<f32> {
    let t = base + vec3<f32>(0.0, 0.0, 1.0);
    let u = detail * vec3<f32>(-1.0, -1.0, 1.0);
    return normalize(t * dot(t, u) / t.z - u);
}

@fragment
fn fs_soldier_textured_ultra(in: TexturedOut) -> @location(0) vec4<f32> {
    // Derivatives of the atlas coordinate, in uniform flow.
    let uv_dx = dpdx(in.uv) * finer();
    let uv_dy = dpdy(in.uv) * finer();
    let maps = material_maps(in.maps, in.uv, uv_dx, uv_dy);
    let a = maps.a;
    let b = maps.b;
    let e = maps.e;
    let grey = dot(a.rgb, vec3<f32>(0.3, 0.59, 0.11));
    let beacon = max(in.tone - BEACON_TONE, 0.0);
    let tone = select(in.tone, 0.0, in.tone >= BEACON_TONE);
    var albedo = mix(
        a.rgb * tone_mul(tone),
        in.team_color * min(grey * 1.25, 1.2) * tone_mul(tone / 3.0),
        a.a,
    );
    var shine = e.rgb;
    // Men have a tone each; a building has none.
    if is_engine(tone) {
        albedo = mix(engine_paint(albedo, in.team_color), albedo, a.a);
    } else if REAL && abs(tone) > 0.004 {
        if (in.maps & GLASSY) != 0u {
            albedo = side_glass(albedo, in.team_color, a.a);
            shine = side_glass(shine, in.team_color, a.a);
        } else {
            albedo = side_cloth(albedo, in.team_color, e.a, a.a);
        }
    } else if REAL {
        albedo = weathered(albedo, e.a);
    }
    var nxy = b.xy * 2.0 - 1.0;
    var rough = b.w;
    var ao = b.z;
    let n0 = in.normal;
    let t = normalize(in.tangent.xyz - n0 * dot(n0, in.tangent.xyz) + vec3<f32>(1e-5, 0.0, 0.0));
    let bt = cross(n0, t) * select(-1.0, 1.0, in.tangent.w >= 0.0);

    // Derivatives of the place, in uniform flow.
    let wp_dx = dpdx(in.world);
    let wp_dy = dpdy(in.world);

    // What the face wears: its vertices' classes where they name any
    // (buildings), else the class map of its material (units).
    var class_a = in.detail & 15u;
    var class_b = (in.detail >> 4u) & 15u;
    var share_b = f32((in.detail >> 8u) & 15u) / 15.0;
    let repeat = (in.detail >> 12u) & 15u;
    let tagged = class_a != 0u && repeat != 0u;
    // A repeat of the Ultra pack covers a tile: half as often as the Standard
    // one at twice the texels, the same texel density.
    var tiles = select(UD_UNIT_MIN_TILES, 0.5 * DETAIL_TILES[max(repeat, 1u) - 1u], tagged);
    var strength = 1.0;
    var fp = sqrt(max(dot(uv_dx, uv_dx), dot(uv_dy, uv_dy))) * tiles;
    var fade = 1.0 - smoothstep(0.5 * UD_FOOTPRINT, UD_FOOTPRINT, fp);
    if !tagged {
        class_a = 0u;
        class_b = 0u;
        share_b = 0.0;
        let material = in.maps >> 16u;
        if fade > 0.0 && material < textureNumLayers(unit_classes) {
            let side = vec2<i32>(textureDimensions(unit_classes));
            let at = clamp(vec2<i32>(floor(in.uv * vec2<f32>(side))), vec2<i32>(0), side - vec2<i32>(1));
            let c = textureLoad(unit_classes, at, i32(material), 0).x;
            class_a = c & 15u;
            strength = f32(c >> 4u) / 15.0;
            tiles = ud_unit_tiles(class_a);
            fp = sqrt(max(dot(uv_dx, uv_dx), dot(uv_dy, uv_dy))) * tiles;
            fade = 1.0 - smoothstep(0.5 * UD_FOOTPRINT, UD_FOOTPRINT, fp);
        }
    }
    fade = fade * strength;
    if class_a != 0u && tiles > 0.0 && fade > 0.0 {
        let ddx = uv_dx * tiles;
        let ddy = uv_dy * tiles;
        // The detail's uv before the courses' shift and the relief's move.
        let duv0 = in.uv * tiles;
        var duv = duv0;
        let two = class_b != 0u && share_b > 0.0;

        // Relief: a steep parallax in the detail's own uv, close to the eye
        // and only where a pixel is small. The atlas is not moved (its texel is
        // 0.06 to 0.2 tile, the shift under 0.03 of a repeat).
        let eye = g.camera_pos.xyz - in.world;
        let dist = length(eye);
        let view = eye / max(dist, 1e-4);
        let facing = dot(view, n0);
        let zone = select(0.0, 1.0, g.ext.z > 0.5)
            * (1.0 - smoothstep(UD_RELIEF_PIXEL.x, UD_RELIEF_PIXEL.y, fp * g.ext.w))
            * (1.0 - smoothstep(UD_RELIEF_EYE.x, UD_RELIEF_EYE.y, dist))
            * smoothstep(UD_GRAZE.x, UD_GRAZE.y, facing);
        if zone > 0.0 {
            // Unit world directions of the detail's +u and +v, from the
            // derivatives (so no tangent convention matters), and the view.
            // The cotangent frame is the gradient of u (and v) times the
            // determinant of the screen's derivatives and the normal, which is
            // negative on a face that looks at the camera (window y points
            // down), so it is turned back by that sign.
            let dp2perp = cross(wp_dy, n0);
            let dp1perp = cross(n0, wp_dx);
            let flip = select(-1.0, 1.0, dot(wp_dx, dp2perp) >= 0.0);
            let tu = (dp2perp * ddx.x + dp1perp * ddy.x) * flip;
            let tv = (dp2perp * ddx.y + dp1perp * ddy.y) * flip;
            let vz = max(facing, UD_GRAZE.x);
            let along = vec2<f32>(
                dot(view, tu) * inverseSqrt(max(dot(tu, tu), 1e-12)),
                dot(view, tv) * inverseSqrt(max(dot(tv, tv), 1e-12)),
            );
            // Where the ray goes between the top and the bottom, in repeats
            // (away from the eye, so the way the view leans, backwards).
            let cls_h = select(class_a, class_b, two && share_b > 0.5);
            let total = -along / vz * ud_depth(cls_h) * zone;
            let lod = clamp(log2(max(fp * 512.0, 1.0)), 0.0, 4.0);
            let steps = ceil(mix(UD_STEPS.y, UD_STEPS.x, clamp(vz, 0.0, 1.0)));
            let n = i32(steps);
            var prev_t = 0.0;
            var prev_gap = 0.0;
            var hit_t = 1.0;
            for (var i = 1; i <= 8; i = i + 1) {
                if i > n {
                    break;
                }
                let ti = f32(i) / steps;
                // The height where the ray is, in the course that is there.
                var tap = duv0 + total * ti;
                tap.x = tap.x + ud_course_shift(cls_h, tap);
                // How far under the ray the surface is here (positive: the
                // ray is still above it).
                let gap = (1.0 - ud_height(cls_h, tap, lod)) - ti;
                if gap <= 0.0 {
                    hit_t = mix(prev_t, ti, prev_gap / max(prev_gap - gap, 1e-4));
                    break;
                }
                prev_t = ti;
                prev_gap = gap;
            }
            duv = duv0 + total * hit_t;
        }
        // Each course of bricks has its own move along u (a whole number of
        // bricks), taken where the ray ends.
        let shift_a = ud_course_shift(class_a, duv);
        duv.x = duv.x + shift_a;

        var d = ud_sample(class_a, duv, ddx, ddy);
        if two {
            var duv_b = duv;
            duv_b.x = duv_b.x + ud_course_shift(class_b, duv) - shift_a;
            let second = ud_sample(class_b, duv_b, ddx, ddy);
            let m = ud_height_mix(share_b, d.relief.w, second.relief.w);
            d = UdSample(mix(d.albedo, second.albedo, m), mix(d.relief, second.relief, m));
        }
        let wear = ud_vary(class_a, duv);
        albedo = albedo * mix(vec3<f32>(1.0), d.albedo.rgb * 2.0 * wear, fade);
        ao = ao * mix(1.0, d.albedo.a, fade);
        rough = clamp(rough + (d.relief.z - 0.5) * fade, 0.04, 1.0);
        // The detail's tilt laid on the baked normal.
        var dxy = (d.relief.xy * 2.0 - 1.0) * (fade * ud_normal(class_a));
        dxy = dxy * min(1.0, 0.95 / max(length(dxy), 1e-5));
        var bxy = nxy;
        bxy = bxy * min(1.0, 0.95 / max(length(bxy), 1e-5));
        let r = ud_rnm(
            vec3<f32>(bxy, sqrt(max(1.0 - dot(bxy, bxy), 0.0))),
            vec3<f32>(dxy, sqrt(max(1.0 - dot(dxy, dxy), 0.0))),
        );
        nxy = r.xy;
    }
    let nt = vec3<f32>(nxy, sqrt(max(1.0 - dot(nxy, nxy), 0.0)));
    let n = normalize(t * nt.x + bt * nt.y + n0 * nt.z);
    // Derivatives here, in uniform control flow (nothing above returns).
    let kernel = normal_kernel(dpdx(n), dpdy(n));
    // The hem: dust, mud, snow and the river's wet on the lowest part.
    let hem = hem_wear(albedo, rough, in.world, in.hem, a.a, e.a);
    albedo = hem.rgb;
    rough = hem.a;
    let dry = albedo;
    let soaked = soak_model(albedo, rough, drench(n) * (1.0 - e.a), a.a);
    albedo = soaked.rgb;
    rough = soaked.a;
    let dust = dusting(n, in.world.xz) * SNOW_ON_MODELS * (1.0 - e.a) * (1.0 - 0.75 * a.a);
    albedo = mix(albedo, SNOW_ALBEDO, dust);
    rough = mix(rough, 0.9, dust);
    let emitted = shine + beacon_light(in.team_color, beacon) * a.a;
    let c = shade_material(albedo, n, in.world, rough, e.a, ao, emitted, kernel) + albedo * rim(n, in.world);
    return vec4<f32>(c + dry * in.highlight * HIGHLIGHT, 1.0);
}
