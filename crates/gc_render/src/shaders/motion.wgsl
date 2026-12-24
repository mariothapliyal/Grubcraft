// How far each point of the men on the screen moved since the last frame
// (motion.rs), for the gathering of frames (temporal.wgsl): the vertices as
// they are posed now against the same ones as they were posed then.

struct Temporal {
    back: mat4x4<f32>,
    jitter: vec4<f32>,
    size: vec4<f32>,
    // The view the frame is drawn with, and the last one, moved alike.
    now: mat4x4<f32>,
    was: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> t: Temporal;
@group(0) @binding(1) var<storage, read> pos_now: array<f32>;
@group(0) @binding(2) var<storage, read> pos_was: array<f32>;
// Where each instance's vertices start, now and then (all ones: not known).
@group(0) @binding(3) var<storage, read> origin_now: array<u32>;
@group(0) @binding(4) var<storage, read> origin_was: array<u32>;

struct Moved {
    @builtin(position) clip: vec4<f32>,
    @location(0) now: vec3<f32>,
    @location(1) was: vec3<f32>,
};

@vertex
fn vs_motion(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> Moved {
    let a = (origin_now[instance] + index) * 3u;
    let now = vec3<f32>(pos_now[a], pos_now[a + 1u], pos_now[a + 2u]);
    var was = now;
    let origin = origin_was[instance];
    if origin != 0xffffffffu {
        let b = (origin + index) * 3u;
        was = vec3<f32>(pos_was[b], pos_was[b + 1u], pos_was[b + 2u]);
    }
    var out: Moved;
    out.clip = t.now * vec4<f32>(now, 1.0);
    out.now = out.clip.xyw;
    out.was = (t.was * vec4<f32>(was, 1.0)).xyw;
    return out;
}

@fragment
fn fs_motion(in: Moved) -> @location(0) vec2<f32> {
    let by = in.was.xy / max(in.was.z, 1e-4) - in.now.xy / max(in.now.z, 1e-4);
    return by * vec2<f32>(0.5, -0.5);
}
