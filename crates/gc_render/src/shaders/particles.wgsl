// Particles. Appended to world.wgsl (see `particles.rs`), so it shares
// `Globals`, `surface_height`, `sunlight`, `finish` and the fog map. The
// `FX_*` flag constants are prepended from `particles::flags`. Group 1 is
// the atlas; every particle is one instance (`ParticleInstance`) drawn as a
// four-vertex strip, and the effects clock is `g.misc.z`.

@group(1) @binding(0) var fx_atlas: texture_2d<f32>;
@group(1) @binding(1) var fx_sampler: sampler;

// How much brighter than its colour an additive particle shines (HDR; the
// bloom takes the rest).
const FX_GAIN: f32 = 2.6;
// Pictures across and down the atlas (`FX_COLUMNS` and `FX_ROWS` are
// prepended from `particles::CELLS`).
const FX_CELLS = vec2<f32>(f32(FX_COLUMNS), f32(FX_ROWS));

struct FxIn {
    @builtin(vertex_index) vi: u32,
    @location(0) pos: vec3<f32>,
    @location(1) vel: vec3<f32>,
    @location(2) start: f32,
    @location(3) life: f32,
    // Radius at birth and at death.
    @location(4) size: vec2<f32>,
    @location(5) color: vec4<f32>,
    @location(6) color_end: vec4<f32>,
    // Gravity, drag and lift.
    @location(7) motion: vec3<f32>,
    // Shape, flags, spin and seed.
    @location(8) bits: vec4<u32>,
};

struct FxOut {
    @builtin(position) clip: vec4<f32>,
    // The picture's coordinates (xy) and the unspun ones the lighting uses (zw).
    @location(0) uv: vec4<f32>,
    // Where its picture is in the atlas (xy); z is 1 for additive particles.
    @location(1) @interpolate(flat) cell: vec3<f32>,
    // Lit colour (rgb, linear) and opacity.
    @location(2) color: vec4<f32>,
    // The sun in the particle's own view basis (xyz), and the extra light a
    // particle between the camera and the sun passes on (w).
    @location(3) sun_local: vec4<f32>,
    @location(4) sun: vec3<f32>,
    @location(5) amb: vec3<f32>,
    // The air in front: its colour to add (rgb) and the share of the
    // particle's own light that gets through (w).
    @location(6) air: vec4<f32>,
    // Height of this corner, of the ground under the particle, and how far
    // above the ground it fades in (0 for no fade).
    @location(7) height: vec3<f32>,
//#if high
    // How far through its life (x), its age in seconds (y), its seed from 0
    // to 1 (z) and the turn of its picture (w).
    @location(8) life: vec4<f32>,
    // The light of the fires round it (rgb, HDR), and how warm it still is
    // from the fire it was born in (a).
    @location(9) glow: vec4<f32>,
//#endif
};
//#if high
const FEW_LIGHTS: u32 = 8u;

// The light the lamps and fires of the frame give a particle at `world`: from
// every side, as a puff lit through is, so without `local_lights`' facing.
//
// It runs for each of a quad's four corners, so a puff that is not born in a
// fire looks only at the first `FEW_LIGHTS` (the list is best first: flashes,
// then the fires the camera cares most about).
fn particle_lights(world: vec3<f32>, whole: bool) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let count = min(u32(g.fx.w), select(FEW_LIGHTS, 64u, whole));
    for (var i = 0u; i < count; i++) {
        var at: vec4<f32>;
        var tint: vec4<f32>;
        if i < 24u {
            at = g.lights[2u * i];
            tint = g.lights[2u * i + 1u];
        } else {
            at = g.lights_extra[2u * (i - 24u)];
            tint = g.lights_extra[2u * (i - 24u) + 1u];
        }
        let d = at.xyz - world;
        let dist2 = dot(d, d);
        if dist2 >= at.w * at.w {
            continue;
        }
        let reach = 1.0 - sqrt(dist2) / at.w;
        let flicker = 0.9 + 0.1 * sin(g.misc.y * (7.0 + tint.w * 0.04) + tint.w * 3.1);
        sum += tint.rgb * (reach * reach * flicker);
    }
    return sum;
}
//#endif

// Where a particle has got to after `t` seconds from its spawn point: its
// push, a constant acceleration (lift less gravity, up) and drag, in closed
// form. A tiny drag stands in for none.
fn fx_displacement(p: FxIn, t: f32) -> vec3<f32> {
    let k = max(p.motion.y, 0.02);
    let a = vec3<f32>(0.0, p.motion.z - p.motion.x, 0.0);
    let e = (1.0 - exp(-k * t)) / k;
    return p.vel * e + a * ((t - e) / k);
}

fn fx_velocity(p: FxIn, t: f32) -> vec3<f32> {
    let k = max(p.motion.y, 0.02);
    let a = vec3<f32>(0.0, p.motion.z - p.motion.x, 0.0);
    return (p.vel - a / k) * exp(-k * t) + a / k;
}

@vertex
fn vs_particle(p: FxIn) -> FxOut {
    var out: FxOut;
    // Outside the clip volume: a degenerate quad, nothing drawn.
    out.clip = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    let age = g.misc.z - p.start;
    if age < 0.0 || age >= p.life {
        return out;
    }
    let u = age / p.life;
    let flags = p.bits.y;
//#if high
    // The FIRE bit means fire on a particle that adds light, and the soot of
    // a fire's smoke on one that does not.
    let is_fire = (flags & FX_FIRE) != 0u && (flags & FX_ADDITIVE) != 0u;
    let is_soot = (flags & FX_FIRE) != 0u && (flags & FX_ADDITIVE) == 0u;
//#endif
    let seed = f32(p.bits.w);

    var world = p.pos + fx_displacement(p, age);
    if (flags & FX_WIND) != 0u {
        world += vec3<f32>(WIND_DIR.x, 0.0, WIND_DIR.y) * (0.45 * age * smoothstep(0.0, 1.5, age));
    }
    let radius = mix(p.size.x, p.size.y, 1.0 - (1.0 - u) * (1.0 - u));
    // The ground's height only matters to particles that rest on it or fade
    // out toward it.
    var ground = 0.0;
    if (flags & (FX_GROUND | FX_SOFT)) != 0u {
        ground = max(surface_height(world.xz), water_surface(world.xz) - 0.05);
    }
    if (flags & FX_GROUND) != 0u {
        world.y = max(world.y, ground + radius * 0.4);
    }

    // A quad facing the camera.
    let fwd = normalize(world - g.camera_pos.xyz);
    var right = cross(fwd, vec3<f32>(0.0, 1.0, 0.0));
    let right_len = length(right);
    right = select(vec3<f32>(1.0, 0.0, 0.0), right / max(right_len, 1e-4), right_len > 1e-3);
    let up = cross(right, fwd);
    let corner = vec2<f32>(f32(p.vi & 1u) * 2.0 - 1.0, f32(p.vi >> 1u) * 2.0 - 1.0);
    var offset: vec3<f32>;
    var lit_uv: vec2<f32>;
//#if high
    var turn = 0.0;
//#endif
    if (flags & FX_STRETCH) != 0u {
        // A streak along the velocity as seen from the camera, its head at
        // the particle and its tail behind.
        let v = fx_velocity(p, age);
        let across = v - fwd * dot(v, fwd);
        let l = length(across);
        let axis = select(right, across / max(l, 1e-4), l > 1e-3);
        let side = cross(fwd, axis);
        let half_len = radius + length(v) * 0.06;
        offset = axis * ((corner.x - 0.6) * half_len) + side * (corner.y * radius);
        lit_uv = vec2<f32>(0.0);
    } else {
        let spin = f32(i32(p.bits.z) - select(0, 256, p.bits.z > 127u)) * 0.25;
//#if high
        var angle = seed * (6.2832 / 256.0) + spin * age;
        if is_fire && p.bits.x >= 8u && p.bits.x < 12u {
            // A flame tongue stands up, and only leans and wavers.
            angle = (seed * (1.0 / 256.0) - 0.5) * 0.5 + 0.12 * sin(age * 6.0 + seed);
        }
        turn = angle;
//#else
        let angle = seed * (6.2832 / 256.0) + spin * age;
//#endif
        let cs = cos(angle);
        let sn = sin(angle);
        let turned = vec2<f32>(corner.x * cs - corner.y * sn, corner.x * sn + corner.y * cs);
        offset = (right * turned.x + up * turned.y) * radius;
        // A ring that gives no light is one on the water: it lies flat.
        if p.bits.x == 7u && (flags & FX_ADDITIVE) == 0u {
            offset = vec3<f32>(turned.x, 0.0, turned.y) * radius;
        }
        lit_uv = turned;
    }
    let corner_world = world + offset;
    out.clip = g.view_proj * vec4<f32>(corner_world, 1.0);
    out.uv = vec4<f32>(corner, lit_uv);

    // Colour and opacity along its life: in fast, out slowly.
    let col = mix(p.color, p.color_end, u);
//#if high
    // A fire's smoke keeps its opacity to the end and leaves by the fade.
    // It also comes in slowly (over its first quarter of life, about the first
    // tile of its rise), so the flame at the fire's foot shows and the dark
    // column stands above it.
    let rise = select(smoothstep(0.0, 0.1, u), smoothstep(0.04, 0.24, u), is_soot);
    var alpha = select(col.a, p.color.a, is_soot) * rise * (1.0 - smoothstep(0.35, 1.0, u));
//#else
    var alpha = col.a * smoothstep(0.0, 0.1, u) * (1.0 - smoothstep(0.35, 1.0, u));
//#endif
    if (flags & FX_FLICKER) != 0u {
        alpha *= 0.8 + 0.2 * sin(g.misc.z * (11.0 + seed * 0.05) + seed * 1.7);
    }
    // Out of sight in the fog of war: hidden where the viewer cannot see.
    let seen = seen_at(world.xz);
    alpha *= smoothstep(0.55, 0.9, seen);
//#if high
    // A fire's green is its heat, not a colour.
    let rgb = select(
        srgb_to_linear(col.rgb) * (0.1 + 0.9 * seen),
        vec3<f32>(col.g, 0.0, 0.0),
        is_fire,
    );
//#else
    let rgb = srgb_to_linear(col.rgb) * (0.1 + 0.9 * seen);
//#endif
    out.color = vec4<f32>(rgb, alpha);

    // Light at the particle's centre; the puff is shaded across its face
    // like a sphere in the fragment shader.
    let sun = g.sun_dir.xyz;
    out.sun_local = vec4<f32>(
        dot(sun, right),
        dot(sun, up),
        dot(sun, -fwd),
        // Dust between the eye and a low sun glows.
        pow(max(dot(fwd, sun), 0.0), 5.0) * 1.2,
    );
    // Added light is not shaded.
    if (flags & FX_ADDITIVE) == 0u {
        out.sun = g.sun_color.rgb * sunlight_soft(world, vec3<f32>(0.0, 1.0, 0.0));
        out.amb = ambient_light(vec3<f32>(0.0, 0.5, 0.0));
    }

//#if high
    // Smoke takes light from the fires round it, and a puff born in a fire
    // is still lit from within.
    var glow = vec4<f32>(0.0);
    if (flags & FX_ADDITIVE) == 0u {
        glow = vec4<f32>(
            particle_lights(world, (flags & FX_EMBER) != 0u),
            select(0.0, 1.0 - smoothstep(0.0, 0.2, u), (flags & FX_EMBER) != 0u),
        );
    }
    out.glow = glow;
    out.life = vec4<f32>(u, age, seed * (1.0 / 255.0), turn);
//#endif
    // The air in front. `finish` is linear in its colour, so two probes
    // give what it adds and what it lets through.
    let f0 = finish(vec3<f32>(0.0), world);
    let f1 = finish(vec3<f32>(1.0), world);
    out.air = vec4<f32>(f0, f1.x - f0.x);

    let soft = select(0.0, radius * 0.8 + 0.05, (flags & FX_SOFT) != 0u);
    out.height = vec3<f32>(corner_world.y, ground, soft);
//#if high
    out.cell = vec3<f32>(
        f32(p.bits.x % FX_COLUMNS) / FX_CELLS.x,
        f32(p.bits.x / FX_COLUMNS) / FX_CELLS.y,
        select(select(0.0, 1.0, (flags & FX_ADDITIVE) != 0u), 2.0, is_fire) - select(0.0, 1.0, is_soot),
    );
//#else
    out.cell = vec3<f32>(
        f32(p.bits.x % FX_COLUMNS) / FX_CELLS.x,
        f32(p.bits.x / FX_COLUMNS) / FX_CELLS.y,
        select(0.0, 1.0, (flags & FX_ADDITIVE) != 0u),
    );
//#endif
    return out;
}

//#if high
// The alpha of light that covers nothing: the more it adds, the further under
// nothing, by too little to see (`MARKS` in particles.rs).
fn fx_mark(light: vec3<f32>) -> f32 {
    return min(max(light.r, max(light.g, light.b)), 1.0) / -64.0;
}

// Fire as light: how hot it is (0 to 1) as a blackbody's colour in the HDR
// scale, where sunlit white paint is about 1.7 and the glow starts at 1.15:
// dull red, orange, yellow, and a pale yellow-white at the heart.
fn fire_ramp(h: f32) -> vec3<f32> {
    let x = clamp(h, 0.0, 1.0);
    var c = mix(vec3<f32>(0.0), vec3<f32>(1.3, 0.07, 0.005), smoothstep(0.0, 0.22, x));
    c = mix(c, vec3<f32>(4.6, 0.75, 0.04), smoothstep(0.22, 0.5, x));
    c = mix(c, vec3<f32>(7.4, 2.7, 0.3), smoothstep(0.5, 0.8, x));
    return mix(c, vec3<f32>(10.0, 6.6, 2.6), smoothstep(0.8, 1.0, x));
}

@fragment
fn fs_particle(in: FxOut) -> @location(0) vec4<f32> {
    let local = in.uv.xy * 0.5 + 0.5;
    let at = in.cell.xy + local * (vec2<f32>(1.0) / FX_CELLS);
    let dx = dpdx(at);
    let dy = dpdy(at);
    let tex = textureSample(fx_atlas, fx_sampler, at);
    let u = in.life.x;
    var a = in.color.a;
    var shade = tex.r;
    if in.cell.z > 1.5 {
        // Fire: the tongue's tip and then its edge are torn off by the noise
        // as it ages; what is left is hot at its heart and cool at its rim.
        let tear = u * (0.3 + 0.9 * tex.b) * 0.7;
        shade = clamp((tex.r - tear) / max(1.0 - tear, 0.2), 0.0, 1.0);
    } else if in.cell.z < 0.5 {
        // Smoke: the noise eats a puff into wisps as its life runs out.
        var noise = tex.b;
        var churn = 1.0;
        if g.quality.x > 1.5 && g.fx.x < 2.5 {
            // Ultra: a second tap of the noise, scrolled round inside the
            // picture, so the inside churns.
            let slide = vec2<f32>(0.05, -0.08) * in.life.y + vec2<f32>(in.life.z * 3.1, in.life.z * 1.7);
            let at2 = in.cell.xy + fract(local * 0.9 + slide) * (vec2<f32>(1.0) / FX_CELLS);
            let n2 = textureSampleGrad(fx_atlas, fx_sampler, at2, dx * 0.9, dy * 0.9).b;
            noise = mix(noise, n2, 0.6);
            churn = 0.62 + 0.76 * n2;
        }
        // A fire's smoke (cell.z is -1) keeps its body whole for most of its
        // life and is eaten at the top of the column only.
        let soot = in.cell.z < -0.5;
        let e = select(u * u, u * u * u, soot) * 1.1 * (0.2 + 0.8 * noise);
        shade = clamp((tex.r * churn - e) / max(1.0 - e, 0.2), 0.0, 1.0);
        if soot {
            shade = max(shade, tex.r * 0.6 * (1.0 - u));
        }
    }
    a *= shade;
    if in.height.z > 0.0 {
        a *= smoothstep(0.0, in.height.z, in.height.x - in.height.y);
    }
    if a < 0.004 {
        discard;
    }
    if in.cell.z > 1.5 {
        // Hotter at a tongue's foot and a fireball's middle, cooler toward the
        // tip and rim; the cool edge is dark and covers what is behind it.
        let row = in.cell.y * FX_CELLS.y;
        var spatial = mix(0.45, 1.0, shade);
        if row > 1.5 && row < 2.5 {
            spatial = (1.0 - 0.75 * tex.g) * (0.5 + 0.5 * tex.a);
        } else if row > 2.5 {
            spatial = mix(0.35, 1.0, tex.g);
        }
        let heat = clamp(in.color.r * (0.25 + 0.75 * spatial), 0.0, 1.0);
        let soot = a * 0.38 * (1.0 - smoothstep(0.12, 0.7, heat));
        return vec4<f32>(fire_ramp(heat) * (a * in.air.w), soot);
    }
    if in.cell.z > 0.5 {
        // Light added to the frame, dimmed by the air.
        let light = in.color.rgb * (a * FX_GAIN * in.air.w);
        return vec4<f32>(light, fx_mark(light));
    }
    // Smoke: a dome lit from the sun's side, its surface roughened by the
    // noise, and darker where the light has to cross more smoke.
    var n = vec3<f32>(in.uv.zw, sqrt(max(1.0 - dot(in.uv.zw, in.uv.zw), 0.0)));
    n = normalize(n + vec3<f32>((tex.b - 0.5) * 0.7, (tex.b - 0.5) * 0.5, 0.0));
    let ndl = dot(n, in.sun_local.xyz);
    var behind = tex.g * (1.0 - smoothstep(-0.2, 0.8, ndl)) * 0.5;
    if g.quality.x > 1.5 && g.fx.x < 2.5 {
        // Ultra: one tap toward the sun, in the picture's own frame, says how
        // much smoke stands between this point and the light.
        let cs = cos(in.life.w);
        let sn = sin(in.life.w);
        let s = in.sun_local.xy;
        let toward = vec2<f32>(cs * s.x + sn * s.y, -sn * s.x + cs * s.y);
        let reach = clamp(length(s), 0.0, 1.0) * 0.2;
        let t3 = in.cell.xy + clamp(local + normalize(toward + vec2<f32>(1e-4)) * reach, vec2<f32>(0.02), vec2<f32>(0.98)) * (vec2<f32>(1.0) / FX_CELLS);
        let d3 = textureSampleGrad(fx_atlas, fx_sampler, t3, dx, dy).r;
        behind = max(behind, d3 * 0.8);
    }
    let direct = in.sun * (smoothstep(-0.35, 1.0, ndl) * (1.0 - 0.6 * behind) + in.sun_local.w + tex.a * 0.12);
    // The sky fills a puff more than it would a flat surface.
    // A puff born in a fire is lit from within in its own colour (dark smoke
    // stays dark, only warmer), not by a glow of its own that would turn it
    // into haze.
    let lit = in.color.rgb * (direct + in.amb * 1.6 + min(in.glow.rgb * 0.05, vec3<f32>(0.25))
        + vec3<f32>(1.0, 0.4, 0.1) * (in.glow.a * 0.6));
    var fired = lit;
    if in.cell.z < -0.5 {
        // Soot is dark, so the fire's light shows on its underside: the part
        // of the puff that faces down takes the light of the fires round it
        // and the warmth it was born in, most at the foot of the column. The
        // warm underside is capped at (0.5, 0.2, 0.06) at every light level;
        // the factor mix(1.0, 0.4, dim) only cuts it further at night, so the
        // body stays a dark shape of its own and does not turn into a pink
        // haze.
        let dim = 1.0 - smoothstep(0.03, 0.3, dot(in.amb, vec3<f32>(0.3333)));
        let below = smoothstep(0.35, -0.85, in.uv.w);
        let young = 1.0 - smoothstep(0.0, 0.7, u);
        let warm = (min(in.glow.rgb, vec3<f32>(3.0)) * 0.16 + vec3<f32>(1.0, 0.36, 0.07) * (in.glow.a * 0.5))
            * below * (0.25 + 0.75 * young);
        fired += min(warm * mix(1.0, 0.4, dim), vec3<f32>(0.5, 0.2, 0.06));
        // A cool floor of sky light, a little more with height, that grows as
        // the light fails, so a column of soot is a blue-grey body against a
        // dark night ground instead of black on black (Standard's smoke is).
        fired += vec3<f32>(0.011, 0.016, 0.033) * dim * (0.6 + 0.4 * u);
    }
    let c = fired * in.air.w + in.air.rgb;
    return vec4<f32>(c * a, a);
}
//#else
@fragment
fn fs_particle(in: FxOut) -> @location(0) vec4<f32> {
    let at = in.cell.xy + (in.uv.xy * 0.5 + 0.5) * (vec2<f32>(1.0) / FX_CELLS);
    let density = textureSample(fx_atlas, fx_sampler, at).r;
    var a = in.color.a * density;
    if in.height.z > 0.0 {
        a *= smoothstep(0.0, in.height.z, in.height.x - in.height.y);
    }
    if a < 0.004 {
        discard;
    }
    if in.cell.z > 0.5 {
        // Light added to the frame, dimmed by the air.
        return vec4<f32>(in.color.rgb * (a * FX_GAIN * in.air.w), 0.0);
    }
    let n = vec3<f32>(in.uv.zw, sqrt(max(1.0 - dot(in.uv.zw, in.uv.zw), 0.0)));
    let ndl = dot(n, in.sun_local.xyz);
    let direct = in.sun * (smoothstep(-0.35, 1.0, ndl) + in.sun_local.w);
    // The sky fills a puff more than it would a flat surface.
    let lit = in.color.rgb * (direct + in.amb * 1.6);
    let c = lit * in.air.w + in.air.rgb;
    return vec4<f32>(c * a, a);
}
//#endif
