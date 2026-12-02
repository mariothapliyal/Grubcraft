// The ground marks map (trample.rs): stamps drawn into a toroidal RGBA8 map
// (R compression, G blood, B scorch, A freshness), a decay pass, and the
// clears that follow the window. A world tile p is at texel fract(p / WINDOW).

const WINDOW: f32 = 128.0;

struct Marks {
    // The window's corner in tiles, its side, and this pass's number (the
    // decay's random draws come from it, so no two passes repeat).
    origin: vec2<f32>,
    span: f32,
    pass_no: u32,
    // Bytes to take off each channel this pass.
    decay: vec4<f32>,
};

@group(0) @binding(0) var<uniform> marks: Marks;

struct StampIn {
    @location(0) at: vec2<f32>,
    @location(1) along: vec2<f32>,
    @location(2) across: vec2<f32>,
    @location(3) weights: vec4<f32>,
    @location(4) seed: f32,
};

struct StampOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat) weights: vec4<f32>,
    @location(2) @interpolate(flat) seed: f32,
    // Where this fragment lies in the window, in tiles from its corner.
    @location(3) rel: vec2<f32>,
};

@vertex
fn vs_stamp(@builtin(vertex_index) vi: u32, i: StampIn) -> StampOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - 1.0;
    let xz = i.at + i.along * corner.x + i.across * corner.y;
    let uv = xz / WINDOW;
    var out: StampOut;
    out.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.p = corner;
    // The stamp's middle lies in the window (the CPU only queues those), so
    // its place there is its toroidal place less the corner, wrapped; the
    // quad's reach is added to that. A quad's copy across the seam has the
    // same place, and the part of either past the window's edge is out.
    let middle = ((i.at - marks.origin) % WINDOW + WINDOW) % WINDOW;
    out.rel = middle + i.along * corner.x + i.across * corner.y;
    out.weights = i.weights;
    out.seed = i.seed;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// What a stamp adds at `d` from its middle (0) to its edge (1): a smooth
// bump, its edge ragged by the stamp's own seed.
@fragment
fn fs_stamp(in: StampOut) -> @location(0) vec4<f32> {
    // Past the window's edge the texel belongs to a tile 128 away, across
    // the torus: no ghost there.
    if any(in.rel < vec2<f32>(0.0)) || any(in.rel >= vec2<f32>(WINDOW)) {
        discard;
    }
    let ragged = (hash21(floor(in.p * 3.0 + in.seed * 40.0)) - 0.5) * 0.3;
    let d = length(in.p) + ragged * length(in.p);
    let t = clamp(1.0 - d, 0.0, 1.0);
    let f = t * t * (3.0 - 2.0 * t);
    return vec4<f32>(in.weights.rgb * f, in.weights.a * smoothstep(0.0, 0.35, f));
}

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - 1.0;
    return vec4<f32>(corner, 0.0, 1.0);
}

// A hash of four whole numbers to four (PCG4D, Jarzynski and Olano): integer
// only, so it is the same on every GPU, with none of the precision a sine
// hash loses at large arguments.
fn pcg4d(p: vec4<u32>) -> vec4<u32> {
    var v = p * 1664525u + 1013904223u;
    v.x += v.y * v.w;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.w += v.y * v.z;
    v = v ^ (v >> vec4<u32>(16u));
    v.x += v.y * v.w;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.w += v.y * v.z;
    return v;
}

// Each texel loses one step with the chance that gives the channel's rate
// (the blend subtracts the output from what is there): floor(p + h) is p on
// average for h evenly spread over 0 to 1, whole steps first when p is more
// than one. h is drawn from the texel and the pass number, a new one for
// every channel, texel and pass, so no texel keeps a rate of its own and no
// two neighbours fade together.
@fragment
fn fs_decay(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = vec2<u32>(frag.xy);
    let bits = pcg4d(vec4<u32>(texel.x, texel.y, marks.pass_no, 0x9e3779b9u));
    let h = vec4<f32>(bits >> vec4<u32>(8u)) * (1.0 / 16777216.0);
    return floor(marks.decay + h) / 255.0;
}

@fragment
fn fs_clear() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
