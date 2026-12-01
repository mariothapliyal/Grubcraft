// The Ultra scenery (docs/31-surface-detail.md, "Ultra textures, stage 3").
//
// This file is not a shader by itself. `scenery_ultra::shader_source` puts it
// into a copy of scenery.wgsl: the "functions" section is appended, and each
// other section replaces the piece of `fs_scenery` named in scenery_ultra.rs,
// so the Standard scenery shader (Battery, Balanced, High) is not touched.
// The stones keep the Standard shader's detail; only their hue is the Ultra's
// (the "foot" section, which runs at every distance, so it cannot pop).
// The bark kits are layers 17 to 19 of the Ultra ground arrays (bindings 12
// and 13, read with the Ultra sampler), and the pack's material table
// (`gm_mean`, `gm_chroma`, `gm_tile`, `gm_normal`) is written in front.

// ==== functions
// ---------------------------------------------------------------- Ultra bark

// The bark kits: layers 17 to 19 of the ground arrays.
const UB_OAK: i32 = 17;
const UB_PINE: i32 = 18;
const UB_MOSS: i32 = 19;
// How far the kits' bark reaches (tiles from the eye): half of the Standard
// bark's. A trunk 35 tiles off is a few pixels wide, and the 1K kit over it is
// mip-averaged to its mean, so what the four BC7 reads buy there is nothing
// to see; at the Standard reach they were 200 ms of a pitched strategy view
// over a pine highland on lavapipe.
const UB_REACH_FULL: f32 = 35.0;
// The governor's first step shortens it (`g.fx.x`, quality.rs): a trunk 16
// tiles off is about the last that shows the furrows at the strategy camera.
const UB_REACH_SHED: f32 = 16.0;
fn ub_reach() -> f32 {
    return select(UB_REACH_FULL, UB_REACH_SHED, g.fx.x > 0.5);
}
// Where a trunk's foot of gathered soil and litter reaches (tiles of model space).
const UB_FOOT: f32 = 0.14;

// A tree's bark kit: oak for broadleaf trees, pine for conifers and dead
// wood, and a moss-grown one on some of each, chosen by where the tree stands
// (the instance's own, stable from frame to frame). The bits 24 to 31 of the
// instance's `kind` are free (gc_game::scenery uses 0 to 7 for the detail,
// 8 to 15 for the tip and 16 to 23 for the fall), but nothing needs them: the
// instance's place is its own variant.
fn bark_layer(kind: u32, at: vec2<f32>) -> i32 {
    let v = hash2(at * 2.9 + vec2<f32>(7.0, 3.0));
    if kind == DETAIL_CONIFER {
        return select(UB_PINE, UB_MOSS, v > 0.9);
    }
    return select(UB_OAK, UB_MOSS, v > 0.64);
}

// Where on the bark kit a tree at `at` takes its trunk from (model units, more
// than the biggest kit's repeat).
fn bark_offset(at: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(
        hash2(at * 1.7 + vec2<f32>(13.0, 5.0)),
        hash2(at * 2.3 + vec2<f32>(3.0, 17.0)),
        hash2(at * 3.1 + vec2<f32>(29.0, 11.0)),
    ) * 8.0;
}

struct BarkTap {
    // The colour as a ratio to the kit's own mean.
    ratio: vec3<f32>,
    // The normal map's x and y, scaled by the kit's strength.
    tilt: vec2<f32>,
    // The kit's relief (0 the furrows' floor, 1 the ridges' tops) and its occlusion.
    h: f32,
    ao: f32,
};

// One bark lookup: the colour and height in one read, the normal, the
// roughness and the occlusion in the other. Four reads on a trunk, as the
// Standard bark's, and nothing more for the height and the occlusion.
fn bark_tap(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> BarkTap {
    let c = textureSampleGrad(ground_color, rock_sampler, uv, layer, dx, dy);
    let n = textureSampleGrad(ground_normal, rock_sampler, uv, layer, dx, dy);
    var r: BarkTap;
    r.ratio = min(c.rgb / gm_mean(u32(layer)), vec3<f32>(3.0));
    r.tilt = (n.xy * 2.0 - 1.0) * gm_normal(u32(layer));
    r.h = c.w;
    r.ao = n.w;
    return r;
}

struct BarkSurface {
    ratio: vec3<f32>,
    normal: vec3<f32>,
    h: f32,
    ao: f32,
};

// A bark kit projected from the model's own space on its two side planes (a
// trunk's ends are tiny), as `triplanar` does for the Standard bark, with the
// kit's relief and occlusion carried along. `nl` is the model-space normal.
fn bark_surface(layer: i32, p: vec3<f32>, nl: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> BarkSurface {
    let scale = 1.0 / gm_tile(u32(layer));
    var w = vec2<f32>(nl.z * nl.z, nl.x * nl.x) + vec2<f32>(0.02, 0.02);
    w = w / (w.x + w.y);
    var ratio = vec3<f32>(0.0);
    var tilt = vec3<f32>(0.0);
    var h = 0.0;
    var ao = 0.0;
    var used = 0.0;
    // Facing +z or -z: the (x, y) plane.
    if w.x > 0.03 {
        let d = bark_tap(layer, vec2<f32>(p.x, -p.y) * scale, vec2<f32>(dpx.x, -dpx.y) * scale, vec2<f32>(dpy.x, -dpy.y) * scale);
        ratio += d.ratio * w.x;
        tilt += vec3<f32>(d.tilt.x, d.tilt.y, 0.0) * w.x;
        h += d.h * w.x;
        ao += d.ao * w.x;
        used += w.x;
    }
    // Facing +x or -x: the (z, y) plane.
    if w.y > 0.03 {
        let d = bark_tap(layer, vec2<f32>(p.z, -p.y) * scale, vec2<f32>(dpx.z, -dpx.y) * scale, vec2<f32>(dpy.z, -dpy.y) * scale);
        ratio += d.ratio * w.y;
        tilt += vec3<f32>(0.0, d.tilt.y, d.tilt.x) * w.y;
        h += d.h * w.y;
        ao += d.ao * w.y;
        used += w.y;
    }
    var r: BarkSurface;
    r.ratio = ratio / used;
    r.normal = normalize(nl + tilt / used);
    r.h = h / used;
    r.ao = ao / used;
    return r;
}

// ==== bark
            let reach = ub_reach();
            if leaf < 0.98 && eye < reach {
                let layer = bark_layer(in.kind, in.at);
                // Each tree's bark is moved by its own offset, so a row of
                // oaks is not one trunk stamped (no reads, one hash).
                let b = bark_surface(layer, in.local + bark_offset(in.at), nl, dpx, dpy);
                // The bark fades in as it comes within reach, not at a line.
                let rf = 1.0 - smoothstep(0.6 * reach, reach, eye);
                // The furrows are dark: the low parts of the kit's relief, and
                // its occlusion, deepen the grooves.
                let furrow = 0.45 + 0.55 * smoothstep(0.08, 0.6, b.h);
                var bark = muted(b.ratio, gm_chroma(u32(layer))) * (furrow * mix(1.0, b.ao, 0.5));
                // Moss on the lower trunk, in the furrows: a band that thins
                // upward, weighed by how low the relief is, in clumps, thicker
                // on some trees than others (the moss-grown bark has its own).
                let band = 1.0 - smoothstep(0.1, 1.3, in.local.y);
                let crev = 1.0 - smoothstep(0.1, 0.5, b.h);
                let clump = smoothstep(0.3, 0.7, vnoise(in.local.xz * 4.0 + vec2<f32>(in.local.y * 1.5, 7.0)));
                let mossy = 0.3 + 0.7 * hash2(in.at * 5.1 + vec2<f32>(2.0, 9.0));
                let own = select(1.0, 0.35, layer == UB_MOSS);
                let moss_k = band * mix(0.2, 1.0, crev) * clump * mossy * own;
                bark = mix(bark, vec3<f32>(0.62, 1.3, 0.42) * (0.55 + 0.7 * b.h), moss_k * 0.75);
                bark = mix(vec3<f32>(1.0), bark, rf);
                ratio = mix(bark, ratio, leaf);
                detailed = normalize(mix(mix(nl, b.normal, rf), detailed, leaf));
            }
// ==== foot
    // Where a rock or a trunk meets the ground, soil has gathered against it
    // and it is shut off from the sky, so it sits in the earth instead of
    // standing on it. Near and far alike (inside the detail's reach it would
    // pop). A trunk's foot is wider, with litter in it, and only where the
    // surface is bark.
    if in.kind >= DETAIL_STONE {
        // The hue of the rock the land and the altitude name (the cliffs' own
        // choice, `ur_land`), at the stone's own brightness: at every
        // distance, since it reads no texture and a hue that began at the
        // detail's reach would be a ring on the ground. Less of it under
        // Clarity, where the cliffs take the palette's stone back.
        let hue = ur_stone_hue(ur_land(in.at), height_at(in.at) / g.map.y);
        albedo = albedo * mix(vec3<f32>(1.0), hue, 0.85 * select(1.0, 0.4, g.quality.y > 0.5));
        let foot = 1.0 - smoothstep(0.0, STONE_FOOT, in.local.y);
        if foot > 0.0 {
            let soil = srgb_to_linear(vec3<f32>(0.32, 0.23, 0.14)) * (0.6 + 0.8 * vnoise(in.local.xz * 9.0));
            albedo = mix(albedo, soil, foot * 0.55) * (1.0 - 0.3 * foot);
        }
    } else if in.kind != DETAIL_NONE && in.kind != DETAIL_FOLIAGE {
        let foot = (1.0 - smoothstep(0.0, UB_FOOT, in.local.y)) * (1.0 - in.leaf);
        if foot > 0.0 {
            let litter = srgb_to_linear(vec3<f32>(0.3, 0.21, 0.12)) * (0.55 + 0.9 * vnoise(in.local.xz * 11.0 + vec2<f32>(3.0, 8.0)));
            albedo = mix(albedo, litter, foot * 0.6) * (1.0 - 0.35 * foot);
        }
    }
