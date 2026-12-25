// The battle effects drawn from animated picture sheets (`battle_fx.rs`,
// which says what each instance holds). Appended to the High and Ultra world
// shader, so it shares `Globals`, `sunlight_soft`, `local_lights`, `finish`
// and the fog of war.
//
// A cloud is one picture that carries its own shading: how much light gets
// through to the eye from each of six sides. Everything that depends on the
// place is worked out at the corners; a pixel costs its texture reads and a
// few sums.

@group(1) @binding(0) var fx_small: texture_2d_array<f32>;
@group(1) @binding(1) var fx_large: texture_2d_array<f32>;
@group(1) @binding(2) var fx_sampler: sampler;

// What `sheet.y` says the maps hold (`gc_assets::effects::Kind`).
const FX_FIRE: u32 = 0u;
const FX_SMOKE: u32 = 1u;
const FX_BURST: u32 = 2u;
const FX_LIQUID: u32 = 3u;
// The bits of `sheet.z`.
const FX_LARGE: u32 = 1u;
const FX_MIRROR: u32 = 2u;
const FX_STANDS: u32 = 4u;
const FX_LOOPS: u32 = 8u;

struct FxIn {
    @builtin(vertex_index) vi: u32,
    // The place, and half the picture's side in tiles.
    @location(0) at: vec4<f32>,
    // The picture's turn (cosine, sine), and how far its top leans with the
    // wind for each tile of height (x, z).
    @location(1) turn: vec4<f32>,
    // The part of the picture that shows: left, top, right, bottom.
    @location(2) shown: vec4<f32>,
    // sRGB and opacity.
    @location(3) tint: vec4<f32>,
    // Which picture (its fraction is on the way to the next), where the
    // ground is in it, how far to pull it toward the eye (tiles), and its own
    // light.
    @location(4) play: vec4<f32>,
    // First layer, kind, the bits above, nothing.
    @location(5) sheet: vec4<u32>,
};

struct FxOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // The two pictures' corners in the sheet.
    @location(1) @interpolate(flat) cells: vec4<f32>,
    // The way from one to the other, and its own light.
    @location(2) @interpolate(flat) play: vec2<f32>,
    @location(3) @interpolate(flat) sheet: vec3<u32>,
    // Linear, and opacity.
    @location(4) @interpolate(flat) tint: vec4<f32>,
    // Toward the sun in the picture's own right, up and toward the eye.
    @location(5) sun_local: vec3<f32>,
    @location(6) sun: vec3<f32>,
    @location(7) sky: vec3<f32>,
    // The light of the fires round it.
    @location(8) fires: vec3<f32>,
    // The air in front: what it adds, and the share it lets through.
    @location(9) air: vec4<f32>,
};

fn fx_cell(i: u32) -> vec2<f32> {
    return vec2<f32>(f32(i % 8u), f32(i / 8u)) * 0.125;
}

@vertex
fn vs_battle_fx(p: FxIn) -> FxOut {
    var out: FxOut;
    let half = p.at.w;
    let to_eye = g.camera_pos.xyz - p.at.xyz;
    let fwd = -to_eye / max(length(to_eye), 1e-3);
    var right = cross(fwd, vec3<f32>(0.0, 1.0, 0.0));
    let across = length(right);
    right = select(vec3<f32>(1.0, 0.0, 0.0), right / max(across, 1e-4), across > 1e-3);
    var up = cross(right, fwd);

    let corner = vec2<f32>(f32(p.vi & 1u), f32(p.vi >> 1u));
    let uv = mix(p.shown.xy, p.shown.zw, corner);
    var q = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let mirrored = (p.sheet.z & FX_MIRROR) != 0u;
    if mirrored {
        q.x = -q.x;
    }
    var world: vec3<f32>;
    if (p.sheet.z & FX_STANDS) != 0u {
        // It stands on the ground: half way between facing the eye and
        // straight up, so that a column seen from above still rises.
        up = normalize(up + vec3<f32>(0.0, 1.2, 0.0));
        let h = (q.y + 1.0 - 2.0 * p.play.y) * half;
        let lean = p.turn.zw * max(h, 0.0) * smoothstep(0.0, half, h);
        world = p.at.xyz + right * (q.x * half) + up * h + vec3<f32>(lean.x, 0.0, lean.y);
    } else {
        let r = right * p.turn.x + up * p.turn.y;
        up = up * p.turn.x - right * p.turn.y;
        right = r;
        world = p.at.xyz + (right * q.x + up * q.y) * half;
    }
    // Its depth is that of a place nearer the eye, so it does not cut a
    // straight line through what it wraps.
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    let from_eye = world - g.camera_pos.xyz;
    let dist = length(from_eye);
    let nearer = g.view_proj * vec4<f32>(world - from_eye * min(p.play.z / max(dist, 1e-3), 0.5), 1.0);
    out.clip.z = nearer.z / nearer.w * out.clip.w;

    out.uv = uv * 0.125;
    let now = u32(p.play.x);
    let next = select(min(now + 1u, 63u), (now + 1u) % 64u, (p.sheet.z & FX_LOOPS) != 0u);
    out.cells = vec4<f32>(fx_cell(now), fx_cell(next));
    out.play = vec2<f32>(fract(p.play.x), p.play.w);
    out.sheet = p.sheet.xyz;
    let seen = seen_at(p.at.xz);
    out.tint = vec4<f32>(srgb_to_linear(p.tint.rgb), p.tint.a * smoothstep(0.55, 0.9, seen));

    let sun = g.sun_dir.xyz;
    out.sun_local = vec3<f32>(dot(sun, right) * select(1.0, -1.0, mirrored), dot(sun, up), dot(sun, cross(right, up)));
    // Lit at its middle height; the shadow of a hill or a wall falls on all
    // of it at once.
    let middle = p.at.xyz + vec3<f32>(0.0, half * (1.0 - 2.0 * p.play.y) * 0.6, 0.0);
    out.sun = g.sun_color.rgb * sunlight_soft(middle, vec3<f32>(0.0, 1.0, 0.0));
    out.sky = ambient_light(vec3<f32>(0.0, 0.5, 0.0));
    out.fires = min(local_lights(middle, vec3<f32>(0.0, -0.5, 0.0)), vec3<f32>(4.0));
    if p.sheet.y == FX_FIRE {
        // A flame takes no light: how far up its picture it is, from the foot.
        out.fires = vec3<f32>(1.0 - uv.y - p.play.y);
    }
    // `finish` is linear in its colour: two probes give both parts.
    let f0 = finish(vec3<f32>(0.0), middle);
    let f1 = finish(vec3<f32>(1.0), middle);
    out.air = vec4<f32>(f0, f1.x - f0.x);
    return out;
}

// A flame's light by its brightness, 0 to 1, in the HDR scale: dull red,
// orange, yellow and a pale heart. The film curve keeps a colour's ratios past
// 2 to 5, where it would else turn yellow by itself: so the green climbs with
// the red there, or a dull pink line shows round every hot heart.
fn fx_fire_ramp(h: f32) -> vec3<f32> {
    let x = clamp(h, 0.0, 1.0);
    var c = vec3<f32>(1.3, 0.09, 0.006) * smoothstep(0.02, 0.30, x);
    c = mix(c, vec3<f32>(2.6, 0.62, 0.03), smoothstep(0.25, 0.60, x));
    c = mix(c, vec3<f32>(5.0, 4.4, 0.50), smoothstep(0.45, 0.88, x));
    return mix(c, vec3<f32>(9.0, 6.6, 2.4), smoothstep(0.82, 1.0, x));
}

// The same in another colour than fire's own: a fire tinted white burns as fire
// does, any other tint is that of its flames (a fox's blue, a ghost's green).
fn fx_flame(h: f32, tint: vec3<f32>) -> vec3<f32> {
    let most = max(tint.r, max(tint.g, tint.b));
    let least = min(tint.r, min(tint.g, tint.b));
    if least > most * 0.98 {
        return fx_fire_ramp(h);
    }
    let x = clamp(h, 0.0, 1.0);
    let c = tint / max(most, 1e-3);
    let body = c * (2.6 * smoothstep(0.04, 0.6, x));
    return mix(body, c * 2.0 + vec3<f32>(3.2), smoothstep(0.55, 1.0, x));
}

// Layer `i` of a sheet's picture whose cell starts at `cell`.
fn fx_picture(in: FxOut, cell: vec2<f32>, i: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let layer = i32(in.sheet.x + i);
    if (in.sheet.z & FX_LARGE) != 0u {
        return textureSampleGrad(fx_large, fx_sampler, in.uv + cell, layer, dx, dy);
    }
    return textureSampleGrad(fx_small, fx_sampler, in.uv + cell, layer, dx, dy);
}

// Layer `i` of a sheet between its two pictures, or of the one it is at.
fn fx_tap(in: FxOut, i: u32, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let first = fx_picture(in, in.cells.xy, i, dx, dy);
    if in.play.x == 0.0 {
        return first;
    }
    return mix(first, fx_picture(in, in.cells.zw, i, dx, dy), in.play.x);
}

@fragment
fn fs_battle_fx(in: FxOut) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let first = fx_tap(in, 0u, dx, dy);
    let kind = in.sheet.y;
    let s = in.sun_local;
    var lit = vec3<f32>(0.0);
    var own = vec3<f32>(0.0);
    var a = first.a * in.tint.a;
    // What goes on past the edge of its picture thins out before that, not at
    // a line: a column at its top above all.
    let cell = in.uv * 8.0;
    let side = min(cell.x, 1.0 - cell.x);
    let column = kind == FX_SMOKE && (in.sheet.z & FX_LOOPS) != 0u;
    let edge_fade = smoothstep(0.0, 0.12, side) * smoothstep(0.0, select(0.12, 0.42, column), cell.y)
        * smoothstep(0.0, select(0.03, 0.2, kind == FX_LIQUID), 1.0 - cell.y);
    a *= edge_fade;
    if kind == FX_FIRE {
        // Soot, dark and in front of what is behind; the flame shines
        // through it.
        a = first.g * in.tint.a * edge_fade;
        lit = vec3<f32>(0.035) * (in.sun + in.sky);
        // The burning pool at its foot would lie over a roof as a white slab:
        // the flames come up out of what burns, reddest where they leave it.
        let foot = smoothstep(0.02, 0.24, in.fires.x);
        own = fx_flame(first.r * in.play.y * mix(0.5, 1.0, foot), in.tint.rgb)
            * (in.tint.a * edge_fade * mix(0.12, 1.0, foot));
    } else if kind == FX_SMOKE || kind == FX_BURST {
        if first.a < 0.004 && kind == FX_SMOKE {
            discard;
        }
        let second = fx_tap(in, 1u, dx, dy);
        let p = max(s, vec3<f32>(0.0));
        let m = max(-s, vec3<f32>(0.0));
        let sun = dot(vec3<f32>(p.x * p.x, p.y * p.y, m.z * m.z), first.rgb)
            + dot(vec3<f32>(m.x * m.x, m.y * m.y, p.z * p.z), second.rgb);
        // The sky lights it from above, the ground a little from below, and
        // the fires round it from their side, mostly under it.
        let sky = first.g * 0.45 + dot(first.rgb + second.rgb, vec3<f32>(0.09));
        lit = in.tint.rgb * (in.sun * sun + in.sky * (sky * 1.25)
            + in.fires * (second.g * 0.55 + second.b * 0.2));
        if kind == FX_BURST {
            own = fx_fire_ramp(second.a * in.play.y) * (in.tint.a * edge_fade);
        } else {
            // Lit from within by the fire it rises from.
            own = vec3<f32>(1.0, 0.33, 0.06) * (in.play.y * second.g * second.g * a);
        }
    } else {
        // Drops and shards: a surface with a shine.
        let n2 = first.rg * 2.0 - 1.0;
        let n = vec3<f32>(n2, sqrt(max(1.0 - dot(n2, n2), 0.04)));
        let shine = max(dot(n, normalize(s + vec3<f32>(0.0, 0.0, 1.0))), 0.0);
        let edge = 1.0 - n.z;
        let glint = in.sun * (pow(shine, 40.0) * 0.9) + in.sky * (0.25 + 0.75 * edge * edge);
        lit = in.tint.rgb * (in.sun * (0.25 + 0.6 * max(dot(n, s), 0.0)) + in.sky + in.fires * 0.5)
            + glint * 0.55;
        if kind == FX_LIQUID {
            // Thin water is clear, a thick drop holds its colour; acid
            // shines by itself.
            a *= 0.45 + 0.55 * min(first.b * 2.0, 1.0);
            own = in.tint.rgb * (in.play.y * a);
        } else {
            own = (in.tint.rgb * 0.5 + 0.5) * (first.b * in.play.y * in.tint.a * edge_fade);
        }
    }
    let c = lit * in.air.w + in.air.rgb;
    // (Light that covers nothing leaves its mark too: `MARKS` in particles.rs.)
    let light = own * in.air.w;
    return vec4<f32>(c * a + light, a - min(light.r, 1.0) / 64.0);
}
