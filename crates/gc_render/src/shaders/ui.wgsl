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
    // 4 a part of it.
    @location(3) glyph: u32,
    @location(4) color: vec4<f32>,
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
    return out;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    if in.glyph == 0u {
        return in.color;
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
