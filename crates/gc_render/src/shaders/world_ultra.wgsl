// The Ultra ground (docs/31-surface-detail.md, "Ultra textures, stage 1").
//
// This file is not a shader by itself. `ground_ultra::world_source` puts it
// into a copy of world.wgsl: the "functions" section is appended, and each
// other section replaces the piece of `ground_material` named in
// ground_ultra.rs, so the Standard shader (Battery, Balanced, High) is not
// touched and costs nothing for what only Ultra does. The material table
// (`gm_mean`, `gm_chroma`, `gm_own`, `gm_tile`, `gm_normal`, `gm_k`) is
// written in front of it from the pack.

// ==== functions
// ---------------------------------------------------------------- Ultra ground
//
// Thirteen 1K kits in two texture arrays: array A (`ground_color`) holds the
// albedo with the height in alpha, array B (`ground_normal`) the normal's x
// and y, the roughness and the occlusion. Layer numbers are the pack's:
//   0 grass, 1 soil, 2 meadow, 3 forest soil, 4 litter, 5 mud, 6 gravel,
//   7 highland earth, 8 moss, 9 sand, 10 snow, 11 worn path, 12 rock.
// Each ground pixel takes the (at most three) layers its priors name,
// blended by height: grass tufts break over soil, pebbles poke through mud.

const UG_STRETCH: f32 = 0.65;
// The lookups' screen derivatives are scaled by this, a third of a mip finer
// than the plain choice: with 16x anisotropy the extra grain costs little and
// keeps a lawn from looking softer than the Standard path's at the same range.
const UG_SHARP: f32 = 0.8;
// How far (in prior and height) a layer may fall behind the top one and
// still show: the width of the blend.
const UG_DEPTH: f32 = 0.22;
// Far ground: a pixel that covers many texels sees only the lookup's mip
// mean, so the second (anti-tiling) lookup and the heights fade out over
// UG_FAR texels a pixel, and the normal map over UG_FAR_N, where the mips have
// all but flattened them. Strategy views are made of such pixels.
const UG_FAR: vec2<f32> = vec2<f32>(2.0, 6.0);
const UG_FAR_N: vec2<f32> = vec2<f32>(2.5, 6.0);
// The tile (world tiles a texture) the ground's far test is made on: one for
// every kit, so the test does not jump where the top layer changes from one
// kit to another (the kits' tiles are 2 to 5, most are 4).
const UG_TILE_FAR: f32 = 4.0;
// What the sampler resolves: with 16x anisotropy a footprint is cut to a
// sixteenth along its long side.
const UG_ANISO: f32 = 16.0;
const UG_SIDE: f32 = 1024.0;
const ROCK_LAYER: i32 = 12;
const GM_ROCK: u32 = 12u;

// How much of the turned lookup at `p` (x, z) a layer uses: exactly 0 or 1
// over a little under half the ground, a wider window than the Standard path's.
fn ug_blend(p: vec2<f32>) -> f32 {
    return smoothstep(0.2, 0.8, vnoise(p * 0.045 + vec2<f32>(5.0, 17.0)));
}

// Variation on the scale of the lawn, from noise alone: about 33 and 90 tiles.
fn ug_macro(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(nz(p * 0.03 + vec2<f32>(3.0, 41.0)), nz(p * 0.011 + vec2<f32>(19.0, 7.0)));
}

// How far a lookup is (0 near, 1 far) from the texels one pixel covers
// (`ux`, `uy` are the lookup's derivatives in tiles) and a fade window. The
// footprint is what the anisotropic sampler still has to average: its short
// side, or a sixteenth of its long side where that is more. At a grazing angle
// (first person) the long side alone would call detail far that the sampler
// resolves.
fn ug_far(ux: vec2<f32>, uy: vec2<f32>, win: vec2<f32>) -> f32 {
    let a = length(ux) * UG_SIDE;
    let b = length(uy) * UG_SIDE;
    return smoothstep(win.x, win.y, max(min(a, b), max(a, b) / UG_ANISO));
}

// One layer of array A at `p`: its colour (linear, the two lookups blended
// about the layer's mean so the contrast is kept) and its height.
fn ug_color(layer: i32, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m0: f32) -> vec4<f32> {
    let inv = 1.0 / gm_tile(u32(layer));
    let flip = vec2<f32>(1.0, -1.0);
    let uv = p * flip * inv;
    let ux = dx * flip * inv * UG_SHARP;
    let uy = dy * flip * inv * UG_SHARP;
    let m = m0 * (1.0 - ug_far(ux, uy, UG_FAR));
    var a = vec4<f32>(0.0);
    if m < 1.0 {
        a = textureSampleGrad(ground_color, rock_sampler, uv, layer, ux, uy);
    }
    var b = vec4<f32>(0.0);
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        b = textureSampleGrad(ground_color, rock_sampler, turn * uv + vec2<f32>(0.31, 0.57), layer, turn * ux, turn * uy);
    }
    let mean = gm_mean(u32(layer));
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    let c = max(mean + (mix(a.rgb, b.rgb, m) - mean) * k, vec3<f32>(0.0));
    return vec4<f32>(c, mix(a.w, b.w, m));
}

// One layer of array B at `p`: the surface's tilt (x and z of the normal
// over its y, scaled by the layer's strength), the roughness and the occlusion.
fn ug_normal(layer: i32, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m0: f32) -> vec4<f32> {
    let inv = 1.0 / gm_tile(u32(layer));
    let flip = vec2<f32>(1.0, -1.0);
    let uv = p * flip * inv;
    let ux = dx * flip * inv * UG_SHARP;
    let uy = dy * flip * inv * UG_SHARP;
    let far = ug_far(ux, uy, UG_FAR_N);
    if far >= 1.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let m = m0 * (1.0 - ug_far(ux, uy, UG_FAR));
    var a = vec4<f32>(0.5, 0.5, 0.0, 1.0);
    if m < 1.0 {
        a = textureSampleGrad(ground_normal, rock_sampler, uv, layer, ux, uy);
    }
    var b = vec4<f32>(0.5, 0.5, 0.0, 1.0);
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        b = textureSampleGrad(ground_normal, rock_sampler, turn * uv + vec2<f32>(0.31, 0.57), layer, turn * ux, turn * uy);
    }
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    // The turned lookup's tilt turns back with it.
    let tilt = mix(a.xy * 2.0 - 1.0, GROUND_TURN * (b.xy * 2.0 - 1.0), m) * (k * gm_normal(u32(layer)));
    return vec4<f32>(tilt * (1.0 - far), mix(a.z, b.z, m), mix(1.0, mix(a.w, b.w, m), 1.0 - far));
}

// A layer's colour on `base`, the palette's colour there: its light and dark
// and (as much as `chroma` keeps) its hue on the palette, or its own colour
// as far as `own` says. Under Clarity the palette leads, as on the Standard path.
fn ug_albedo(layer: i32, base: vec3<f32>, tex: vec3<f32>) -> vec3<f32> {
    let ratio = min(tex / gm_mean(u32(layer)), vec3<f32>(3.0));
    var chroma = gm_chroma(u32(layer));
    var own = gm_own(u32(layer));
    if g.quality.y > 0.5 {
        chroma = min(chroma, 0.35);
        own = 0.0;
    }
    return mix(base * muted(ratio, chroma), tex, own);
}

// The mud's and the worn track's own earth, as the Standard path paints it
// (soaked ground "has to be plain to see"): the kit adds grain and its light
// and dark to this, not to the grass or soil under it.
fn ug_mud() -> vec3<f32> {
    return srgb_to_linear(vec3<f32>(0.22, 0.17, 0.1));
}
fn ug_track() -> vec3<f32> {
    return srgb_to_linear(vec3<f32>(0.37, 0.29, 0.18));
}

// The colour a layer is made on: the palette's at the pixel, but the mud's
// (`mud` is the damp habitat's green where that is what makes the mud layer)
// for layer 5.
fn ug_base(layer: i32, base: vec3<f32>, mud: vec3<f32>) -> vec3<f32> {
    if layer == 5 {
        return mud;
    }
    return base;
}

struct UgOut {
    col: vec3<f32>,
    tilt: vec2<f32>,
    ao: f32,
};

// What layer `layer` adds at `xz`, given its colour and height `ta` (array A's
// lookup, already made to weigh it). The kits' roughness (array B's z) is not
// used on the ground in stage 1: the ground's stays procedural (wet, snow,
// the faction's land); only the rock takes the kit's.
fn ug_slot(layer: i32, ta: vec4<f32>, base: vec3<f32>, xz: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m: f32) -> UgOut {
    var o: UgOut;
    o.col = ug_albedo(layer, base, ta.rgb);
    let n = ug_normal(layer, xz, dx, dy, m);
    o.tilt = n.xy;
    o.ao = n.w;
    return o;
}

// Rock035 as a plane of the triplanar lookup: like `rock_plane`, with the
// kit's height, from the same arrays as the ground, its two lookups blended
// by `m`. The colour and height come first (two reads at most); the normal
// map (two more) is read only for a plane that ends up showing.
fn rock_plane_ultra(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m0: f32) -> vec4<f32> {
    let s = 1.0 / gm_tile(GM_ROCK);
    let q = uv * s;
    let qx = dx * s;
    let qy = dy * s;
    let m = m0 * (1.0 - ug_far(qx, qy, UG_FAR));
    var a = vec4<f32>(0.0);
    if m < 1.0 {
        a = textureSampleGrad(ground_color, rock_sampler, q, ROCK_LAYER, qx, qy);
    }
    var b = vec4<f32>(0.0);
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        b = textureSampleGrad(ground_color, rock_sampler, turn * q + vec2<f32>(0.31, 0.57), ROCK_LAYER, turn * qx, turn * qy);
    }
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    let mean = gm_mean(GM_ROCK);
    return vec4<f32>(max(mean + (mix(a.rgb, b.rgb, m) - mean) * k, vec3<f32>(0.0)), mix(a.w, b.w, m));
}

struct PlaneN {
    rough: f32,
    tn: vec3<f32>,
};

// The same plane's normal map: its roughness and the surface's normal in the
// plane's own axes (`ng2` the geometric normal's two axes there, `ngn` its
// third).
fn rock_tilt_ultra(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, ng2: vec2<f32>, ngn: f32, m0: f32) -> PlaneN {
    let s = 1.0 / gm_tile(GM_ROCK);
    let q = uv * s;
    let qx = dx * s;
    let qy = dy * s;
    var r: PlaneN;
    // Far off the roughness is the kit's usual and the surface has no tilt.
    let far_n = ug_far(qx, qy, UG_FAR_N);
    if far_n >= 1.0 {
        r.rough = 0.88;
        r.tn = vec3<f32>(ng2, ngn);
        return r;
    }
    let m = m0 * (1.0 - ug_far(qx, qy, UG_FAR));
    var an = vec4<f32>(0.5, 0.5, 0.0, 1.0);
    if m < 1.0 {
        an = textureSampleGrad(ground_normal, rock_sampler, q, ROCK_LAYER, qx, qy);
    }
    var bn = vec4<f32>(0.5, 0.5, 0.0, 1.0);
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        bn = textureSampleGrad(ground_normal, rock_sampler, turn * q + vec2<f32>(0.31, 0.57), ROCK_LAYER, turn * qx, turn * qy);
    }
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    r.rough = mix(mix(an.z, bn.z, m), 0.88, far_n);
    var t = mix(an.xy * 2.0 - 1.0, GROUND_TURN * (bn.xy * 2.0 - 1.0), m) * (k * gm_normal(GM_ROCK)) * (1.0 - far_n);
    t = t * min(1.0, 0.9 / max(length(t), 1e-4));
    r.tn = vec3<f32>(t + ng2, sqrt(1.0 - dot(t, t)) * ngn);
    return r;
}

// Triplanar Rock035 on the Ultra kit: `rock_surface`'s planes, each with the
// anti-tiling lookups and the height, and the planes' weights pushed by it
// (the plane whose relief stands higher takes the pixel, so a diagonal face
// does not smear one plane into another). The albedo is scaled to the
// standard one's mean, which `rock_pattern` reads.
fn rock_surface_ultra(p: vec3<f32>, ng: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> Rock {
    var w = pow(abs(ng), vec3<f32>(4.0));
    w = w / (w.x + w.y + w.z);
    let m = ug_blend(vec2<f32>(p.x + p.y * 0.8, p.z + p.y * 1.3));
    var c0 = vec4<f32>(0.0);
    var c1 = vec4<f32>(0.0);
    var c2 = vec4<f32>(0.0);
    var s = vec3<f32>(-4.0);
    // A plane that stands this far behind the top one cannot show (the
    // heights move a plane's weight by 0.3 at most, a flat far one not at all).
    let rt = 1.0 / gm_tile(GM_ROCK);
    let far = ug_far(vec2<f32>(length(dpx) * rt, 0.0), vec2<f32>(length(dpy) * rt, 0.0), UG_FAR);
    let wmin = max(w.x, max(w.y, w.z)) - (0.5 - 0.3 * far);
    let ax = vec2<f32>(p.z, -p.y);
    let ay = vec2<f32>(p.x, -p.z);
    let az = vec2<f32>(p.x, -p.y);
    let axx = vec2<f32>(dpx.z, -dpx.y);
    let ayx = vec2<f32>(dpx.x, -dpx.z);
    let azx = vec2<f32>(dpx.x, -dpx.y);
    let axy = vec2<f32>(dpy.z, -dpy.y);
    let ayy = vec2<f32>(dpy.x, -dpy.z);
    let azy = vec2<f32>(dpy.x, -dpy.y);
    if w.x > 0.04 && w.x >= wmin {
        c0 = rock_plane_ultra(ax, axx, axy, m);
        s.x = w.x + 0.3 * mix(0.5, c0.w, 1.0 - far);
    }
    if w.y > 0.04 && w.y >= wmin {
        c1 = rock_plane_ultra(ay, ayx, ayy, m);
        s.y = w.y + 0.3 * mix(0.5, c1.w, 1.0 - far);
    }
    if w.z > 0.04 && w.z >= wmin {
        c2 = rock_plane_ultra(az, azx, azy, m);
        s.z = w.z + 0.3 * mix(0.5, c2.w, 1.0 - far);
    }
    let top = max(s.x, max(s.y, s.z));
    var u = max(s - vec3<f32>(top - 0.2), vec3<f32>(0.0));
    u = u / (u.x + u.y + u.z);
    var col = vec3<f32>(0.0);
    var nn = vec3<f32>(0.0);
    var rough = 0.0;
    // Each plane that carries weight adds its colour; the normal map is read
    // for the ones above 0.03, and the others take the geometric normal.
    if u.x > 0.0 {
        col += c0.rgb * u.x;
        if u.x > 0.03 {
            let t = rock_tilt_ultra(ax, axx, axy, ng.zy, ng.x, m);
            nn += t.tn.zyx * u.x;
            rough += t.rough * u.x;
        } else {
            nn += ng * u.x;
            rough += 0.88 * u.x;
        }
    }
    if u.y > 0.0 {
        col += c1.rgb * u.y;
        if u.y > 0.03 {
            let t = rock_tilt_ultra(ay, ayx, ayy, ng.xz, ng.y, m);
            nn += t.tn.xzy * u.y;
            rough += t.rough * u.y;
        } else {
            nn += ng * u.y;
            rough += 0.88 * u.y;
        }
    }
    if u.z > 0.0 {
        col += c2.rgb * u.z;
        if u.z > 0.03 {
            let t = rock_tilt_ultra(az, azx, azy, ng.xy, ng.z, m);
            nn += t.tn.xyz * u.z;
            rough += t.rough * u.z;
        } else {
            nn += ng * u.z;
            rough += 0.88 * u.z;
        }
    }
    var r: Rock;
    r.albedo = col * (0.0095 / luma(gm_mean(GM_ROCK)));
    r.rough = rough;
    r.n = normalize(nn);
    return r;
}

// ==== declare
    var nd = n;
    var wet = 0.0;
    // The height of the layer under the surface, for snow and marks to be
    // laid against (0 to 1).
    var ug_h = 0.5;
// ==== detail
        let grassy = grass_in * (1.0 - dry_in) * (1.0 - fringe * 0.7);
        let base = albedo;
        let um = ug_blend(xz);
        let mac = ug_macro(xz);
        var pat = 0u;
        var hg = Habitat(vec3<f32>(0.0), 0.0, 0.0);
        if has_look {
            pat = look & 15u;
            if pat > 0u {
                hg = habitat_ground(pat, xz, pixel);
            }
        }
        // Layer 5 is mud (brown) or, under the damp habitat, the damp's green.
        var mudb = ug_mud();
        if pat == GROUND_DAMP {
            mudb = hg.albedo;
        }
        // What each layer would be, from what the map already says (the
        // palette's bands, the habitat, the season, the shore): the layers
        // the habitats name, then the palette's own share of what is left.
        var pri: array<f32, 12>;
        switch pat {
            case GROUND_LITTER: { pri[4] = clamp(hg.k * 2.2, 0.0, 1.0); }
            case GROUND_MUD: { pri[5] = clamp(hg.k * 1.25, 0.0, 1.0); }
            case GROUND_DAMP: { pri[5] = hg.k * 2.0; }
            case GROUND_GRAVEL: { pri[6] = clamp(hg.k * 1.2, 0.0, 1.0); }
            case GROUND_MOSS: { pri[8] = clamp(hg.k * 1.8, 0.0, 1.0); }
            case GROUND_BOG: { pri[8] = hg.k * 0.5; }
            case GROUND_RIPPLE: { pri[9] = hg.k * 0.7; }
            case GROUND_HEATHER, GROUND_STRAW, GROUND_FLOWERS: { pri[2] = hg.k * 0.6; }
            default: {}
        }
        let left = 1.0 - min(pri[2] + pri[4] + pri[5] + pri[6] + pri[8] + pri[9], 0.95);
        // Patches of meadow in a lawn, and more of it in a dry season.
        let meadow = clamp(parched * 0.9 + smoothstep(0.6, 0.85, mac.x) * 0.3, 0.0, 1.0);
        pri[0] = grassy * (1.0 - meadow) * left;
        pri[2] += grassy * meadow * left;
        let bare = (1.0 - grassy) * left;
        let forest = clamp(fringe * 0.9 + smoothstep(0.5, 0.8, mac.y) * 0.5, 0.0, 1.0);
        let ridge = smoothstep(0.62, 0.78, h);
        pri[7] = bare * dry_in * (1.0 - ridge);
        pri[6] += bare * ridge * 0.7;
        pri[1] = bare * (1.0 - dry_in) * (1.0 - forest);
        pri[3] = bare * (1.0 - dry_in) * forest;
        // Sand on the flat ground by water, and under it (only where it can
        // be: not on a slope, not on what mud or moss already holds).
        if ground < g.ext.y + 0.7 && slope < 0.16 && pri[5] + pri[8] < 1.0 {
            let above = ground - water_surface(xz);
            let shore = (1.0 - smoothstep(0.1, 0.55, above)) * (1.0 - smoothstep(0.05, 0.16, slope));
            let sand = shore * (1.0 - clamp(pri[5] + pri[8], 0.0, 1.0));
            if sand > 0.0 {
                for (var l = 0; l < 12; l++) {
                    pri[l] = pri[l] * (1.0 - sand * 0.95);
                }
                pri[9] = max(pri[9], sand);
            }
        }
        // The three biggest.
        var li = vec3<i32>(-1, -1, -1);
        var lw = vec3<f32>(0.0);
        for (var l = 0; l < 12; l++) {
            let v = pri[l];
            if v > 0.02 {
                if v > lw.x {
                    li = vec3<i32>(l, li.x, li.y);
                    lw = vec3<f32>(v, lw.x, lw.y);
                } else if v > lw.y {
                    li = vec3<i32>(li.x, l, li.y);
                    lw = vec3<f32>(lw.x, v, lw.y);
                } else if v > lw.z {
                    li.z = l;
                    lw.z = v;
                }
            }
        }
        var stony = 0.0;
        if li.x >= 0 {
            // Colour and height of each: the blend is by prior plus height.
            // Far off the heights do not show and the minor layers are not
            // looked up: the weights are the priors', as far as `far` says.
            let far = ug_far(dpx.xz / UG_TILE_FAR * UG_SHARP, dpy.xz / UG_TILE_FAR * UG_SHARP, UG_FAR);
            let own_h = 1.0 - far;
            var ta0 = ug_color(li.x, xz, dpx.xz, dpy.xz, um);
            var ta1 = vec4<f32>(0.0);
            var ta2 = vec4<f32>(0.0);
            let top_far = lw.x + gm_k(u32(li.x)) * 0.5 - UG_DEPTH;
            var s = vec3<f32>(lw.x + gm_k(u32(li.x)) * mix(0.5, ta0.w, own_h), -4.0, -4.0);
            // Where the heights are gone a layer's score is its prior plus
            // half its k: one that falls short of the top layer's by more than
            // the blend's width has no weight and is not read.
            if li.y >= 0 && (far < 1.0 || lw.y + gm_k(u32(li.y)) * 0.5 >= top_far) {
                ta1 = ug_color(li.y, xz, dpx.xz, dpy.xz, um);
                s.y = lw.y + gm_k(u32(li.y)) * mix(0.5, ta1.w, own_h);
            }
            if li.z >= 0 && (far < 1.0 || lw.z + gm_k(u32(li.z)) * 0.5 >= top_far) {
                ta2 = ug_color(li.z, xz, dpx.xz, dpy.xz, um);
                s.z = lw.z + gm_k(u32(li.z)) * mix(0.5, ta2.w, own_h);
            }
            let top = max(s.x, max(s.y, s.z));
            var wt = max(s - vec3<f32>(top - UG_DEPTH), vec3<f32>(0.0));
            wt = wt / (wt.x + wt.y + wt.z);
            var col = vec3<f32>(0.0);
            var tilt = vec2<f32>(0.0);
            var ao = 0.0;
            var seen = 0.0;
            var hh = 0.0;
            if wt.x > 0.03 {
                let o = ug_slot(li.x, ta0, ug_base(li.x, base, mudb), xz, dpx.xz, dpy.xz, um);
                col += o.col * wt.x;
                tilt += o.tilt * wt.x;
                ao += o.ao * wt.x;
                seen += wt.x;
            }
            if wt.y > 0.03 {
                let o = ug_slot(li.y, ta1, ug_base(li.y, base, mudb), xz, dpx.xz, dpy.xz, um);
                col += o.col * wt.y;
                tilt += o.tilt * wt.y;
                ao += o.ao * wt.y;
                seen += wt.y;
            }
            if wt.z > 0.03 {
                let o = ug_slot(li.z, ta2, ug_base(li.z, base, mudb), xz, dpx.xz, dpy.xz, um);
                col += o.col * wt.z;
                tilt += o.tilt * wt.z;
                ao += o.ao * wt.z;
                seen += wt.z;
            }
            hh = (ta0.w * wt.x + ta1.w * wt.y + ta2.w * wt.z);
            ug_h = hh;
            stony = pri[4] + pri[6] + pri[9] * 0.9;
            let lawn = 1.0 + (mac.x - 0.5) * 0.16 + (mac.y - 0.5) * 0.16;
            // A little of the kit's occlusion, for the crevices.
            albedo = col / seen * lawn * mix(1.0, ao / seen, 0.4);
            // The surface, tilted by the ground's normal map (whiteout blend,
            // the map's plane being the ground's); steeper ground takes less
            // of it, so it cannot turn the normal over.
            let tl = tilt / seen;
            nd = normalize(vec3<f32>(n.x + tl.x * n.y, n.y, n.z + tl.y * n.y));
        }
        // Pebbles and grit near the eye (nothing is worked out from far off,
        // or from a high camera). Their bumps are put on the normal after
        // the faction lands, which cover them. The gravel and litter layers
        // carry their own, and sand is fine, so the grit's share falls there.
        if pixel < GRIT_FAR && g.camera_pos.y - world.y < GRIT_EYE_HEIGHT {
            let bit = close_grit(albedo, xz, pixel, (1.0 - grassy * 0.85) * (1.0 - 0.6 * clamp(stony, 0.0, 1.0)));
            albedo = bit.albedo;
            grit_tilt = bit.tilt * n.y;
        }

        // The habitat's ground over it where the layers do not stand for it:
        // bog pools, flowers, heather and the like; the mud's pools.
        if pat > 0u {
            switch pat {
                case GROUND_LITTER, GROUND_GRAVEL, GROUND_MOSS: {}
                case GROUND_MUD: {
                    let pool = clamp((hg.wet - 0.3) / 0.6, 0.0, 1.0);
                    albedo = mix(albedo, srgb_to_linear(vec3<f32>(0.1, 0.1, 0.09)), pool * 0.7 * hg.k);
                    wet = hg.wet;
                }
                case GROUND_DAMP: { wet = hg.wet; }
                default: {
                    albedo = mix(albedo, hg.albedo, hg.k);
                    wet = hg.wet;
                }
            }
        }
// ==== mud
            let mud = habitat_ground(GROUND_MUD, xz, pixel);
            let mt = ug_color(5, xz, dpx.xz, dpy.xz, ug_blend(xz));
            let mud_pool = clamp((mud.wet - 0.3) / 0.6, 0.0, 1.0);
            let mud_col = mix(ug_albedo(5, ug_mud(), mt.rgb), srgb_to_linear(vec3<f32>(0.1, 0.1, 0.09)), mud_pool * 0.7);
            // Mud fills the low parts of what is under it first.
            let mud_k = smoothstep(0.1, 0.9, soaked * mud.k + (mt.w - ug_h) * 0.4 * soaked);
            albedo = mix(albedo, mud_col, mud_k);
            wet = max(wet, soaked * mud.wet);
// ==== worn
        if worn > 0.0 {
            // The path's own earth, its pebbles standing out of the ground
            // where the track is thin.
            let pt = ug_color(11, xz, dpx.xz, dpy.xz, ug_blend(xz));
            let path_col = ug_albedo(11, ug_track(), pt.rgb) * grit;
            let path_k = smoothstep(0.1, 0.9, worn + (pt.w - ug_h) * 0.35 * worn) * 0.9;
            albedo = mix(albedo, path_col, path_k);
        }
// ==== snow
        // The snow's own texture, thin where what lies under it stands up:
        // tufts and pebbles show through a light fall.
        // Nothing is looked up where none shows (faction land, steep ground,
        // wet ground and water).
        if cover > 0.0 {
            let sn = ug_color(10, xz, dpx.xz, dpy.xz, ug_blend(xz));
            let snow_col = SNOW_ALBEDO * muted(min(sn.rgb / gm_mean(10u), vec3<f32>(3.0)), 0.5);
            let snow_k = smoothstep(0.15, 0.85, cover + (sn.w - ug_h) * 0.45) * min(cover * 5.0, 1.0);
            albedo = mix(albedo, snow_col, snow_k * 0.95);
            nd = normalize(mix(nd, vec3<f32>(0.0, 1.0, 0.0), cover * 0.5));
        }
// ==== rock
        let r = rock_surface_ultra(world, n, dpx, dpy);
