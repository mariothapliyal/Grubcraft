// The hero abilities' and faction powers' shapes (`particles/spells.rs`, which
// says what each is). Appended to the High and Ultra world shader, so it shares
// `Globals`, the ground's height, the fog of war and the air.
//
// Every pattern is worked out from its place in the shape: no textures. A
// pattern gives light (which adds) and ink (which covers), both premultiplied.

const MARK_WAVE: u32 = 0u;
const MARK_SEAL: u32 = 1u;
const MARK_SUN: u32 = 2u;
const MARK_CRACKS: u32 = 3u;
const MARK_VEINS: u32 = 4u;
const MARK_MAW: u32 = 5u;
const MARK_HARMONIC: u32 = 6u;
const MARK_GHOST: u32 = 7u;
const MARK_LEDGER: u32 = 8u;
const MARK_STREAK: u32 = 9u;
const MARK_RIM: u32 = 10u;
const MARK_GUT: u32 = 11u;
const MARK_FIELD: u32 = 12u;

const BAND_SLASH: u32 = 0u;
const BAND_BEAM: u32 = 1u;
const BAND_THREAD: u32 = 2u;
const BAND_PILLAR: u32 = 3u;
const BAND_CHAIN: u32 = 4u;
const BAND_WISP: u32 = 5u;

const TURN: f32 = 6.2831853;

// Light and what covers.
struct Paint {
    own: vec3<f32>,
    ink: vec4<f32>,
};

// A bump of height 1 at `c`, about `w` either side.
fn sp_bump(x: f32, c: f32, w: f32) -> f32 {
    let d = (x - c) / w;
    return exp(-d * d);
}

// A line `w` either side of 0, never thinner than a pixel (`px` tiles).
fn sp_line(d: f32, w: f32, px: f32) -> f32 {
    let e = max(px, w * 0.35);
    return (1.0 - smoothstep(max(w - e, 0.0), w + e, abs(d))) * min(w / max(px, 1e-4) + 0.35, 1.0);
}

fn sp_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let q = b - a;
    return length(p - a - q * clamp(dot(p - a, q) / dot(q, q), 0.0, 1.0));
}

fn sp_ring_noise(a: f32, r: f32, n: f32, t: f32) -> f32 {
    // Round a circle without a seam.
    return vnoise(vec2<f32>(cos(a), sin(a)) * n + vec2<f32>(r + 17.0, t + 31.0));
}

// Seconds of the effects' own clock.
struct SigilIn {
    @builtin(vertex_index) vi: u32,
    // Middle, and half its width and length.
    @location(0) at: vec4<f32>,
    // Which way its length lies, seconds since it began, how far it has grown.
    @location(1) look: vec4<f32>,
    // sRGB and strength.
    @location(2) color: vec4<f32>,
    @location(3) heart: vec4<f32>,
    // Mark, rim, seed.
    @location(4) kind: vec4<u32>,
};

struct SigilOut {
    @builtin(position) clip: vec4<f32>,
    // In the shape's own directions, in tiles: x across, y along.
    @location(0) q: vec2<f32>,
    @location(1) @interpolate(flat) half: vec2<f32>,
    @location(2) @interpolate(flat) look: vec2<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) heart: vec3<f32>,
    @location(5) @interpolate(flat) kind: vec3<u32>,
    // The light on the ground there, for ink and mist.
    @location(6) lit: vec3<f32>,
    @location(7) air: vec4<f32>,
    @location(8) seen: f32,
};

fn sp_corner(vi: u32) -> vec2<u32> {
    // Two triangles: 0 1 2, 2 1 3.
    let c = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u)[vi % 6u];
    return vec2<u32>(c & 1u, c >> 1u);
}

// Corner `vi` of the band along a field's edge, `reach` tiles outside a
// footprint `foot` tiles either way from the middle, of the part of it `part`
// (0 to 1 is all of it): where it is, how far it is outside the edge, and how
// far round. (`Sigil::field_edge` in spells.rs.)
fn sp_field_corner(vi: u32, foot: vec2<f32>, reach: f32, part: vec2<f32>) -> vec4<f32> {
    let d = array<f32, 3>(-1.8, 0.0, 0.7)[vi % 3u];
    let bend = reach * TURN * 0.25;
    let whole = 4.0 * (foot.x + foot.y) + bend * 4.0;
    let along = mix(part.x, part.y, f32(vi / 3u) / f32(FIELD_STEPS)) * whole;
    // Straight along a side, then round its corner, four times over.
    var left = select(along, along - whole, along > whole);
    var out = vec2<f32>(1.0, 0.0);
    var side = foot.yx;
    for (var i = 0; i < 3 && left > side.x * 2.0 + bend; i++) {
        left -= side.x * 2.0 + bend;
        out = vec2<f32>(-out.y, out.x);
        side = side.yx;
    }
    let up = vec2<f32>(-out.y, out.x);
    let a = max(left - side.x * 2.0, 0.0) / reach;
    let away = out * cos(a) + up * sin(a);
    let at = out * side.y + up * (min(left, side.x * 2.0) - side.x) + away * (reach + d);
    return vec4<f32>(at, d, along);
}

@vertex
fn vs_sigil(p: SigilIn) -> SigilOut {
    var out: SigilOut;
    let grid = vec2<u32>(p.vi % (SIGIL_GRID + 1u), p.vi / (SIGIL_GRID + 1u));
    let uv = vec2<f32>(grid) / f32(SIGIL_GRID) * 2.0 - 1.0;
    // A little past the edge, for what glows over it.
    let over = p.at.zw * 1.06 + 0.35;
    var q = uv * over;
    let along = p.look.xy;
    let across = vec2<f32>(-along.y, along.x);
    var xz = p.at.xy + across * q.x + along * q.y;
    out.half = p.at.zw;
    if p.kind.x == MARK_FIELD {
        let foot = p.at.zw - p.look.w;
        let edge = sp_field_corner(p.vi, foot, p.look.w, p.look.xy);
        xz = p.at.xy + edge.xy;
        q = edge.zw;
        // (All the way round.)
        out.half = vec2<f32>(4.0 * (foot.x + foot.y) + p.look.w * TURN);
    }
    let y = max(height_at(xz), water_surface(xz)) + 0.1;
    let world = vec3<f32>(xz.x, y, xz.y);
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    // Its depth is that of a place nearer the eye, over the grass and the
    // small bumps between the grid's corners.
    let from_eye = world - g.camera_pos.xyz;
    let nearer = g.view_proj * vec4<f32>(world - normalize(from_eye) * min(0.45, length(from_eye) * 0.3), 1.0);
    out.clip.z = nearer.z / nearer.w * out.clip.w;
    out.q = q;
    out.look = p.look.zw;
    out.color = vec4<f32>(srgb_to_linear(p.color.rgb), p.color.a);
    out.heart = srgb_to_linear(p.heart.rgb);
    out.kind = p.kind.xyz;
    out.lit = g.sun_color.rgb * sunlight_soft(world, vec3<f32>(0.0, 1.0, 0.0)) * max(g.sun_dir.y, 0.0)
        + ambient_light(vec3<f32>(0.0, 1.0, 0.0));
    let f0 = finish(vec3<f32>(0.0), world);
    let f1 = finish(vec3<f32>(1.0), world);
    out.air = vec4<f32>(f0, f1.x - f0.x);
    out.seen = smoothstep(0.55, 0.9, seen_at(xz));
    return out;
}

// How far `p` is from the nearest crack of a broken plain, and the crack's own
// number.
fn sp_crack(p: vec2<f32>) -> f32 {
    let n = floor(p);
    let f = p - n;
    var near = vec2<f32>(0.0);
    var best = 8.0;
    for (var i = 0; i < 9; i++) {
        let o = vec2<f32>(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let r = o + vec2<f32>(hash2(n + o), hash2(n + o + 57.3)) - f;
        let d = dot(r, r);
        if d < best {
            best = d;
            near = r;
        }
    }
    var edge = 8.0;
    for (var i = 0; i < 9; i++) {
        let o = vec2<f32>(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let r = o + vec2<f32>(hash2(n + o), hash2(n + o + 57.3)) - f;
        let d = r - near;
        if dot(d, d) > 1e-5 {
            edge = min(edge, dot(0.5 * (near + r), normalize(d)));
        }
    }
    return edge;
}

// A written character in the unit square round 0: a few brush strokes of its
// own number.
fn sp_glyph(p: vec2<f32>, n: f32) -> f32 {
    var d = 9.0;
    for (var i = 0; i < 4; i++) {
        let k = n * 7.13 + f32(i) * 3.7;
        let h = vec4<f32>(hash2(vec2<f32>(k, 1.0)), hash2(vec2<f32>(k, 2.0)), hash2(vec2<f32>(k, 3.0)), hash2(vec2<f32>(k, 4.0)));
        // Strokes lie across or down, a little askew.
        let c = (h.xy - 0.5) * 0.9;
        let way = select(vec2<f32>(0.42, 0.08), vec2<f32>(-0.06, 0.42), h.z > 0.45) * (0.6 + 0.5 * h.w);
        d = min(d, sp_segment(p, c - way, c + way));
    }
    return d;
}

fn sp_spectrum(x: f32) -> vec3<f32> {
    return clamp(vec3<f32>(0.5) + 0.5 * cos(TURN * (vec3<f32>(x) + vec3<f32>(0.0, 0.33, 0.67))), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sp_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let d = abs(p) - b + r;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

fn sp_sigil(in: SigilOut, px: f32) -> Paint {
    var out: Paint;
    let age = in.look.x;
    let grow = in.look.y;
    let seed = f32(in.kind.z);
    let c = in.color.rgb;
    let hot = in.heart;
    let big = in.half.x;
    let r = length(in.q);
    let u = r / big;
    let a = atan2(in.q.y, in.q.x);
    let pu = px / big;
    let mark = in.kind.x;

    if mark == MARK_FIELD {
        // x outward of the edge, y round it.
        let lit = smoothstep(0.7, 1.0, in.color.a);
        let d = in.q.x;
        let round_ = in.half.x;
        // A whole number of waves, so there is no seam.
        let spans = max(round(round_ / 2.6), 1.0);
        let k = in.q.y / round_ * spans;
        let swing = sin(k * TURN * 0.5) * (0.11 + 0.05 * lit) * cos(age * 2.6 + seed);
        let w = 0.035 + 0.035 * lit;
        let string = min(sp_line(d - swing, w, px) + sp_line(d + swing, w, px) * 0.7, 1.0);
        let bead_at = vec2<f32>((fract(k + 0.5) - 0.5) * round_ / spans, d);
        let bead = 1.0 - smoothstep(0.07 + 0.04 * lit, 0.07 + 0.04 * lit + max(px, 0.05), length(bead_at));
        // A note running round.
        let note = pow(fract(k / spans * 3.0 - age * 0.09), 14.0);
        let within = step(d, 0.0) * exp(d * 2.2) * smoothstep(-1.8, -1.0, d);
        let halo = sp_bump(d, 0.0, 0.2 + 0.1 * lit);
        out.own = c * (string * 1.1 + halo * 0.22 + within * (0.1 + 0.3 * lit))
            + hot * (bead * 1.3 + string * (0.25 + 0.5 * lit + note * 1.8));
        // Quiet while nothing is being placed by it.
        out.own *= 0.8 + 0.3 * lit;
        // Dark under it, so it reads on the pale ground of the Choir.
        out.ink = vec4<f32>(0.0, 0.0, 0.0, 1.0) * (sp_bump(d, 0.0, 0.26) * 0.42 + within * 0.1);
        return out;
    }
    // A brush's hairs and a flame's unrest.
    let hair = 0.55 + 0.45 * vnoise(vec2<f32>(a * 9.0 + seed, r * 1.4));

    if mark == MARK_WAVE {
        let rag = (sp_ring_noise(a, 0.0, 3.5, seed) - 0.5) * 0.07;
        let front = grow + rag * grow;
        // (At most a third of a tile wide: it is to pass over men, not hide
        // them.)
        let w = min(0.02 + 0.03 * grow, 0.36 / big);
        let crest = sp_bump(u, front, max(w, pu));
        let wake = smoothstep(front - 0.34, front, u) * step(u, front);
        let comb = 0.35 + 0.65 * sp_ring_noise(a, r * 0.25, 16.0, seed);
        out.own = mix(c, hot, 0.6) * (crest * 1.7) + c * (wake * comb * 0.5 + sp_bump(u, front - 0.13, 0.03) * 0.6);
        out.ink = vec4<f32>(c * 0.25, 1.0) * (wake * 0.25);
        return out;
    }
    if mark == MARK_SEAL {
        // Drawn on round the circle, the star after it.
        let turn = age * 0.12;
        let sweep = fract((a + turn) / TURN + 0.25 + seed * 0.07);
        let on = smoothstep(0.0, 0.03, grow * 1.35 - sweep);
        let rough = (vnoise(in.q * 5.0 + seed) - 0.5) * 0.012;
        var ink = sp_line(u - 0.965 + rough, 0.022, pu) + sp_line(u - 0.76 + rough, 0.012, pu);
        // Characters between the two circles.
        let n = 14.0;
        let slot = sweep * n;
        let mid = (floor(slot) + 0.5) / n;
        let local = vec2<f32>((fract(slot) - 0.5) * TURN * 0.86 / n, u - 0.862) / 0.17;
        ink += sp_line(sp_glyph(local.xy, floor(slot) + seed), 0.07, pu / 0.17) * step(abs(local.x), 0.75);
        ink *= on;
        let star_on = smoothstep(0.0, 1.0, grow * 2.4 - 1.3);
        var star = 9.0;
        for (var i = 0; i < 5; i++) {
            let k0 = f32(i) * TURN * 0.4 - turn * 2.0;
            let k1 = k0 + TURN * 0.4;
            star = min(star, sp_segment(in.q / big, vec2<f32>(cos(k0), sin(k0)) * 0.74, vec2<f32>(cos(k1), sin(k1)) * 0.74));
        }
        ink += sp_line(star + rough, 0.012, pu) * star_on;
        let core = min(ink, 1.0) * hair;
        let halo = (sp_bump(u, 0.965, 0.07) * on + exp(-star * 26.0) * star_on * 0.7) * 0.5;
        let beat = 0.8 + 0.2 * sin(age * 5.0);
        out.own = (hot * core * 2.6 + c * (halo + smoothstep(1.0, 0.0, u) * 0.10 * on)) * beat;
        // The ground darkens under the writing, so it reads on pale earth.
        out.ink = vec4<f32>(0.0, 0.0, 0.0, 1.0) * (smoothstep(1.02, 0.9, u) * 0.42 * grow);
        return out;
    }
    if mark == MARK_SUN {
        let turn = a + age * 0.09;
        let rays = abs(fract(turn / TURN * 16.0) - 0.5) * 2.0;
        let fw = 16.0 * pu / max(u, 0.05) / 3.14159;
        let ray = smoothstep(0.5 + fw, 0.5 - fw, rays) * smoothstep(0.24, 0.4, u) * smoothstep(0.93, 0.7, u);
        // Tongues over the rim.
        let lick = sp_ring_noise(a, 0.0, 13.0, -age * 1.9) * 0.6 + sp_ring_noise(a, 3.0, 31.0, -age * 3.1) * 0.4;
        let edge = 0.93 + 0.11 * lick;
        let rim = smoothstep(0.86, 0.92, u) * smoothstep(edge, edge - 0.05, u);
        let disc = sp_line(u - 0.2, 0.022, pu);
        let opens = smoothstep(grow + 0.04, grow - 0.04, u);
        out.own = (hot * (rim * rim * 2.2 + disc * 0.9) + c * (rim * 1.6 + ray * hair * 0.62)) * opens;
        out.ink = vec4<f32>(0.0, 0.0, 0.0, 1.0) * ((ray * 0.18 + rim * 0.3) * opens);
        return out;
    }
    if mark == MARK_CRACKS {
        let warp = vec2<f32>(vnoise(in.q * 1.3 + seed), vnoise(in.q * 1.3 + 40.0 + seed)) - 0.5;
        let far = u + (sp_ring_noise(a, 0.0, 2.6, seed) - 0.5) * 0.5;
        let on = smoothstep(grow, grow - 0.25, far);
        let d = sp_crack(in.q * 0.85 + warp * 0.8 + seed);
        let w = 0.085 * (1.0 - far * 0.8);
        let gap = sp_line(d, max(w, 0.0), px * 0.85) * on * step(far, 1.0);
        let glow = exp(-d * 9.0) * on * smoothstep(1.0, 0.2, far);
        let cool = exp(-age * 0.9);
        out.own = hot * (gap * 2.4 * cool) + c * (glow * 0.9 * cool);
        // Turned earth, darker than what lies round it.
        let soil = on * smoothstep(1.0, 0.55, far) * (0.35 + 0.3 * vnoise(in.q * 3.1));
        out.ink = vec4<f32>(0.035, 0.026, 0.018, 1.0) * max(soil, gap * 0.92);
        out.ink = vec4<f32>(out.ink.rgb * in.lit, out.ink.a);
        return out;
    }
    if mark == MARK_VEINS {
        let warp = vec2<f32>(vnoise(in.q * 0.9 + seed), vnoise(in.q * 0.9 + 23.0 + seed)) - 0.5;
        let far = u + (sp_ring_noise(a, 0.0, 5.0, seed) - 0.5) * 0.35;
        let on = smoothstep(grow, grow - 0.12, far);
        // Branches: noise stretched outward, folded to ridges.
        let s = vec2<f32>(a * 3.8, r * 0.7) + warp * 1.7;
        let wrap = smoothstep(3.1416, 2.7, abs(a));
        let one = abs(vnoise(s + seed) - 0.5);
        let two = abs(vnoise(in.q * 1.7 + warp * 2.0 + 9.0) - 0.5);
        let vein = max(sp_line(one, 0.05 * (1.2 - u), 0.012) * wrap, sp_line(two, 0.03, 0.02) * 0.8);
        let beat = 0.55 + 0.45 * sin(r * 1.6 - age * 7.0);
        let tip = sp_bump(far, grow, 0.05) * step(grow, 0.999);
        out.own = hot * (vein * on * beat * 1.1 + tip * 0.8) + c * (vein * on * 0.35 + sp_bump(u, 0.97, 0.02) * on * 0.8);
        let flesh = on * smoothstep(1.05, 0.7, far) * (0.35 + 0.4 * vnoise(in.q * 2.3 + seed));
        out.ink = vec4<f32>(vec3<f32>(0.05, 0.02, 0.05) * in.lit, 1.0) * max(flesh * 0.75, vein * on * 0.8);
        return out;
    }
    if mark == MARK_MAW {
        let open = grow * 0.96;
        let wet = (sp_ring_noise(a, 0.0, 4.0, age * 0.4) - 0.5) * 0.06;
        let lip = open + wet;
        let pit = smoothstep(lip + 0.02, lip - 0.03, u);
        // Two rows of teeth, pointing in.
        var teeth = 0.0;
        var shade = 0.0;
        for (var i = 0; i < 2; i++) {
            let n = select(15.0, 22.0, i == 0);
            let root = lip * (1.0 - 0.27 * f32(i));
            let k = fract(a / TURN * n + f32(i) * 0.37 + seed * 0.1);
            let long = lip * (0.3 - 0.07 * f32(i)) * (0.75 + 0.5 * hash2(vec2<f32>(floor(a / TURN * n + f32(i) * 0.37 + seed * 0.1), seed)));
            let into = (root - u) / max(long, 1e-3);
            let side = abs(k - 0.5) * 2.0;
            let t = step(0.0, into) * smoothstep(0.06, 0.0, side - (1.0 - into) * 0.8);
            teeth = max(teeth, t);
            shade = max(shade, t * (0.45 + 0.55 * (1.0 - side)) * (0.5 + 0.5 * into));
        }
        let throat = sin(u * 26.0 / max(open, 0.2) + age * 6.0) * 0.5 + 0.5;
        let flesh = vec3<f32>(0.20, 0.022, 0.035) * (0.2 + 0.8 * throat) * smoothstep(0.0, 1.0, u / max(lip, 0.01));
        let gum = smoothstep(lip + 0.10, lip, u) * (1.0 - pit);
        let bone = vec3<f32>(0.72, 0.62, 0.44) * shade;
        var ink = mix(flesh, bone, teeth) * in.lit;
        ink = mix(ink, vec3<f32>(0.16, 0.03, 0.05) * in.lit, gum);
        out.ink = vec4<f32>(ink, 1.0) * max(pit, gum) * step(0.01, grow);
        out.own = c * (sp_bump(u, lip, 0.03) * 0.8 * step(0.01, grow)) + hot * (pit * (1.0 - teeth) * exp(-u * 5.0) * 1.1);
        return out;
    }
    if mark == MARK_HARMONIC {
        let wave = fract(u * 5.0 - age * 1.1);
        let ring = sp_line(wave - 0.5, 0.055, pu * 5.0);
        // A figure of sand on a sounding plate.
        let node = abs(cos(a * 6.0) * cos(u * 13.0) - cos(a * 3.0 + 0.7) * cos(u * 8.0));
        let figure = sp_line(node, 0.07, pu * 13.0) * smoothstep(0.1, 0.3, u);
        let within = smoothstep(grow + 0.02, grow - 0.05, u);
        let hue = sp_spectrum(u * 1.2 - age * 0.25 + a / TURN);
        let fade = 0.35 + 0.65 * u;
        out.own = (mix(c, hue, 0.55) * (ring * 1.5 * fade + figure * 0.55) + hot * sp_line(u - 0.97, 0.012, pu) * 2.0) * within;
        out.ink = vec4<f32>(0.0, 0.0, 0.0, 1.0) * (within * (0.12 + 0.2 * ring));
        return out;
    }
    if mark == MARK_GHOST {
        // A slow whirl.
        let spin = a + 2.6 * (1.0 - u) + age * 0.5;
        let p = vec2<f32>(cos(spin), sin(spin)) * u * 3.2 + seed;
        let smoke = fbm(p + vec2<f32>(0.0, -age * 0.35)) ;
        let body = smoothstep(0.38, 0.72, smoke) * smoothstep(1.0, 0.72, u) * smoothstep(0.0, 0.15, grow);
        let within = smoothstep(grow + 0.03, grow - 0.12, u);
        let edge = sp_bump(u, 0.96, 0.03) * (0.5 + 0.8 * sp_ring_noise(a, 0.0, 9.0, age * 0.8));
        let wisp = sp_line(abs(smoke - 0.52), 0.03, 0.02) * smoothstep(1.0, 0.8, u);
        out.own = (c * (body * 0.55 + edge * 1.2) + hot * (wisp * 0.9)) * within;
        out.ink = vec4<f32>(vec3<f32>(0.03, 0.045, 0.04) * in.lit, 1.0) * ((0.3 + 0.55 * body) * within * smoothstep(1.02, 0.85, u));
        return out;
    }
    if mark == MARK_LEDGER {
        let turn = age * 0.1;
        let q = vec2<f32>(in.q.x * cos(turn) - in.q.y * sin(turn), in.q.x * sin(turn) + in.q.y * cos(turn)) / big;
        let hole = max(abs(q.x), abs(q.y));
        var ink = sp_line(u - 0.95, 0.028, pu) + sp_line(hole - 0.2, 0.018, pu) + sp_line(u - 0.64, 0.01, pu);
        let n = 20.0;
        let slot = (a + turn) / TURN * n;
        let local = vec2<f32>((fract(slot) - 0.5) * TURN * 0.79 / n, u - 0.79) / 0.2;
        ink += sp_line(sp_glyph(local, floor(slot + 40.0) + seed), 0.06, pu / 0.2) * step(abs(local.x), 0.62);
        // Lines ruled across the coin, struck through one after another.
        let row = fract(q.y * 9.0) - 0.5;
        ink += sp_line(row, 0.06, pu * 9.0) * step(u, 0.62) * step(0.24, hole) * 0.8 * step(vnoise(vec2<f32>(floor(q.y * 9.0) + seed, q.x * 5.0)), 0.62);
        let on = smoothstep(grow + 0.02, grow - 0.04, u);
        let core = min(ink, 1.0) * (0.6 + 0.4 * hair) * on;
        out.own = hot * core * 2.2 + c * ((sp_bump(u, 0.95, 0.07) * 0.5 + 0.06) * on * step(u, 1.02));
        out.ink = vec4<f32>(0.0, 0.0, 0.0, 1.0) * (smoothstep(1.02, 0.92, u) * 0.5 * on);
        return out;
    }
    if mark == MARK_STREAK {
        // Along y, from -1 to 1; x across.
        let v = in.q / in.half;
        let wide = v.x * (1.0 + 0.5 * (vnoise(vec2<f32>(in.q.y * 1.7, seed)) - 0.5));
        let on = smoothstep(grow * 2.0 - 1.0, grow * 2.0 - 1.06, v.y) * smoothstep(-1.02, -0.95, v.y);
        let cool = exp(-age * 1.6);
        let core = sp_bump(wide, 0.0, 0.18);
        let bed = smoothstep(1.0, 0.35, abs(wide)) * (0.55 + 0.45 * vnoise(in.q * 3.0 + seed));
        let vein = sp_line(sp_crack(in.q * 1.6 + seed) , 0.05, px * 1.6) * smoothstep(1.0, 0.2, abs(wide));
        out.own = (hot * (core * 3.4 * cool + vein * 1.4 * sqrt(cool)) + c * (bed * 1.1 * cool)) * on;
        out.ink = vec4<f32>(vec3<f32>(0.012, 0.011, 0.012) * in.lit, 1.0) * (bed * 0.85 * on);
        return out;
    }
    if mark == MARK_GUT {
        let long = in.half.y * 2.0;
        let at = in.q.y + in.half.y;
        let ends = smoothstep(0.0, 0.5, at) * smoothstep(0.0, 0.5, long - at);
        // It winds, but begins and ends where it should.
        let loose = smoothstep(0.0, 2.5, at) * smoothstep(0.0, 2.5, long - at);
        let d = in.q.x - (vnoise(vec2<f32>(at * 0.34, seed)) - 0.5) * 1.1 * loose
            - (vnoise(vec2<f32>(at * 1.1, seed + 9.0)) - 0.5) * 0.25 * loose;
        // Mouthfuls, all going one way.
        let alive = step(0.01, max(hot.r, hot.g));
        let gulp = sp_bump(fract(at * 0.24 - age * 0.5 + seed * 0.13), 0.5, 0.13) * alive;
        let w = 0.13 + 0.24 * gulp + 0.05 * vnoise(vec2<f32>(at * 2.3, seed + 4.0));
        let k = d / w;
        let body = smoothstep(w + px, w - px, abs(d)) * ends;
        let round_ = sqrt(max(1.0 - k * k, 0.0));
        // Small roots that hold it to the ground.
        let root = sp_line(abs(vnoise(in.q * vec2<f32>(1.1, 1.9) + seed) - 0.5), 0.035, 0.02 + px)
            * smoothstep(0.95, 0.25, abs(d)) * ends;
        let shade = smoothstep(w * 2.6, w * 0.8, abs(d)) * 0.55 * ends;
        // Raw meat, with only a breath of its side's colour; dry, the grey
        // it is given.
        let meat = mix(c, mix(vec3<f32>(0.20, 0.012, 0.03), c * 0.5, 0.3), alive);
        let flesh = meat * in.lit * (0.05 + 0.42 * round_ * round_ * (0.7 + 0.6 * vnoise(in.q * 6.0)));
        let wet = sp_bump(k, -0.35, 0.16) * body;
        var ink = vec4<f32>(vec3<f32>(0.03, 0.012, 0.02) * in.lit, 1.0) * max(shade, root * 0.75);
        ink = mix(ink, vec4<f32>(flesh, 1.0), body);
        out.ink = ink;
        out.own = hot * (body * gulp * gulp * round_ * 0.5) + in.lit * (wet * 0.07) + c * (root * gulp * 0.35);
        return out;
    }
    // MARK_RIM: round a regiment's block. `d` is 0 on its edge, more outside.
    let inner = in.half - 0.75;
    let d = sp_round_box(in.q, inner, min(0.6, min(inner.x, inner.y)));
    // How far round it, in tiles, near enough.
    let along = select(in.q.x * sign(in.q.y), -in.q.y * sign(in.q.x), abs(in.q.x) * inner.y > abs(in.q.y) * inner.x)
        + select(0.0, 40.0, in.q.x + in.q.y > 0.0);
    let rim = in.kind.y;
    let out_side = smoothstep(0.75, 0.0, d) * smoothstep(-0.7, 0.0, d);
    if rim == 0u {
        let n = vnoise(vec2<f32>(along * 1.7 + seed, d * 1.4 - age * 2.3)) * 0.6 + vnoise(vec2<f32>(along * 4.1, d * 3.0 - age * 4.0)) * 0.4;
        let flame = smoothstep(0.0, 0.35, n - 0.25 - max(d, 0.0) * 0.75) * smoothstep(-0.45, -0.05, d);
        out.own = c * (flame * 1.5) + hot * (flame * flame * smoothstep(0.35, 0.0, abs(d)) * 1.8);
        out.ink = vec4<f32>(0.0, 0.0, 0.0, 1.0) * (flame * 0.35);
    } else if rim == 1u {
        // Chevrons through the block, running forward.
        let k = fract((in.q.y - abs(in.q.x) * 0.55) * 0.42 - age * 1.5);
        let v = smoothstep(0.55, 0.95, k) * smoothstep(1.0, 0.96, k) * smoothstep(0.1, -0.5, d);
        out.own = c * (v * 0.75 + sp_line(d, 0.05, px) * 0.9) + hot * (v * v * 0.5);
    } else if rim == 2u {
        let k = fract(along * 0.16 - age * 0.9 + seed * 0.1);
        let spark = pow(k, 5.0);
        let line = sp_line(d - 0.06 * sin(along * 5.0 + age * 14.0), 0.05, px);
        out.own = c * (line * 0.9 + out_side * 0.32) + hot * (line * spark * 4.0 + out_side * spark * 0.8);
    } else if rim == 3u {
        let n = fbm(in.q * 0.55 + vec2<f32>(seed, -age * 0.35));
        let mist = smoothstep(0.36, 0.7, n) * smoothstep(0.75, -0.2, d);
        out.own = c * (mist * 0.45 + out_side * n * 0.9) + hot * sp_line(n - 0.52, 0.02, 0.015) * out_side * 0.9;
        out.ink = vec4<f32>(c * 0.16 * in.lit, 1.0) * (mist * 0.45);
    } else if rim == 4u {
        let k = fract(d * 1.7 - age * 1.2);
        let ripple = sp_line(k - 0.5, 0.11, px * 1.7) * smoothstep(0.75, -0.1, d) * smoothstep(-2.2, -0.2, d);
        let hue = sp_spectrum(along * 0.06 + age * 0.2);
        out.own = mix(c, hue, 0.45) * (ripple * 1.1) + hot * sp_line(d, 0.04, px) * 0.8;
    } else {
        let n = vnoise(in.q * 1.5 + vec2<f32>(seed, 0.0)) * 0.6 + vnoise(in.q * 3.7 + vec2<f32>(age * 0.5, seed)) * 0.4;
        let patch_ = smoothstep(0.5, 0.62, n) * smoothstep(0.5, -0.1, d);
        let seam = sp_bump(n, 0.52, 0.025) * smoothstep(0.5, -0.1, d);
        // Wet and deep in colour under the men, alight only at the rim.
        let near = smoothstep(-1.5, -0.1, d);
        out.own = hot * (seam * (0.2 + 0.7 * near)) + c * (patch_ * 0.05 + out_side * (0.12 + 0.25 * n));
        out.ink = vec4<f32>(c * 0.07 * in.lit, 1.0) * (patch_ * (0.35 + 0.3 * near));
    }
    return out;
}

// The film curve turns bright orange to pink: what is very bright is held
// back, and a bright warm light leans to yellow as fire does.
fn sp_glow(own: vec3<f32>) -> vec3<f32> {
    let most = max(own.r, max(own.g, own.b));
    var l = own / (1.0 + 0.3 * most);
    l.g += 0.3 * max(l.r - 0.7, 0.0) * smoothstep(0.25, 0.5, own.g / max(own.r, 1e-3));
    return l;
}

@fragment
fn fs_sigil(in: SigilOut) -> @location(0) vec4<f32> {
    let step = fwidth(in.q);
    let paint = sp_sigil(in, max(step.x, step.y) * 0.75);
    let k = in.color.a * in.seen;
    let light = sp_glow(paint.own) * (k * in.air.w);
    let a = clamp(paint.ink.a * k, 0.0, 1.0);
    let c = (paint.ink.rgb * in.air.w + in.air.rgb * paint.ink.a) * k + light;
    return vec4<f32>(max(c, vec3<f32>(0.0)), a - min(max(light.r, light.g), 1.0) / 64.0);
}

// ---------------------------------------------------------------- in the air

struct RibbonIn {
    @builtin(vertex_index) vi: u32,
    // Where it starts, and half its width.
    @location(0) start: vec4<f32>,
    // Where it ends, and seconds since it began.
    @location(1) end: vec4<f32>,
    // How far its middle is off the straight line, and how far it has grown.
    @location(2) bend: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) heart: vec4<f32>,
    // Band and seed.
    @location(5) kind: vec4<u32>,
};

struct RibbonOut {
    @builtin(position) clip: vec4<f32>,
    // Along it from 0 to 1, across it from -1 to 1.
    @location(0) uv: vec2<f32>,
    // Its length and half width, its age and growth.
    @location(1) @interpolate(flat) look: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) heart: vec3<f32>,
    @location(4) @interpolate(flat) kind: vec2<u32>,
    @location(5) lit: vec3<f32>,
    @location(6) air: vec4<f32>,
    @location(7) seen: f32,
};

@vertex
fn vs_ribbon(p: RibbonIn) -> RibbonOut {
    var out: RibbonOut;
    let corner = sp_corner(p.vi);
    let u = f32(p.vi / 6u + corner.x) / f32(RIBBON_STEPS);
    let v = f32(corner.y) * 2.0 - 1.0;
    let span = p.end.xyz - p.start.xyz;
    let mid = p.start.xyz + span * u + p.bend.xyz * (4.0 * u * (1.0 - u));
    let tangent = normalize(span + p.bend.xyz * (4.0 - 8.0 * u) + vec3<f32>(1e-5));
    let to_eye = normalize(g.camera_pos.xyz - mid);
    var side = cross(tangent, to_eye);
    side = side / max(length(side), 1e-3);
    // Never thinner than a pixel or two from far up.
    let far = distance(g.camera_pos.xyz, mid);
    let half = max(p.start.w, far * 0.0014);
    let world = mid + side * (v * half);
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    let nearer = g.view_proj * vec4<f32>(world + to_eye * min(0.5, far * 0.3), 1.0);
    out.clip.z = nearer.z / nearer.w * out.clip.w;
    out.uv = vec2<f32>(u, v);
    out.look = vec4<f32>(length(span) + length(p.bend.xyz), half, p.end.w, p.bend.w);
    out.color = vec4<f32>(srgb_to_linear(p.color.rgb), p.color.a);
    out.heart = srgb_to_linear(p.heart.rgb);
    out.kind = p.kind.xy;
    out.lit = g.sun_color.rgb * 0.6 + ambient_light(vec3<f32>(0.0, 1.0, 0.0));
    let f0 = finish(vec3<f32>(0.0), mid);
    let f1 = finish(vec3<f32>(1.0), mid);
    out.air = vec4<f32>(f0, f1.x - f0.x);
    out.seen = smoothstep(0.55, 0.9, seen_at(mid.xz));
    return out;
}

@fragment
fn fs_ribbon(in: RibbonOut) -> @location(0) vec4<f32> {
    let u = in.uv.x;
    let v = in.uv.y;
    let long = in.look.x;
    let age = in.look.z;
    let grow = in.look.w;
    let seed = f32(in.kind.y);
    let tiles = u * long;
    let c = in.color.rgb;
    let hot = in.heart;
    var own = vec3<f32>(0.0);
    var ink = vec4<f32>(0.0);
    let band = in.kind.x;
    if band == BAND_SLASH {
        // The brush lands, swells and lifts; its hairs leave gaps at the end.
        let head = smoothstep(grow + 0.01, grow - 0.05, u);
        let body = sin(3.14159 * pow(max(u, 0.0), 0.75)) * 0.95;
        let hairs = vnoise(vec2<f32>(u * 5.0 + seed, v * 9.0 + seed));
        let dry = smoothstep(0.15, 0.5, hairs + (1.0 - u) * 0.75);
        let w = abs(v) / max(body, 0.02);
        let stroke = smoothstep(1.0, 0.72, w) * dry * head;
        // The cutting edge burns, behind it the ink.
        let edge = v / max(body, 0.02);
        let blade = exp(-(edge - 0.45) * (edge - 0.45) * 17.64) * head * step(w, 1.0);
        own = hot * (blade * 3.2) + c * (blade * 1.6 + stroke * 0.35);
        ink = vec4<f32>(vec3<f32>(0.004), 1.0) * (stroke * smoothstep(0.7, -0.4, edge) * 0.9);
    } else if band == BAND_BEAM {
        let head = smoothstep(grow + 0.005, grow - 0.01, u) * smoothstep(0.0, 0.01, u);
        let flow = 0.75 + 0.5 * vnoise(vec2<f32>(tiles * 1.3 - age * 26.0, v * 3.0 + seed));
        let core = exp(-v * v * 60.0);
        // Its colours part from one side to the other.
        let split = sp_spectrum(v * 0.42 + 0.5) * exp(-v * v * 4.0) * (1.0 - v * v);
        own = (hot * (core * 4.6) + (split * 0.8 + c * exp(-v * v * 9.0)) * 1.2 * flow) * head;
    } else if band == BAND_THREAD {
        let y = v - 0.45 * sin(tiles * 2.1 + age * 9.0 + seed) * sin(3.14159 * u) - 0.2 * sin(tiles * 5.3 - age * 13.0);
        let w = 0.5 / max(in.look.y * 14.0, 1.0);
        let line = exp(-(y * y) / (max(w, 0.2) * max(w, 0.2)));
        let bead = pow(0.5 + 0.5 * cos((tiles * 0.7 - age * 2.6) * TURN * 0.5), 10.0);
        let head = smoothstep(grow + 0.02, grow - 0.02, u) * smoothstep(0.0, 0.06, u);
        own = (c * line * 1.1 + hot * line * bead * 4.0 + c * exp(-y * y * 5.0) * 0.18 * (1.0 - v * v)) * head;
        // A dark sheath, or its light is lost over pale crystal ground.
        ink = vec4<f32>(c * 0.06, 1.0) * (exp(-y * y * 4.5) * 0.9 * (1.0 - v * v) * head);
    } else if band == BAND_PILLAR {
        // From the ground (0) up.
        let streak = vnoise(vec2<f32>(v * 6.0 + seed, tiles * 0.7 - age * 5.0)) * 0.6 + 0.4;
        let wide = 0.55 + 0.45 * u;
        let shaft = exp(-(v * v) * 4.0 / (wide * wide)) * (1.0 - v * v);
        let top = pow(max(1.0 - u, 0.0), 1.6) * smoothstep(0.0, 0.05, u);
        own = c * (shaft * streak * top * 1.1) + hot * (exp(-v * v * 40.0) * top * 1.4);
    } else if band == BAND_CHAIN {
        let n = max(round(long / (in.look.y * 2.6)), 1.0);
        let k = u * n;
        let odd = fract(floor(k) * 0.5) > 0.25;
        let x = (fract(k) - 0.5) * 2.0;
        // A link seen flat, then one on edge.
        let flat_ = abs(length(max(abs(vec2<f32>(x * 1.25, v)) - vec2<f32>(0.5, 0.05), vec2<f32>(0.0))) - 0.55);
        let d = select(flat_, max(abs(v), 0.0), odd);
        let w = 0.24;
        let px = max(fwidth(v), 0.02);
        let iron = smoothstep(w + px, w - px, d) * select(1.0, step(abs(x), 1.0), odd);
        let head = smoothstep(grow + 0.02, grow - 0.01, u);
        let round_ = sqrt(max(1.0 - (d * d) / (w * w), 0.0));
        ink = vec4<f32>(vec3<f32>(0.10, 0.095, 0.085) * in.lit * (0.25 + 0.9 * round_), 1.0) * (iron * head);
        own = c * ((exp(-d * d * 5.0) * 0.5 * (1.0 - v * v) + iron * (1.0 - round_) * 0.7) * head)
            + hot * (iron * head * pow(0.5 + 0.5 * cos(tiles * 1.2 - age * 6.0), 12.0) * 1.2);
    } else {
        let y = v - 0.5 * (vnoise(vec2<f32>(tiles * 0.8 - age * 2.4, seed)) - 0.5) * 2.0 * sin(3.14159 * u);
        let n = fbm(vec2<f32>(tiles * 0.9 - age * 3.2, y * 1.8 + seed));
        let body = smoothstep(0.3, 0.75, n + 0.35 - abs(y) * 0.8) * (1.0 - v * v);
        let head = smoothstep(grow + 0.05, grow - 0.15, u) * smoothstep(0.0, 0.1, u) * smoothstep(1.0, 0.9, u);
        own = (c * body * 0.8 + hot * pow(body, 3.0) * exp(-y * y * 12.0) * 2.0) * head;
        ink = vec4<f32>(c * 0.12 * in.lit, 1.0) * (body * 0.4 * head);
    }
    let k = in.color.a * in.seen;
    let light = sp_glow(own) * (k * in.air.w);
    let a = clamp(ink.a * k, 0.0, 1.0);
    let rgb = (ink.rgb * in.air.w + in.air.rgb * ink.a) * k + light;
    return vec4<f32>(max(rgb, vec3<f32>(0.0)), a - min(max(light.r, light.g), 1.0) / 64.0);
}
