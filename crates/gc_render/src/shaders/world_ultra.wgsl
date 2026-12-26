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
// Stage 3: the scenery pack's seven kits are layers 13 to 19 of the same arrays
// (layer 12, Rock035, is the stage 1 rock and no longer drawn on Ultra).
// Rock kits: 13 slate, 14 strata (grey lichen), 15 sandstone, 16 mossy rock.
// (Bark kits 17 to 19 are the scenery's: scenery_ultra.wgsl.)
const UR_KIT0: i32 = 13;

// How much of the turned lookup at `p` (x, z) a layer uses: exactly 0 or 1
// over a little under half the ground, a wider window than the Standard path's.
fn ug_blend(p: vec2<f32>) -> f32 {
    return smoothstep(0.2, 0.8, read_noise(p * 0.045 + vec2<f32>(5.0, 17.0)));
}

// Variation on the scale of the lawn, from noise alone: about 33 and 90 tiles.
fn ug_macro(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(read_nz(p * 0.03 + vec2<f32>(3.0, 41.0)), read_nz(p * 0.011 + vec2<f32>(19.0, 7.0)));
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

// The mip of a level lookup made along the view: the footprint's geometric
// mean (a level lookup has no anisotropic taps, and the anisotropy-reduced
// footprint `ug_far` measures would pick a level too fine along the view and
// shimmer).
fn ug_lod_iso(ux: vec2<f32>, uy: vec2<f32>) -> f32 {
    // The side as uploaded: the lighter presets halve it.
    let side = f32(textureDimensions(ground_color).x);
    let a = length(ux) * side;
    let b = length(uy) * side;
    return log2(max(sqrt(a * b), 1.0));
}

// The anti-tiling blend `ug_color` makes a layer's lookup with at this
// footprint: `m0` less what the far fade takes (the height the relief marches
// must be the one drawn).
fn ug_blend_near(layer: i32, dx: vec2<f32>, dy: vec2<f32>, m0: f32) -> f32 {
    let inv = 1.0 / gm_tile(u32(layer));
    return m0 * (1.0 - ug_far(dx * inv * UG_SHARP, dy * inv * UG_SHARP, UG_FAR));
}

// Put layer `l` of weight `v` among the three biggest, `li` and `lw`, the
// biggest first; of equals the one that came first stays ahead.
fn ug_rank(li: ptr<function, vec3<i32>>, lw: ptr<function, vec3<f32>>, l: i32, v: f32) {
    if v <= 0.02 {
        return;
    }
    let i = *li;
    let w = *lw;
    if v > w.x {
        *li = vec3<i32>(l, i.x, i.y);
        *lw = vec3<f32>(v, w.x, w.y);
    } else if v > w.y {
        *li = vec3<i32>(i.x, l, i.y);
        *lw = vec3<f32>(w.x, v, w.y);
    } else if v > w.z {
        *li = vec3<i32>(i.x, i.y, l);
        *lw = vec3<f32>(w.x, w.y, v);
    }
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

// ------------------------------------------------------------ Ultra relief
//
// Stage 2 (docs/31-surface-detail.md, "Ultra textures, stage 2"): the kits'
// heights, already in array A's alpha, make the ground near the eye stand in
// relief. Ground within a few tiles of a low eye is shifted along the view
// by a small ray march through the dominant layer's height; the shift moves
// only the lookups' position (never `world`, so shadows, fog, water depth
// and foam do not see it) and the near-eye grit with it. The height also
// darkens the hollows between pebbles and clods. Rock near the eye takes a
// one-step offset on its dominant plane. `g.ext.z` is the dev switch (0 is
// off, and then nothing here runs and the pixel takes stage 1's path: the
// lookups at the ground's own xz, no cavity).

// Where a pixel's footprint (tiles of ground a pixel covers, at 720 lines;
// `g.ext.w` scales it for the world image's real height, so the zone covers
// the same share of the screen at every resolution) is this small the relief
// is full, and it fades out to nothing at the larger.
const UR_PIXEL: vec2<f32> = vec2<f32>(0.01, 0.03);
// The eye's height over the ground (tiles) the relief fades out over: a
// hero's eye is 1 to 2.5 (the ride's is 2.5, a hill's valley a little more);
// the strategy camera's closest zoom (14 tiles out at 30 degrees) is 7, so
// it is outside the zone and pays nothing.
const UR_EYE: vec2<f32> = vec2<f32>(3.0, 5.0);
// Rock: the eye's distance (tiles) over which its offset fades out (on top of
// the same pixel and eye-height fades as the ground's).
const UR_ROCK_DIST: vec2<f32> = vec2<f32>(12.0, 20.0);
// Two layers whose priors are this close (the dominant's lead over the
// second) take no relief: the dominant layer is picked by a hard comparison,
// and its march and its cavity would jump where two priors cross.
const UR_LEAD: f32 = 0.12;
// A view this flat (y of the unit vector to the eye) takes the shift of one
// this steep: the ground's shift is at most 1 / 0.3 times the depth, so a
// grazing view cannot swim or tear.
const UR_GRAZE: f32 = 0.3;
// Height taps of the ground's march, from the fewest (at the edge of the
// zone, where the shift is small) to the most (it stops at the first
// surface; a secant follows, with no more taps).
const UR_STEPS_MIN: f32 = 3.0;
const UR_STEPS_MAX: i32 = 6;
// The cavity is looked up where the relief is at least this strong.
const UR_CAV_FROM: f32 = 0.25;
// How much the height's hollows (the height under its own blur) darken the
// albedo (less under Clarity, where the palette leads and the kit's own
// contrast is held down). There is no ambient half: bare ground is lit by
// `shade`, which has no occlusion term, so one would show on faction land and
// wet ground only, with a seam where those begin.
const UR_CAV_GAIN: f32 = 3.0;
const UR_CAV_ALBEDO: f32 = 0.6;
const UR_CAV_CLARITY: f32 = 0.5;

// How deep the kit's relief goes (tiles, from its top to its lowest). A tile
// of a kit is 2 to 5 tiles of ground across, so 0.06 to 0.1 is a pebble's or a
// clod's height at about 1 cm in 10 of its width: the first tuning, 0.02 to
// 0.04, moved the lookups by less than a pixel at three paces and did not show.
fn ur_amp(layer: i32) -> f32 {
    switch layer {
        case 0: { return 0.06; }
        case 1: { return 0.085; }
        case 2: { return 0.07; }
        case 3: { return 0.09; }
        case 4: { return 0.09; }
        case 5: { return 0.06; }
        case 6: { return 0.105; }
        case 7: { return 0.085; }
        case 8: { return 0.085; }
        case 9: { return 0.035; }
        case 10: { return 0.04; }
        case 11: { return 0.07; }
        default: { return 0.1; }
    }
}

// How much relief the ground at `world` takes, 0 to 1: by the pixel's
// footprint, the eye's height and the ground's slope (the march treats the
// ground as flat), and 0 with the dev switch off.
fn ur_zone(world: vec3<f32>, pixel: f32, slope: f32) -> f32 {
    if g.ext.z < 0.5 {
        return 0.0;
    }
    return ur_near(world, pixel) * (1.0 - smoothstep(0.04, 0.14, slope));
}

// The footprint's and the eye's height's share of the zone, for the ground and
// the rock alike (`pixel` in tiles, as the pixel's own, not yet scaled).
fn ur_near(world: vec3<f32>, pixel: f32) -> f32 {
    let eye = g.camera_pos.y - world.y;
    return (1.0 - smoothstep(UR_PIXEL.x, UR_PIXEL.y, pixel * g.ext.w))
        * (1.0 - smoothstep(UR_EYE.x, UR_EYE.y, eye));
}

// A kit's height at the texture position `q` (a repeat is 1) from the mip
// `lod`, its two anti-tiling lookups blended by `m` as `ug_color` does. A
// level lookup: no anisotropic taps, so a march costs one cheap read a step.
fn ug_height(layer: i32, q: vec2<f32>, lod: f32, m: f32) -> f32 {
    var a = 0.0;
    if m < 1.0 {
        a = textureSampleLevel(ground_color, rock_sampler, q, layer, lod).w;
    }
    var b = 0.0;
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        b = textureSampleLevel(ground_color, rock_sampler, turn * q + vec2<f32>(0.31, 0.57), layer, lod).w;
    }
    return mix(a, b, m);
}

// The ground's relief: how far down the layer's relief (0 its top, 1 its
// lowest) the view ray from the eye meets the surface. `total` is how far in
// tiles (x, z) the ray moves between the top and the bottom. A linear search
// of `steps` (a fraction: the step's length is 1 / steps, the last one stops
// at the bottom, so the grid, and with it the result, changes continuously
// with the zone) height taps that stops at the first one under the surface,
// then the crossing is found between it and the one before by a secant (no
// more taps: a second one at the secant's end was tried and cost a tenth of a
// frame for a shift the stills do not show).
fn ug_march(layer: i32, xz: vec2<f32>, total: vec2<f32>, lod: f32, m: f32, steps: f32) -> f32 {
    let inv = 1.0 / gm_tile(u32(layer));
    let flip = vec2<f32>(1.0, -1.0);
    var t_prev = 0.0;
    // Where the ray is above the surface this is negative.
    var d_prev = ug_height(layer, xz * flip * inv, lod, m) - 1.0;
    if d_prev >= 0.0 {
        return 0.0;
    }
    let dt = 1.0 / steps;
    for (var i = 1; i <= UR_STEPS_MAX; i++) {
        let t = min(f32(i) * dt, 1.0);
        let d = ug_height(layer, (xz + total * t) * flip * inv, lod, m) - (1.0 - t);
        if d >= 0.0 {
            return mix(t_prev, t, -d_prev / max(d - d_prev, 1e-4));
        }
        t_prev = t;
        d_prev = d;
        if t >= 1.0 {
            break;
        }
    }
    return 1.0;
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
    if REAL && g.quality.y < 0.5 {
        // The scan leads: more of its own light and dark, and its own colour.
        let r = pow(ratio, vec3<f32>(1.35));
        return mix(base * muted(r, max(chroma, 0.7)), tex * 0.75, max(own, 0.3));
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
    if REAL && layer == 4 {
        o.col = real_earth(o.col) * 1.1;
    }
    let n = ug_normal(layer, xz, dx, dy, m);
    o.tilt = n.xy;
    o.ao = n.w;
    return o;
}

// Rock035 as a plane of the triplanar lookup: like `rock_plane`, with the
// kit's height, from the same arrays as the ground, its two lookups blended
// by `m`. The colour and height come first (two reads at most); the normal
// map (two more) is read only for a plane that ends up showing.
fn rock_plane_ultra(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m0: f32) -> vec4<f32> {
    let s = 1.0 / gm_tile(u32(layer));
    let q = uv * s;
    let qx = dx * s;
    let qy = dy * s;
    let m = m0 * (1.0 - ug_far(qx, qy, UG_FAR));
    var a = vec4<f32>(0.0);
    if m < 1.0 {
        a = textureSampleGrad(ground_color, rock_sampler, q, layer, qx, qy);
    }
    var b = vec4<f32>(0.0);
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        b = textureSampleGrad(ground_color, rock_sampler, turn * q + vec2<f32>(0.31, 0.57), layer, turn * qx, turn * qy);
    }
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    let mean = gm_mean(u32(layer));
    return vec4<f32>(max(mean + (mix(a.rgb, b.rgb, m) - mean) * k, vec3<f32>(0.0)), mix(a.w, b.w, m));
}

// The rock's cracks and pits (low in the kit's height) are darker near the eye.
fn ur_rock_cav(h: f32, rz: f32) -> f32 {
    let held = select(1.0, UR_CAV_CLARITY, g.quality.y > 0.5);
    return mix(1.0, 0.55 + 0.45 * smoothstep(0.05, 0.55, h), rz * held);
}

struct PlaneN {
    rough: f32,
    tn: vec3<f32>,
};

// The same plane's normal map: its roughness and the surface's normal in the
// plane's own axes (`ng2` the geometric normal's two axes there, `ngn` its
// third).
fn rock_tilt_ultra(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, ng2: vec2<f32>, ngn: f32, m0: f32) -> PlaneN {
    let s = 1.0 / gm_tile(u32(layer));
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
        an = textureSampleGrad(ground_normal, rock_sampler, q, layer, qx, qy);
    }
    var bn = vec4<f32>(0.5, 0.5, 0.0, 1.0);
    if m > 0.0 {
        let turn = GROUND_TURN * UG_STRETCH;
        bn = textureSampleGrad(ground_normal, rock_sampler, turn * q + vec2<f32>(0.31, 0.57), layer, turn * qx, turn * qy);
    }
    let k = 1.0 / sqrt((1.0 - m) * (1.0 - m) + m * m);
    r.rough = mix(mix(an.z, bn.z, m), 0.88, far_n);
    var t = mix(an.xy * 2.0 - 1.0, GROUND_TURN * (bn.xy * 2.0 - 1.0), m) * (k * gm_normal(u32(layer))) * (1.0 - far_n);
    t = t * min(1.0, 0.9 / max(length(t), 1e-4));
    r.tn = vec3<f32>(t + ng2, sqrt(1.0 - dot(t, t)) * ngn);
    return r;
}

// What a rock kit gives a pixel: its own colour, roughness, normal and relief
// (0 the lowest, 1 the highest of the kit's height).
struct RockU {
    albedo: vec3<f32>,
    rough: f32,
    n: vec3<f32>,
    h: f32,
};

// Triplanar rock kit `layer` (13 to 16): `rock_surface`'s planes, each with the
// anti-tiling lookups and the height, and the planes' weights pushed by it
// (the plane whose relief stands higher takes the pixel, so a diagonal face
// does not smear one plane into another). The albedo is the kit's own colour.
fn rock_surface_ultra(layer: i32, p: vec3<f32>, ng: vec3<f32>, dpx: vec3<f32>, dpy: vec3<f32>) -> RockU {
    // The planes go by the way the face drawn here lies. The normal is the
    // whole slope's, smoother than its broken face: by that alone a sheer
    // facet of a gentle slope took the ground's plane, drawn out into streaks.
    let face = cross(dpx, dpy);
    let lies = mix(ng, face / max(length(face), 1e-12) * sign(dot(face, ng) + 1e-12), 0.85);
    var w = pow(abs(lies), vec3<f32>(4.0));
    w = w / (w.x + w.y + w.z);
    let m = ug_blend(vec2<f32>(p.x + p.y * 0.8, p.z + p.y * 1.3));
    var c0 = vec4<f32>(0.0);
    var c1 = vec4<f32>(0.0);
    var c2 = vec4<f32>(0.0);
    var s = vec3<f32>(-4.0);
    // A plane that stands this far behind the top one cannot show (the
    // heights move a plane's weight by 0.3 at most, a flat far one not at all).
    let rt = 1.0 / gm_tile(u32(layer));
    let far = ug_far(vec2<f32>(length(dpx) * rt, 0.0), vec2<f32>(length(dpy) * rt, 0.0), UG_FAR);
    let wmin = max(w.x, max(w.y, w.z)) - (0.5 - 0.3 * far);
    var ax = vec2<f32>(p.z + ROCK_SIDE_SHIFT, -p.y);
    var ay = vec2<f32>(p.x, -p.z);
    var az = vec2<f32>(p.x, -p.y);
    let axx = vec2<f32>(dpx.z, -dpx.y);
    let ayx = vec2<f32>(dpx.x, -dpx.z);
    let azx = vec2<f32>(dpx.x, -dpx.y);
    let axy = vec2<f32>(dpy.z, -dpy.y);
    let ayy = vec2<f32>(dpy.x, -dpy.z);
    let azy = vec2<f32>(dpy.x, -dpy.y);
    // Relief: within a few paces of a low eye, and only where a pixel is
    // small, the dominant plane's lookup (a plane that carries over a third
    // of the pixel, fading in from a quarter) is moved along the view by how
    // deep its height says the surface is (one cheap height read, then the
    // lookups as before at the moved place). The shift is the view's own
    // sideways part times the depth (offset limiting: not divided by how
    // steeply the view meets the plane, which would swim on a wall seen along
    // its face).
    let to_eye = g.camera_pos.xyz - p;
    let dist = length(to_eye);
    var rz = 0.0;
    var v = vec3<f32>(0.0);
    var lod_r = 0.0;
    if g.ext.z > 0.5 {
        rz = (1.0 - smoothstep(UR_ROCK_DIST.x, UR_ROCK_DIST.y, dist))
            * ur_near(p, max(length(dpx), length(dpy)));
    }
    var mh = m;
    if rz > 0.0 {
        v = to_eye / max(dist, 1e-3);
        lod_r = ug_lod_iso(vec2<f32>(length(dpx) * rt, 0.0), vec2<f32>(length(dpy) * rt, 0.0));
        mh = m * (1.0 - far);
    }
    let amp = ur_amp(layer) * rz;
    if w.x > 0.04 && w.x >= wmin {
        if rz > 0.0 && w.x > 0.25 {
            let k = (1.0 - ug_height(layer, ax * rt, lod_r, mh)) * amp * smoothstep(0.25, 0.35, w.x);
            ax = ax + vec2<f32>(-v.z, v.y) * k;
        }
        c0 = rock_plane_ultra(layer, ax, axx, axy, m);
        s.x = w.x + 0.3 * mix(0.5, c0.w, 1.0 - far);
    }
    if w.y > 0.04 && w.y >= wmin {
        if rz > 0.0 && w.y > 0.25 {
            let k = (1.0 - ug_height(layer, ay * rt, lod_r, mh)) * amp * smoothstep(0.25, 0.35, w.y);
            ay = ay + vec2<f32>(-v.x, v.z) * k;
        }
        c1 = rock_plane_ultra(layer, ay, ayx, ayy, m);
        s.y = w.y + 0.3 * mix(0.5, c1.w, 1.0 - far);
    }
    if w.z > 0.04 && w.z >= wmin {
        if rz > 0.0 && w.z > 0.25 {
            let k = (1.0 - ug_height(layer, az * rt, lod_r, mh)) * amp * smoothstep(0.25, 0.35, w.z);
            az = az + vec2<f32>(-v.x, v.y) * k;
        }
        c2 = rock_plane_ultra(layer, az, azx, azy, m);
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
        col += c0.rgb * (u.x * ur_rock_cav(c0.w, rz));
        if u.x > 0.03 {
            let t = rock_tilt_ultra(layer, ax, axx, axy, ng.zy, ng.x, m);
            nn += t.tn.zyx * u.x;
            rough += t.rough * u.x;
        } else {
            nn += ng * u.x;
            rough += 0.88 * u.x;
        }
    }
    if u.y > 0.0 {
        col += c1.rgb * (u.y * ur_rock_cav(c1.w, rz));
        if u.y > 0.03 {
            let t = rock_tilt_ultra(layer, ay, ayx, ayy, ng.xz, ng.y, m);
            nn += t.tn.xzy * u.y;
            rough += t.rough * u.y;
        } else {
            nn += ng * u.y;
            rough += 0.88 * u.y;
        }
    }
    if u.z > 0.0 {
        col += c2.rgb * (u.z * ur_rock_cav(c2.w, rz));
        if u.z > 0.03 {
            let t = rock_tilt_ultra(layer, az, azx, azy, ng.xy, ng.z, m);
            nn += t.tn.xyz * u.z;
            rough += t.rough * u.z;
        } else {
            nn += ng * u.z;
            rough += 0.88 * u.z;
        }
    }
    var r: RockU;
    r.albedo = col;
    r.rough = rough;
    r.n = normalize(nn);
    // The relief the pixel stands on, plane by plane as they weigh.
    r.h = c0.w * u.x + c1.w * u.y + c2.w * u.z;
    return r;
}

// ------------------------------------------------------------ Ultra rock kits
//
// Stage 3 (docs/31-surface-detail.md, "Ultra textures, stage 3"): the terrain
// rock is one of four real kits, chosen by the land and the altitude, and
// blended by height where two meet.

// The six lands' ground colours, sRGB bytes: `gc_map::def::Land::colour`, in
// the order of `Land::ALL` (meadow, forest, fen, highland, waste, valley). The
// ground tint is these, averaged over four tiles and blended between texels,
// and a test in ground_ultra.rs holds this table to the lands' own.
const UL_MEADOW: vec3<f32> = vec3<f32>(112.0, 150.0, 70.0) / 255.0;
const UL_FOREST: vec3<f32> = vec3<f32>(72.0, 98.0, 52.0) / 255.0;
const UL_FEN: vec3<f32> = vec3<f32>(104.0, 112.0, 66.0) / 255.0;
const UL_HIGHLAND: vec3<f32> = vec3<f32>(128.0, 120.0, 104.0) / 255.0;
const UL_WASTE: vec3<f32> = vec3<f32>(196.0, 184.0, 150.0) / 255.0;
const UL_VALLEY: vec3<f32> = vec3<f32>(92.0, 156.0, 76.0) / 255.0;

// One line between two lands' colours as a fit for the tint `t`: `best` is
// (the distance squared to the best line so far, how far along it, and the
// kit groups of its two ends: 0 meadow and valley, 1 forest and fen, 2
// highland, 3 waste); the line from `a` (group `ga`) to `b` (`gb`) replaces
// it if it fits better. The first of equal fits wins (every line through a
// land's own colour fits it), so a pure land is one line's end, not noise.
fn ur_fit(best: vec4<f32>, t: vec3<f32>, a: vec3<f32>, ga: f32, b: vec3<f32>, gb: f32) -> vec4<f32> {
    let d = b - a;
    let s = clamp(dot(t - a, d) / dot(d, d), 0.0, 1.0);
    let e = t - (a + d * s);
    let res = dot(e, e);
    // Not a branch, and a straight line of code: this runs for every pixel of
    // a stone (an instance's hue is the same over all of them), and as a loop
    // over a table it was 40% of a strategy frame on lavapipe.
    let better = res < best.x - 1e-5;
    return select(best, vec4<f32>(res, s, ga, gb), better);
}

fn ur_group(g: f32) -> vec4<f32> {
    return vec4<f32>(
        select(0.0, 1.0, g < 0.5),
        select(0.0, 1.0, g > 0.5 && g < 1.5),
        select(0.0, 1.0, g > 1.5 && g < 2.5),
        select(0.0, 1.0, g > 2.5),
    );
}

// How much of each land a tint colour `t` (0 to 1) says: the tint between two
// lands is a mix of their two colours, so the pair of lands whose line the
// colour lies nearest to, and how far along it, give the shares (x meadow and
// valley, y forest and fen, z highland, w waste; they sum to 1). Colour
// thresholds read a border between two lands as a third (the meadow to waste
// blend crosses the highland's blue long before it reaches the waste's red);
// this reads it as the two. A tint that lies on no line is read as the nearest
// one's mix. The 15 lines are all the pairs of the six lands.
fn ur_land_of(t: vec3<f32>) -> vec4<f32> {
    var b = vec4<f32>(1e9, 0.0, 0.0, 0.0);
    b = ur_fit(b, t, UL_MEADOW, 0.0, UL_FOREST, 1.0);
    b = ur_fit(b, t, UL_MEADOW, 0.0, UL_FEN, 1.0);
    b = ur_fit(b, t, UL_MEADOW, 0.0, UL_HIGHLAND, 2.0);
    b = ur_fit(b, t, UL_MEADOW, 0.0, UL_WASTE, 3.0);
    b = ur_fit(b, t, UL_MEADOW, 0.0, UL_VALLEY, 0.0);
    b = ur_fit(b, t, UL_FOREST, 1.0, UL_FEN, 1.0);
    b = ur_fit(b, t, UL_FOREST, 1.0, UL_HIGHLAND, 2.0);
    b = ur_fit(b, t, UL_FOREST, 1.0, UL_WASTE, 3.0);
    b = ur_fit(b, t, UL_FOREST, 1.0, UL_VALLEY, 0.0);
    b = ur_fit(b, t, UL_FEN, 1.0, UL_HIGHLAND, 2.0);
    b = ur_fit(b, t, UL_FEN, 1.0, UL_WASTE, 3.0);
    b = ur_fit(b, t, UL_FEN, 1.0, UL_VALLEY, 0.0);
    b = ur_fit(b, t, UL_HIGHLAND, 2.0, UL_WASTE, 3.0);
    b = ur_fit(b, t, UL_HIGHLAND, 2.0, UL_VALLEY, 0.0);
    b = ur_fit(b, t, UL_WASTE, 3.0, UL_VALLEY, 0.0);
    return ur_group(b.z) * (1.0 - b.y) + ur_group(b.w) * b.y;
}

// How much of each land the ground tint says at `xz` (the lookup is wobbled as
// the ground's own is, so a rock's land border runs with the grass's), as
// `ur_land_of` reads it. A map without lands is all meadow, and its altitude
// chooses.
fn ur_land(xz: vec2<f32>) -> vec4<f32> {
    if textureDimensions(ground_tint).x <= 1u {
        return vec4<f32>(1.0, 0.0, 0.0, 0.0);
    }
    let tiles = f32(textureDimensions(heightmap).x - 1u) / g.map.x;
    let wobble = vec2<f32>(read_noise(xz * 0.07), read_noise(xz * 0.07 + vec2<f32>(37.0, 11.0))) - 0.5;
    let t = textureSampleLevel(ground_tint, soft_sampler, (xz + wobble * 10.0) / tiles, 0.0).rgb;
    return ur_land_of(t);
}

// The four rock kits' shares for a land and the altitude `h` (0 to 1 of the
// map's height): x slate, y strata, z sandstone, w mossy rock. The highland
// is slate, the waste sandstone, the meadow grey lichen strata, the forest
// mossy; high ground of any green land turns to slate. They sum to 1. The
// highland is slate through and through (a land that is the commonest place
// for rock should be one kit, a read per plane, not two): its strata is the
// meadow's, across the border.
fn ur_kit_weights(land: vec4<f32>, h: f32) -> vec4<f32> {
    let alt = smoothstep(0.45, 0.85, h);
    return vec4<f32>(
        land.z * (0.75 + 0.25 * alt) + (land.x + land.y) * alt * 0.6,
        land.x * (1.0 - alt * 0.6) + land.z * (0.25 - 0.25 * alt),
        land.w,
        land.y * (1.0 - alt * 0.6),
    );
}

// A hue fix for one kit: the forest's rock (Rock053, rust and moss) has the
// rust in its mean, and on cliffs and stones alike it read orange, as the
// waste's sandstone does; this takes it to an olive grey, so the mossy lands
// do not share a hue with the waste.
fn ur_kit_fix(i: i32) -> vec3<f32> {
    if i == 3 {
        return vec3<f32>(0.72, 1.03, 1.25);
    }
    return vec3<f32>(1.0);
}

// The hue the land's and the altitude's rock gives a stone (the kits' shares
// of each kit's own mean hue, at luminance 1): the scenery shader's stones are
// the Standard Rock035 detail with this multiplied in.
fn ur_stone_hue(land: vec4<f32>, h: f32) -> vec3<f32> {
    let sw = ur_kit_weights(land, h);
    let hue = sw.x * ur_kit_hue(0) + sw.y * ur_kit_hue(1) + sw.z * ur_kit_hue(2) + sw.w * ur_kit_hue(3);
    // A stone is a little rock: the kits' own hues at full strength read as
    // paint on it (the waste's sandstone turned salmon pink).
    return muted(hue, 0.7);
}

fn ur_kit_hue(i: i32) -> vec3<f32> {
    let m = gm_mean(u32(UR_KIT0 + i)) * ur_kit_fix(i);
    return m / luma(m);
}

// How far behind the top kit (in share) the second may be and not be read (it
// fades out over the last 0.2 of that), and the weight of the kits' relief in
// the blend (the ground's formula).
const UR_KIT_LEAD: f32 = 0.5;
const UR_KIT_K: f32 = 0.35;

fn ur_rock_mix(a: RockU, b: RockU, t: f32) -> RockU {
    var r: RockU;
    r.albedo = mix(a.albedo, b.albedo, t);
    r.rough = mix(a.rough, b.rough, t);
    r.n = normalize(mix(a.n, b.n, t));
    r.h = mix(a.h, b.h, t);
    return r;
}

// The habitat pattern at `at` (tiles) and how much of it there is (0 to 1),
// from the four tiles about it: it gives way to its neighbours over a tile,
// not along the tile's edge.
fn ug_pattern(at: vec2<f32>, tiles: f32) -> vec2<f32> {
    let corner = floor(at - 0.5);
    let f = at - 0.5 - corner;
    let four = vec4<u32>(textureGather(3, ground_look, soft_sampler, (corner + 1.0) / tiles) * 255.0 + 0.5) & vec4<u32>(15u);
    let share = vec4<f32>((1.0 - f.x) * f.y, f.x * f.y, f.x * (1.0 - f.y), (1.0 - f.x) * (1.0 - f.y));
    var best = vec2<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let own = dot(share, select(vec4<f32>(0.0), vec4<f32>(1.0), four == vec4<u32>(four[i])));
        if four[i] > 0u && own > best.y {
            best = vec2<f32>(f32(four[i]), own);
        }
    }
    return vec2<f32>(best.x, smoothstep(0.15, 0.7, best.y));
}

// ==== declare
    var nd = n;
    var wet = 0.0;
    // The height of the layer under the surface, for snow and marks to be
    // laid against (0 to 1).
    var ug_h = 0.5;
    // Where the relief moves the lookups (tiles; the ground's xz when it is
    // off or far) and how far it moves the grit.
    var pxz = xz;
    var ug_gs = vec2<f32>(0.0);
// ==== detail
        let grassy = grass_in * (1.0 - dry_in) * (1.0 - fringe * 0.7);
        let base = albedo;
        let um = ug_blend(xz);
        let mac = ug_macro(xz);
        var pat = 0u;
        var hg = Habitat(vec3<f32>(0.0), 0.0, 0.0);
        if has_look {
            pat = look & 15u;
            var cover = 1.0;
            if REAL {
                let near = ug_pattern(look_at, look_tiles);
                pat = u32(near.x);
                cover = near.y;
            }
            if pat > 0u {
                hg = habitat_ground(pat, xz, pixel);
                hg.k = hg.k * cover;
                hg.wet = hg.wet * cover;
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
        var pri: array<f32, 10>;
        switch pat {
            case GROUND_LITTER: { pri[4] = clamp(hg.k * 2.2, 0.0, 1.0); }
            case GROUND_MUD: { pri[5] = clamp(hg.k * 1.25, 0.0, 1.0); }
            case GROUND_DAMP: { pri[5] = hg.k * 2.0; }
            case GROUND_GRAVEL: { pri[6] = clamp(hg.k * 1.2, 0.0, 1.0); }
            case GROUND_MOSS: { pri[8] = clamp(hg.k * 1.8, 0.0, 1.0); }
            case GROUND_BOG: { pri[8] = hg.k * 0.5; }
            case GROUND_RIPPLE: { pri[9] = hg.k * select(0.7, 1.25, REAL); }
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
                let rest = 1.0 - sand * 0.95;
                pri[0] *= rest;
                pri[1] *= rest;
                pri[2] *= rest;
                pri[3] *= rest;
                pri[4] *= rest;
                pri[5] *= rest;
                pri[6] *= rest;
                pri[7] *= rest;
                pri[8] *= rest;
                pri[9] *= rest;
                pri[9] = max(pri[9], sand);
            }
        }
        // The three biggest.
        var li = vec3<i32>(-1, -1, -1);
        var lw = vec3<f32>(0.0);
        // (Each by its number, and no loop over the array: numbers a chip
        // knows beforehand can stay in its registers.)
        ug_rank(&li, &lw, 0, pri[0]);
        ug_rank(&li, &lw, 1, pri[1]);
        ug_rank(&li, &lw, 2, pri[2]);
        ug_rank(&li, &lw, 3, pri[3]);
        ug_rank(&li, &lw, 4, pri[4]);
        ug_rank(&li, &lw, 5, pri[5]);
        ug_rank(&li, &lw, 6, pri[6]);
        ug_rank(&li, &lw, 7, pri[7]);
        ug_rank(&li, &lw, 8, pri[8]);
        ug_rank(&li, &lw, 9, pri[9]);
        var stony = 0.0;
        if li.x >= 0 {
            // Colour and height of each: the blend is by prior plus height.
            // Far off the heights do not show and the minor layers are not
            // looked up: the weights are the priors', as far as `far` says.
            let far = ug_far(dpx.xz / UG_TILE_FAR * UG_SHARP, dpy.xz / UG_TILE_FAR * UG_SHARP, UG_FAR);
            let own_h = 1.0 - far;
            // Relief: the lookups of this pixel are made where the view ray
            // meets the dominant layer's surface, not where it meets the
            // flat ground.
            // The relief fades out where the dominant layer is not clearly
            // ahead of the second, so that no shift jumps where they swap.
            let lead = smoothstep(0.0, UR_LEAD, lw.x - lw.y);
            let rz = ur_zone(world, pixel, slope) * lead;
            var total = vec2<f32>(0.0);
            var lod_r = 0.0;
            // The anti-tiling blend as drawn (`ug_color`'s), for the heights.
            var mh = um;
            if rz > 0.0 {
                let inv = 1.0 / gm_tile(u32(li.x));
                lod_r = ug_lod_iso(dpx.xz * inv, dpy.xz * inv);
                mh = ug_blend_near(li.x, dpx.xz, dpy.xz, um);
                let to_eye = normalize(g.camera_pos.xyz - world);
                total = -to_eye.xz / max(to_eye.y, UR_GRAZE) * (ur_amp(li.x) * rz);
                let steps = mix(UR_STEPS_MIN, f32(UR_STEPS_MAX), rz);
                pxz = xz + total * ug_march(li.x, xz, total, lod_r, mh, steps);
                // The grit lies at the relief's middle depth and moves with it
                // as a whole (a shift that followed the height would bend the
                // pebbles).
                ug_gs = total * 0.5;
            }
            var ta0 = ug_color(li.x, pxz, dpx.xz, dpy.xz, um);
            var ta1 = vec4<f32>(0.0);
            var ta2 = vec4<f32>(0.0);
            let top_far = lw.x + gm_k(u32(li.x)) * 0.5 - UG_DEPTH;
            var s = vec3<f32>(lw.x + gm_k(u32(li.x)) * mix(0.5, ta0.w, own_h), -4.0, -4.0);
            // Where the heights are gone a layer's score is its prior plus
            // half its k: one that falls short of the top layer's by more than
            // the blend's width has no weight and is not read.
            // (Near, one that the greatest height would not bring within it.)
            if li.y >= 0 && (far < 1.0 || lw.y + gm_k(u32(li.y)) * 0.5 >= top_far)
                && lw.y + gm_k(u32(li.y)) * mix(0.5, 1.0, own_h) > s.x - UG_DEPTH {
                ta1 = ug_color(li.y, pxz, dpx.xz, dpy.xz, um);
                s.y = lw.y + gm_k(u32(li.y)) * mix(0.5, ta1.w, own_h);
            }
            if li.z >= 0 && (far < 1.0 || lw.z + gm_k(u32(li.z)) * 0.5 >= top_far)
                && lw.z + gm_k(u32(li.z)) * mix(0.5, 1.0, own_h) > max(s.x, s.y) - UG_DEPTH {
                ta2 = ug_color(li.z, pxz, dpx.xz, dpy.xz, um);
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
                let o = ug_slot(li.x, ta0, ug_base(li.x, base, mudb), pxz, dpx.xz, dpy.xz, um);
                col += o.col * wt.x;
                tilt += o.tilt * wt.x;
                ao += o.ao * wt.x;
                seen += wt.x;
            }
            if wt.y > 0.03 {
                let o = ug_slot(li.y, ta1, ug_base(li.y, base, mudb), pxz, dpx.xz, dpy.xz, um);
                col += o.col * wt.y;
                tilt += o.tilt * wt.y;
                ao += o.ao * wt.y;
                seen += wt.y;
            }
            if wt.z > 0.03 {
                let o = ug_slot(li.z, ta2, ug_base(li.z, base, mudb), pxz, dpx.xz, dpy.xz, um);
                col += o.col * wt.z;
                tilt += o.tilt * wt.z;
                ao += o.ao * wt.z;
                seen += wt.z;
            }
            hh = (ta0.w * wt.x + ta1.w * wt.y + ta2.w * wt.z);
            ug_h = hh;
            // The hollows of the height (it lies under its own blur, three
            // mips coarser) are darker.
            var cav = 0.0;
            if rz > UR_CAV_FROM {
                let inv = 1.0 / gm_tile(u32(li.x));
                let hc = ug_height(li.x, pxz * vec2<f32>(1.0, -1.0) * inv, lod_r + 3.0, mh);
                let held = select(1.0, UR_CAV_CLARITY, g.quality.y > 0.5);
                cav = smoothstep(UR_CAV_FROM, 2.0 * UR_CAV_FROM, rz) * own_h * held * clamp((hc - ta0.w) * UR_CAV_GAIN, 0.0, 1.0);
            }
            stony = pri[4] + pri[6] + pri[9] * 0.9;
            let lawn = 1.0 + (mac.x - 0.5) * 0.16 + (mac.y - 0.5) * 0.16;
            // A little of the kit's occlusion, for the crevices.
            albedo = col / seen * lawn * mix(1.0, ao / seen, 0.4) * (1.0 - UR_CAV_ALBEDO * cav);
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
            let bit = close_grit(albedo, xz + ug_gs, pixel, (1.0 - grassy * 0.85) * (1.0 - 0.6 * clamp(stony, 0.0, 1.0)));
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
                case GROUND_RIPPLE, GROUND_CRUST, GROUND_BONE, GROUND_STRAW: {
                    if !REAL {
                        albedo = mix(albedo, hg.albedo, hg.k);
                    } else if pat != GROUND_RIPPLE {
                        // Paint, on the surface under it. (Sand is its layer.)
                        albedo = mix(albedo, real_earth(hg.albedo) * (0.55 + 0.9 * ug_h), hg.k * 0.8);
                    }
                    wet = hg.wet;
                }
                default: {
                    albedo = mix(albedo, hg.albedo, hg.k);
                    wet = hg.wet;
                }
            }
        }
// ==== mud
            let mud = habitat_ground(GROUND_MUD, xz, pixel);
            let mt = ug_color(5, pxz, dpx.xz, dpy.xz, ug_blend(xz));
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
            let pt = ug_color(11, pxz, dpx.xz, dpy.xz, ug_blend(xz));
            var path_col = mix(albedo * 0.42, ug_albedo(11, ug_track(), pt.rgb), grass_k) * grit;
            if REAL {
                // Trodden turf, not a gravel path: the scan is pale stones.
                let trodden = srgb_to_linear(vec3<f32>(0.33, 0.29, 0.225));
                let grain = muted(min(pt.rgb / gm_mean(11u), vec3<f32>(2.5)), 0.4);
                path_col = mix(albedo * 0.55, trodden * grain, 0.35 + 0.45 * grass_k) * grit;
            }
            let path_k = smoothstep(0.1, 0.9, worn + (pt.w - ug_h) * 0.35 * worn) * 0.9;
            albedo = mix(albedo, path_col, path_k);
        }
// ==== snow
        // The snow's own texture, thin where what lies under it stands up:
        // tufts and pebbles show through a light fall.
        // Nothing is looked up where none shows (faction land, steep ground,
        // wet ground and water).
        if cover > 0.0 {
            let sn = ug_color(10, pxz, dpx.xz, dpy.xz, ug_blend(xz));
            let snow_col = SNOW_ALBEDO * muted(min(sn.rgb / gm_mean(10u), vec3<f32>(3.0)), 0.5);
            let snow_k = smoothstep(0.15, 0.85, cover + (sn.w - ug_h) * 0.45) * min(cover * 5.0, 1.0);
            albedo = mix(albedo, snow_col, snow_k * 0.95);
            nd = normalize(mix(nd, vec3<f32>(0.0, 1.0, 0.0), cover * 0.5));
        }
// ==== rock
        // The kit or kits the land and the altitude name; the second is read
        // only where it has weight. Its weight fades out as the leader's lead
        // over it comes to 0.5, and as the third kit comes level with it (so
        // no kit appears at a line where the second and third swap places).
        let rl = ur_land(xz);
        let kw = ur_kit_weights(rl, h);
        var k0 = 0;
        var w0 = kw.x;
        var k1 = -1;
        var w1 = -1.0;
        var w2 = -1.0;
        for (var i = 1; i < 4; i++) {
            let v = kw[i];
            if v > w0 {
                k1 = k0;
                w2 = w1;
                w1 = w0;
                k0 = i;
                w0 = v;
            } else if v > w1 {
                k1 = i;
                w2 = w1;
                w1 = v;
            } else if v > w2 {
                w2 = v;
            }
        }
        var r = rock_surface_ultra(UR_KIT0 + k0, world, n, dpx, dpy);
        r.albedo = r.albedo * ur_kit_fix(k0);
        let two = smoothstep(0.0, 0.12, w1 - max(w2, 0.0)) * smoothstep(0.0, 0.05, w1)
            * (1.0 - smoothstep(UR_KIT_LEAD - 0.2, UR_KIT_LEAD, w0 - w1));
        if k1 >= 0 && two > 0.0 {
            var r1 = rock_surface_ultra(UR_KIT0 + k1, world, n, dpx, dpy);
            r1.albedo = r1.albedo * ur_kit_fix(k1);
            // Their heights decide where each stands, as the ground's do, and
            // are gone as the pixel grows (strategy views blend by share).
            let rt = 1.0 / gm_tile(u32(UR_KIT0));
            let own_h = 1.0 - ug_far(vec2<f32>(length(dpx) * rt, 0.0), vec2<f32>(length(dpy) * rt, 0.0), UG_FAR);
            let s0 = w0 + UR_KIT_K * mix(0.5, r.h, own_h);
            let s1 = w1 + UR_KIT_K * mix(0.5, r1.h, own_h);
            let top = max(s0, s1);
            let a0 = max(s0 - (top - UG_DEPTH), 0.0);
            let a1 = max(s1 - (top - UG_DEPTH), 0.0);
            r = ur_rock_mix(r, r1, a1 / (a0 + a1) * two);
        }
        // Mostly the kit's own colour, with the strata's slow bands and warmth
        // over it: the kit has its own strata, so the bands are quiet.
        let band = vnoise(vec2<f32>(world.y * 1.5 + vnoise(xz * 0.25) * 3.0, 3.0));
        let warm = vnoise(vec2<f32>(world.y * 0.4, 9.0));
        var rc = r.albedo * (0.86 + 0.28 * band) * mix(vec3<f32>(1.0), vec3<f32>(1.08, 1.0, 0.9), warm);
        // Higher stone is a little paler and cooler.
        rc = rc * mix(vec3<f32>(0.96), vec3<f32>(1.05, 1.06, 1.1), smoothstep(0.4, 0.9, h));
        // Under Clarity the palette's stone leads (a cliff must read as a cliff
        // against every land's ground): the kit gives its light and dark.
        if g.quality.y > 0.5 {
            let stone = srgb_to_linear(vec3<f32>(0.5, 0.45, 0.38)) * 0.8;
            let pat = pow(clamp(luma(r.albedo) / max(luma(gm_mean(u32(UR_KIT0 + k0))), 1e-3), 0.2, 3.0), 0.5);
            rc = mix(rc, stone * pat, 0.6);
        }
        // Crevices: the low parts of the mesh's relief are dark and get less sky.
        // (Steep ground no relief stands on has none of either.)
        let relieved = smoothstep(0.0, 0.2, w);
        let cavity = mix(1.0, mix(0.4, 1.0, smoothstep(0.05, 0.55, parts.x)), relieved);
        let tall = mix(1.0, mix(0.7, 1.0, smoothstep(0.0, 0.6, parts.y)), relieved);
        rc = rc * mix(1.0, cavity, 0.6);
        // What the kit's relief (read already, in `r.h`) says is a ledge or a
        // crevice: soil and moss collect in the low parts of what faces up,
        // snow sits on the tops. No fetch of their own.
        let up = smoothstep(0.55, 0.92, n.y);
        let crev = 1.0 - smoothstep(0.12, 0.55, r.h);
        let tops = smoothstep(0.35, 0.8, r.h);
        let soil_k = up * (0.1 + 0.4 * crev);
        rc = mix(rc, soil * 0.55, soil_k * 0.7);
        // Moss wants damp: the mossy lands most, the meadow some, and not on
        // the high bare stone. It is the climate's, not the weather's (rain
        // darkens the stone below, it does not grow moss on the desert), and
        // under Clarity there is none, so a cliff reads as a cliff.
        let damp = clamp(rl.y + rl.x * 0.4, 0.0, 1.0) * (1.0 - smoothstep(0.55, 0.85, h));
        let patch_n = 0.55 + 0.9 * vnoise(xz * 0.8 + vec2<f32>(world.y * 1.7, 5.0));
        let moss_k = clamp((up * 0.5 + crev * 0.55) * damp * patch_n, 0.0, 1.0);
        let moss_col = srgb_to_linear(vec3<f32>(0.2, 0.31, 0.1)) * (0.55 + 0.9 * r.h);
        rc = mix(rc, moss_col, moss_k * 0.8 * select(1.0, 0.0, g.quality.y > 0.5));
        // Snow on the ledges and crests; with more of it the crevices fill.
        let snow_k = clamp(lying * 1.5 * (up * 0.9 + 0.1) * mix(0.35 + 0.65 * tops, 1.0, lying * lying), 0.0, 1.0);
        rc = mix(rc, SNOW_ALBEDO, snow_k * 0.85);
        // Rain darkens the stone, the crevices most.
        let rain = g.misc.w;
        rc = rc * mix(1.0, mix(0.55, 0.75, tops), rain * (1.0 - snow_k));
// ==== rockm
        m.rough = mix(1.0, mix(max(r.rough, 0.75), 0.42, g.misc.w * 0.8), rock);
