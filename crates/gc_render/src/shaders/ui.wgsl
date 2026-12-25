// Menus and the HUD: solid rectangles, antialiased glyphs drawn from a
// one-byte coverage atlas, and pictures, all in screen pixels.

struct UiGlobals {
    // Target width and height in pixels, unused, unused.
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> ug: UiGlobals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var portraits: texture_2d<f32>;
@group(0) @binding(3) var smooth_sampler: sampler;
@group(0) @binding(4) var skin: texture_2d<f32>;
@group(0) @binding(5) var icons: texture_2d<f32>;
@group(0) @binding(6) var grain: texture_2d<f32>;
@group(0) @binding(7) var skin_sampler: sampler;
@group(1) @binding(0) var live: texture_2d<f32>;

// A portrait cell's side in texels.
const CELL: f32 = 96.0;
// A part of the live picture is a quarter of it each way, 128 texels.
const PARTS: f32 = 4.0;
const PART: f32 = 128.0;

struct QuadIn {
    // Top-left corner and size in screen pixels; whole pixels for a glyph.
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    // Top-left texel of a glyph or a portrait in its atlas, or which part of
    // the live picture.
    @location(2) uv: vec2<u32>,
    // 0 for a filled rectangle, 1 a glyph, 2 a portrait, 3 the live picture,
    // 4 a part of it; 5 and up a look quad (`gc_ui::skin`).
    @location(3) glyph: u32,
    @location(4) color: vec4<f32>,
    // For a look quad: its picture's size and corner in texels, or its
    // parameter; then screen pixels to a UI pixel, in 64ths.
    @location(5) more: vec4<u32>,
};

struct QuadOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) color: vec4<f32>,
    // How light the text is, 0 to 1, as its colour is authored.
    @location(2) @interpolate(flat) light: f32,
    @location(3) @interpolate(flat) glyph: u32,
    // For a portrait, half the texels a pixel covers, each way.
    @location(4) @interpolate(flat) step: vec2<f32>,
    // For a look quad: the place in it and its size, in UI pixels; where its
    // picture starts; `more`.
    @location(5) at: vec2<f32>,
    @location(6) @interpolate(flat) size: vec2<f32>,
    @location(7) @interpolate(flat) start: vec2<f32>,
    @location(8) @interpolate(flat) more: vec4<u32>,
};

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, q: QuadIn) -> QuadOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let px = q.pos + corner * q.size;
    var out: QuadOut;
    out.clip = vec4<f32>(px.x / ug.screen.x * 2.0 - 1.0, 1.0 - px.y / ug.screen.y * 2.0, 0.0, 1.0);
    out.texel = vec2<f32>(q.uv) + corner * q.size;
    out.step = vec2<f32>(0.0);
    if q.glyph == 2u {
        out.step = 0.5 * CELL / max(q.size, vec2<f32>(1.0));
        out.texel = vec2<f32>(q.uv) + clamp(corner * CELL, vec2<f32>(0.5), vec2<f32>(CELL - 0.5));
    } else if q.glyph == 3u {
        out.texel = corner;
    } else if q.glyph == 4u {
        // Half a texel in, so that its neighbours don't bleed over the edge.
        let at = clamp(corner, vec2<f32>(0.5 / PART), vec2<f32>(1.0 - 0.5 / PART));
        out.texel = (vec2<f32>(q.uv) + at) / PARTS;
    }
    // Colours are authored in sRGB; the surface is sRGB, so write linear.
    out.color = vec4<f32>(pow(q.color.rgb, vec3<f32>(2.2)), q.color.a);
    out.light = dot(q.color.rgb, vec3<f32>(0.3, 0.6, 0.1));
    out.glyph = q.glyph;
    let scale = max(f32(q.more.w) / 64.0, 0.01);
    out.at = corner * q.size / scale;
    out.size = q.size / scale;
    out.start = vec2<f32>(q.uv);
    out.more = q.more;
    return out;
}

// The kinds of look quad, as `gc_ui::skin` numbers them.
const FILL: u32 = 5u;
const OUTLINE: u32 = 6u;
const SHADE: u32 = 7u;
const INNER: u32 = 8u;
const FADE: u32 = 9u;
const STUFF: u32 = 10u;
const FRAME: u32 = 11u;
const SPRITE: u32 = 12u;
const ICON: u32 = 13u;
const ARC: u32 = 14u;

// How far outside a box of half size `half` with corners rounded by `r`.
fn rounded(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// A texel coordinate that runs back and forth over 0 to `len`.
fn back_and_forth(x: f32, len: f32) -> f32 {
    let t = fract(x / (2.0 * len)) * 2.0;
    return (1.0 - abs(1.0 - t)) * len;
}

// Along one axis of a nine-slice: `at` of `size` UI pixels, to texels of a
// picture `len` long whose first and last `corner` texels are kept whole.
fn slice(at: f32, size: f32, len: f32, corner: f32) -> f32 {
    let c = min(corner / SKIN_SCALE, size * 0.5);
    let k = corner / max(c, 0.01);
    if at < c {
        return at * k;
    }
    if at > size - c {
        return len - (size - at) * k;
    }
    return corner + back_and_forth((at - c) * SKIN_SCALE, max(len - 2.0 * corner, 1.0));
}

// Half how much of the circle an arc takes (radians), half how thick it is at
// its middle, and how far its glow goes, in UI pixels.
const ARC_REACH: f32 = 0.42;
const ARC_THICK: f32 = 5.0;
const ARC_GLOW: f32 = 14.0;

// The skin is drawn at three texels to a UI pixel.
const SKIN_SCALE: f32 = 3.0;

fn look(in: QuadOut) -> vec4<f32> {
    let scale = f32(in.more.w) / 64.0;
    let half = in.size * 0.5;
    let p = in.at - half;
    let param = in.more.x;
    // One screen pixel, in UI pixels: how soft an edge is.
    let soft = 1.0 / scale;
    let color = in.color;
    if in.glyph == FILL {
        // Corner 0 to 31, shading 0 to 7 (darker towards the bottom), gloss.
        let r = min(f32(param & 31u), min(half.x, half.y));
        let shade = f32((param >> 5u) & 7u) / 7.0;
        let v = in.at.y / in.size.y;
        var rgb = color.rgb * mix(1.0 + 0.35 * shade, 1.0 - 0.62 * shade, v);
        if (param >> 8u) != 0u {
            // A lit band along the top, as on glass or enamel.
            rgb += (rgb * 0.7 + 0.02) * smoothstep(0.52, 0.42, v) * (1.0 - v);
        }
        let d = rounded(p, half, r);
        return vec4<f32>(rgb, color.a * saturate(0.5 - d / soft));
    }
    if in.glyph == OUTLINE {
        let r = min(f32(param & 31u), min(half.x, half.y));
        let t = f32((param >> 5u) & 15u) * 0.5;
        let d = rounded(p, half, r);
        let cover = saturate(0.5 - d / soft) * saturate(0.5 + (d + t) / soft);
        return vec4<f32>(color.rgb, color.a * cover);
    }
    if in.glyph == SHADE {
        // The box is smaller than the quad by the blur on every side.
        let blur = f32(param);
        let d = rounded(p, half - blur, blur * 0.4) / blur;
        let t = saturate(0.5 - d * 0.5);
        return vec4<f32>(color.rgb, color.a * t * t * (3.0 - 2.0 * t));
    }
    if in.glyph == INNER {
        let depth = f32(param);
        let q = half - abs(p);
        let a = vec2<f32>(1.0) - saturate(q / depth);
        let t = 1.0 - (1.0 - a.x * a.x) * (1.0 - a.y * a.y);
        return vec4<f32>(color.rgb, color.a * t);
    }
    if in.glyph == FADE {
        let u = in.at / in.size;
        var t = 1.0 - u.x;
        switch param {
            case 1u: { t = u.x; }
            case 2u: { t = 1.0 - u.y; }
            case 3u: { t = u.y; }
            default: {}
        }
        t = saturate(t);
        return vec4<f32>(color.rgb, color.a * t * t * (3.0 - 2.0 * t));
    }
    if in.glyph == STUFF {
        // 0 leather, 1 iron; the corner's radius above that. The grain runs
        // on across neighbouring quads.
        let g = textureSampleLevel(grain, skin_sampler, in.clip.xy / scale / 256.0,
            log2(max(2.0 / scale, 1.0)));
        let cloud = textureSampleLevel(grain, skin_sampler, in.clip.xy / scale / 900.0, 0.0).a;
        let fine = select(g.r, g.g, (param & 1u) == 1u);
        let v = in.at.y / in.size.y;
        let light = (0.62 + 0.76 * fine) * (0.72 + 0.56 * cloud) * mix(1.18, 0.82, v);
        let r = min(f32(param >> 1u), min(half.x, half.y));
        let d = rounded(p, half, r);
        return vec4<f32>(color.rgb * light, color.a * saturate(0.5 - d / soft));
    }
    if in.glyph == ARC {
        // A crescent on the circle inside the quad, its middle `param` 1024ths
        // of a turn clockwise from the top, its ends drawn out to points, with
        // a glow about it and a dark rim that shows it on any ground.
        let r = length(p);
        let turn = f32(param) * 6.2831853 / 1024.0;
        let mid = vec2<f32>(sin(turn), -cos(turn));
        let off = acos(clamp(dot(p, mid) / max(r, 0.01), -1.0, 1.0)) / ARC_REACH;
        let taper = saturate(1.0 - off * off);
        let ring = min(half.x, half.y) - ARC_GLOW - ARC_THICK;
        let d = abs(r - ring) - ARC_THICK * taper;
        let glow = saturate(1.0 - d / ARC_GLOW) * taper;
        let cover = saturate(0.5 - d / soft) * step(0.001, taper);
        let rim = saturate(0.5 - (d + 1.5) / soft);
        let a = max(cover, glow * glow * 0.45);
        return vec4<f32>(color.rgb * mix(0.3, 1.0, rim), color.a * a);
    }
    if in.glyph == ICON {
        let side = vec2<f32>(in.more.xy);
        let texel = side / in.size;
        let lod = max(log2(texel.x / scale) - 0.35, 0.0);
        let sheet = vec2<f32>(textureDimensions(icons));
        let uv = (in.start + clamp(in.at * texel, vec2<f32>(1.0), side - 1.0)) / sheet;
        let m = textureSampleLevel(icons, skin_sampler, uv, lod).r;
        // Struck metal: lit from above by the slope of its own edge.
        let up = vec2<f32>(0.0, 1.1 / scale) * texel / sheet;
        let slope = textureSampleLevel(icons, skin_sampler, uv + up, lod + 0.5).r
            - textureSampleLevel(icons, skin_sampler, uv - up, lod + 0.5).r;
        let v = in.at.y / in.size.y;
        let rgb = color.rgb * mix(1.2, 0.72, v) * (1.0 + 0.75 * clamp(slope, -0.8, 1.0));
        return vec4<f32>(rgb, color.a * m);
    }
    // A frame or a whole picture from the skin.
    let whole = vec2<f32>(in.more.xy);
    var at = in.at / in.size * whole;
    var texels = whole.x / in.size.x;
    if in.glyph == FRAME {
        let corner = f32(in.more.z);
        at = vec2<f32>(slice(in.at.x, in.size.x, whole.x, corner),
            slice(in.at.y, in.size.y, whole.y, corner));
        texels = SKIN_SCALE;
    }
    let lod = max(log2(texels / scale) - 0.25, 0.0);
    let uv = (in.start + at) / vec2<f32>(textureDimensions(skin));
    let s = textureSampleLevel(skin, skin_sampler, uv, lod);
    return vec4<f32>(s.rgb / max(s.a, 1e-4) * color.rgb, s.a * color.a);
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    if in.glyph == 0u {
        return in.color;
    }
    if in.glyph >= FILL {
        return look(in);
    }
    // Pictures are sampled outside any branch on their pixels, with no mips,
    // so sample the one level.
    if in.glyph == 2u {
        let size = vec2<f32>(textureDimensions(portraits));
        // The atlas has no mips: a picture drawn well under its size takes
        // four samples across each pixel's share of it.
        let step = in.step / size;
        let uv = in.texel / size;
        var sum = vec4<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            let at = uv + step * vec2<f32>(f32(i & 1) - 0.5, f32(i >> 1) - 0.5);
            let s = textureSampleLevel(portraits, smooth_sampler, at, 0.0);
            sum += vec4<f32>(s.rgb * s.a, s.a);
        }
        return vec4<f32>(sum.rgb / max(sum.a, 1e-4), sum.a / 4.0) * in.color;
    }
    if in.glyph >= 3u {
        return textureSampleLevel(live, smooth_sampler, in.texel, 0.0) * in.color;
    }
    let cover = textureLoad(atlas, vec2<i32>(floor(in.texel)), 0).r;
    // The surface blends in linear light, which would thin dark letters on
    // linen and fatten light ones on madder. Bend the coverage the other way.
    let dark = 1.0 - pow(1.0 - cover, 1.9);
    let pale = pow(cover, 1.4);
    return vec4<f32>(in.color.rgb, in.color.a * mix(dark, pale, in.light));
}
