// Blades of grass near the camera (grass.rs). Nothing is stored: a blade is
// worked out from its patch's corner and its number, and stands, takes its
// colour and is trodden down by what the ground under it says.

struct BladeOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) n: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) albedo: vec3<f32>,
    @location(3) @interpolate(perspective, centroid) up: f32,
};

// Tufts of grass in a patch.
const TUFTS: u32 = 71u;

// Four numbers from 0 to 1 for a blade (pcg3d, Jarzynski and Olano 2020). A
// hash of floats falls on a lattice here, and the grass stands in rows.
fn blade_random(key: vec3<u32>) -> vec4<f32> {
    var v = key * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    let f = vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
    return vec4<f32>(f, fract(f.x * 61.7 + f.y * 37.3 + f.z * 19.1));
}

// The open grass's colour at `xz`: `ground_material`'s, before its texture.
fn blade_ground(xz: vec2<f32>, eco: vec4<f32>) -> vec3<f32> {
    var grass = srgb_to_linear(vec3<f32>(0.4, 0.5, 0.22));
    if textureDimensions(ground_tint).x > 1u {
        let tiles = f32(textureDimensions(heightmap).x - 1u) / g.map.x;
        let tint = textureSampleLevel(ground_tint, soft_sampler, xz / tiles, 0.0);
        grass = mix(grass, srgb_to_linear(tint.rgb), tint.a);
    }
    if textureDimensions(ground_look).x > 1u {
        let look = textureSampleLevel(ground_look, soft_sampler, xz / f32(textureDimensions(ground_look).x), 0.0).rgb;
        grass = grass * look * (255.0 / 128.0);
    }
    if g.haze.w > 0.0 {
        grass = mix(grass, STRAW * clamp(luma(grass) / 0.17, 0.6, 1.3), g.haze.w * 0.52);
    }
    return real_grass(grass, eco, xz);
}

// How well grass grows at `xz` (0 none), `h0` the ground's height: on the
// palette's grass, off cliffs, water, roads, scorch and the factions' lands.
fn blade_growth(xz: vec2<f32>, h0: f32, eco: vec4<f32>) -> f32 {
    let h = h0 / g.map.y;
    var k = off_shore(xz, h0) * (1.0 - smoothstep(0.46, 0.56, h));
    k *= smoothstep(0.05, 0.22, h0 - water_surface(xz));
    k *= 1.0 - smoothstep(0.0, 0.05, cliff_weight(xz));
    if k <= 0.0 {
        return 0.0;
    }
    let tiles = f32(textureDimensions(scar_map).x);
    let scar = textureSampleLevel(scar_map, soft_sampler, xz / tiles, 0.0);
    k *= 1.0 - smoothstep(0.1, 0.5, max(max(scar.r, scar.g), max(scar.b, scar.a)));
    let land = textureSampleLevel(land_map, soft_sampler, xz / f32(textureDimensions(land_map).x), 0.0);
    k *= 1.0 - smoothstep(0.05, 0.4, land.r);
    switch look_byte(vec2<i32>(xz)) & 15u {
        case GROUND_LITTER, GROUND_MUD, GROUND_GRAVEL, GROUND_BOG, GROUND_RIPPLE: { k *= 0.15; }
        case GROUND_MOSS: { k *= 0.4; }
        default: {}
    }
    let marks = textureSampleLevel(trample_map, rock_sampler, xz / MARKS_WINDOW, 0.0) * marks_fade(xz);
    k *= 1.0 - 0.85 * smoothstep(0.05, 0.6, max(marks.x, marks.z));
    // None in a ditch (DITCH in ecology.rs).
    if (u32(textureLoad(ecology, vec2<i32>(xz), 0).b * 255.0 + 0.5) & 1u) == 1u {
        return 0.0;
    }
    return k * (1.0 - 0.75 * eco.z);
}

@vertex
fn vs_blade(@builtin(vertex_index) vi: u32, @location(0) patch_at: vec4<f32>) -> BladeOut {
    var out: BladeOut;
    out.clip = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    // patch_at: the corner (tiles), the vertices a blade has, the share of the
    // blades this preset draws.
    let verts = u32(patch_at.z);
    let id = vi / verts;
    let corner = vi % verts;
    let r = blade_random(vec3<u32>(vec2<u32>(patch_at.xy), id));
    var xz = patch_at.xy + r.xy * PATCH_SIDE;
    // Two in three blades grow in tufts, which stand anywhere in the patch
    // (on a grid, however strayed, they would show rows), tight or loose.
    let tuft = blade_random(vec3<u32>(vec2<u32>(patch_at.xy), 77777u + id % TUFTS));
    if r.w < 0.66 {
        let spread = (r.xy - 0.5) * (r.xy - 0.5) * sign(r.xy - 0.5) * 4.0;
        xz = patch_at.xy + tuft.xy * PATCH_SIDE + spread * mix(0.12, 0.5, tuft.z);
    }

    let h0 = height_at(xz);
    let eye = distance(g.camera_pos.xyz, vec3<f32>(xz.x, h0, xz.y));
    // Fewer and wider with distance, by the blade's own number, so none pops.
    let order = (f32(id) + 0.5) / (BLADES_NEAR * patch_at.w);
    let share = min(1.0, pow(BLADE_FULL / max(eye, 1.0), 1.6)) * (1.0 - smoothstep(0.75 * BLADE_REACH, BLADE_REACH, eye));
    let stand = 1.0 - smoothstep(0.75 * share, share, order);
    if stand <= 0.0 {
        return out;
    }
    let eco = textureSampleLevel(ecology, soft_sampler, xz / f32(textureDimensions(ecology).x), 0.0);
    let growth = blade_growth(xz, h0, eco);
    if growth < 0.08 + 0.4 * r.z * r.z {
        return out;
    }
    let long = smoothstep(0.35, 0.75, vnoise(xz * 0.35 + 5.0));
    var tall = mix(0.15, 0.34, long) * (0.65 + 0.7 * r.z) * mix(0.5, 1.0, growth) * stand;
    tall *= 1.0 - 0.7 * g.light_meta.y;
    let wide = 0.02 * (0.8 + 0.5 * r.w) / sqrt(max(share, 0.02));

    // Along the blade (0 root, 1 tip) and across it (-1 to 1).
    var along = 0.0;
    var across = 0.0;
    if verts == 3u {
        along = select(0.0, 1.0, corner == 2u);
        across = select(select(-1.0, 1.0, corner == 1u), 0.0, corner == 2u);
    } else {
        // Two quads' worth in three triangles: root pair, middle pair, tip.
        var a = array<vec2<f32>, 9>(
            vec2<f32>(0.0, -1.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.5, -0.72),
            vec2<f32>(0.5, -0.72), vec2<f32>(0.0, 1.0), vec2<f32>(0.5, 0.72),
            vec2<f32>(0.5, -0.72), vec2<f32>(0.5, 0.72), vec2<f32>(1.0, 0.0),
        );
        along = a[corner].x;
        across = a[corner].y;
    }
    let turn = r.x * 41.0;
    let side = vec2<f32>(cos(turn), sin(turn));
    let fwd = vec2<f32>(-side.y, side.x);
    let gust = gust_lean(xz);
    let flutter = sin(g.misc.y * (2.2 + 2.0 * r.y) + r.z * 6.28) * 0.10 * gust;
    let lean = fwd * (0.25 + 0.55 * r.y) + WIND_DIR * (gust * 0.55 + flutter);
    let bend = along * along * tall;
    let at = xz + side * across * wide + lean * bend;
    let droop = dot(lean, lean) * 0.32 * along * along;
    let world = vec3<f32>(at.x, h0 - 0.02 + tall * along * (1.0 - droop), at.y);

    let size = vec2<f32>(textureDimensions(ground_slope));
    let d = textureSampleLevel(ground_slope, soft_sampler, (xz * g.map.x + 0.5) / size, 0.0).xy;
    let ground_n = normalize(vec3<f32>(d.x, 2.0 / g.map.x, d.y));
    // Rounded across the blade, and mostly the ground's: a meadow is lit as
    // one body and not as a heap of cards.
    let face = normalize(vec3<f32>(fwd.x + side.x * across * 0.7, 0.35, fwd.y + side.y * across * 0.7));
    let near = 1.0 - smoothstep(0.4 * BLADE_REACH, 0.8 * BLADE_REACH, eye);
    out.n = normalize(mix(ground_n, face, 0.32 * near));

    let ground = blade_ground(xz, eco);
    let straw = smoothstep(0.72, 0.95, r.w + 0.35 * eco.a) * 0.55;
    var c = mix(ground, vec3<f32>(0.17, 0.15, 0.07), straw);
    c *= mix(0.82, 1.22, r.y) * mix(vec3<f32>(1.0), vec3<f32>(1.16, 1.06, 0.82), along);
    let shade = mix(1.0, mix(0.5, 1.6, along), 0.45 + 0.55 * near);
    out.albedo = c * shade;
    out.albedo = mix(out.albedo, SNOW_ALBEDO, snow_blanket(xz, snow_lying(look_byte(vec2<i32>(xz)))) * SNOW_ON_SCENERY * along);
    out.up = tall * along;
    out.world = world;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    return out;
}

// Wet blades are as dark as the wet ground between them (`wx_wet`).
const WET_DARK_MEADOW: f32 = 0.45;

@fragment
fn fs_blade(in: BladeOut) -> @location(0) vec4<f32> {
    let n = normalize(in.n);
    let lit = sunlight_soft(in.world, n);
    let direct = max(dot(n, g.sun_dir.xyz), 0.0) * lit;
    let albedo = in.albedo * (1.0 - select(WET_DARK, WET_DARK_MEADOW, REAL) * drench(n));
    // Light through the blade, where the sun is behind it.
    let v = normalize(in.world - g.camera_pos.xyz);
    let through = pow(max(dot(v, g.sun_dir.xyz), 0.0), 3.0) * lit * smoothstep(0.0, 0.25, in.up);
    let emit = albedo * vec3<f32>(1.2, 1.1, 0.6) * g.sun_color.rgb * through * g.sun_color.a;
    let c = shade_ao_sun(albedo, n, in.world, model_contact(in.world, in.up), emit, direct);
    return vec4<f32>(veil(c, in.world.xz), 1.0);
}
