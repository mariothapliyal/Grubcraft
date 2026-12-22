// Menus and the HUD: solid rectangles and antialiased glyphs in screen
// pixels, drawn from a one-byte coverage atlas.

struct UiGlobals {
    // Target width and height in pixels, unused, unused.
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> ug: UiGlobals;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct QuadIn {
    // Top-left corner and size in screen pixels; whole pixels for a glyph.
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    // Top-left texel of a glyph in the atlas.
    @location(2) uv: vec2<u32>,
    // 1 for a glyph, 0 for a filled rectangle.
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
};

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, q: QuadIn) -> QuadOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let px = q.pos + corner * q.size;
    var out: QuadOut;
    out.clip = vec4<f32>(px.x / ug.screen.x * 2.0 - 1.0, 1.0 - px.y / ug.screen.y * 2.0, 0.0, 1.0);
    out.texel = vec2<f32>(q.uv) + corner * q.size;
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
    let cover = textureLoad(atlas, vec2<i32>(floor(in.texel)), 0).r;
    // The surface blends in linear light, which would thin dark letters on
    // linen and fatten light ones on madder. Bend the coverage the other way.
    let dark = 1.0 - pow(1.0 - cover, 1.9);
    let pale = pow(cover, 1.4);
    return vec4<f32>(in.color.rgb, in.color.a * mix(dark, pale, in.light));
}
