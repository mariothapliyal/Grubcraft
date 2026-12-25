// The realistic look's sky (weather.rs): two compute passes.
//
// `cs_noise` runs once, at the start: four tiling noises in one texture, which
// the clouds here and the cloud shadows, puddles, snow drifts and fog on the
// ground (weather.wgsl) all read, so the deck overhead and the shadows under
// it are one field.
//
// `cs_dome` keeps a picture of the whole sky, with its clouds marched and lit
// by the sun: longitude across, the square root of the height up (so most of
// its rows are near the horizon, where a low camera looks). A 32nd of its
// texels is made again each frame, spread evenly over it, so a full sky costs
// about what a 180 by 180 image does. The sky, every puddle, the wet ground and
// the water then read it with one tap.

struct Sky {
    // xyz: toward the sun (or the moon), w: 1 at night
    sun: vec4<f32>,
    // rgb: its light (HDR), w: how much of the sky is cloud
    sun_color: vec4<f32>,
    // rgb: the sky overhead (HDR), w: how stormy the deck is
    top: vec4<f32>,
    // rgb: the sky at the horizon (HDR)
    horizon: vec4<f32>,
    // rgb: the air toward the sun (HDR), w: the phase (0 to 31), or -1 for
    // every texel
    haze: vec4<f32>,
    // xy: how far the deck has drifted (in noise tiles)
    drift: vec4<f32>,
};

@group(0) @binding(0) var<uniform> s: Sky;
@group(0) @binding(1) var noise: texture_2d<f32>;
@group(0) @binding(2) var wrap: sampler;
@group(0) @binding(3) var dome: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var noise_out: texture_storage_2d<rgba8unorm, write>;

// ---- the noises

fn hash_cell(c: vec2<i32>, period: vec2<i32>, seed: u32) -> vec2<f32> {
    let w = vec2<u32>(((c % period) + period) % period);
    var h = w.x * 0x9E3779B1u ^ (w.y * 0x85EBCA77u) ^ (seed * 0xC2B2AE3Du);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12u)) * 0x297A2D39u;
    h = h ^ (h >> 15u);
    return vec2<f32>(f32(h & 0xFFFFu), f32(h >> 16u)) / 65535.0;
}

// Gradient noise that repeats every `period` cells, about -0.7 to 0.7.
fn gradient(p: vec2<f32>, period: vec2<i32>, seed: u32) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var corner: array<f32, 4>;
    for (var k = 0; k < 4; k++) {
        let o = vec2<i32>(k & 1, k >> 1);
        let a = hash_cell(i + o, period, seed).x * 6.2831853;
        corner[k] = dot(vec2<f32>(cos(a), sin(a)), f - vec2<f32>(o));
    }
    return mix(mix(corner[0], corner[1], u.x), mix(corner[2], corner[3], u.x), u.y);
}

// How near the nearest of a scatter of points is: 1 on it, 0 a cell away.
fn cells(p: vec2<f32>, side: i32, seed: u32) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let period = vec2<i32>(side);
    var near = 1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<i32>(x, y);
            let d = vec2<f32>(o) + hash_cell(i + o, period, seed) - f;
            near = min(near, dot(d, d));
        }
    }
    return 1.0 - sqrt(near);
}

fn gradient_fbm(uv: vec2<f32>, first: i32, octaves: i32, seed: u32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var period = first;
    for (var i = 0; i < octaves; i++) {
        sum += amp * gradient(uv * f32(period), vec2<i32>(period), seed + u32(i));
        amp *= 0.5;
        period *= 2;
    }
    return sum;
}

fn cells_fbm(uv: vec2<f32>, first: i32, seed: u32) -> f32 {
    return cells(uv * f32(first), first, seed) * 0.6
        + cells(uv * f32(first * 2), first * 2, seed + 1u) * 0.27
        + cells(uv * f32(first * 4), first * 4, seed + 2u) * 0.13;
}

@compute @workgroup_size(8, 8)
fn cs_noise(@builtin(global_invocation_id) id: vec3<u32>) {
    let side = textureDimensions(noise_out);
    if id.x >= side.x || id.y >= side.y {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(side);
    // r: the deck's cover, broad billows; g: the billows' own edges;
    // b: the lie of the land for water and snow; a: long ripples across x.
    let soft = gradient_fbm(uv, 4, 6, 11u);
    let puff = cells_fbm(uv, 7, 23u);
    let cover = clamp(0.5 + soft * 0.95 + (puff - 0.5) * 0.42, 0.0, 1.0);
    let edges = clamp((cells_fbm(uv, 14, 41u) - 0.18) * 1.5, 0.0, 1.0);
    let lie = clamp(0.5 + gradient_fbm(uv, 8, 6, 67u) * 1.05, 0.0, 1.0);
    let bent = uv + vec2<f32>(0.0, gradient_fbm(uv, 4, 4, 83u) * 0.05);
    let long = gradient(vec2<f32>(bent.x * 6.0, bent.y * 40.0), vec2<i32>(6, 40), 97u) * 0.8
        + gradient(vec2<f32>(bent.x * 14.0, bent.y * 88.0), vec2<i32>(14, 88), 101u) * 0.4;
    textureStore(noise_out, vec2<i32>(id.xy), vec4<f32>(cover, edges, lie, clamp(0.5 + long * 0.8, 0.0, 1.0)));
}

// ---- the dome

// Noise tiles across a cloud base's own height, and how deep the deck is.
const DECK_SCALE: f32 = 0.105;
const DECK_DEPTH: f32 = 0.62;
const STEPS: i32 = 18;

fn deck_cover(d: vec3<f32>) -> f32 {
    let cover = s.sun_color.w;
    // A storm breaks open low toward the sun, so the light comes in under it.
    let flat_sun = normalize(vec2<f32>(s.sun.x, s.sun.z) + vec2<f32>(1e-4, 0.0));
    let toward = max(dot(normalize(d.xz + vec2<f32>(1e-5, 0.0)), flat_sun), 0.0);
    let gap = s.top.w * pow(toward, 3.0) * (1.0 - smoothstep(0.05, 0.5, d.y)) * (1.0 - s.sun.w);
    return cover * (1.0 - 0.42 * gap);
}

// How thick the cloud is at `uv` (noise tiles), `h` of the way up the deck,
// `near` times the deck's height away.
fn density(uv: vec2<f32>, h: f32, cover: f32, near: f32) -> f32 {
    if h <= 0.0 || h >= 1.0 {
        return 0.0;
    }
    let broad = textureSampleLevel(noise, wrap, uv + s.drift.xy, 0.0).r;
    let edge = mix(0.80, 0.14, cover);
    let body = clamp((broad - edge) / (1.0 - edge) * 1.9, 0.0, 1.0);
    if body <= 0.0 {
        return 0.0;
    }
    // Flat below, heaped above: the thicker the cloud the taller.
    let shape = smoothstep(0.0, 0.10, h) * (1.0 - smoothstep(0.35 + 0.35 * body, 0.55 + 0.45 * body, h));
    if shape <= 0.0 {
        return 0.0;
    }
    // Far off, where a row of the dome steps over whole billows, only their
    // average is left: the fine ones would draw as lines.
    var f1 = 0.45;
    if near < 9.0 {
        let fine = textureSampleLevel(noise, wrap, uv * 4.0 + s.drift.xy * 2.1 + vec2<f32>(h * 0.31, h * 0.17), 0.0).g;
        f1 = mix(f1, fine, 1.0 - smoothstep(4.0, 9.0, near));
    }
    var f2 = 0.45;
    if near < 3.6 {
        let finer = textureSampleLevel(noise, wrap, uv * 11.0 - s.drift.xy * 1.3 + vec2<f32>(-h * 0.4, h * 0.6), 0.0).g;
        f2 = mix(f2, finer, 1.0 - smoothstep(1.6, 3.6, near));
    }
    let worn = body * shape - (1.0 - f1) * 0.62 * (1.0 - 0.7 * body) - (1.0 - f2) * 0.30 * (1.0 - 0.5 * body);
    return clamp(worn * 2.2, 0.0, 1.0);
}

fn phase(cos_sun: f32, k: f32) -> f32 {
    return (1.0 - k * k) / pow(1.0 + k * k - 2.0 * k * cos_sun, 1.5) * 0.25;
}

// The sky with nothing in it.
fn clear_sky(d: vec3<f32>) -> vec3<f32> {
    let up = clamp(d.y, 0.0, 1.0);
    let cos_sun = dot(d, s.sun.xyz);
    var c = mix(s.horizon.rgb, s.top.rgb, pow(up, 0.42));
    // Deeper blue away from the sun, a warm band along the horizon under it.
    let side = 0.5 + 0.5 * cos_sun;
    c *= mix(0.72, 1.08, side);
    let low = pow(1.0 - up, 7.0);
    c = mix(c, s.haze.rgb, low * side * side * 0.75);
    let m = max(cos_sun, 0.0);
    let veil = 1.0 - 0.75 * s.top.w;
    c += s.sun_color.rgb * (pow(m, 7.0) * 0.10 + pow(m, 48.0) * 0.30 + pow(m, 420.0) * 0.9) * veil;
    return c;
}

fn sky_at(d: vec3<f32>, jitter: f32) -> vec4<f32> {
    let clear = clear_sky(d);
    let cover = deck_cover(d);
    let storm = s.top.w;
    var c = clear;
    var through = 1.0;
    // Ice cloud, high and thin, in streaks: only where the deck lets it show.
    let hi = d.xz / (d.y + 0.12);
    let turned = vec2<f32>(hi.x * 0.8 + hi.y * 0.6, hi.y * 0.8 - hi.x * 0.6) * 2.2;
    let streak = textureSampleLevel(noise, wrap, turned * vec2<f32>(0.035, 0.05) + s.drift.xy * 0.4, 0.0);
    let ice = smoothstep(0.42, 0.95, streak.r * 0.7 + streak.a * 0.45) * smoothstep(0.02, 0.3, d.y) * (0.07 + 0.30 * cover) * (1.0 - storm) * (1.0 - 0.7 * s.sun.w);
    let cos_sun = dot(d, s.sun.xyz);
    let ice_light = s.sun_color.rgb * (0.22 + 0.55 * phase(cos_sun, 0.6)) + s.top.rgb * 0.5;
    c = mix(c, ice_light, ice * 0.75);
    through *= 1.0 - ice * 0.55;
    if cover > 0.02 {
        // The deck curves down to the horizon.
        let near = 1.0 / (d.y + 0.075);
        let across = near * DECK_DEPTH / f32(STEPS);
        let ahead = phase(cos_sun, 0.62) * 1.5 + phase(cos_sun, -0.2) * 0.9;
        let sun_uv = s.sun.xz / max(s.sun.y, 0.22);
        // Under a storm the deck's foot is lit by what is left of the sky
        // and by the break toward the sun; its bellies hang dark between.
        let foot_uv = d.xz * near * DECK_SCALE;
        let bend = textureSampleLevel(noise, wrap, foot_uv * 1.7 + s.drift.xy * 1.4, 0.0).rg - 0.5;
        let broad = textureSampleLevel(noise, wrap, foot_uv * vec2<f32>(0.9, 1.5) + bend * 0.10 + s.drift.xy, 0.0);
        let small = textureSampleLevel(noise, wrap, foot_uv * vec2<f32>(3.1, 4.3) + bend * 0.22 + s.drift.xy * 1.8, 0.0);
        let hang = clamp((broad.r - 0.5) * 1.7 + (small.r - 0.5) * 0.9 + (small.g - 0.45) * 0.35 + 0.5, 0.0, 1.0);
        let belly = mix(mix(1.18, 1.75, storm), mix(0.74, 0.30, storm), hang);
        let break_light = s.haze.rgb * (storm * 0.40 * pow(0.5 + 0.5 * cos_sun, 9.0) * exp(-d.y * 3.0));
        let shade_low = (mix(s.horizon.rgb * 0.60, s.top.rgb * vec3<f32>(0.92, 0.88, 1.18), storm) + break_light) * belly;
        let shade_high = mix(s.top.rgb, s.horizon.rgb, 0.45 * (1.0 - storm)) * mix(1.25, 0.9, storm) * mix(1.0, belly, 0.6);
        // Fair clouds are as white as sunlit paint; a storm's are only lit
        // round the break; the moon's are a faint silver.
        let bright = mix(mix(0.17 + ahead * 0.42, ahead * 0.42 * smoothstep(0.35, 0.98, cos_sun), storm), 0.05 + ahead * 0.10, s.sun.w);
        // The last sun comes through a long way of air: dimmer, and rose.
        let last = (1.0 - smoothstep(0.10, 0.32, s.sun.y)) * (1.0 - s.sun.w) * (1.0 - storm);
        let sunlight = s.sun_color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.36, 0.34), last);
        var light = vec3<f32>(0.0);
        var seen = 1.0;
        for (var i = 0; i < STEPS; i++) {
            let h = (f32(i) + jitter) / f32(STEPS);
            let uv = d.xz * (near + across * f32(i) + across * jitter) * DECK_SCALE;
            let here = density(uv, h, cover, near);
            if here > 0.004 {
                var over = 0.0;
                for (var k = 1; k <= 3; k++) {
                    let step = f32(k) * f32(k) * 0.055;
                    over += density(uv + sun_uv * step * DECK_DEPTH * DECK_SCALE, h + step, cover, near) * f32(k);
                }
                let direct = exp(-over * 1.25) + 0.30 * exp(-over * 0.28);
                let powder = 1.0 - 0.6 * exp(-here * 5.0);
                let lit = sunlight * (direct * powder * bright)
                    + mix(shade_low, shade_high, h);
                let take = 1.0 - exp(-here * mix(5.0, 7.5, storm) * 3.0 / f32(STEPS) * (1.0 + 0.25 * near / 4.0));
                light += seen * take * lit;
                seen *= 1.0 - take;
                if seen < 0.02 {
                    break;
                }
            }
        }
        // Far cloud goes into the air's colour.
        let air = exp(-near * mix(0.085, 0.11, storm));
        let far = mix(mix(s.horizon.rgb, clear, 0.6), s.top.rgb * 1.3 + break_light, storm * 0.8);
        let cloud = light + c * seen;
        c = mix(mix(c, far, (1.0 - seen) * 0.8), cloud, air);
        // Right at the horizon no cloud keeps its shape: what is seen there goes
        // on down past the edge of the map, where a shape would draw a streak.
        c = mix(mix(clear, far, cover * 0.8), c, smoothstep(0.0, 0.05, d.y));
        through *= mix(1.0, seen, air);
    }
    return vec4<f32>(min(c, vec3<f32>(40.0)), through);
}

@compute @workgroup_size(8, 8)
fn cs_dome(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(dome);
    var at = id.xy;
    if s.haze.w >= 0.0 {
        // The phase's bits, interleaved, so each frame's texels are spread
        // evenly and neighbours are never of the same age.
        let p = u32(s.haze.w);
        let x = ((p & 1u) << 2u) | ((p >> 1u) & 2u) | ((p >> 4u) & 1u);
        let y = (((p >> 1u) & 1u) << 1u) | ((p >> 3u) & 1u);
        at = id.xy * vec2<u32>(8u, 4u) + vec2<u32>(x ^ y, y);
    }
    if at.x >= size.x || at.y >= size.y {
        return;
    }
    let uv = (vec2<f32>(at) + 0.5) / vec2<f32>(size);
    let up = uv.y * uv.y;
    let turn = uv.x * 6.2831853;
    let flat_len = sqrt(max(1.0 - up * up, 0.0));
    let d = vec3<f32>(cos(turn) * flat_len, up, sin(turn) * flat_len);
    let jitter = fract(52.9829189 * fract(dot(vec2<f32>(at), vec2<f32>(0.06711056, 0.00583715))));
    textureStore(dome, vec2<i32>(at), sky_at(d, 0.1 + 0.8 * jitter));
}
