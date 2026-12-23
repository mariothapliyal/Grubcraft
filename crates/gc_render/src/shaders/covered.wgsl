// The interface's opaque rectangles, drawn first in the world pass at the
// nearest depth with colour writes off (covered.rs): what the world would
// draw under them fails the depth test before it is shaded.

// `rect`: left, top, right and bottom in clip space.
@vertex
fn vs_covered(@builtin(vertex_index) i: u32, @location(0) rect: vec4<f32>)
    -> @builtin(position) vec4<f32> {
    return vec4<f32>(
        select(rect.x, rect.z, (i & 1u) == 1u),
        select(rect.y, rect.w, (i & 2u) == 2u),
        0.0,
        1.0,
    );
}

@fragment
fn fs_covered() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
