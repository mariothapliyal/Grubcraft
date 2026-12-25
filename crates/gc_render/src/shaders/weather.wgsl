// The realistic look's weather in the world shader (weather.rs): the sky
// read from the dome, the deck's shadows on the land, fog that rolls, wet
// ground with standing water, and snow with a surface.
//
// This file is not a shader by itself. `weather::apply` puts it after the
// High and Ultra text of world.wgsl, whose own functions of these names it
// has renamed (`..._painted`), so everything that calls them (the ground, the
// water, the grass, the scenery, the soldiers) calls these.

// The whole sky, clouds and all (weather_sky.wgsl): longitude across, the
// square root of the height up; alpha is how much of what is behind the
// clouds shows.
@group(0) @binding(27) var sky_dome: texture_2d<f32>;
// Tiling noises. r: the deck's cover, g: billows, b: the lie of the land,
// a: long ripples across x.
@group(0) @binding(28) var wx_noise: texture_2d<f32>;

// World tiles one repeat of the deck's shadow covers.
const WX_DECK_TILES: f32 = 210.0;

fn wx(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(wx_noise, rock_sampler, uv, 0.0);
}

// ---- the sky

// Where the dome holds what is seen along `d`.
fn wx_dome_uv(d: vec3<f32>) -> vec2<f32> {
    let edge = 0.5 / f32(textureDimensions(sky_dome).y);
    return vec2<f32>(atan2(d.z, d.x) * 0.15915494, clamp(sqrt(clamp(d.y, 0.0, 1.0)), edge, 1.0 - edge));
}

fn wx_dome_tap(u: f32, v: f32) -> vec4<f32> {
    return textureSampleLevel(sky_dome, rock_sampler, vec2<f32>(u, v), 0.0);
}

// Lightning lights the deck from inside, its thick parts the most (the dome
// itself is too slow to follow a flash).
fn wx_flash(c: vec4<f32>) -> vec4<f32> {
    let flash = g.sky_horizon.w;
    return vec4<f32>(c.rgb * (1.0 + 2.0 * flash) + vec3<f32>(0.55, 0.62, 0.9) * (flash * (1.0 - 0.7 * c.a)), c.a);
}

fn sky_color(d: vec3<f32>, disc: bool) -> vec3<f32> {
    let uv = wx_dome_uv(d);
    let sky = wx_flash(wx_dome_tap(uv.x, uv.y));
    if !disc {
        return sky.rgb;
    }
    let s = dot(d, g.sun_dir.xyz);
    return sky.rgb + g.sun_color.rgb * (smoothstep(0.99985, 0.99992, s) * 14.0 * sky.a * sky.a);
}

// The dome has the clouds in it already.
fn sky_clouds(d: vec3<f32>, sun_side: f32) -> vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let far = g.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let d = normalize(far.xyz / far.w - g.camera_pos.xyz);
    // Off the edge of the map the horizon's own light goes on down a way (the
    // air's colour right under it drew a hard band), and then lies the air.
    if d.y <= -0.25 {
        return vec4<f32>(g.fog.rgb, 1.0);
    }
    // The dome is coarser than the screen: a little noise in where it is read
    // gives a cloud's edge the wisps its texels are too big for.
    let near = d.xz / (max(d.y, 0.0) + 0.09);
    let fray = wx(near * 0.9 + WIND_DIR * g.misc.y * 0.002).rg - 0.5;
    let finer = wx(near * 3.7 - WIND_DIR * g.misc.y * 0.003).gr - 0.5;
    let rise = smoothstep(0.0, 0.12, d.y);
    let bent = normalize(d + vec3<f32>(fray.x + finer.x * 0.5, 0.0, fray.y + finer.y * 0.5) * (0.022 * rise));
    // The march's steps leave a grain in the dome; four taps about the place
    // take it out (a tap is a texel or so off the next).
    let side = normalize(vec3<f32>(-bent.z, 0.0, bent.x)) * 0.0042;
    let rise_by = vec3<f32>(0.0, 0.0036 * sqrt(max(bent.y, 0.004)) + 0.0004, 0.0);
    let p = wx_dome_uv(bent + side + rise_by);
    let q = wx_dome_uv(bent - side - rise_by);
    let sky = wx_flash((wx_dome_tap(p.x, p.y) + wx_dome_tap(q.x, p.y)
        + wx_dome_tap(p.x, q.y) + wx_dome_tap(q.x, q.y)) * 0.25);
    var c = sky.rgb;
    let s = dot(d, g.sun_dir.xyz);
    let night = g.sun_dir.w;
    if night > 0.0 && d.y > 0.0 {
        let starry = g.light_meta.z;
        let hidden = smoothstep(0.0, 0.10, d.y) * sky.a * sky.a * (1.0 - 0.9 * pow(max(s, 0.0), 60.0));
        // The Milky Way: a band of dust and faint light across the stars.
        let band = 1.0 - smoothstep(0.0, 0.42, abs(dot(d, normalize(vec3<f32>(0.45, 0.35, -0.82)))));
        let dust = wx(vec2<f32>(atan2(d.z, d.x) * 0.32, d.y * 0.7)).r;
        c += (vec3<f32>(0.85, 0.9, 1.0) * stars(d) * 1.8
            + vec3<f32>(0.10, 0.12, 0.19) * band * smoothstep(0.35, 0.8, dust)) * starry * hidden;
        // The moon, a real disc with its seas, in place of the sun's glare.
        let m = smoothstep(0.99955, 0.99965, s);
        if m > 0.0 {
            let side = normalize(cross(g.sun_dir.xyz, vec3<f32>(0.0, 1.0, 0.0)));
            let up = cross(side, g.sun_dir.xyz);
            let face = vec2<f32>(dot(d, side), dot(d, up)) / 0.0265;
            let seas = mix(0.55, 1.15, smoothstep(0.35, 0.65, wx(face * 0.12 + 0.3).r));
            c = mix(c, vec3<f32>(1.9, 1.95, 2.0) * seas, m * night * mix(0.12, 1.0, sky.a));
        }
    }
    c += g.sun_color.rgb * (smoothstep(0.99988, 0.99993, s) * 14.0 * sky.a * sky.a * (1.0 - night));
    c = mix(g.fog.rgb, c, smoothstep(-0.25, -0.03, d.y));
    return vec4<f32>(c, 1.0);
}

// ---- the deck's shadows on the land

// How much of the sun the drifting deck lets through at `xz`: shadows of
// whole clouds with broken edges under a fair sky, and pools of light
// crossing the field under a storm.
fn clouds(xz: vec2<f32>) -> f32 {
    let dark = g.ground_ambient.a;
    if dark <= 0.0 {
        return 1.0;
    }
    let cover = g.light_meta.w;
    let at = xz / WX_DECK_TILES - WIND_DIR * (g.misc.y * 0.0062);
    let n = wx(at).r * 0.80 + wx(at * 3.7 + 0.31).g * 0.20;
    let edge = mix(0.60, 0.44, cover);
    return 1.0 - dark * smoothstep(edge - 0.09, edge + 0.07, n);
}

// ---- the air

// What lies in the air over the plain exponential fog, along the ray to
// `world`: mist on wet low ground at dawn, dusk and after rain; in a fog,
// banks that roll over the land with clear lanes between; and under rain,
// curtains that cross the far field.
fn fog_bank(world: vec3<f32>, dist: f32) -> f32 {
    let mist = g.fx.z;
    let fogged = smoothstep(0.0045, 0.0085, g.fog.a) * (1.0 - g.quality.y);
    let raining = smoothstep(0.35, 0.9, g.camera_pos.w) * (1.0 - g.quality.y);
    if mist <= 0.01 && fogged <= 0.0 && raining <= 0.0 {
        return 0.0;
    }
    let drift = WIND_DIR * g.misc.y;
    // Read where the ray is a little over the ground too, so a bank slides
    // over what stands in it as the view moves, and has a depth.
    let to_eye = (g.camera_pos.xyz - world) / max(dist, 1e-3);
    let lifted = world.xz + to_eye.xz * (1.6 / max(to_eye.y, 0.25));
    var moist = 0.0;
    if mist > 0.01 {
        moist = smoothstep(0.12, 0.7, textureSampleLevel(ecology, soft_sampler, world.xz / f32(textureDimensions(ecology).x), 0.0).r);
    }
    var billow = 0.0;
    if moist > 0.0 || fogged > 0.0 {
        billow = wx(world.xz / 74.0 - drift * 0.0056).r * 0.62 + wx(lifted / 33.0 - drift * 0.0105 + 0.37).r * 0.38;
    }
    var through = 1.0;
    let base = g.misc.x;
    if moist > 0.0 {
        let k = 1.0 / BANK_DEPTH;
        let high = max(g.camera_pos.y - base, 0.0);
        let deep = max(world.y - base, 0.0);
        var along = exp(-k * deep);
        if abs(high - deep) > 0.05 {
            along = (exp(-k * deep) - exp(-k * high)) / (k * (high - deep));
        }
        let clump = smoothstep(0.38, 0.66, billow);
        let tau = BANK_DENSITY * mist * moist * clump * dist * along
            // It keeps its distance: round the men being watched it would
            // be a film over the fight.
            * smoothstep(35.0, 110.0, dist);
        through *= 1.0 - min(1.0 - exp(-tau), BANK_MOST * mist);
    }
    if fogged > 0.0 {
        // Thick low down, gone from the hilltops; never so thick at play
        // height that a regiment in it is lost.
        let low = exp(-max(world.y - base, 0.0) * 0.22);
        let bank = smoothstep(0.40, 0.68, billow) * (0.35 + 0.65 * low);
        through *= 1.0 - fogged * 0.62 * bank * (1.0 - exp(-dist * 0.045));
    }
    if raining > 0.0 {
        // Sheets of rain, long across the wind and quick along it.
        let across = vec2<f32>(dot(lifted, WIND_DIR), dot(lifted, vec2<f32>(-WIND_DIR.y, WIND_DIR.x)));
        let sheet = wx(vec2<f32>(across.x / 46.0 - g.misc.y * 0.11, across.y / 130.0)).r;
        through *= 1.0 - raining * 0.17 * smoothstep(0.42, 0.80, sheet) * (1.0 - exp(-dist * 0.03));
    }
    return 1.0 - through;
}

// The Gut Fog's own colour, a sick pale flesh, how thick it is at the ground
// and how quickly it thins with height (tiles).
const GUT_TINT = vec3<f32>(0.70, 0.46, 0.38);
const GUT_THICK: f32 = 0.75;
const GUT_DEEP: f32 = 1.9;
// The most of what stands in it that it hides.
const GUT_MOST: f32 = 0.74;
const GUT_STEPS: i32 = 6;

// `c` seen through the Gut Fog: each bank is a low dome of fog, walked
// through in a few steps from where the ray enters it. Only what lies in or
// behind a bank pays for the steps.
fn gut_fog(c: vec3<f32>, world: vec3<f32>, dist: f32) -> vec3<f32> {
    if g.gut[0].z <= 0.0 {
        return c;
    }
    // It is seen only where the viewer sees the ground (read at the first
    // bank the ray crosses; -1 until then).
    var seen = -1.0;
    let slow = g.misc.y * 0.004;
    let glow = GUT_TINT * (g.sun_color.rgb * 0.42 + g.sky_ambient.rgb) * 1.3;
    let ray = (world - g.camera_pos.xyz) / max(dist, 1e-3);
    let across = max(dot(ray.xz, ray.xz), 1e-5);
    var out = c;
    for (var b = 0; b < 4; b++) {
        let bank = g.gut[b];
        if bank.z <= 0.0 {
            break;
        }
        // Where the ray is inside the bank's round and under its top.
        let to = bank.xy - g.camera_pos.xz;
        let mid = dot(to, ray.xz) / across;
        let off = to - ray.xz * mid;
        let reach = bank.z * 1.35;
        let half2 = (reach * reach - dot(off, off)) / across;
        if half2 <= 0.0 {
            continue;
        }
        let half = sqrt(half2);
        var near = max(mid - half, 0.0);
        let far = min(mid + half, dist);
        let top = bank.w + GUT_DEEP * 4.0;
        if ray.y < -1e-3 {
            near = max(near, (top - g.camera_pos.y) / ray.y);
        }
        if near >= far {
            continue;
        }
        if seen < 0.0 {
            seen = smoothstep(0.8, 0.98, seen_at(world.xz));
        }
        if seen <= 0.0 {
            return c;
        }
        let stride = (far - near) / f32(GUT_STEPS);
        var tau = 0.0;
        var lit = 0.0;
        for (var i = 0; i < GUT_STEPS; i++) {
            let p = g.camera_pos.xyz + ray * (near + (f32(i) + 0.5) * stride);
            let roll = smoothstep(0.38, 0.65, wx(p.xz / 52.0 + vec2<f32>(slow, -slow * 0.7)).r * 0.6
                + wx(p.xz / 19.0 + vec2<f32>(-slow * 1.9, slow) + p.y * 0.025).r * 0.4);
            let round = distance(p.xz, bank.xy) / bank.z + (0.5 - roll) * 0.45;
            let high = max(p.y - bank.w, 0.0) / (GUT_DEEP * (0.35 + 0.95 * roll));
            let here = GUT_THICK * stride * exp(-high) * (0.08 + 1.2 * roll * roll) * (1.0 - smoothstep(0.70, 1.12, round));
            lit += here * exp(-tau) * (0.45 + 0.45 * roll + 0.22 * min(high, 1.5));
            tau += here;
        }
        if tau <= 0.002 {
            continue;
        }
        out = mix(out, glow * (lit / tau), GUT_MOST * (1.0 - exp(-tau)) * seen);
    }
    return out;
}

// ---- snow

// The Highland keeps its snow a tile at a time. Toward a barer tile it thins
// away (1 to 0), or the snow line would run round squares.
fn wx_kept_edge(xz: vec2<f32>, lying: f32) -> f32 {
    if lying <= g.light_meta.y + 0.01 {
        return 1.0;
    }
    let corner = vec2<i32>(floor(xz - 0.5));
    let f = fract(xz - 0.5);
    let at = vec4<f32>(
        snow_lying(look_byte(corner)),
        snow_lying(look_byte(corner + vec2<i32>(1, 0))),
        snow_lying(look_byte(corner + vec2<i32>(0, 1))),
        snow_lying(look_byte(corner + vec2<i32>(1, 1))),
    );
    let smoothed = mix(mix(at.x, at.y, f.x), mix(at.z, at.w, f.x), f.y);
    return clamp(2.0 * min(smoothed / lying, 1.0) - 1.0, 0.0, 1.0);
}

// How much of the ground at `xz` lying snow covers: it fills the hollows
// first and leaves the windswept rises until there is a lot of it.
fn snow_blanket(xz: vec2<f32>, lying: f32) -> f32 {
    if lying <= 0.0 {
        return 0.0;
    }
    let n = wx(xz / 41.0).b * 0.6 + wx(xz / 9.3 + 0.21).b * 0.4;
    let kept = lying * wx_kept_edge(xz, lying);
    let edge = mix(0.86, 0.02, sqrt(kept));
    if REAL {
        // A little snow is a thin crust the grass stands through, ragged and
        // fading out at its rim; only a lot of it is white to a clean edge.
        let much = smoothstep(0.12, 0.7, kept);
        let ragged = n + (wx(xz / 2.7 + 0.37).b - 0.5) * 0.22 * (1.0 - much);
        return smoothstep(edge, edge + mix(0.34, 0.13, much), ragged) * mix(0.55, 1.0, much);
    }
    return smoothstep(edge, edge + 0.13, n);
}

// The height of the drifts at `xz` (tiles of a repeat), long across the wind
// and rippled by `combed` of it.
fn wx_drift(xz: vec2<f32>, combed: f32) -> f32 {
    let p = vec2<f32>(dot(xz, vec2<f32>(-WIND_DIR.y, WIND_DIR.x)), dot(xz, WIND_DIR));
    return wx(p / vec2<f32>(26.0, 19.0)).a * 0.42 * combed + wx(xz / 15.0).b * 1.1;
}

fn wx_snow(world: vec3<f32>, m: GroundMat, pixel: f32) -> GroundMat {
    var r = m;
    let xz = world.xz;
    // `ground_material` has laid the snow; what is white is what is dressed
    // here, so faction land, soft ground and the river's bed stay as it left
    // them.
    var white = smoothstep(0.22, 0.5, m.albedo.b);
    if white <= 0.0 {
        return r;
    }
    let lying = snow_lying(look_byte(vec2<i32>(xz)));
    white *= smoothstep(0.0, 0.05, lying);
    if white <= 0.0 {
        return r;
    }
    let e = max(0.35, pixel * 1.5);
    // (Ripples in fields: from one end of a hill to the other are stripes.)
    let combed = smoothstep(0.38, 0.62, wx(xz / 83.0 + 0.6).b);
    let h = wx_drift(xz, combed);
    // The wind cuts drifts in deep snow; a thin or melting patch lies flat.
    let deep = select(1.0, mix(0.15, 0.7, smoothstep(0.35, 0.9, lying)), REAL);
    let slope = vec2<f32>(wx_drift(xz + vec2<f32>(e, 0.0), combed) - h, wx_drift(xz + vec2<f32>(0.0, e), combed) - h) / e;
    r.n = normalize(m.n - vec3<f32>(slope.x, 0.0, slope.y) * (1.25 * white * deep));
    // Fresh on the crests, old and blue in the hollows.
    let fresh = smoothstep(0.55, 1.1, h);
    var c = mix(vec3<f32>(0.60, 0.68, 0.81), vec3<f32>(0.86, 0.88, 0.92), fresh);
    // Under a high sun the eye narrows: or a field of snow would be a white
    // sheet with nothing on it.
    let glare = luma(g.sun_color.rgb) * max(g.sun_dir.y, 0.0) + luma(g.sky_ambient.rgb);
    c *= clamp(1.45 / max(glare, 1e-3), 0.55, 1.0);
    // Close by, the grains catch the sun one by one.
    let close = 1.0 - smoothstep(0.012, 0.04, pixel);
    if close > 0.0 {
        let grain = floor(xz * 52.0);
        let v = normalize(g.camera_pos.xyz - world);
        let spark = hash2(grain + floor(v.xz * 24.0));
        r.glow += g.sun_color.rgb * (step(0.988, spark) * close * white * 0.45 * max(g.sun_dir.y, 0.0));
        c *= 0.95 + 0.1 * hash2(grain);
    }
    r.albedo = mix(m.albedo, c, white);
    r.rough = mix(m.rough, 0.62, step(0.5, white));
    r.grass = m.grass * (1.0 - white);
    return r;
}

// ---- rain on the ground

fn wx_wet(world: vec3<f32>, m: GroundMat, pixel: f32) -> GroundMat {
    var r = m;
    let soak = g.misc.w;
    if soak <= 0.0 {
        return r;
    }
    let xz = world.xz;
    // What lies under a river or a ford is wet already: no rain lands on it.
    let dry_bed = smoothstep(-0.02, 0.03, world.y - water_surface(xz));
    let level = smoothstep(0.90, 0.985, m.n.y) * dry_bed;
    let rain = g.camera_pos.w;
    // Standing water: in the low places of a broad lie and a fine one, so a
    // pool has a ragged shore and smaller pools about it, and more of them
    // where the ground is trodden bare.
    let bare = 1.0 - m.grass;
    var pool = 0.0;
    var damp = 0.0;
    if level > 0.0 {
        let lie = wx(xz / 47.0 + 0.13).b * 0.55 + wx(xz / 12.5).b * 0.30 + wx(xz / 3.1 + 0.4).b * 0.15;
        let brim = mix(0.31, 0.385, soak) + 0.03 * bare - 0.03 * m.grass;
        pool = (1.0 - smoothstep(brim - 0.028, brim, lie)) * level * smoothstep(0.25, 0.7, soak);
        damp = (1.0 - smoothstep(brim, brim + 0.09, lie)) * level;
    }
    // Wet earth is darker and richer: water in its pores lets less light back.
    let wet = soak * mix(0.55, 1.0, max(damp, 0.45 * bare));
    let grey = luma(r.albedo);
    r.albedo = max(mix(vec3<f32>(grey), r.albedo, 1.0 + 0.30 * wet), vec3<f32>(0.0)) * mix(1.0, 0.52, wet);
    // Earth shines when wet. Under grass the blades hide it: a meadow that
    // shone all over would read as snow against the light.
    let shine = 1.0 - 0.9 * m.grass;
    if !REAL {
        r.rough = min(r.rough, mix(PLAIN_GROUND, mix(0.52, 0.34, damp), smoothstep(0.15, 0.6, wet) * shine));
    }
    r.wet = max(r.wet * (1.0 - 0.5 * pool), damp * soak * 0.22 * shine);
    if pool > 0.0 {
        let silt = vec3<f32>(0.055, 0.044, 0.032);
        r.albedo = mix(r.albedo, mix(r.albedo * 0.55, silt, 0.5), pool);
        r.n = normalize(mix(r.n, vec3<f32>(0.0, 1.0, 0.0), pool));
        let falling = smoothstep(0.1, 0.6, rain);
        // (The governor's step "rain rings".)
        if falling > 0.0 && pixel < 0.04 && g.quality.x > 1.5 && g.fx.x < 6.5 {
            var ring = rain_rings(xz, pixel);
            if pixel * 1.7 < 0.04 {
                ring += rain_rings(xz * 1.7 + 5.0, pixel * 1.7);
            }
            r.n = normalize(r.n + vec3<f32>(ring.x, 0.0, ring.y) * (0.8 * pool * falling));
        }
        r.rough = mix(r.rough, select(0.11, PLAIN_GROUND, REAL), pool);
        r.wet = max(r.wet, pool);
        r.grass = m.grass * (1.0 - pool);
        r.ao = mix(m.ao, 1.0, pool);
        // What a pool mirrors is the sky, seen from any height: more of it
        // than water's own few parts in a hundred, or it reads as a stain.
        let v = normalize(g.camera_pos.xyz - world);
        let up = reflect(-v, r.n);
        // The realistic look keeps to water's own way: dark seen from above,
        // bright along the ground.
        let part = select(0.22, 0.03 + 0.20 * pow(1.0 - clamp(v.y, 0.0, 1.0), 3.0), REAL);
        r.glow += dulled(sky_color(vec3<f32>(up.x, abs(up.y), up.z), false)) * (part * pool * mix(1.0, 0.5, g.quality.y));
    }
    // Drops bursting on whatever they hit.
    let falling = smoothstep(0.35, 0.9, rain) * dry_bed * (1.0 - smoothstep(0.02, 0.05, pixel)) * (1.0 - g.quality.y);
    if falling > 0.0 {
        let p = xz * 3.3;
        let cell = floor(p);
        let seed = hash2(cell);
        let beat = g.misc.y * (1.6 + seed) + seed * 17.0;
        let life = fract(beat);
        if life < 0.35 {
            let turn = floor(beat);
            let at = vec2<f32>(hash2(cell + turn * 3.1), hash2(cell - turn * 1.7)) * 0.7 + 0.15;
            let far = length(fract(p) - at);
            let size = 0.05 + 0.16 * life;
            let burst = (1.0 - smoothstep(size * 0.55, size, far)) * (1.0 - smoothstep(0.0, 0.35, life));
            r.glow += (g.sky_ambient.rgb * 0.9 + g.sun_color.rgb * 0.10) * (burst * falling * 0.55);
        }
    }
    return r;
}

// The ground under the weather, then lit as it always was.
fn light_ground(world: vec3<f32>, m: GroundMat, pixel: f32) -> vec4<f32> {
    var dressed = m;
    if !m.deep {
        dressed = wx_snow(world, wx_wet(world, m, pixel), pixel);
    }
    return light_ground_painted(world, dressed, pixel);
}
