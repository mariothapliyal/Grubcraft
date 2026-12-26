// Smooth edges and full resolution from many frames (temporal.rs). Each frame
// the world is drawn smaller than the screen, moved by a part of a pixel; here
// its samples join those of the frames before, brought along with the camera.
//
// What the camera's move does not explain (men, leaves in the wind, smoke) is
// caught by its colour: the past is held within what the samples round a pixel
// show now (Salvi, "An excursion in temporal supersampling", 2016).

struct Temporal {
    // From a place on the screen now, with its depth, to where it was then.
    back: mat4x4<f32>,
    // xy: how far this frame's picture is moved (a share of it), z: 1 to
    // forget the past, -1 with no motion of the last frame, w: the drawn picture's size as a share of the screen's
    jitter: vec4<f32>,
    // xy: the drawn picture's size, zw: the finished one's
    size: vec4<f32>,
    // For motion.wgsl.
    now: mat4x4<f32>,
    was: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> t: Temporal;
@group(0) @binding(1) var drawn: texture_2d<f32>;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var past: texture_2d<f32>;
@group(0) @binding(4) var past_sampler: sampler;
// Where a man was, less where he is (a share of the picture); 9 elsewhere.
@group(0) @binding(5) var motion: texture_2d<f32>;
// The same of the frame before.
@group(0) @binding(6) var motion_was: texture_2d<f32>;

// The most samples' worth the past counts for: with the camera still, and as
// it moves (each move filters the past again, which softens it).
const MOST_STILL: f32 = 14.0;
const MOST_MOVING: f32 = 7.0;
// The share of the past a man at a run keeps.
const RUNNING_KEEPS: f32 = 0.2;
// How many standard deviations from the mean the past may be.
const HOLD_STILL: f32 = 1.35;
const HOLD_MOVING: f32 = 1.0;
// And where sparks, flames and smoke are, which move as nothing here knows.
const MOST_CLOUDS: f32 = 2.5;

struct Fullscreen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_temporal(@builtin(vertex_index) vi: u32) -> Fullscreen {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: Fullscreen;
    out.clip = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

// Blended squeezed to 0 to 1, or one glint would outweigh everything round it;
// and as brightness and two colour differences, along which colours spread.
fn squeeze(c: vec3<f32>) -> vec3<f32> {
    let s = c / (1.0 + max(c.r, max(c.g, c.b)));
    return vec3<f32>(dot(s, vec3<f32>(0.25, 0.5, 0.25)), (s.r - s.b) * 0.5, dot(s, vec3<f32>(-0.25, 0.5, -0.25)));
}

fn unsqueeze(y: vec3<f32>) -> vec3<f32> {
    let m = y.x - y.z;
    let s = max(vec3<f32>(m + y.y, y.x + y.z, m - y.y), vec3<f32>(0.0));
    return s / max(1.0 - max(s.r, max(s.g, s.b)), 1e-3);
}

// The past at `uv` through a Catmull-Rom filter, which keeps it sharp where a
// plain filtered read would soften it more each frame. Five reads: the corners
// count for next to nothing.
fn past_at(uv: vec2<f32>) -> vec4<f32> {
    let size = t.size.zw;
    let at = uv * size;
    let mid = floor(at - 0.5) + 0.5;
    let f = at - mid;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (mid - 1.0) / size;
    let p12 = (mid + w2 / w12) / size;
    let p3 = (mid + 2.0) / size;
    let centre = textureSampleLevel(past, past_sampler, p12, 0.0);
    let a = w12.x * w0.y;
    let b = w0.x * w12.y;
    let c = w12.x * w12.y;
    let d = w3.x * w12.y;
    let e = w12.x * w3.y;
    let sum = squeeze(textureSampleLevel(past, past_sampler, vec2<f32>(p12.x, p0.y), 0.0).rgb) * a
        + squeeze(textureSampleLevel(past, past_sampler, vec2<f32>(p0.x, p12.y), 0.0).rgb) * b
        + squeeze(centre.rgb) * c
        + squeeze(textureSampleLevel(past, past_sampler, vec2<f32>(p3.x, p12.y), 0.0).rgb) * d
        + squeeze(textureSampleLevel(past, past_sampler, vec2<f32>(p12.x, p3.y), 0.0).rgb) * e;
    return vec4<f32>(sum / (a + b + c + d + e), centre.a);
}

// Whether this place showed a man then where it shows none now, or the other
// way about: what was gathered there is not of what is here.
fn uncovered(was: vec2<f32>, man: bool) -> bool {
    if t.jitter.z < -0.5 {
        return false;
    }
    let last = vec2<i32>(t.size.xy) - 1;
    let at = vec2<i32>(floor(was * t.size.xy));
    if !man {
        return textureLoad(motion_was, clamp(at, vec2<i32>(0), last), 0).x < 4.0;
    }
    // His rim is a sample wider than he is.
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if textureLoad(motion_was, clamp(at + vec2<i32>(x, y), vec2<i32>(0), last), 0).x < 4.0 {
                return false;
            }
        }
    }
    return true;
}

// Whether a drawn colour is one: not none, nor endless.
fn is_whole(c: vec3<f32>) -> bool {
    return !(any(c != c) || any(abs(c) > vec3<f32>(1e6)));
}

// The 3 x 3 samples round `at`, smoothed. Only where there is no past, so
// they are read again there and not weighed at every pixel.
fn softly(at: vec2<f32>, mid: vec2<i32>, last: vec2<i32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let texel = mid + vec2<i32>(x, y);
            let c = textureLoad(drawn, clamp(texel, vec2<i32>(0), last), 0).rgb;
            let s = squeeze(select(vec3<f32>(0.0), max(c, vec3<f32>(0.0)), is_whole(c)));
            let d = vec2<f32>(texel) + 0.5 - at;
            let w = exp(-0.9 * dot(d, d));
            sum += s * w;
            weight += w;
        }
    }
    return sum / weight;
}

@fragment
fn fs_temporal(in: Fullscreen) -> @location(0) vec4<f32> {
    let last = vec2<i32>(t.size.xy) - 1;
    // Where this pixel is in the drawn picture, and the 3 x 3 samples there.
    let at = (in.uv + t.jitter.xy) * t.size.xy;
    let mid = vec2<i32>(floor(at));
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    var mean = vec3<f32>(0.0);
    var square = vec3<f32>(0.0);
    var nearest = 1.0;
    var nearest_at = clamp(mid, vec2<i32>(0), last);
    var off = 9.0;
    var clouds = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let texel = mid + vec2<i32>(x, y);
            let held = clamp(texel, vec2<i32>(0), last);
            let taken = textureLoad(drawn, held, 0);
            let whole = is_whole(taken.rgb);
            if whole {
                // Their mark in the alpha (`MARKS` in particles.rs).
                clouds = max(clouds, max(taken.a - 1.0, (1.0 - taken.a) * 64.0));
            }
            let s = squeeze(select(vec3<f32>(0.0), max(taken.rgb, vec3<f32>(0.0)), whole));
            let d = vec2<f32>(texel) + 0.5 - at;
            let far = dot(d, d);
            let w = exp(-2.3 * far);
            sum += s * w;
            weight += w;
            mean += s;
            square += s * s;
            off = min(off, far);
            // The nearest thing's move counts, so an edge brings its smooth
            // rim along with it.
            let z = textureLoad(depth, held, 0);
            if z < nearest {
                nearest = z;
                nearest_at = held;
            }
        }
    }
    let now = sum / weight;
    mean /= 9.0;
    let spread = sqrt(max(square / 9.0 - mean * mean, vec3<f32>(0.0)));
    // What this frame knows of this very pixel: a sample a pixel of the screen
    // away says little.
    let knows = max(exp(-1.6 * off / (t.jitter.w * t.jitter.w)), 0.08);

    let then = t.back * vec4<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, nearest, 1.0);
    let ndc = then.xy / max(then.w, 1e-6);
    var was = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let by = textureLoad(motion, nearest_at, 0).xy;
    let man = by.x < 4.0;
    // How far he went by himself, in pixels of the screen.
    var ran = 0.0;
    if man {
        ran = length((in.uv + by - was) * t.size.zw);
        was = in.uv + by;
    }
    if t.jitter.z > 0.5 || then.w <= 0.0 || any(was < vec2<f32>(0.0)) || any(was > vec2<f32>(1.0)) || uncovered(was, man) {
        // Nothing to go by but this frame: smoothed, or its samples show.
        return vec4<f32>(unsqueeze(softly(at, mid, last)), knows);
    }
    let moving = clamp(length((was - in.uv) * t.size.zw) * 2.0, 0.0, 1.0);
    let before = past_at(was);
    // Held to the box of what is here now, moved straight toward its middle.
    let half = spread * mix(HOLD_STILL, HOLD_MOVING, moving) + 0.002;
    let away = before.rgb - mean;
    let over = abs(away) / half;
    let out = max(over.x, max(over.y, over.z));
    let kept = mean + away / max(out, 1.0);
    // A past far outside was of something else: it soon counts for less.
    let trust = 1.0 / (1.0 + 0.7 * max(out - 1.0, 0.0));
    let most = mix(mix(MOST_STILL, MOST_MOVING, moving), MOST_CLOUDS, clamp(clouds, 0.0, 1.0));
    let count = min(before.a * trust, most)
        // A man running among others: what was gathered of him has them in it.
        * mix(1.0, RUNNING_KEEPS, smoothstep(2.0, 9.0, ran));
    let c = (kept * count + now * knows) / (count + knows);
    return vec4<f32>(unsqueeze(c), count + knows);
}
