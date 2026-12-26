// Ultra's shadows and light in the air, spliced into the High and Ultra text
// of the world shader (shadow_ultra.rs) behind the Ultra ground, scenery and
// soldier entries only: Battery, Balanced and High never see this text.
//
// `sunlight_taps` and `finish` of world.wgsl are renamed (`sunlight_taps_fixed`
// and `finish_air`) and the two below take their names, calling them where the
// Ultra looks are off (shed by the governor, or the near map not made): with
// the hardening and the near map both off the shadows are High's, and with
// the shafts off the air is.
//
//   sunlight_taps: contact-hardening shadows (PCSS-lite) over two maps. The
//     far map (the camera's whole view, as before) and the near map (a small
//     square round where the camera looks, drawn again each frame): a pixel
//     inside the near square reads only it, over the outer tenth of the
//     square's half-width the two blend. Each is read at the point and with eight taps spread
//     over the widest edge a tall caster would make; where they all agree
//     (nearly every pixel) that is the answer, and only where they do not, in
//     a penumbra, are the blockers looked for (seven loads), the distance to
//     them found and the edge filtered again over a radius that grows with it
//     (the sun's apparent size times the distance, clamped to 0.8 to 8
//     texels), in twelve taps (a fixed pattern, turned by a per-point angle
//     where the edge is wide, so it is fine grain and not bands). The
//     receiver's own depth slope goes into every tap's depth. The early-out
//     and the blocker search both look at the point itself first, so a
//     shadow a texel or two across (a spear's) is not missed.
//   finish: the air's colour as before, and the sun's light in it: a few
//     jittered steps along the view ray look the shadow map up; the air that
//     stands in shadow takes light off the colour and the air in the sun
//     adds a little, both most looking toward the sun.
//
// ==== bindings
// The near map, and what the Ultra shadows read that Globals does not: a
// uniform of its own (`NearShadow` in lib.rs, kept in step by hand).
@group(0) @binding(25) var shadow_near: texture_depth_2d;
struct NearShadow {
    // World to the near map, like Globals.sun_view_proj.
    view_proj: mat4x4<f32>,
    // x: how far to push a lookup out along the surface normal (tiles), y: 1
    // when the near map is drawn this frame, z: one near texel in tiles, w:
    // how deep both maps reach, in tiles.
    near: vec4<f32>,
    // x: 1 with the contact-hardening shadows (0 for the fixed edge: shed, or
    // Clarity), y: the sun's apparent radius as a tangent (`Look::sun_size`),
    // z: one far texel in tiles, w: 1 to mark the near map's square.
    soft: vec4<f32>,
    // x: how strong the sun's light in the air is (0 for none), y: how far
    // along the view ray it is looked for, in tiles.
    shaft: vec4<f32>,
};
@group(0) @binding(26) var<uniform> ns: NearShadow;

// ==== functions
// The share of the sun's width, in shadow texels, a shadow edge is filtered
// over at the least and the most (the same numbers as shadows.rs), the
// tallest caster the blocker search expects, and the near map's blend band.
const PENUMBRA_MIN: f32 = 0.8;
const PENUMBRA_MAX: f32 = 8.0;
const BLOCKER_REACH: f32 = 24.0;
const NEAR_BLEND: f32 = 0.1;

// The sunflower spiral over the unit disc: point `i` of `n` lies
// sqrt((i + 0.5) / n) from the middle at an angle of 2.3999632 i. (A test in
// shadow_ultra.rs holds the numbers to that.) The middle, then the points of
// six:
const SPIRAL_1_6 = array<vec2<f32>, 7>(
    vec2<f32>(0.0, 0.0),
    vec2<f32>(0.288675129, 0.000000000),
    vec2<f32>(-0.368684409, 0.337745180),
    vec2<f32>(0.056432946, -0.643025631),
    vec2<f32>(0.464703149, 0.606122333),
    vec2<f32>(-0.852786932, -0.150845687),
    vec2<f32>(0.807834115, -0.513878174),
);
const SPIRAL_12 = array<vec2<f32>, 12>(
    vec2<f32>(0.204124153, 0.000000000),
    vec2<f32>(-0.260699241, 0.238821903),
    vec2<f32>(0.039904121, -0.454687806),
    vec2<f32>(0.328594750, 0.428593214),
    vec2<f32>(-0.603011455, -0.106664014),
    vec2<f32>(0.571224963, -0.363366730),
    vec2<f32>(-0.191062881, 0.710747264),
    vec2<f32>(-0.364379607, -0.701589280),
    vec2<f32>(0.790556861, 0.288709458),
    vec2<f32>(-0.822442331, 0.339492782),
    vec2<f32>(0.396471284, -0.847237022),
    vec2<f32>(0.292982697, 0.934074133),
);

// What makes the spiral of twelve that of eight, and on past its rim:
// sqrt(12 / 8).
const SPIRAL_12_TO_8: f32 = 1.224744871;

// The point `p` turned by `rot` (a cosine and a sine).
fn turned(p: vec2<f32>, rot: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(p.x * rot.x - p.y * rot.y, p.x * rot.y + p.y * rot.x);
}

// The radius, in texels, an edge is filtered over for a blocker `dist` tiles
// nearer the sun: `penumbra_texels` in shadows.rs.
fn penumbra_texels(dist: f32, texel: f32) -> f32 {
    return clamp(ns.soft.y * max(dist, 0.0) / texel, PENUMBRA_MIN, PENUMBRA_MAX);
}

// The sun's light at a point of one shadow map: `uv` and the receiver's depth
// `z`, as sunlight_taps_fixed finds them. `grad` is how fast the receiver's
// own depth runs with a tile along the map's x and y (tiles of depth for a tile
// across), so a tap off the middle compares with the depth the surface really
// has there.
fn map_light(t: texture_depth_2d, uv: vec2<f32>, z: f32, texel: f32, grad: vec2<f32>, turn: f32) -> f32 {
    let dims = f32(textureDimensions(t).x);
    let unit = 1.0 / dims;
    let range = ns.near.w;
    let pcss = ns.soft.x > 0.5;
    let reach = select(SHADOW_SOFTNESS, max(penumbra_texels(BLOCKER_REACH, texel), 2.0), pcss);
    // The point itself, then the eight around it: a shadow a texel or two
    // across (the spear's) is under the middle tap or between the others.
    var lit = textureSampleCompareLevel(t, shadow_sampler, uv, z);
    // The far half of the ring first: where those five agree on full sun or
    // full shade, and nearly every pixel does, that is the answer.
    for (var i = 4u; i < 8u; i++) {
        let o = SHADOW_SPIRAL[i] * reach;
        lit += textureSampleCompareLevel(t, shadow_sampler, uv + o * unit,
            z + dot(grad, vec2<f32>(o.x, -o.y) * texel) / range);
    }
    if REAL && (lit < 0.01 || lit > 4.99) {
        return lit / 5.0;
    }
    for (var i = 0u; i < 4u; i++) {
        let o = SHADOW_SPIRAL[i] * reach;
        lit += textureSampleCompareLevel(t, shadow_sampler, uv + o * unit,
            z + dot(grad, vec2<f32>(o.x, -o.y) * texel) / range);
    }
    lit /= 9.0;
    if !pcss || lit < 0.002 || lit > 0.998 {
        return lit;
    }
    // A penumbra: the blockers at the point and within the widest edge, from
    // seven loads.
    var depth = 0.0;
    var found = 0.0;
    let size = vec2<f32>(textureDimensions(t));
    for (var i = 0u; i < 7u; i++) {
        // (The first is the point itself.)
        let o = SPIRAL_1_6[i] * reach;
        let zt = z + dot(grad, vec2<f32>(o.x, -o.y) * texel) / range;
        let at = clamp(vec2<i32>(floor((uv + o * unit) * size)), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
        let d = textureLoad(t, at, 0);
        if d < zt - 0.25 * texel / range {
            depth += zt - d;
            found += 1.0;
        }
    }
    if found < 0.5 {
        return lit;
    }
    let r = penumbra_texels(depth / found * range, texel);
    // Where the edge is wide the twelve taps are turned by an angle that
    // changes point to point: fine grain, not twelve copies of the edge.
    let rot = select(vec2<f32>(1.0, 0.0), vec2<f32>(cos(turn), sin(turn)), r > 3.0);
    var sum = 0.0;
    for (var i = 0u; i < 12u; i++) {
        let o = turned(SPIRAL_12[i], rot) * r;
        sum += textureSampleCompareLevel(t, shadow_sampler, uv + o * unit,
            z + dot(grad, vec2<f32>(o.x, -o.y) * texel) / range);
    }
    return sum / 12.0;
}

// How much sunlight reaches a surface, 0 in shadow to 1 in full sun, over the
// near and far maps. `taps` is as for sunlight_taps_fixed: one tap (light that
// only tints) stays on the far map as it was.
fn sunlight_taps(world: vec3<f32>, n: vec3<f32>, taps: u32) -> f32 {
    if taps == 1u || g.shadow.y < 0.5 || g.quality.x < 1.5
        || (ns.soft.x < 0.5 && ns.near.y < 0.5) {
        return sunlight_taps_fixed(world, n, taps);
    }
    // How the surface's depth runs across the map: where along the sun's way
    // a step across lands on the plane of the surface.
    let vp = g.sun_view_proj;
    let ex = normalize(vec3<f32>(vp[0][0], vp[1][0], vp[2][0]));
    let ey = normalize(vec3<f32>(vp[0][1], vp[1][1], vp[2][1]));
    let ndl = max(dot(n, g.sun_dir.xyz), 0.25);
    let grad = vec2<f32>(dot(n, ex), dot(n, ey)) / ndl;
    // An angle for the wide edges' taps, fixed over the ground.
    let turn = 6.2831853 * gradient_noise(vec2<f32>(world.x + world.y * 0.37, world.z + world.y * 0.61) * 48.0);
    var near_w = 0.0;
    var lit_near = 1.0;
    if ns.near.y > 0.5 {
        let cn = ns.view_proj * vec4<f32>(world + n * ns.near.x, 1.0);
        let edge = max(abs(cn.x), abs(cn.y));
        if edge < 1.0 && cn.z >= 0.0 && cn.z < 1.0 {
            near_w = 1.0 - smoothstep(1.0 - NEAR_BLEND, 1.0, edge);
            lit_near = map_light(shadow_near, cn.xy * vec2<f32>(0.5, -0.5) + 0.5, cn.z, ns.near.z, grad, turn);
        }
    }
    var lit = lit_near;
    if near_w < 0.999 {
        var lit_far = 1.0;
        let c = g.sun_view_proj * vec4<f32>(world + n * g.shadow.x, 1.0);
        let edge = max(abs(c.x), abs(c.y));
        if edge < 1.0 && c.z < 1.0 {
            lit_far = map_light(shadow_map, c.xy * vec2<f32>(0.5, -0.5) + 0.5, c.z, ns.soft.z, grad, turn);
            lit_far = mix(lit_far, 1.0, smoothstep(g.shadow.z, 1.0, edge));
        }
        lit = mix(lit_far, lit_near, near_w);
    }
    // (A dev mark: the near map's square, darkened, with its blend band.)
    return lit * clouds(world.xz) * (1.0 - 0.2 * ns.soft.w * near_w);
}

// ---- the sun's light in the air

const SHAFT_STEPS: u32 = select(12u, 8u, REAL);
// The Henyey-Greenstein anisotropy of the air, and the share of a lit column
// the air's own colour already holds: a column lit more than that adds the
// sun's light (up to 0.15 of its colour times the strength), one lit less
// takes it off.
const SHAFT_ANISOTROPY: f32 = 0.5;
const SHAFT_BASE: f32 = 0.85;
// The most a column's strength is, and the least of its colour a pixel keeps
// (a share of what it was: shadowed air takes at most 30% off, so a unit the
// shafts do not touch (particles, vertex-colour soldiers) is not left far
// brighter than the ground behind it).
const SHAFT_MOST: f32 = 0.7;
const SHAFT_LEAST: f32 = 0.7;

// Interleaved gradient noise (Jimenez): a fixed pattern over the pixels.
fn gradient_noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

// The Henyey-Greenstein phase toward the viewer, relative to an even one.
fn air_phase(cos_sun: f32) -> f32 {
    let k = SHAFT_ANISOTROPY;
    let d = 1.0 + k * k - 2.0 * k * cos_sun;
    return (1.0 - k * k) / pow(d, 1.5) * 0.5;
}

// How much of the sun's light the air at a point has (`cn` and `c`: where
// it lies in the near and far maps), 0 in shadow to 1 (1 outside
// the maps): one tap of the near map where it is inside it, else the far.
// `soft` is how far to spread the tap, in far texels, by how wide the sun
// looks (the beams widen with a cloud deck over them).
fn air_light(cn: vec4<f32>, c: vec4<f32>, off: vec2<f32>) -> f32 {
    // The far map alone is fine enough for beams, and saves the realistic
    // look the near one's test at every step.
    if !REAL && ns.near.y > 0.5 {
        if max(abs(cn.x), abs(cn.y)) < 0.95 && cn.z >= 0.0 && cn.z < 1.0 {
            let unit = 1.0 / f32(textureDimensions(shadow_near).x);
            return textureSampleCompareLevel(shadow_near, shadow_sampler,
                cn.xy * vec2<f32>(0.5, -0.5) + 0.5 + off * (ns.soft.z / ns.near.z) * unit, cn.z);
        }
    }
    let edge = max(abs(c.x), abs(c.y));
    if edge >= 1.0 || c.z >= 1.0 || c.z < 0.0 {
        return 1.0;
    }
    let unit = 1.0 / f32(textureDimensions(shadow_map).x);
    return mix(textureSampleCompareLevel(shadow_map, shadow_sampler,
        c.xy * vec2<f32>(0.5, -0.5) + 0.5 + off * unit, c.z), 1.0, smoothstep(g.shadow.z, 1.0, edge));
}

// What the sun's light in the air adds to a colour seen through the air from
// the camera to `world`: the air's thickness over the first `ns.shaft.y` tiles
// of the ray (the same law as the fog's), times the phase toward the sun, times
// how much more or less of the sun's light the air along it has than a lit
// column's share (`SHAFT_BASE`): lit air adds a little, air in shadow takes
// light off. Zero where there is nothing to see: no air, or the sun away.
var<private> shaft_for: vec3<f32> = vec3<f32>(1.0e9);
var<private> shaft_is: vec3<f32> = vec3<f32>(0.0);
fn shaft_light(world: vec3<f32>) -> vec3<f32> {
    // The water's passes ask for the same point more than once.
    if all(shaft_for == world) {
        return shaft_is;
    }
    shaft_for = world;
    shaft_is = vec3<f32>(0.0);
    let eye = g.camera_pos.xyz;
    let to = world - eye;
    let dist = length(to);
    let ray = to / max(dist, 1e-3);
    let reach = min(dist, ns.shaft.y);
    let phase = air_phase(dot(ray, g.sun_dir.xyz));
    // How thick the air is over the stretch (the fog law, to its far end).
    let thick = air_amount(eye + ray * reach, reach);
    let strength = min(ns.shaft.x * phase * thick, SHAFT_MOST);
    if strength < 0.004 || reach < 2.0 {
        return shaft_is;
    }
    // A pixel's own start for the march, by where it is on the screen: by the
    // ray's direction the pattern was cells several pixels long, which drew as
    // dark dashes over shaded ground.
    let clip = g.view_proj * vec4<f32>(world, 1.0);
    let wide = length(vec3<f32>(g.view_proj[0].y, g.view_proj[1].y, g.view_proj[2].y))
        / length(vec3<f32>(g.view_proj[0].x, g.view_proj[1].x, g.view_proj[2].x));
    // (Moved on every frame where frames are gathered.)
    let jitter = fract(ns.shaft.z
        + gradient_noise(floor(clip.xy / clip.w * vec2<f32>(wide, 1.0) * (360.0 * g.ext.w))));
    // Spread the taps by the sun's width: a cloud deck's beams are broad.
    let spread = clamp(ns.soft.y * 24.0 / ns.soft.z, 0.0, 6.0);
    // Both maps are drawn without perspective, so a step along the ray is the
    // same step across them: the matrices are used once, not at each point.
    let near_eye = ns.view_proj * vec4<f32>(eye, 1.0);
    let near_ray = ns.view_proj * vec4<f32>(ray, 0.0);
    let far_eye = g.sun_view_proj * vec4<f32>(eye, 1.0);
    let far_ray = g.sun_view_proj * vec4<f32>(ray, 0.0);
    var lit = 0.0;
    for (var i = 0u; i < SHAFT_STEPS; i++) {
        let t = (f32(i) + jitter) / f32(SHAFT_STEPS);
        // More taps near the eye, where the air in view is: spaced as t to
        // the one and a half (the last covers an eighth of the reach).
        let s = reach * t * sqrt(t);
        // The first and last taps count for the stretch out to their end of
        // the ray. Counted alike, only the pixels whose last tap comes down
        // to the ground would see its shadow: dark specks in the air.
        var share = 1.0;
        if i == 0u {
            share = 0.5 + jitter;
        } else if i == SHAFT_STEPS - 1u {
            share = 1.5 - jitter;
        }
        lit += share
            * air_light(near_eye + near_ray * s, far_eye + far_ray * s, SPIRAL_12[i] * (SPIRAL_12_TO_8 * spread));
    }
    lit /= f32(SHAFT_STEPS);
    shaft_is = g.sun_color.rgb * (strength * (lit - SHAFT_BASE));
    return shaft_is;
}

// Fade lit colour into the air, with the sun's light in it.
fn finish(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let out = finish_air(c, world);
    if ns.shaft.x <= 0.0 || g.quality.x < 1.5 {
        return out;
    }
    let lit = max(out + shaft_light(world), out * SHAFT_LEAST);
    if g.fx.y > 0.0 {
        return min(lit, vec3<f32>(g.fx.y));
    }
    return lit;
}
