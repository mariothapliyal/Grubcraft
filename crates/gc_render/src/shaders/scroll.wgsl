// The war scroll, hung over the whole window (docs/54-war-scroll.md): the
// painted sheet from an array of strips, unrolled as far as it has got, with
// what is still rolled up on the roller at its foot.

struct Scroll {
    // The window, in pixels; the sheet's left edge in it; and its scale.
    size: vec2f,
    left: f32,
    scale: f32,
    // In the sheet's own pixels: what is at the window's top edge, how far
    // it is unrolled, how tall it is, and how tall its roller.
    top: f32,
    unrolled: f32,
    total: f32,
    roller: f32,
    // How much of the field behind it shows no more; the silk's edge; the
    // width of the sheet; the rows of the sheet a strip holds.
    opacity: f32,
    silk: f32,
    wide: f32,
    strip: f32,
    // Each scene: its top and foot, how far its ink has come out, its left.
    scenes: array<vec4f, 8>,
}

// Rows each strip repeats of its neighbours, above and below.
const PAD: f32 = 12.0;

@group(0) @binding(0) var<uniform> u: Scroll;
@group(0) @binding(1) var strips: texture_2d_array<f32>;
@group(0) @binding(2) var smoothly: sampler;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(p: vec2f) -> f32 {
    let q = fract(p * vec2f(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2f(1.0, 0.0)), w.x),
        mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), w.x),
        w.y,
    );
}

fn sheet(x: f32, y: f32) -> vec3f {
    let at = clamp(y, 0.0, u.total - 1.0);
    let k = floor(at / u.strip);
    let rows = u.strip + 2.0 * PAD;
    let uv = vec2f(x / u.wide, (at - k * u.strip + PAD) / rows);
    let per = 1.0 / u.scale;
    let c = textureSampleGrad(
        strips, smoothly, uv, i32(k),
        vec2f(per / u.wide, 0.0), vec2f(0.0, per / rows),
    );
    return c.rgb;
}

// The sheet with its scenes' ink still coming out.
fn painted(x: f32, y: f32) -> vec3f {
    var c = sheet(x, y);
    for (var i = 0; i < 8; i++) {
        let s = u.scenes[i];
        if s.z >= 1.0 || y < s.x || y > s.y || x < s.w || x > u.wide - s.w {
            continue;
        }
        // Blots spread from many places at once, and run together.
        let n = 0.6 * noise(vec2f(x, y) * 0.011) + 0.3 * noise(vec2f(x, y) * 0.045)
            + 0.1 * noise(vec2f(x, y) * 0.2);
        let out = smoothstep(0.0, 0.16, s.z * 1.2 - n);
        let bare = vec3f(0.83, 0.72, 0.52);
        c = mix(bare, c, out);
    }
    return c;
}

@fragment
fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let x = (pos.x - u.left) / u.scale;
    let y = pos.y / u.scale + u.top;
    // A dark room, a little lighter behind the scroll.
    let mid = (pos.xy / u.size - vec2f(0.5, 0.42)) * vec2f(1.0, 0.8);
    var c = vec3f(0.030, 0.021, 0.016) * (1.0 - 0.9 * smoothstep(0.1, 0.75, length(mid)));
    c *= 0.9 + 0.2 * noise(pos.xy * vec2f(0.012, 0.4));

    // What is still rolled up makes the roller stouter.
    let left = max(u.total - u.unrolled, 0.0);
    let bulk = u.roller + 74.0 * sqrt(left / u.total);
    let foot = u.unrolled;
    let head = foot - bulk;
    let on = x >= 0.0 && x < u.wide;
    let silk = x >= u.silk && x < u.wide - u.silk;

    // Its shadow on the wall.
    let dx = max(max(u.silk - x, x - (u.wide - u.silk)), 0.0);
    let dy = max(y - foot, 0.0);
    c *= 1.0 - 0.6 * exp(-(dx * dx + dy * dy) / 5200.0);

    if on && y >= 0.0 && y < head {
        let bare = silk || y < 40.0;
        if bare {
            c = painted(x, y);
            // Curling up on to the roller, and in the roller's shade.
            let near = (head - y) / 150.0;
            let bend = smoothstep(1.0, 0.0, near);
            c *= 1.0 - 0.42 * bend * bend;
            c += c * 0.16 * smoothstep(0.25, 0.0, abs(near - 0.75));
            // Hung cloth is never quite flat.
            c *= 0.985 + 0.03 * sin(x * 0.006 + y * 0.0011);
        }
    } else if on && y >= head && y < foot {
        let v = (y - head) / bulk;
        let round = sqrt(max(1.0 - (2.0 * v - 1.0) * (2.0 * v - 1.0), 0.0));
        // The wood's own share of the roller, in its middle.
        let rod = (v - 0.5) * bulk / u.roller + 0.5;
        let wood = sheet(x, u.total - u.roller + clamp(rod, 0.02, 0.98) * u.roller);
        let done = smoothstep(260.0, 0.0, left);
        if silk {
            // The back of the scroll: backing paper, wound on.
            let lines = 0.94 + 0.06 * noise(vec2f(x * 0.02, v * 40.0));
            let gleam = 0.35 * smoothstep(0.22, 0.0, abs(v - 0.30));
            let back = vec3f(0.50, 0.40, 0.26) * (0.10 + 0.80 * round * (1.0 - 0.45 * v) + gleam);
            let hem = min(x - u.silk, u.wide - u.silk - x);
            c = mix(back * lines * (0.75 + 0.25 * smoothstep(0.0, 14.0, hem)), wood, done);
        } else if rod >= 0.0 && rod <= 1.0 {
            c = wood;
        }
    }
    return vec4f(c, u.opacity);
}
