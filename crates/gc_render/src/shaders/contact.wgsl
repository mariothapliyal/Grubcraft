// The contact and canopy occlusion field (contact.rs): soft discs and
// rounded boxes drawn into an R8 map, each multiplying what is there by
// `1 - s` (the blend is `src * dst`), so a texel holds how much of the sky
// the objects around it leave open, 1 for all of it. Drawn only when the
// scenery or the buildings change. The same shape as `splat` in contact.rs.

struct Field {
    // The map's corner, in tiles, and its side in tiles.
    origin: vec2<f32>,
    span: f32,
    pad: f32,
};

@group(0) @binding(0) var<uniform> field: Field;

struct In {
    // Centre and half extents, tiles.
    @location(0) at: vec2<f32>,
    @location(1) half: vec2<f32>,
    // x strength, y roundness (1 a disc), z softness.
    @location(2) params: vec4<f32>,
};

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs_contact_field(@builtin(vertex_index) vi: u32, i: In) -> Out {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - 1.0;
    let xz = i.at + corner * i.half;
    let uv = (xz - field.origin) / field.span;
    var out: Out;
    out.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.p = corner;
    out.params = i.params;
    return out;
}

// How much of the sky the shape shuts out at `p`, in the quad's own space
// (-1 to 1 across). A rounded box whose corner radius is `round` (1 is a
// disc), full strength inside and falling to nothing over `soft` of the
// radius up to its edge.
fn splat(p: vec2<f32>, params: vec4<f32>) -> f32 {
    let rr = clamp(params.y, 0.02, 1.0);
    let q = abs(p) - vec2<f32>(1.0 - rr);
    let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
    let w = max(params.z, 0.02) * rr;
    return params.x * (1.0 - smoothstep(rr - w, rr, d));
}

@fragment
fn fs_contact_field(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(1.0 - splat(in.p, in.params), 0.0, 0.0, 1.0);
}
