// After the world is drawn in linear HDR: the glow (bloom) and the film
// curve and colour grade that bring the frame to the screen.
//
// Glow: the bright parts of the frame (sun glints on metal, emitted light)
// are kept and shrunk down a chain of half-size images, then grown back up,
// each level adding its blur to the one above, so a highlight spreads into a
// soft halo (the method of Jimenez, "Next generation post processing in Call
// of Duty: Advanced Warfare", 2014).

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;

// Composite only.
@group(0) @binding(2) var bloom: texture_2d<f32>;
//#if high

// What the composite grades the frame with (`Grade` in post.rs).
struct Grade {
    // x: exposure, y: contrast, z: saturation, w: vignette
    tone: vec4<f32>,
    // rgb: tint of the dark end
    shadow_tint: vec4<f32>,
    // rgb: tint of the bright end
    light_tint: vec4<f32>,
    // x: film grain, y: time in seconds, z: the world's resolution as a share
    // of the screen's (under 1 it is scaled up, and sharpened), w: how much
    // it is sharpened at full resolution
    film: vec4<f32>,
    // xy: the shake (an offset of the picture), z: the zoom that hides its
    // edges, w: the height of each letterbox bar, as a share of the screen
    camera: vec4<f32>,
    // x: tilt-shift strength, y: sun shaft strength, zw: where the sun is on
    // the screen (a share of its width and height)
    focus: vec4<f32>,
    // x: the tier (0 standard, 1 High, 2 Ultra), y: 1 for the hue-keeping
    // film curve and the grade table, z: the display's peak white (HDR
    // scale; 1 for an ordinary screen), w: the height of the glow's first
    // level in texels
    mode: vec4<f32>,
    // High and Ultra's glow. x: threshold, y: knee, z: a multiplier on the
    // glow's strength, w: how warm the coarse levels are (the halation)
    bloom: vec4<f32>,
    // The weather's veils (High and Ultra). x: rain, y: snow, z: the waste's
    // dust, w: how many layers of rain and snow (0 for none)
    air: vec4<f32>,
    // x: the lean of the rain across the screen, y: how strong the veils are
    // at this zoom, z: 1 where Ultra's extras are on, w: how many sources of
    // haze and shock there are
    view: vec4<f32>,
    // The sources of heat haze and shock rings (`Distortion` in post.rs):
    // xy where on the screen, z how big (a share of its height), w how far
    // they move the picture (above zero a shimmering column over a fire,
    // below it a ring of shocked air).
    distort: array<vec4<f32>, 12>,
    // The way out of the eye through the screen's middle, and what a step of
    // 1 across and up it (-1 to 1) adds
    ray: array<vec4<f32>, 3>,
    // xyz: the way rain falls, w: how far the eye is above the ground
    fall: vec4<f32>,
};
@group(0) @binding(3) var<uniform> grade: Grade;

// The grade table of High and Ultra (grade_lut.rs): 32 slices of 32 x 32 side
// by side, x = red + 32 * blue, y = green. Composite only.
@group(0) @binding(4) var lut: texture_2d<f32>;

const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);
//#endif

// How strongly the glow adds to the frame; 0 with the glow off.
override BLOOM_STRENGTH: f32 = 0.0;

// Light brighter than this (in the HDR scale, where sunlit white paint is
// about 1.7) starts to glow, easing in over `KNEE` below it.
const THRESHOLD: f32 = 2.2;
const KNEE: f32 = 0.8;

struct Fullscreen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle that covers the screen.
@vertex
fn vs_fullscreen(@builtin(vertex_index) vi: u32) -> Fullscreen {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: Fullscreen;
    out.clip = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn tap(uv: vec2<f32>, texel: vec2<f32>, x: f32, y: f32) -> vec3<f32> {
    return textureSampleLevel(src, src_sampler, uv + texel * vec2<f32>(x, y), 0.0).rgb;
}

// Thirteen filtered taps: a 6 × 6 texel footprint without the blockiness of
// a plain 2 × 2 average.
fn downsample(uv: vec2<f32>) -> vec3<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    let inner = tap(uv, t, -1.0, -1.0) + tap(uv, t, 1.0, -1.0) + tap(uv, t, -1.0, 1.0)
        + tap(uv, t, 1.0, 1.0);
    let corners = tap(uv, t, -2.0, -2.0) + tap(uv, t, 2.0, -2.0) + tap(uv, t, -2.0, 2.0)
        + tap(uv, t, 2.0, 2.0);
    let edges = tap(uv, t, 0.0, -2.0) + tap(uv, t, -2.0, 0.0) + tap(uv, t, 2.0, 0.0)
        + tap(uv, t, 0.0, 2.0);
    return tap(uv, t, 0.0, 0.0) * 0.125 + inner * 0.125 + corners * 0.03125 + edges * 0.0625;
}

// The first step down keeps only light above the threshold.
@fragment
fn fs_bloom_prefilter(in: Fullscreen) -> @location(0) vec4<f32> {
    var c = downsample(in.uv);
    // A pixel that came out not-a-number or infinite must not spread over
    // the screen through the blur.
    if any(c != c) || any(abs(c) > vec3<f32>(1e6)) {
        c = vec3<f32>(0.0);
    }
    let bright = max(c.r, max(c.g, c.b));
    var soft = clamp(bright - THRESHOLD + KNEE, 0.0, 2.0 * KNEE);
    soft = soft * soft / (4.0 * KNEE + 1e-4);
    let keep = max(soft, bright - THRESHOLD) / max(bright, 1e-4);
    // Clamp single blazing pixels so they don't flicker as they move.
    return vec4<f32>(min(c * keep, vec3<f32>(32.0)), 1.0);
}

//#if high
// High and Ultra's first step: the same 13 taps, but each of the five
// overlapping boxes they make is weighted by 1 / (1 + its brightness) before
// they are added (Karis, "High quality bloom", 2013), so one blazing pixel
// cannot flicker through the whole glow; then a lower threshold over a wider
// knee, so light from about the white of sunlit paint starts to glow.
fn downsample_karis(uv: vec2<f32>) -> vec3<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    let a = tap(uv, t, -2.0, -2.0);
    let b = tap(uv, t, 0.0, -2.0);
    let c = tap(uv, t, 2.0, -2.0);
    let d = tap(uv, t, -2.0, 0.0);
    let e = tap(uv, t, 0.0, 0.0);
    let f = tap(uv, t, 2.0, 0.0);
    let g = tap(uv, t, -2.0, 2.0);
    let h = tap(uv, t, 0.0, 2.0);
    let i = tap(uv, t, 2.0, 2.0);
    let j = tap(uv, t, -1.0, -1.0);
    let k = tap(uv, t, 1.0, -1.0);
    let l = tap(uv, t, -1.0, 1.0);
    let m = tap(uv, t, 1.0, 1.0);
    let g0 = (a + b + d + e) * 0.25;
    let g1 = (b + c + e + f) * 0.25;
    let g2 = (d + e + g + h) * 0.25;
    let g3 = (e + f + h + i) * 0.25;
    let g4 = (j + k + l + m) * 0.25;
    let w0 = 0.125 / (1.0 + dot(g0, LUMA));
    let w1 = 0.125 / (1.0 + dot(g1, LUMA));
    let w2 = 0.125 / (1.0 + dot(g2, LUMA));
    let w3 = 0.125 / (1.0 + dot(g3, LUMA));
    let w4 = 0.5 / (1.0 + dot(g4, LUMA));
    return (g0 * w0 + g1 * w1 + g2 * w2 + g3 * w3 + g4 * w4) / (w0 + w1 + w2 + w3 + w4);
}

@fragment
fn fs_bloom_prefilter_hq(in: Fullscreen) -> @location(0) vec4<f32> {
    var c = downsample_karis(in.uv);
    if any(c != c) || any(abs(c) > vec3<f32>(1e6)) {
        c = vec3<f32>(0.0);
    }
    let threshold = grade.bloom.x;
    let knee = grade.bloom.y;
    let bright = max(c.r, max(c.g, c.b));
    var soft = clamp(bright - threshold + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee + 1e-4);
    let keep = max(soft, bright - threshold) / max(bright, 1e-4);
    return vec4<f32>(min(c * keep, vec3<f32>(32.0)), 1.0);
}

//#endif
@fragment
fn fs_bloom_down(in: Fullscreen) -> @location(0) vec4<f32> {
    return vec4<f32>(downsample(in.uv), 1.0);
}

// A 3 × 3 tent blur of the smaller level, added onto the larger one.
@fragment
fn fs_bloom_up(in: Fullscreen) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = tap(in.uv, t, 0.0, 0.0) * 4.0;
    c += (tap(in.uv, t, -1.0, 0.0) + tap(in.uv, t, 1.0, 0.0) + tap(in.uv, t, 0.0, -1.0)
        + tap(in.uv, t, 0.0, 1.0)) * 2.0;
    c += tap(in.uv, t, -1.0, -1.0) + tap(in.uv, t, 1.0, -1.0) + tap(in.uv, t, -1.0, 1.0)
        + tap(in.uv, t, 1.0, 1.0);
    return vec4<f32>(c / 16.0, 1.0);
}

//#if high

// High and Ultra's step up: the same tent, and the coarse levels (the wide,
// faint halo) take a warm cast, as light scattering inside a lens and film
// does: the glow of a bright thing is white at its heart and amber at its
// edge. The level is found from the size of the image read (`mode.w` is the
// first level's height).
const HALATION = vec3<f32>(1.0, 0.64, 0.4);

@fragment
fn fs_bloom_up_hq(in: Fullscreen) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    var c = tap(in.uv, t, 0.0, 0.0) * 4.0;
    c += (tap(in.uv, t, -1.0, 0.0) + tap(in.uv, t, 1.0, 0.0) + tap(in.uv, t, 0.0, -1.0)
        + tap(in.uv, t, 0.0, 1.0)) * 2.0;
    c += tap(in.uv, t, -1.0, -1.0) + tap(in.uv, t, 1.0, -1.0) + tap(in.uv, t, -1.0, 1.0)
        + tap(in.uv, t, 1.0, 1.0);
    let level = log2(grade.mode.w * t.y);
    let warm = grade.bloom.w * smoothstep(1.0, 3.5, level);
    return vec4<f32>(c / 16.0 * mix(vec3<f32>(1.0), HALATION, warm), 1.0);
}
//#else
// What the composite grades the frame with (`Grade` in post.rs).
struct Grade {
    // x: exposure, y: contrast, z: saturation, w: vignette
    tone: vec4<f32>,
    // rgb: tint of the dark end
    shadow_tint: vec4<f32>,
    // rgb: tint of the bright end
    light_tint: vec4<f32>,
    // x: film grain, y: time in seconds, z: the world's resolution as a share
    // of the screen's (under 1 it is scaled up, and sharpened), w: how much
    // it is sharpened at full resolution
    film: vec4<f32>,
    // xy: the shake (an offset of the picture), z: the zoom that hides its
    // edges, w: the height of each letterbox bar, as a share of the screen
    camera: vec4<f32>,
    // x: tilt-shift strength, y: sun shaft strength, zw: where the sun is on
    // the screen (a share of its width and height)
    focus: vec4<f32>,
};
@group(0) @binding(3) var<uniform> grade: Grade;
//#endif

// The film curve: Narkowicz's fit of the ACES curve (2015). look.rs has its
// inverse, which turns an authored colour into the HDR value that draws as it.
fn film(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

//#if high
// High and Ultra's curve. Below an HDR value of 2 (about 0.96 once drawn,
// above every authored sky, haze and paint colour but the very whitest) it
// is the plain curve per channel, so those colours (look.rs turns an sRGB
// colour into the HDR value that draws as it with the inverse of that curve)
// land where they always did. Above it the colour keeps its ratios instead: the
// plain curve squeezes each channel on its own, so a blazing orange turns
// yellow and a bright blue turns cyan; here the brightest channel is
// curved and the others follow in proportion, and what is far past the
// shoulder runs to white, as light does on film.
fn film_hue(x: vec3<f32>) -> vec3<f32> {
    let per = film(x);
    let m = max(x.r, max(x.g, x.b));
    let peak = film(vec3<f32>(m)).x;
    var keep = x * (peak / max(m, 1e-4));
    keep = mix(keep, vec3<f32>(peak), smoothstep(3.0, 14.0, m));
    return mix(per, keep, smoothstep(2.0, 5.0, m));
}

// The grade of a display colour from the table, by hand: a filtered tap on
// each of the two slices the blue falls between (a tap never reaches
// across to the next slice), blended by its fraction.
fn grade_table(u: vec3<f32>) -> vec3<f32> {
    let z = clamp(u.b, 0.0, 1.0) * 31.0;
    let s0 = floor(z);
    let s1 = min(s0 + 1.0, 31.0);
    let x = clamp(u.r, 0.0, 1.0) * 31.0 + 0.5;
    let y = (clamp(u.g, 0.0, 1.0) * 31.0 + 0.5) / 32.0;
    let a = textureSampleLevel(lut, src_sampler, vec2<f32>((s0 * 32.0 + x) / 1024.0, y), 0.0).rgb;
    let b = textureSampleLevel(lut, src_sampler, vec2<f32>((s1 * 32.0 + x) / 1024.0, y), 0.0).rgb;
    return mix(a, b, z - s0);
}

// ---- the weather in front of the lens (High and Ultra). The particles draw
// rain and snow in the world, where the camera is near them; from the
// strategy view's far zooms (past about 110 tiles) they are specks, so these
// layers of streaks and flakes, drawn on the screen over the finished glow,
// carry the weather at every zoom. Layers are at different scales and speeds,
// so the near ones move across the far ones (a parallax), and a gust mask
// rolling with the wind thickens and thins them in sheets. Cells of a grid,
// each holding at most one streak or flake; nothing is read from a texture.

fn vnoise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash12(i), hash12(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash12(i + vec2<f32>(0.0, 1.0)), hash12(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// How much of a pixel one layer of blown grit covers: a streak per occupied
// cell, leaning with the wind and falling at the layer's speed.
fn grit_layer(uv: vec2<f32>, aspect: f32, t: f32, i: f32, density: f32, lean: f32) -> f32 {
    let scale = 46.0 * pow(0.68, i);
    var p = vec2<f32>(uv.x * aspect, uv.y) * scale;
    p.x += p.y * lean;
    p.y -= t * (1.3 + 0.55 * i) * scale;
    let cell = floor(p);
    let f = fract(p);
    let h = hash12(cell + vec2<f32>(i * 17.0, 3.0));
    if h > density {
        return 0.0;
    }
    let width = 0.05 + 0.025 * i;
    let x = width + (1.0 - 2.0 * width) * hash12(cell * 1.7 + vec2<f32>(5.0, i));
    let across = 1.0 - smoothstep(0.0, width, abs(f.x - x));
    let along = smoothstep(0.0, 0.18, f.y) * (1.0 - smoothstep(0.55, 0.95, f.y));
    return across * along * (0.55 + 0.45 * hash12(cell + vec2<f32>(11.0, 29.0)));
}

// Rain and snow fall through the world round the eye, not down the glass:
// each layer is the wall of a cylinder about the way they fall, some tiles
// out, unrolled into cells. So streaks run together toward the ground under
// a high camera, as they do from a tower, and stand upright to a rider.
//
// `q`: x the way round (0 to 1), y how far down the wall per tile of radius,
// z how far off the axis the ray points (its sine), w the angle a pixel spans.
const FALL_RADII = array<f32, 5>(44.0, 27.0, 16.0, 9.5, 5.5);

// How much of layer `i` stands above the ground, which is `reach` tiles from
// the axis along this ray.
fn above_ground(i: i32, reach: f32) -> f32 {
    return 1.0 - smoothstep(0.75, 1.0, FALL_RADII[i] / reach);
}

fn falling_rain(q: vec4<f32>, t: f32, i: i32, density: f32) -> f32 {
    let near = f32(i) * 0.25;
    let columns = floor(mix(620.0, 230.0, near));
    let long = mix(0.13, 0.42, near);
    let x = q.x * columns;
    let column = floor(x);
    let own = hash12(vec2<f32>(column, f32(i) * 31.0 + 7.0));
    let y = q.y / long - t * (13.0 / (FALL_RADII[i] * long)) * (0.85 + 0.3 * own) + own * 37.0;
    let row = floor(y);
    let h = hash12(vec2<f32>(column + f32(i) * 57.0, row));
    if h > density {
        return 0.0;
    }
    // A streak never thinner than a pixel: a finer one is fainter instead.
    let cell = 6.2831853 / columns * q.z;
    let thin = mix(0.045, 0.06, near);
    let width = max(thin, 0.9 * q.w / cell);
    let at = 0.25 + 0.5 * hash12(vec2<f32>(row, column + 3.0));
    let across = 1.0 - smoothstep(0.0, width, abs(fract(x) - at));
    let f = fract(y);
    let along = smoothstep(0.02, 0.6, f) * (1.0 - smoothstep(0.86, 0.96, f));
    return across * along * min(thin / width * 1.6, 1.0) * (0.45 + 0.55 * h / density);
}

// Soft flakes, round on the screen, wandering as they come down.
fn falling_snow(q: vec4<f32>, t: f32, i: i32, density: f32) -> f32 {
    let near = f32(i) * 0.25;
    let columns = floor(mix(560.0, 150.0, near));
    let side = 6.2831853 / columns;
    let wander = sin(t * 0.9 + q.y * 9.0 + f32(i) * 2.1) * 0.30 + sin(t * 0.37 + q.x * 40.0) * 0.25;
    let x = q.x * columns + wander;
    let long = side * mix(1.6, 2.2, near);
    let y = q.y / long - t * (1.9 / (FALL_RADII[i] * long));
    let cell = vec2<f32>(floor(x), floor(y));
    let h = hash12(cell + vec2<f32>(f32(i) * 57.0, 9.0));
    if h > density {
        return 0.0;
    }
    let at = 0.28 + 0.44 * vec2<f32>(hash12(cell + vec2<f32>(3.0, 1.0)), hash12(cell + vec2<f32>(8.0, 6.0)));
    let off = (vec2<f32>(fract(x), fract(y)) - at) * vec2<f32>(side * q.z, long * q.z * q.z);
    let size = max(side * q.z * (0.13 + 0.10 * h / density), 1.1 * q.w);
    return 1.0 - smoothstep(size * 0.35, size, length(off));
}

fn precipitation(c: vec3<f32>, uv: vec2<f32>, aspect: f32) -> vec3<f32> {
    let t = grade.film.y;
    let lean = grade.view.x;
    let strength = grade.view.y;
    let layers = i32(grade.air.w);
    let luma = dot(c, LUMA);
    var out = c;
    // A gust mask, rolling with the wind: the weather comes in sheets.
    let gust = 0.55 + 0.45 * smoothstep(0.3, 0.8, vnoise2(uv * vec2<f32>(2.2 * aspect, 1.1) - vec2<f32>(t * (0.05 + lean * 0.4), 0.0)));
    if grade.air.x + grade.air.y > 0.0 && layers > 0 {
        let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
        let d = normalize(grade.ray[0].xyz + grade.ray[1].xyz * ndc.x + grade.ray[2].xyz * ndc.y);
        let axis = grade.fall.xyz;
        let side = normalize(cross(axis, vec3<f32>(0.0, 0.0, 1.0)));
        let down = dot(d, axis);
        let off = max(sqrt(max(1.0 - down * down, 0.0)), 0.02);
        let round = atan2(dot(d, cross(axis, side)), dot(d, side)) * 0.15915494 + 0.5;
        let pixel = 2.0 * length(grade.ray[2].xyz) / f32(textureDimensions(src).y);
        let q = vec4<f32>(round, down / off, off, pixel);
        // What would fall past the ground is not there.
        let ground = grade.fall.w / max(-d.y, 1e-4);
        // Straight down the axis the cells run to nothing.
        let open = smoothstep(0.10, 0.28, off);
        // Rain shows against what is behind it: faint in the dark, brighter
        // over light ground, and as gold as the light toward a low sun.
        if grade.air.x > 0.0 {
            let density = (0.08 + 0.40 * grade.air.x) * gust;
            var rain = 0.0;
            for (var i = 0; i < layers; i++) {
                let seen = above_ground(i, off * ground);
                if seen > 0.0 {
                    rain += falling_rain(q, t, i, density) * seen * (0.55 + 0.12 * f32(i));
                }
            }
            let tone = mix(vec3<f32>(0.72, 0.82, 1.0), grade.light_tint.rgb, 0.3) * (0.09 + 0.60 * luma);
            out += tone * min(rain, 1.0) * open * (grade.air.x * 0.9 + 0.1) * strength;
        }
        if grade.air.y > 0.0 {
            let density = (0.08 + 0.34 * grade.air.y) * gust;
            var snow = 0.0;
            for (var i = 0; i < layers; i++) {
                let seen = above_ground(i, off * ground);
                if seen > 0.0 {
                    snow += falling_snow(q, t, i, density) * seen * (0.9 - 0.08 * f32(i));
                }
            }
            out += vec3<f32>(0.92, 0.95, 1.0) * (0.16 + 0.62 * luma) * min(snow, 1.0) * open * strength;
        }
    }
    if grade.air.z > 0.0 {
        // The waste's dust: a warm veil in drifting bands, and grit blown
        // along the ground.
        let drift = vec2<f32>(t * (0.07 + lean * 0.3) + 3.0, 0.0);
        let band = vnoise2(uv * vec2<f32>(2.6 * aspect, 1.3) - drift) * 0.65 + vnoise2(uv * vec2<f32>(6.1 * aspect, 3.0) - drift * 2.0) * 0.35;
        let veil = grade.air.z * smoothstep(0.3, 0.85, band) * (0.25 + 0.75 * uv.y);
        let dust = vec3<f32>(0.95, 0.62, 0.34) * (0.08 + 0.5 * luma);
        out = mix(out, dust, min(veil * 0.2 * strength, 0.25));
        var grit = 0.0;
        for (var i = 0; i < 2; i++) {
            // The rain's cells turned on their side: streaks along the wind.
            grit += grit_layer(vec2<f32>(uv.y, 1.0 - uv.x + 0.0), 1.0 / aspect, t, f32(i + 1), 0.16 * grade.air.z, -0.35) * 0.6;
        }
        out += dust * min(grit, 1.0) * grade.air.z * 0.7 * strength;
    }
    return out;
}

// How far round the sun its glow makes ghosts, and how far a ghost may reach
// on the screen, both in heights of the picture.
const GHOST_REACH: f32 = 0.12;
const GHOST_SIZE: f32 = 0.35;
// Ghosts of the sun's glow, for the ride and first person on Ultra: the glow
// mirrored through the middle of the picture a few times, each in its own tint
// and fading toward the edge, as light bouncing between a lens's glass does.
// Taken from the finished glow image, so they cost a few taps in the pixels they
// cover while the sun is near the screen (`grade.focus.y`), nothing otherwise. Only the glow
// close round the sun counts: a bright sky mirrored whole lies over the ground
// as a coloured fog.
fn lens_ghosts(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(src));
    let wide = size.x / size.y;
    var acc = vec3<f32>(0.0);
    for (var i = 0; i < 5; i++) {
        var k = 0.0;
        var tint = vec3<f32>(1.0);
        switch i {
            case 0: { k = 0.45; tint = vec3<f32>(1.0, 0.75, 0.5); }
            case 1: { k = 0.9; tint = vec3<f32>(0.6, 0.85, 1.0); }
            case 2: { k = 1.4; tint = vec3<f32>(0.24, 0.32, 0.24); }
            case 3: { k = 2.0; tint = vec3<f32>(0.3, 0.2, 0.26); }
            default: { k = -0.5; tint = vec3<f32>(1.0, 0.9, 0.6); }
        }
        let at = uv + (vec2<f32>(0.5) - uv) * k;
        // A ghost is drawn 1 / |1 - k| times the size of what it mirrors.
        let reach = min(GHOST_REACH, GHOST_SIZE * abs(1.0 - k));
        let off = (at - grade.focus.zw) * vec2<f32>(wide, 1.0);
        let inside = f32(all(at == clamp(at, vec2<f32>(0.0), vec2<f32>(1.0))));
        let edge = 1.0 - smoothstep(0.25, 0.75, length(at - 0.5));
        let share = inside * edge * (1.0 - smoothstep(0.0, reach, length(off)));
        if share > 0.0 {
            acc += textureSampleLevel(bloom, src_sampler, at, 0.0).rgb * tint * share;
        }
    }
    return acc;
}
//#else
const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);
//#endif

fn hash12(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

// The tilt-shift look blurs the picture up to this many texels at its top and
// bottom edges, over a spiral of this many taps.
const TILT_RADIUS: f32 = 9.0;
const TILT_TAPS: i32 = 12;
// The row of the screen that stays sharp: the middle of the field, which is
// above the middle of the window (the command bar fills the bottom).
const TILT_CENTRE: f32 = 0.4;
// Sun shafts: steps of a march from a pixel toward the sun, how much of the
// way it goes, how much each step counts less, and how bright (in the HDR
// scale) the sky must be to send light down a shaft.
const SHAFT_STEPS: i32 = 14;
const SHAFT_REACH: f32 = 0.85;
const SHAFT_FADE: f32 = 0.93;
const SHAFT_LOW: f32 = 1.0;
const SHAFT_HIGH: f32 = 2.2;

// How much a world drawn at a lower resolution is sharpened as it is scaled
// up, at the lowest scale (less nearer full size).
const SHARPEN: f32 = 0.9;
// The lowest scale (`MIN_WORLD_SCALE` in lib.rs).
const MIN_SCALE: f32 = 0.5;

// The picture at `uv`: the filtered texel, sharpened against its four
// neighbours to give back the edges the filtering softens, and held inside
// their range so no edge rings (after AMD's contrast-adaptive sharpening).
fn sharpened(uv: vec2<f32>, amount: f32) -> vec3<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(src));
    let c = textureSampleLevel(src, src_sampler, uv, 0.0).rgb;
    let n = textureSampleLevel(src, src_sampler, uv - vec2<f32>(0.0, t.y), 0.0).rgb;
    let s = textureSampleLevel(src, src_sampler, uv + vec2<f32>(0.0, t.y), 0.0).rgb;
    let w = textureSampleLevel(src, src_sampler, uv - vec2<f32>(t.x, 0.0), 0.0).rgb;
    let e = textureSampleLevel(src, src_sampler, uv + vec2<f32>(t.x, 0.0), 0.0).rgb;
    let lo = min(c, min(min(n, s), min(w, e)));
    let hi = max(c, max(max(n, s), max(w, e)));
    return clamp(c + (c - (n + s + w + e) * 0.25) * amount, lo, hi);
}

// The world drawn at `scale` of the screen's resolution, sharpened at least as
// much as the full-size picture is (so stepping the scale down never softens
// it).
fn upscaled(uv: vec2<f32>, scale: f32) -> vec3<f32> {
    let amount = SHARPEN * clamp((1.0 - scale) / (1.0 - MIN_SCALE), 0.0, 1.0);
    return sharpened(uv, max(amount, grade.film.w));
}

//#if high
// The most the picture is moved at any point (a share of the screen's height).
const MOST_BEND: f32 = 0.0032;

// How far the sources of heat and shock move the picture at `at` (a share of
// the screen). Each has an early-out: a pixel far from every source pays a
// few compares for each.
fn air_bend(at: vec2<f32>) -> vec2<f32> {
    let aspect = f32(textureDimensions(src).x) / f32(textureDimensions(src).y);
    let t = grade.film.y;
    var bend = vec2<f32>(0.0);
    let count = u32(grade.view.w);
    for (var i = 0u; i < count; i++) {
        let d = grade.distort[i];
        let p = (at - d.xy) * vec2<f32>(aspect, 1.0);
        let r = d.z;
        if d.w > 0.0 {
            // Heat: the air shimmers in a column that rises from the source,
            // wider at the foot and dying out above.
            if abs(p.x) > r * 2.2 || p.y > r * 0.8 || p.y < -r * 6.0 {
                continue;
            }
            let q = vec2<f32>(p.x / (r * (1.0 + 0.5 * clamp(-p.y / r, 0.0, 3.0))), (p.y + r * 1.5) / (r * 3.2));
            let fall = exp(-dot(q, q) * 2.2);
            let wave = vec2<f32>(
                sin(p.y / r * 9.0 - t * 7.0 + p.x / r * 3.0 + f32(i)),
                cos(p.y / r * 7.0 - t * 5.3 + p.x / r * 2.3),
            );
            bend += wave * vec2<f32>(1.0 / aspect, 1.0) * (fall * d.w);
        } else {
            // A ring of shocked air: the picture is pushed along the ring's
            // normal where the front is, and a little back inside it.
            let dist = length(p);
            if dist > r * 1.5 || dist < 1e-4 {
                continue;
            }
            let front = (dist - r) / (0.16 * r + 0.004);
            let band = exp(-front * front) - 0.35 * exp(-(front + 1.6) * (front + 1.6));
            bend += (p / dist) * vec2<f32>(1.0 / aspect, 1.0) * (band * d.w);
        }
    }
    // Sources overlap over a burning street: the sum never bends the
    // picture more than the strongest of them can alone.
    let most = length(bend);
    return bend * min(1.0, MOST_BEND / max(most, 1e-6));
}
//#endif
@fragment
fn fs_composite(in: Fullscreen) -> @location(0) vec4<f32> {
    // The picture, shaken: zoomed in about the middle and moved.
//#if high
    let shaken = (in.uv - 0.5) / grade.camera.z + 0.5 + grade.camera.xy;
    // High and Ultra: bent by the heat over fires and by shock rings.
    var uv = shaken;
    if grade.view.w > 0.5 {
        uv += air_bend(shaken);
    }
//#else
    let uv = (in.uv - 0.5) / grade.camera.z + 0.5 + grade.camera.xy;
//#endif
    var c: vec3<f32>;
    // Tilt-shift: out of focus toward the top and bottom edges, so the
    // battlefield looks like a table of miniatures. The centre stays sharp.
    let blur = grade.focus.x * smoothstep(0.12, 0.4, abs(in.uv.y - TILT_CENTRE));
    if blur > 0.03 {
        // Screen pixels, whatever the world's resolution.
        let texel = grade.film.z / vec2<f32>(textureDimensions(src));
        var acc = vec3<f32>(0.0);
        for (var i = 0; i < TILT_TAPS; i++) {
            let a = f32(i) * 2.3999632;
            let r = sqrt((f32(i) + 0.5) / f32(TILT_TAPS)) * blur * TILT_RADIUS;
            acc += textureSampleLevel(src, src_sampler, uv + vec2<f32>(cos(a), sin(a)) * r * texel, 0.0).rgb;
        }
        c = acc / f32(TILT_TAPS);
    } else if grade.film.z < 0.999 {
        c = upscaled(uv, grade.film.z);
    } else if grade.film.w > 0.0 {
        c = sharpened(uv, grade.film.w);
    } else {
        c = textureSampleLevel(src, src_sampler, uv, 0.0).rgb;
    }
    if BLOOM_STRENGTH > 0.0 {
//#if high
        c += textureSampleLevel(bloom, src_sampler, uv, 0.0).rgb * (BLOOM_STRENGTH * grade.bloom.z);
        if grade.view.z > 0.5 && grade.focus.y > 0.0 {
            c += lens_ghosts(uv) * (BLOOM_STRENGTH * 0.1 * grade.focus.y);
        }
    }
    if grade.mode.x > 0.5 && (grade.air.x + grade.air.y + grade.air.z) > 0.0 {
        c = precipitation(c, uv, vec2<f32>(textureDimensions(src)).x / vec2<f32>(textureDimensions(src)).y);
//#else
        c += textureSampleLevel(bloom, src_sampler, uv, 0.0).rgb * BLOOM_STRENGTH;
//#endif
    }
    // Sun shafts: march from here toward the sun, gathering the bright sky
    // seen through gaps (what is in the way is dark and gathers nothing).
    if grade.focus.y > 0.0 {
        let step = (grade.focus.zw - uv) * (SHAFT_REACH / f32(SHAFT_STEPS));
        var p = uv;
        var w = 1.0;
        var shaft = vec3<f32>(0.0);
        for (var i = 0; i < SHAFT_STEPS; i++) {
            p += step;
            let s = textureSampleLevel(src, src_sampler, p, 0.0).rgb;
            // Past the edge of the picture there is nothing to gather (the
            // edge texel would smear down the screen).
            let inside = f32(all(p == clamp(p, vec2<f32>(0.0), vec2<f32>(1.0))));
            shaft += s * smoothstep(SHAFT_LOW, SHAFT_HIGH, dot(s, LUMA)) * w * inside;
            w *= SHAFT_FADE;
        }
        c += shaft / f32(SHAFT_STEPS) * grade.focus.y * grade.light_tint.rgb;
    }
//#if high
    var p: vec3<f32>;
    if grade.mode.x > 0.5 && grade.mode.y > 0.5 {
        // High and Ultra: the hue-keeping curve, saturation, then the rest of
        // the grade as a table (split toning and contrast, made once for the
        // look; grade_lut.rs).
        var t = film_hue(c * grade.tone.x);
        t = max(mix(vec3<f32>(dot(t, LUMA)), t, grade.tone.z), vec3<f32>(0.0));
        p = min(grade_table(pow(t, vec3<f32>(1.0 / 2.2))), vec3<f32>(grade.mode.z));
    } else {
        // Film curve, then split toning: cool shade, warm light.
        var t = film(c * grade.tone.x);
        t = t * mix(grade.shadow_tint.rgb, grade.light_tint.rgb, smoothstep(0.05, 0.7, dot(t, LUMA)));
        // Saturation, then contrast round mid grey in display space.
        t = max(mix(vec3<f32>(dot(t, LUMA)), t, grade.tone.z), vec3<f32>(0.0));
        p = pow(t, vec3<f32>(1.0 / 2.2));
        p = clamp((p - 0.45) * grade.tone.y + 0.45, vec3<f32>(0.0), vec3<f32>(1.0));
    }
//#else
    // Film curve, then split toning: cool shade, warm light.
    var t = film(c * grade.tone.x);
    t = t * mix(grade.shadow_tint.rgb, grade.light_tint.rgb, smoothstep(0.05, 0.7, dot(t, LUMA)));
    // Saturation, then contrast round mid grey in display space.
    t = max(mix(vec3<f32>(dot(t, LUMA)), t, grade.tone.z), vec3<f32>(0.0));
    var p = pow(t, vec3<f32>(1.0 / 2.2));
    p = clamp((p - 0.45) * grade.tone.y + 0.45, vec3<f32>(0.0), vec3<f32>(1.0));
//#endif
    // Vignette.
    let q = in.uv - 0.5;
    p = p * (1.0 - grade.tone.w * smoothstep(0.15, 0.75, dot(q, q) * 2.2));
    // Film grain, strongest in the mid tones, and dither (triangular noise
    // of one display step) so the sky's gradient does not band.
    // Both change every frame.
    let seed = in.clip.xy + fract(grade.film.y * 7.13) * 91.7;
    let grain = hash12(seed) - 0.5;
    let mid = 4.0 * p.g * (1.0 - p.g);
    let dither = (hash12(seed + 17.1) + hash12(seed + 43.7) - 1.0) * (1.0 / 255.0);
    p = clamp(p + grain * grade.film.x * mid + dither, vec3<f32>(0.0), vec3<f32>(1.0));
    // Letterbox bars, with a soft edge of a pixel or two.
    let bar = grade.camera.w;
    if bar > 0.0 {
        let edge = fwidth(in.uv.y) * 1.5;
        p = p * smoothstep(bar - edge, bar + edge, min(in.uv.y, 1.0 - in.uv.y));
    }
    return vec4<f32>(pow(p, vec3<f32>(2.2)), 1.0);
}
