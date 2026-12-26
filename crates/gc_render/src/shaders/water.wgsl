// The water's own surface, for the realistic look on High and Ultra
// (water.rs). It goes behind the Ultra world shader and uses its functions.
//
// The ground is drawn first as a dry bed. Over it go two draws of one mesh:
// `fs_water_through` dims what is under the surface by the way its light goes
// through the water (each colour its own), and `fs_water` lays the water's own
// light, its mirror, its foam and its ice on top. So whatever stands in the
// water (a pier, a wader, a drifting log) is under it as the bed is.

// How far the water stands over the map's line, a texel a tile: r now (its
// own level, the rivers' rise, less how low they run), g its own level.
@group(1) @binding(0) var water_level: texture_2d<f32>;
// The distance to the water's edge, two texels a tile: a half on the edge, up
// to one `SHORE_SPAN` tiles out, down to nothing as far ashore.
@group(1) @binding(1) var water_shore: texture_2d<f32>;
// The rules' news, a texel a tile: r how thick ice covers it, g a hole broken
// in that ice, b how much silt a flood has stirred up, a a dug channel.
@group(1) @binding(2) var water_state: texture_2d<f32>;
// Waves that repeat (water_waves.rs): rg the slope, b the height, a foam lace.
@group(1) @binding(3) var water_waves: texture_2d<f32>;
@group(1) @binding(4) var wave_sampler: sampler;

// Light lost in a tile of clear water: red first, so shallows are clear, then
// green, then blue-black.
const WT_ABSORB = vec3<f32>(2.6, 1.25, 1.35);
// The colour clear deep water gives back, and a silted flood's (linear).
const WT_DEEP = vec3<f32>(0.0055, 0.0170, 0.0185);
const WT_SHOAL = vec3<f32>(0.015, 0.031, 0.021);
const WT_SILT = vec3<f32>(0.125, 0.078, 0.038);

struct WaterOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
};

fn wt_level(xz: vec2<f32>) -> vec2<f32> {
    let size = vec2<f32>(textureDimensions(water_level));
    return textureSampleLevel(water_level, soft_sampler, xz / size, 0.0).rg;
}

fn wt_state(xz: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(water_state));
    return textureSampleLevel(water_state, soft_sampler, xz / size, 0.0);
}

fn wt_shore(xz: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(water_level));
    return (textureSampleLevel(water_shore, soft_sampler, xz / size, 0.0).r * 2.0 - 1.0) * SHORE_SPAN;
}

// How rough the wind makes the water, 0.3 on a still day to 1 in a storm.
fn wt_wind() -> f32 {
    return clamp(0.3 + 0.22 * g.wind.z, 0.3, 1.0);
}

fn wt_wind_dir() -> vec2<f32> {
    return select(WIND_DIR, g.wind.xy / max(g.wind.z, 1e-3), g.wind.z > 0.05);
}

// The long waves that lift the surface itself, in tiles, on open water.
fn wt_swell(xz: vec2<f32>, t: f32, open: f32) -> f32 {
    let d = wt_wind_dir();
    let s = vec2<f32>(-d.y, d.x);
    let a = sin(dot(xz, d) * 0.9 - t * 1.25 + 1.3 * sin(dot(xz, s) * 0.21));
    let b = sin(dot(xz, d * 0.8 + s * 0.6) * 1.55 - t * 1.7);
    let c = sin(dot(xz, d * 0.7 - s * 0.7) * 2.4 - t * 2.2);
    return (a * 0.5 + b * 0.3 + c * 0.2) * 0.075 * open * wt_wind();
}

// A block of water (its corner, its side, the quads along it), cut into
// triangles.
@vertex
fn vs_water(@builtin(vertex_index) vi: u32, @location(0) block: vec4<f32>) -> WaterOut {
    let quads = u32(block.w);
    let q = vi / 6u;
    let k = vi % 6u;
    let corner = vec2<f32>(f32(k == 1u || k == 2u || k == 4u), f32(k == 2u || k >= 4u));
    let xz = block.xy + (vec2<f32>(f32(q % quads), f32(q / quads)) + corner) * (block.z / block.w);
    var out: WaterOut;
    var y = g.misc.x + wt_level(xz).x;
    // Waves only near the eye, so blocks cut coarsely meet those cut finely.
    let near = 1.0 - smoothstep(30.0, 60.0, distance(g.camera_pos.xyz, vec3<f32>(xz.x, y, xz.y)));
    if near > 0.0 {
        let open = smoothstep(0.5, 3.9, wt_shore(xz));
        y += wt_swell(xz, g.misc.y, open) * near * (1.0 - g.sky_top.w);
    }
    out.world = vec3<f32>(xz.x, y, xz.y);
    out.clip = g.view_proj * vec4<f32>(out.world, 1.0);
    return out;
}

// What both draws need to know of a pixel of water.
struct Wet {
    // How deep the bed lies under it, where the view goes through it.
    depth: f32,
    // The way the light goes through the water, in and out.
    path: f32,
    // How silted: 0 clear, 1 a river in spate.
    flood: f32,
    swell: f32,
    // 1 in a dug channel, whose bed the heights don't know.
    dug: f32,
    through: vec3<f32>,
};

fn wt_wet(wp: vec3<f32>, v: vec3<f32>) -> Wet {
    var w: Wet;
    let lv = wt_level(wp.xz);
    let state = wt_state(wp.xz);
    w.dug = smoothstep(0.1, 0.4, state.a);
    let risen = max(lv.x - lv.y, 0.0);
    w.swell = risen + max(g.ext.x, 0.0);
    // Water that stands (behind a dam, say) lets its silt sink.
    w.flood = max(smoothstep(0.04, 0.35, risen) * state.b, smoothstep(0.04, 0.35, g.ext.x));
    // The view bends down as it goes in, so the bed it meets lies nearer.
    let down = sqrt(1.0 - (1.0 - v.y * v.y) * 0.565);
    let dug = CHANNEL_BED * w.dug;
    let under = max(wp.y - height_at(wp.xz) + dug, 0.0);
    let bent = -v.xz / max(down, 0.3) * 0.75;
    let bed = height_at(wp.xz + bent * min(under, 1.5)) - dug;
    w.depth = max(wp.y - bed, 0.0);
    w.path = w.depth * (1.0 / max(down, 0.3) + 1.0);
    // A little cloudy at best, so that a hand's depth already shows.
    w.through = exp(-WT_ABSORB * (1.0 + 7.0 * w.flood) * w.path);
    return w;
}

// Sunlight gathered by the waves on a shallow bed: the bright net.
fn wt_net(xz: vec2<f32>, t: f32) -> f32 {
    let a = textureSample(water_waves, wave_sampler, xz * 0.21 + vec2<f32>(t * 0.013, t * 0.009)).a;
    let b = textureSample(water_waves, wave_sampler, vec2<f32>(-xz.y, xz.x) * 0.27 + vec2<f32>(-t * 0.011, t * 0.015)).a;
    return min(a, b);
}

// What is under the surface, times how much of its light comes through.
@fragment
fn fs_water_through(in: WaterOut) -> @location(0) vec4<f32> {
    let wp = in.world;
    let v = normalize(g.camera_pos.xyz - wp);
    let w = wt_wet(wp, v);
    let net = wt_net(wp.xz - v.xz * w.depth * 0.5, g.misc.y);
    // Finer than a pixel from high up: gone by then.
    let pixel = max(length(dpdx(wp.xz)), length(dpdy(wp.xz)));
    let bright = max(g.sun_dir.y, 0.0) * (1.0 - smoothstep(0.015, 0.06, pixel)) * smoothstep(0.02, 0.25, w.depth) * (1.0 - g.sky_top.w) * (1.0 - w.flood)
        * (1.0 - 0.7 * g.light_meta.w);
    // The veil and the haze already lie on what was drawn, so this keeps to
    // the water's share.
    return vec4<f32>(w.through * (1.0 + bright * (net * 1.6 - 0.25)), 1.0);
}

struct Ripples {
    slope: vec2<f32>,
    // The slope lost to the texture's smaller copies, as a square.
    lost: f32,
    foam: f32,
    height: f32,
};

fn wt_tap(uv: vec2<f32>) -> vec4<f32> {
    let s = textureSample(water_waves, wave_sampler, uv);
    return vec4<f32>(s.rg * 2.0 - 1.0, s.b, s.a);
}

fn wt_tap_at(uv: vec2<f32>, lod: f32) -> vec4<f32> {
    let s = textureSampleLevel(water_waves, wave_sampler, uv, lod);
    return vec4<f32>(s.rg * 2.0 - 1.0, s.b, s.a);
}

// The waves the wind makes: four sizes, each at its own pace.
fn wt_wind_waves(xz: vec2<f32>, t: f32, pixel: f32, open: f32) -> Ripples {
    let d = wt_wind_dir();
    // The picture's waves run along +x: turn it to the wind.
    let m = mat2x2<f32>(d.x, -d.y, d.y, d.x);
    let p = m * xz;
    let k0 = wt_wind();
    let a = wt_tap(p * 0.031 - vec2<f32>(t * 0.020, 0.0));
    let b = wt_tap(p * vec2<f32>(0.083, 0.079) + vec2<f32>(0.37 - t * 0.043, t * 0.006));
    let c = wt_tap(p.yx * vec2<f32>(0.19, -0.21) + vec2<f32>(t * 0.05, 0.61 - t * 0.045));
    let e = wt_tap(p * 0.47 + vec2<f32>(0.11 - t * 0.12, t * 0.05));
    let s = a.xy * 0.16 * open + b.xy * 0.22 * (0.35 + 0.65 * open) + vec2<f32>(-c.y, c.x) * 0.16 + e.xy * 0.12;
    // Cat's-paws: the wind lies on the water in patches.
    let gusts = wt_tap(p * vec2<f32>(0.0045, 0.0080) - vec2<f32>(t * 0.0030, 0.0)).z;
    let k = k0 * (0.45 + 1.1 * smoothstep(0.30, 0.68, gusts));
    var out: Ripples;
    out.slope = (s * m) * k;
    out.lost = 0.0022 * k * k * smoothstep(0.0, 0.25, pixel);
    out.foam = b.a * 0.55 + c.a * 0.45;
    out.height = a.z * 0.6 * open + b.z * 0.4;
    return out;
}

// Threads of foam drawn out along `dir`, slid `by` tiles down it. The picture
// is turned to the two nearest of sixteen fixed ways and the two are mixed: turned to
// `dir` itself, a slight bend would swing it far off, so far from the map's
// corner, and tear it to specks.
fn wt_threads(xz: vec2<f32>, dir: vec2<f32>, scale: vec2<f32>, by: f32, lod: f32) -> vec4<f32> {
    let turn = atan2(dir.y, dir.x) * 2.5464791;
    let first = floor(turn);
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 2; i++) {
        let way = (first + f32(i)) * 0.39269908;
        let d = vec2<f32>(cos(way), sin(way));
        let q = vec2<f32>(dot(xz, d) - by, dot(xz, vec2<f32>(-d.y, d.x)));
        let share = 1.0 - abs(turn - first - f32(i));
        sum += textureSampleLevel(water_waves, wave_sampler, q * scale + 0.17, lod) * share;
    }
    return sum;
}

// The waves and the foam a current carries: a picture that slides down it in
// two fading copies (never the time since the start times the current, which
// would shear without end).
fn wt_run(xz: vec2<f32>, flow: vec2<f32>, t: f32, pixel: f32) -> Ripples {
    let speed = length(flow);
    let dir = flow / max(speed, 1e-4);
    let fast = smoothstep(0.08, 0.40, speed);
    var out: Ripples;
    let cycle = 3.0;
    let lod = log2(max(pixel * 512.0 * 0.21, 1e-3)) - 0.6;
    for (var i = 0; i < 2; i++) {
        let ph = fract(t / cycle + f32(i) * 0.5);
        let w = 1.0 - abs(2.0 * ph - 1.0);
        let q = xz - flow * ((ph - 0.5) * cycle * 3.2) + f32(i) * vec2<f32>(3.7, 9.1);
        let a = wt_tap_at(q * 0.085, lod - 1.3);
        let b = wt_tap_at(q.yx * 0.23 + 0.4, lod + 0.13);
        // Long threads down the current.
        let thread = wt_threads(q, dir, vec2<f32>(0.05, 0.21), 0.0, lod);
        out.slope += w * (a.xy * 0.20 + vec2<f32>(b.y, b.x) * 0.17) * (0.55 + 0.75 * fast);
        out.foam += w * (a.a * 0.35 + b.a * 0.25 + thread.a * 0.40);
        out.height += w * (a.z * 0.5 + thread.z * 0.5);
    }
    out.lost = 0.0030 * (0.5 + fast) * smoothstep(0.0, 0.25, pixel);
    return out;
}

// Plates of ice: how far to the nearest crack (x), and a number a plate (y).
fn wt_cracks(p: vec2<f32>) -> vec2<f32> {
    let cell = floor(p);
    let f = p - cell;
    var near = vec2<f32>(8.0);
    var own = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = vec2<f32>(f32(i), f32(j));
            let h = hash2(cell + c);
            let d = length(c + vec2<f32>(h, fract(h * 57.31)) - f);
            if d < near.x {
                near = vec2<f32>(d, near.x);
                own = fract(h * 13.7);
            } else {
                near.y = min(near.y, d);
            }
        }
    }
    return vec2<f32>(near.y - near.x, own);
}

// How open the ice is that something heavy went through: a ragged hole, not
// the tiles the rules break, with a few plates of it still afloat.
fn wt_broken(xz: vec2<f32>) -> f32 {
    let bend = vec2<f32>(vnoise(xz * 1.1), vnoise(xz.yx * 1.1 + 17.0)) - 0.5;
    let chip = vec2<f32>(vnoise(xz * 3.9 + 5.0), vnoise(xz.yx * 3.9 + 29.0)) - 0.5;
    let open = smoothstep(0.42, 0.50, wt_state(xz + bend * 1.5 + chip * 0.6).g);
    let plate = wt_cracks(xz * 0.75 + bend * 0.25);
    let afloat = smoothstep(0.07, 0.10, plate.x) * step(0.66, plate.y);
    return open * (1.0 - afloat);
}

// What the water mirrors: the sky and its clouds, or the banks, their trees and
// the hills, found by following the ray over the height map. (Not the soldiers
// and buildings: they are not in any map.)
// `off` is how far the nearest land is.
fn wt_mirror(wp: vec3<f32>, r: vec3<f32>, sun: f32, off: f32) -> vec3<f32> {
    let d = normalize(vec3<f32>(r.x, max(r.y, 0.03), r.z));
    let side = d.xz / max(length(d.xz), 1e-3);
    let climb = d.y / max(length(d.xz), 1e-3);
    var sky = sky_color(d, false);
    if g.light_meta.w > 0.02 {
        let cl = sky_clouds(d, pow(max(dot(d, g.sun_dir.xyz), 0.0), 3.0));
        sky = mix(sky, cl.rgb, cl.a);
    }
    // Clear of the land's height by the time it gets there.
    if climb * max(off, 1.0) > 5.0 {
        return sky;
    }
    let tiles = f32(textureDimensions(ecology).x);
    var gone = max(off * 0.85, 0.45);
    var hit = 0.0;
    var soil = vec3<f32>(0.0);
    var before = wp.y;
    var bare = 0.0;
    for (var i = 0; i < 9; i++) {
        let rise = gone * climb;
        if rise > 8.0 {
            break;
        }
        let at = wp.xz + side * gone;
        let ground = sample_height(vec2<i32>(fold(at) * g.map.x));
        let tree = textureSampleLevel(ecology, soft_sampler, at / tiles, 0.0).b;
        let top = ground + tree * 2.4;
        let y = wp.y + rise;
        let over = smoothstep(-0.05, 0.12 + 0.05 * gone, top - y);
        if over > hit {
            hit = over;
            // A bank that stands up out of the water shows its bare face.
            let face = smoothstep(0.25, 0.6, ground - max(before, wp.y)) * smoothstep(-0.1, 0.1, ground - y);
            soil = mix(vec3<f32>(0.075, 0.078, 0.030), vec3<f32>(0.018, 0.028, 0.010), clamp(tree * 1.6, 0.0, 1.0));
            soil = mix(soil, vec3<f32>(0.13, 0.12, 0.095), face);
            bare = face;
            if hit >= 1.0 {
                break;
            }
        }
        before = ground;
        gone = gone * 1.55;
    }
    // The face looks back at the eye, so it is lit only with the sun behind.
    let lit = mix(max(g.sun_dir.y, 0.0) * 0.45, max(dot(-side, g.sun_dir.xz), 0.0) * 0.8, bare);
    let land = soil * (g.sky_ambient.rgb * mix(0.8, 0.5, bare) + g.sun_color.rgb * lit * (0.3 + 0.7 * sun));
    return mix(sky, land, hit);
}

// The sun on waves: a lobe as wide as the waves too small to see make it.
fn wt_glint(n: vec3<f32>, v: vec3<f32>, lost: f32) -> f32 {
    let h = normalize(v + g.sun_dir.xyz);
    let nh = max(dot(n, h), 0.0);
    let a2 = 0.0007 + lost * 1.6;
    let den = nh * nh * (a2 - 1.0) + 1.0;
    let f = 0.02 + 0.98 * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    return f * a2 / (den * den * 12.6);
}

@fragment
fn fs_water(in: WaterOut) -> @location(0) vec4<f32> {
    let wp = in.world;
    let xz = wp.xz;
    let t = g.misc.y;
    let to_eye = g.camera_pos.xyz - wp;
    let dist = length(to_eye);
    let v = to_eye / max(dist, 1e-4);
    let pixel = max(length(dpdx(xz)), length(dpdy(xz)));
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let w = wt_wet(wp, v);
    let wd = water_data_at(xz);
    let state = wt_state(xz);
    let open = smoothstep(0.5, 6.0, wd.a * SHORE_REACH);
    // (A channel is all calm water, close to its banks.)
    let ashore = mix(wt_shore(xz), 3.0, w.dug);

    // The surface. The current slows toward the banks and doubles in a flood,
    // as the simulation's does.
    var flow = (wd.gb * 2.0 - 1.0) * FLOW_SCALE;
    flow = flow * mix(0.45, 1.0, smoothstep(0.0, 1.5, wd.a * SHORE_REACH)) * (1.0 + smoothstep(0.01, 0.05, w.swell));
    let speed = length(flow);
    let runs = smoothstep(0.02, 0.07, speed);
    let still = wt_wind_waves(xz, t, pixel, open);
    var run: Ripples;
    if runs > 0.0 {
        run = wt_run(xz, flow, t, pixel);
    }
    var fall = smoothstep(0.12, 0.45, wd.r * FALL_SCALE);
    // Which way the water itself runs down, and the falls a flood or a dam
    // makes (the bake knows only the map's own).
    var tilt = vec2<f32>(0.0);
    if fall > 0.0 || w.swell > 0.01 {
        let e = 0.6;
        tilt = vec2<f32>(
            wt_level(xz + vec2<f32>(e, 0.0)).x - wt_level(xz - vec2<f32>(e, 0.0)).x,
            wt_level(xz + vec2<f32>(0.0, e)).x - wt_level(xz - vec2<f32>(0.0, e)).x,
        ) / (2.0 * e);
        fall = max(fall, smoothstep(0.15, 0.5, length(tilt)) * smoothstep(0.05, 0.2, w.depth) * smoothstep(0.0, 1.0, ashore));
    }
    let calm = smoothstep(0.0, 0.18, w.depth) * (1.0 + 0.8 * w.flood + 1.5 * fall);
    let slope = mix(still.slope, run.slope + still.slope * 0.3, runs) * calm;
    let lost = mix(still.lost, run.lost, runs) + 0.02 * fall;
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    // White water. On an open shore, lines of small breakers come in and run
    // out at the edge; in a current it gathers where the bed is shallow and
    // the water fast; a fall is all white; a gale tears the crests.
    let edge = clamp(w.depth / 0.10, 0.0, 1.0);
    let ragged = (still.height - 0.5) * 1.3;
    let lap = fract(ashore * 0.62 + t * 0.16 + ragged * 0.35);
    let breaker = smoothstep(0.62, 0.94, lap) * (1.0 - smoothstep(0.94, 1.0, lap))
        * (1.0 - smoothstep(0.6, 2.6, ashore)) * (0.25 + 0.75 * open);
    let wash = 1.0 - smoothstep(0.02, 0.13 + 0.10 * sin(t * 0.9 + ragged * 5.0) * open, w.depth);
    var white = smoothstep(0.42, 0.75, still.foam) * breaker * 0.9;
    white = max(white, wash * smoothstep(0.30, 0.62, still.foam) * mix(0.55, 0.85, open));
    let shoal = 1.0 - smoothstep(0.10, 0.55, w.depth);
    let rush = smoothstep(0.10, 0.42, speed) * (0.22 + 0.78 * shoal) + 0.45 * w.flood * runs;
    white = max(white, smoothstep(0.80 - 0.52 * rush, 1.08 - 0.45 * rush, run.foam + 0.25 * (run.height - 0.5)) * runs);
    // (A fall's threads run down it, along the slope of the water itself.)
    if fall > 0.0 {
        let down = -tilt / max(length(tilt), 1e-3);
        let lod = log2(max(pixel * f32(textureDimensions(water_waves).x), 1e-3));
        let a = wt_threads(xz, down, vec2<f32>(0.05, 0.21), t * 1.7, max(lod - 2.6, 0.0));
        let b = wt_threads(xz, down, vec2<f32>(0.10, 0.36), t * 1.5, max(lod - 1.8, 0.0));
        let threads = a.b * 0.55 + b.b * 0.45 + (a.a - 0.3) * 0.25;
        white = max(white, smoothstep(0.80 - 0.48 * fall, 1.05 - 0.40 * fall, threads));
    }
    let gale = smoothstep(0.75, 1.0, wt_wind()) * open;
    white = max(white, gale * smoothstep(0.60, 0.80, still.height) * smoothstep(0.45, 0.8, still.foam));
    white = clamp(white, 0.0, 1.0) * edge;

    // Light: the sun and sky through the surface, given back by the deep.
    let sun = sunlight(wp, up);
    let sun_up = g.sun_color.rgb * max(g.sun_dir.y, 0.0) * sun;
    let sky_light = ambient_light(up);
    let clear = mix(WT_SHOAL, WT_DEEP, smoothstep(0.15, 1.6, w.depth));
    // A fen's water is brown, a highland's cold: a third of the land's hue.
    var body = clear * mix(vec3<f32>(1.0), water_albedo(xz) / vec3<f32>(0.0116, 0.0467, 0.0467), 0.35);
    let cloudy = 0.8 + 0.4 * run.height;
    // (Darker in the realistic look, whose storm sun is strong and warm: it
    // would light the silt to the colour of dry sand.)
    body = mix(body, WT_SILT * select(1.0, 0.4, REAL) * cloudy, w.flood);
    // Thin crests let the light through.
    let crest = max(mix(still.height, run.height, runs) - 0.5, 0.0) * 0.9;
    body = body * (1.0 + crest * open);
    // The faces turned to the sun take in more of it: what shows the waves
    // from straight above, where the mirror is weak.
    let toward = dot(-slope, g.sun_dir.xz) / max(g.sun_dir.y, 0.25);
    body = body * clamp(1.0 + 2.6 * toward, 0.35, 2.4);
    let deep = body * (sun_up + sky_light * 1.2) * (vec3<f32>(1.0) - w.through);

    let nv = max(dot(n, v), 0.0);
    // Rough water, seen low, shows its near faces: less of a mirror.
    let fresnel = (0.025 + 0.975 * pow(1.0 - nv, 5.0) / (1.0 + 20.0 * lost + 1.5 * w.flood)) * edge;
    let r = reflect(-v, normalize(vec3<f32>(n.x * 0.7, n.y, n.z * 0.7)));
    // (Within the shore map's reach the finer distance.)
    let land_off = select(wd.a * SHORE_REACH - 1.0, max(ashore, 0.0), ashore < 3.0) * (1.0 - 0.9 * w.dug);
    var mirror = wt_mirror(wp, r, sun, land_off);
    if REAL {
        // Rain breaks the mirror up, and the river under it is dark and cold
        // with only a gleam of the low sun's sky.
        let rain = smoothstep(0.4, 0.9, g.misc.w);
        let cold = luma(mirror) * vec3<f32>(0.80, 1.0, 1.12);
        mirror = mix(mirror, mix(cold, mirror, 0.35) / (1.6 + 2.5 * luma(mirror)), rain);
    }
    // Under heavy cloud the sun has no edge to glitter with.
    let dull = 1.0 - 0.85 * smoothstep(0.35, 0.8, g.light_meta.w);
    var glint = g.sun_color.rgb * min(wt_glint(n, v, lost) * 0.6, 0.8) * sun * edge * dull;
    var streak = vec3<f32>(0.0);
    if g.fx.w > 0.5 {
        let wl = water_lights(wp, n, r);
        streak = wl.streak * 0.8 * edge;
    }

    var cover = fresnel;
    var c = deep * (1.0 - cover) + mirror * cover + glint + streak;

    if white > 0.0 {
        let foam = FOAM_ALBEDO * 0.85 * mix(vec3<f32>(1.0), vec3<f32>(0.80, 0.66, 0.50), w.flood * 0.7);
        let lit = foam * (sun_up * (0.75 + 0.25 * dot(n, g.sun_dir.xyz)) + sky_light);
        c = mix(c, lit, white * 0.92);
        cover = mix(cover, 1.0, white * 0.92);
    }

    // Ice: a cold winter's in the shallows, or as thick as the rules say.
    var frozen = g.sky_top.w * (1.0 - smoothstep(0.30, 0.46, w.depth + (still.height - 0.5) * 0.12));
    frozen = max(frozen, smoothstep(0.35, 0.65, state.r + (vnoise(xz * 1.9) - 0.5) * 0.3));
    if state.g > 0.004 {
        frozen *= 1.0 - wt_broken(xz);
    }
    if frozen > 0.002 {
        // (The copy to read is worked out: no differences inside a branch.)
        let lod = log2(max(pixel * f32(textureDimensions(water_waves).x), 1e-3));
        let s1 = textureSampleLevel(water_waves, wave_sampler, xz * 0.060, lod - 4.06);
        let s2 = textureSampleLevel(water_waves, wave_sampler, xz.yx * 0.17 + 0.3, lod - 2.56);
        // Black ice where it is clear and white where it froze full of air;
        // long cracks part it into plates, some healed white and some open.
        let bent = xz + (s1.rg - 0.5) * 2.2 + (s2.rg - 0.5) * 0.5;
        let big = wt_cracks(bent * 0.13);
        let small = wt_cracks(bent * 0.41 + 7.0);
        let fade = 1.0 / (1.0 + pixel * 12.0);
        let line = max(1.0 - smoothstep(0.0, 0.014 + pixel * 0.16, big.x),
            0.55 * (1.0 - smoothstep(0.0, 0.016 + pixel * 0.45, small.x)) * step(0.55, small.y)) * fade;
        let blind = smoothstep(0.30, 0.75, vnoise(xz * 0.11 + 3.0) * 0.55 + s1.b * 0.30 + s2.b * 0.15 + (big.y - 0.5) * 0.25);
        let thin = vec3<f32>(0.028, 0.070, 0.088);
        var ice = mix(thin, vec3<f32>(0.36, 0.47, 0.53), 0.10 + 0.75 * blind);
        ice = mix(ice, vec3<f32>(0.70, 0.78, 0.82), line * 0.8);
        let snow = max(snow_blanket(xz, g.light_meta.y), 0.75 * smoothstep(0.50, 0.66, s1.b) * g.sky_top.w);
        ice = mix(ice, SNOW_ALBEDO, snow);
        let flat_n = normalize(vec3<f32>((s2.r - 0.5) * 0.05, 1.0, (s2.g - 0.5) * 0.05));
        let gloss = (0.04 + 0.96 * pow(1.0 - max(dot(flat_n, v), 0.0), 5.0)) * (1.0 - snow) * 0.7;
        let lit = ice * (sun_up + sky_light) * (1.0 - gloss)
            + wt_mirror(wp, reflect(-v, flat_n), sun, land_off) * gloss
            + g.sun_color.rgb * min(wt_glint(flat_n, v, 0.004), 1.0) * sun * dull * (1.0 - snow);
        // Thin at its rim, where the dark water shows.
        let sheet = frozen * mix(0.72, 1.0, max(max(snow, blind), line));
        c = mix(c, lit, sheet);
        cover = mix(cover, 1.0, sheet);
    }

    // What this hides of the bed, colour by colour, takes its share of the
    // air between it and the eye; the bed's own share lies on it already.
    let hides = vec3<f32>(1.0) - w.through * (1.0 - cover);
    let some = max(hides, vec3<f32>(1e-3));
    let out = finish(c / some, wp) * hides;
    return vec4<f32>(veil(out, xz), cover);
}
