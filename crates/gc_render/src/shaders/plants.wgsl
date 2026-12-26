// The revamp's trees, bushes, grass and rocks: textured models in place of
// the vertex-coloured ones (`plants.rs`). Appended to the world shader and
// scenery.wgsl, whose instances, wind (`gust`, `wind_strength`) and falls
// (`tip_of`) they share. Group 1 is the models' material arrays, of this
// pack's own maps. PLANT_SCALE (a model position's steps a tile) and
// PLANT_CUTOFF are prepended.

// Every plant's maps, an array for each size of them (512, 1,024 and 2,048
// texels a side), as sRGB and as linear, and for each material where its
// layers start (`table_entry` in plant_maps.rs).
@group(1) @binding(1) var materials_srgb: texture_2d_array<f32>;
@group(1) @binding(2) var materials_linear: texture_2d_array<f32>;
@group(1) @binding(3) var material_sampler: sampler;
@group(1) @binding(18) var materials_1k_srgb: texture_2d_array<f32>;
@group(1) @binding(19) var materials_1k_linear: texture_2d_array<f32>;
@group(1) @binding(20) var materials_2k_srgb: texture_2d_array<f32>;
@group(1) @binding(21) var materials_2k_linear: texture_2d_array<f32>;
@group(1) @binding(22) var<uniform> material_table: array<vec4<u32>, 256>;

struct PlantIn {
    @location(0) pos: vec4<i32>,
    // How freely the vertex moves as modelled (0 the root, 255 the tips),
    // and its material, plus one.
    @location(1) free_material: vec2<u32>,
    @location(2) normal: vec4<f32>,
    @location(3) tangent: vec4<f32>,
    // The light that reaches it past the model itself (linear), and its wind
    // weight as scenery.wgsl's vertices have it.
    @location(4) shade: vec4<f32>,
    @location(5) uv: vec2<f32>,
    // The instance, as `SceneryIn`'s.
    @location(6) at: vec2<f32>,
    @location(7) facing: vec2<f32>,
    @location(8) scale: f32,
    @location(9) tint: vec4<f32>,
    @location(10) kind: u32,
};

struct PlantOut {
    // To the bit as `vs_plant_shadow`'s: leaves are drawn where its depth is.
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    // Light past the model itself, and how freely the vertex moves.
    @location(4) shade: vec4<f32>,
    // Height over its foot, in tiles.
    @location(5) up: f32,
    // The material's table entry (array, first layer, flags), the layer its
    // colour is read from, and 1 if that one is its snowy look.
    @location(6) @interpolate(flat) entry: u32,
    @location(7) @interpolate(flat) look: u32,
    @location(8) @interpolate(flat) tint: vec3<f32>,
    @location(9) @interpolate(flat) at: vec2<f32>,
};

const PLANT_CUTOUT: u32 = 1u << 16u;
const PLANT_SHADED: u32 = 2u << 16u;
// Set by `vs_plant`: grass, a herb or a bush, not a tree.
const PLANT_FOLIAGE: u32 = 1u << 31u;
// Set by `vs_plant`: wickerwork (`surface_kind::WICKER`), whose gaps let the sun by.
const PLANT_WICKER: u32 = 1u << 30u;
// The seasons a material has a look for (`Season` in gc_assets), from bit 19.
const PLANT_AUTUMN: u32 = 1u;
const PLANT_SNOW: u32 = 3u;

fn plant_entry(v: PlantIn) -> u32 {
    let m = max(v.free_material.y, 1u) - 1u;
    return material_table[m >> 2u][m & 3u];
}

// Which layer past the first a plant at `at` takes its colour from: summer's,
// or as snow comes to lie or autumn on, that look for more and more of them,
// each in its own time. The second is 1 for the snowy look.
fn plant_look(entry: u32, at: vec2<f32>) -> vec2<u32> {
    let seasons = (entry >> 19u) & 31u;
    if seasons == 0u {
        return vec2<u32>(0u);
    }
    let own = 0.08 + 0.84 * hash2(at * 2.3 + vec2<f32>(5.0, 11.0));
    if (seasons & (1u << PLANT_SNOW)) != 0u && snow_lying(look_on(at)) > own {
        return vec2<u32>(3u + countOneBits(seasons & ((1u << PLANT_SNOW) - 1u)), 1u);
    }
    if (seasons & (1u << PLANT_AUTUMN)) != 0u && g.air.w > own {
        return vec2<u32>(3u + countOneBits(seasons & ((1u << PLANT_AUTUMN) - 1u)), 0u);
    }
    return vec2<u32>(0u);
}

// The share of the grass and bushes that grows on a faction's land.
const PLANTS_LEFT: f32 = 0.08;

// The share of its size a plant at `v.at` stands at: grass and bushes give way
// as a faction's land comes to lie there (paving, crops, flesh), each in its
// own time, to the one in twelve that grows on; trees and rocks stay.
fn plant_growth(v: PlantIn) -> f32 {
    // (What is planted on the land, `ambient::yards`, is tipped by a hair, as
    // nothing that grew there is.)
    if (v.kind & 255u) != DETAIL_FOLIAGE || tip_of(v.kind).x > 0.0 {
        return 1.0;
    }
    let own = hash2(v.at * 1.9 + vec2<f32>(17.0, 3.0));
    if own > 1.0 - PLANTS_LEFT {
        return 1.0;
    }
    let cover = land_at(v.at).r;
    let gone = 0.15 + 0.5 * own;
    return 1.0 - smoothstep(gone - 0.1, gone + 0.1, cover);
}

// Where a vertex stands (`place` of scenery.wgsl, for these).
fn plant_place(v: PlantIn) -> vec3<f32> {
    let left = vec2<f32>(v.facing.y, -v.facing.x);
    var local = vec3<f32>(v.pos.xyz) * (v.scale * plant_growth(v) / PLANT_SCALE);
    if (v.kind & 255u) >= DETAIL_STONE {
        // Boulders stand among men, not over them: each its own size and
        // squatness, and bedded in the ground.
        let size = mix(0.42, 0.85, hash2(v.at * 1.7 + vec2<f32>(3.0, 8.0)));
        let squat = mix(0.6, 1.0, hash2(v.at * 2.9 + vec2<f32>(11.0, 2.0)));
        local = local * vec3<f32>(size, size * squat, size) - vec3<f32>(0.0, 0.07, 0.0);
    }
    let t = tip_of(v.kind);
    if t.x > 0.0 {
        local = tipped(local, t);
    }
    let flat_xz = v.at + left * local.x + v.facing * local.z;
    let ground = max(surface_height(v.at), water_surface(v.at) - 0.05);
    // (A felled tree rests on the ground; a stone on end is set into it.)
    if t.x > 0.0 && (v.kind & 255u) < DETAIL_STONE {
        local.y = max(local.y, max(surface_height(flat_xz), water_surface(flat_xz) - 0.05) - ground);
    }
    var move_by = vec3<f32>(0.0);
    if v.shade.a > 0.0 {
        let strength = wind_strength();
        let weight = v.shade.a * SWAY_MAX * v.scale * cos(t.x) * strength;
        let lean = gust(v.at, v.tint.a) * weight;
        move_by = vec3<f32>(lean.x, 0.0, lean.y);
        // The leaves shiver as a gust passes over.
        if t.x <= 0.0 && g.quality.x > 1.5 && g.fx.x < 4.5 {
            let p = vec3<f32>(v.pos.xyz) / PLANT_SCALE;
            let beat = g.misc.y * (8.0 + 2.5 * strength) + v.tint.a * 6.2832 + dot(p, vec3<f32>(3.7, 2.1, 4.3));
            let free = f32(v.free_material.x) / 255.0;
            let gusty = 0.35 + 0.65 * smoothstep(0.15, 0.7, gust_lean(v.at));
            move_by += vec3<f32>(sin(beat), 0.5 * sin(beat * 1.21 + 1.3), sin(beat * 1.1 + 2.1))
                * (0.02 * free * free * v.scale * (strength - 0.25) * gusty);
        }
    }
    return vec3<f32>(flat_xz.x, ground + local.y, flat_xz.y) + move_by;
}

fn plant_turn(v: PlantIn, n: vec3<f32>) -> vec3<f32> {
    var d = n;
    let t = tip_of(v.kind);
    if t.x > 0.0 {
        d = tipped(d, t);
    }
    let left = vec2<f32>(v.facing.y, -v.facing.x);
    let xz = left * d.x + v.facing * d.z;
    return vec3<f32>(xz.x, d.y, xz.y);
}

@vertex
fn vs_plant(v: PlantIn) -> PlantOut {
    var out: PlantOut;
    out.world = plant_place(v);
    out.clip = g.view_proj * vec4<f32>(out.world, 1.0);
    out.normal = normalize(plant_turn(v, v.normal.xyz) + vec3<f32>(0.0, 1e-4, 0.0));
    out.tangent = vec4<f32>(plant_turn(v, v.tangent.xyz), sign(v.tangent.w));
    out.uv = v.uv;
    out.shade = vec4<f32>(v.shade.rgb, f32(v.free_material.x) / 255.0);
    out.up = f32(v.pos.y) * v.scale / PLANT_SCALE;
    out.entry = plant_entry(v);
    let look = plant_look(out.entry, v.at);
    out.look = look.x | (look.y << 8u);
    if (v.kind & 255u) == DETAIL_FOLIAGE {
        out.entry |= PLANT_FOLIAGE;
    }
    if (v.kind >> 31u) != 0u {
        out.entry |= PLANT_WICKER;
    }
    // The placing's tint is made for the painted look: half of it here.
    out.tint = mix(vec3<f32>(1.0), srgb_to_linear(v.tint.rgb) / srgb_to_linear(vec3<f32>(128.0 / 255.0)), 0.5);
    out.at = v.at;
    return out;
}

struct PlantShadow {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) entry: u32,
    @location(2) @interpolate(flat) look: u32,
};

@vertex
fn vs_plant_shadow(v: PlantIn) -> PlantShadow {
    var out: PlantShadow;
    out.clip = g.view_proj * vec4<f32>(plant_place(v), 1.0);
    out.uv = v.uv;
    out.entry = plant_entry(v);
    out.look = plant_look(out.entry, v.at).x;
    return out;
}

fn plant_color(entry: u32, look: u32, uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    let layer = i32((entry & 0xfffu) + (look & 255u));
    switch (entry >> 12u) & 3u {
        case 1u: {
            return textureSampleGrad(materials_1k_srgb, material_sampler, uv, layer, ddx, ddy);
        }
        case 2u: {
            return textureSampleGrad(materials_2k_srgb, material_sampler, uv, layer, ddx, ddy);
        }
        default: {
            return textureSampleGrad(materials_srgb, material_sampler, uv, layer, ddx, ddy);
        }
    }
}

// The normal, occlusion and roughness layer.
fn plant_relief(entry: u32, uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    let layer = i32((entry & 0xfffu) + 1u);
    switch (entry >> 12u) & 3u {
        case 1u: {
            return textureSampleGrad(materials_1k_linear, material_sampler, uv, layer, ddx, ddy);
        }
        case 2u: {
            return textureSampleGrad(materials_2k_linear, material_sampler, uv, layer, ddx, ddy);
        }
        default: {
            return textureSampleGrad(materials_linear, material_sampler, uv, layer, ddx, ddy);
        }
    }
}

// Depth alone, holes left out: for the sun's maps, and before the leaves'
// colour, so that only the leaf in front is lit.
@fragment
fn fs_plant_shadow(in: PlantShadow) {
    let a = plant_color(in.entry, in.look, in.uv, dpdx(in.uv), dpdy(in.uv)).a;
    if (in.entry & PLANT_CUTOUT) != 0u && a < PLANT_CUTOFF {
        discard;
    }
}

// The same for the sun's maps from a camera among the men, where a wood fills
// them: one plain read of the nearest size of the map, in place of up to four
// between two sizes. Seen all but edge on, a leaf is read at the size the
// full read would take.
@fragment
fn fs_plant_shadow_quick(in: PlantShadow) {
    let across = vec2<f32>(length(dpdx(in.uv)), length(dpdy(in.uv)));
    let step = max(min(across.x, across.y), max(across.x, across.y) / 4.0);
    if (in.entry & PLANT_CUTOUT) == 0u {
        return;
    }
    let layer = i32((in.entry & 0xfffu) + (in.look & 255u));
    var a = 1.0;
    switch (in.entry >> 12u) & 3u {
        case 1u: {
            let level = plant_level(step, textureDimensions(materials_1k_srgb).x);
            a = textureSampleLevel(materials_1k_srgb, material_sampler, in.uv, layer, level).a;
        }
        case 2u: {
            let level = plant_level(step, textureDimensions(materials_2k_srgb).x);
            a = textureSampleLevel(materials_2k_srgb, material_sampler, in.uv, layer, level).a;
        }
        default: {
            let level = plant_level(step, textureDimensions(materials_srgb).x);
            a = textureSampleLevel(materials_srgb, material_sampler, in.uv, layer, level).a;
        }
    }
    if a < PLANT_CUTOFF {
        discard;
    }
}

// The size of a map `side` texels across whose texels are nearest `step`.
fn plant_level(step: f32, side: u32) -> f32 {
    return round(log2(max(step * f32(side), 1.0)));
}

fn plant_light(in: PlantOut, color: vec4<f32>, relief: vec4<f32>, leafy: f32) -> vec4<f32> {
    let n0 = normalize(in.normal);
    let t = normalize(in.tangent.xyz - n0 * dot(n0, in.tangent.xyz) + vec3<f32>(1e-5, 0.0, 0.0));
    // As `fs_soldier_textured` reads the same maps.
    let bt = cross(n0, t) * select(-1.0, 1.0, in.tangent.w >= 0.0);
    let nxy = relief.xy * 2.0 - 1.0;
    let leaf = normalize(t * nxy.x + bt * nxy.y + n0 * sqrt(max(1.0 - dot(nxy, nxy), 0.0)));
    // From the map, the low leaves in the grass are lit as the grass is, by the
    // ground they grow on: each by its own facing, half of them are black
    // specks. Snow, rain and light from behind still fall on them as they are.
    var n = leaf;
    if (in.entry & PLANT_CUTOUT) != 0u && (in.entry & PLANT_FOLIAGE) != 0u {
        let low = 1.0 - smoothstep(0.15, 0.4, in.up);
        let far = smoothstep(12.0, 30.0, distance(in.world, g.camera_pos.xyz));
        n = normalize(mix(leaf, vec3<f32>(0.0, 1.0, 0.0), 0.75 * low * far));
    }
    let kernel = normal_kernel(dpdx(n), dpdy(n));
    // Neighbours are not one colour.
    var albedo = color.rgb * in.tint * (0.88 + 0.24 * hash2(in.at * 3.7));
    // Ripe straw is pale in its map: in a whole field of it, too pale.
    if (in.entry & PLANT_CUTOUT) != 0u {
        albedo = albedo / (1.0 + 4.0 * max(luma(albedo) - 0.12, 0.0));
    } else {
        // So is a boulder's: chalk, that a low sun burns white.
        albedo *= mix(1.0, 0.42, smoothstep(0.04, 0.22, luma(albedo)));
        albedo = weathered(albedo, 0.0);
    }
    var rough = relief.w;
    var ao = relief.z * luma(in.shade.rgb) * model_contact(in.world, max(in.up, 0.0));
    let wicker = (in.entry & PLANT_WICKER) != 0u;
    if wicker {
        ao = mix(ao, 1.0, 0.45);
    }
    let soaked = drench(leaf);
    albedo *= 1.0 - WET_DARK * soaked;
    rough = mix(rough, min(rough, 0.35), soaked * 0.6);
    let bare = albedo;
    // The snowy look has its snow painted on.
    let snow = dusting(leaf, in.at) * select(SNOW_ON_SCENERY, 0.0, in.look > 255u);
    albedo = mix(albedo, SNOW_ALBEDO, snow);
    var c = shade_material(albedo, n, in.world, rough, 0.0, ao, vec3<f32>(0.0), kernel);
    // Sun comes through between the rods and along their rounds, so the side
    // away from it is brown, not black. (Read past the fence's own shadow.)
    if wicker {
        let away = max(-dot(n0, g.sun_dir.xyz), 0.0);
        if away > 0.0 {
            let sun = sunlight_soft(in.world + g.sun_dir.xyz * 0.4, g.sun_dir.xyz);
            c += bare * g.sun_color.rgb * (0.45 * min(away * 2.0, 1.0) * sun * relief.z) * (1.0 - air_amount(in.world, distance(in.world, g.camera_pos.xyz)));
        }
    }
    // Leaves pass the sun on: with it behind them they glow, yellower than
    // they are lit from the front, and it wraps round the lit side's edge.
    if leafy > 0.0 {
        let ndl = dot(leaf, g.sun_dir.xyz);
        let through = max(-ndl, 0.0) * 0.9 + max(0.3 - abs(ndl), 0.0) * 0.5;
        if through > 0.0 {
            let glow = bare * vec3<f32>(1.25, 1.15, 0.55) * g.sun_color.rgb * through * sunlight_soft(in.world, g.sun_dir.xyz);
            c += glow * (leafy * relief.z * luma(in.shade.rgb)) * (1.0 - air_amount(in.world, distance(in.world, g.camera_pos.xyz)));
        }
    }
    return vec4<f32>(veil(c, in.world.xz), 1.0);
}

@fragment
fn fs_plant_leaves(in: PlantOut) -> @location(0) vec4<f32> {
    let ddx = dpdx(in.uv) * finer();
    let ddy = dpdy(in.uv) * finer();
    let color = plant_color(in.entry, in.look, in.uv, ddx, ddy);
    let relief = plant_relief(in.entry, in.uv, ddx, ddy);
    // What moves freely is leaf and twig; bark is brown and still.
    let green = smoothstep(0.0, 0.03, color.g - color.b * 1.3);
    return plant_light(in, color, relief, green * smoothstep(0.1, 0.45, in.shade.a));
}

@fragment
fn fs_plant_solid(in: PlantOut) -> @location(0) vec4<f32> {
    let ddx = dpdx(in.uv) * finer();
    let ddy = dpdy(in.uv) * finer();
    return plant_light(in, plant_color(in.entry, in.look, in.uv, ddx, ddy), plant_relief(in.entry, in.uv, ddx, ddy), 0.0);
}
