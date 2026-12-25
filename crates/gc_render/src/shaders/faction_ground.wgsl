// The ground of each faction's land, from textures (faction_ground.rs).
//
// Each faction has three kits (FG_CLANS_YARD and so on are their layers,
// which faction_ground.rs finds by name and puts in front): the Clans
// (trodden yard, stone paving, a tilled plot), the Brood (flesh, resin,
// fringe), the Concord (ash, slabs, bones), the Choir (frost, plates,
// shards). `fg_land` lays them: by how far the ground is from the nearest
// building, by noise, and by each kit's height, so stones stand out of the
// dirt that fills their joints.
//
// Nothing here depends on the time, so the kept ground holds it all; what
// glows or pulses is `fg_glow`'s, called where the ground is lit.

// The tilled plots' side, tiles: a repeat of their texture is one plot, with
// its banks.
const FG_PLOT: f32 = 5.0;
// The flesh is drawn this much bigger than its texture's own size.
const FG_FLESH: f32 = 0.55;
// And the Choir's plates.
const FG_PLATES: f32 = 0.6;
// And the Concord's bones and slabs.
const FG_BONES: f32 = 0.65;

// A kit, or a blend of them, at a point.
struct FgKit {
    col: vec3<f32>,
    h: f32,
    tilt: vec2<f32>,
    rough: f32,
    ao: f32,
};

fn fg_read(layer: i32, p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, m: f32) -> FgKit {
    let a = ug_color(layer, p, dx, dy, m);
    let b = ug_normal(layer, p, dx, dy, m);
    // `ug_normal` reads nothing from far off, where it gives no roughness.
    return FgKit(a.rgb, a.w, b.xy, select(0.8, b.z, b.z > 0.0), b.w);
}

// `b` over `a` as far as `k` (0 to 1) says, the higher of the two first.
// `sharp`: how much their heights weigh against `k`.
fn fg_over(a: FgKit, b: FgKit, k: f32, sharp: f32) -> FgKit {
    let t = smoothstep(0.35, 0.65, k + (b.h - a.h) * sharp * min(k, 1.0 - k) * 2.0);
    return FgKit(
        mix(a.col, b.col, t),
        mix(a.h, b.h, t),
        mix(a.tilt, b.tilt, t),
        mix(a.rough, b.rough, t),
        mix(a.ao, b.ao, t),
    );
}

// How far `fg_over` has to be told to lay `b` before any height at all would
// leave some of `a` showing, and before any would let `b` show: a kit that
// cannot show is not read (and laying another over it hides it).
const FG_ALL: f32 = 0.89;
const FG_NONE: f32 = 0.11;

// `ug_blend` with a narrower band where both of the anti-tiling lookups are
// made: these kits break up over patches of their own as well.
fn fg_turn(xz: vec2<f32>) -> f32 {
    return smoothstep(0.42, 0.58, vnoise(xz * 0.09 + vec2<f32>(5.0, 17.0)));
}

// Where patches lie, 0 to 1: noise turned off the tiles' axes and roughened,
// since a narrow threshold on plain value noise cuts straight lines.
fn fg_patch(p: vec2<f32>) -> f32 {
    let q = mat2x2<f32>(0.80, 0.60, -0.60, 0.80) * p;
    return vnoise(q) * 0.62 + vnoise(q.yx * 2.6 + 17.0) * 0.26 + vnoise(q * 7.3 + 5.0) * 0.12;
}

// The spread of a land past which it hides all of the ground under it.
const FG_INSIDE: f32 = 0.88;

// Whether a faction's land hides all of the ground under it at `xz`, whatever
// its noise and its height do at the edge (`fg_land`'s cover is 1).
fn fg_covered(xz: vec2<f32>) -> bool {
    return textureSampleLevel(land_map, soft_sampler, xz / f32(textureDimensions(land_map).x), 0.0).r > FG_INSIDE;
}

// The most covered of the four tiles nearest `xz`: its cover and its kind.
fn fg_kind_at(xz: vec2<f32>) -> vec2<f32> {
    let uv = xz / f32(textureDimensions(land_map).x);
    let covers = textureGather(0, land_map, soft_sampler, uv);
    let ids = textureGather(1, land_map, soft_sampler, uv);
    var id = ids.x;
    var most = covers.x;
    if covers.y > most { most = covers.y; id = ids.y; }
    if covers.z > most { most = covers.z; id = ids.z; }
    if covers.w > most { most = covers.w; id = ids.w; }
    return vec2<f32>(most, id);
}

// The kind of land at `xz`. Where two lands meet, the border wanders off the
// tiles' edges; at the end of all land there is nothing to wander into.
fn fg_kind(xz: vec2<f32>) -> u32 {
    let off = vec2<f32>(vnoise(xz * 0.8), vnoise(xz * 0.8 + vec2<f32>(13.0, 41.0))) * 0.7
        + vec2<f32>(vnoise(xz * 2.9), vnoise(xz * 2.9 + vec2<f32>(7.0, 3.0))) * 0.3 - 0.5;
    var k = fg_kind_at(xz + off * 2.6);
    if k.x < 0.3 {
        k = fg_kind_at(xz);
    }
    return u32(round(k.y * 255.0));
}

// The Clans: a yard of trodden earth, stone paving against the walls, and
// farm plots with their banks where the land is wide enough to hold them.
fn fg_clans(xz: vec2<f32>, dist: f32, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    // Damp, dark earth and dry dust, over several tiles.
    let damp = vnoise(xz * 0.19 + vec2<f32>(11.0, 3.0)) * 0.65 + vnoise(xz * 0.7) * 0.35;
    // Paving round the walls, worn away in places.
    let pave = 1.0 - smoothstep(0.7, 2.3, dist + (fg_patch(xz * 0.6 + 21.0) - 0.42) * 3.4);
    var k: FgKit;
    if pave < FG_ALL {
        // A plot stands whole or not at all: its middle says.
        let cell = floor(xz / FG_PLOT);
        let mid = (cell + 0.5) * FG_PLOT;
        let at = textureSampleLevel(land_map, soft_sampler, mid / f32(textureDimensions(land_map).x), 0.0);
        let pick = hash2(cell + vec2<f32>(7.0, 3.0));
        var plot = 0.0;
        var ragged = 0.0;
        if at.r > 0.4 && at.b * 63.75 > 3.2 && pick > 0.12 {
            // Its edge breaks up into the paths between the plots.
            ragged = vnoise(xz * 6.0) * 0.6 + vnoise(xz * 13.0) * 0.4;
            let edge = 0.5 * FG_PLOT - max(abs(xz.x - mid.x), abs(xz.y - mid.y));
            plot = smoothstep(0.0, 0.5, edge + (ragged - 0.5) * 0.25);
        }
        if plot < FG_ALL {
            k = fg_read(FG_CLANS_YARD, xz, dx, dy, fg_turn(xz));
            k.col = k.col * mix(vec3<f32>(0.42, 0.48, 0.55), vec3<f32>(0.80, 0.96, 1.20), smoothstep(0.25, 0.75, damp));
        }
        if plot > FG_NONE {
            k = fg_over(k, fg_plot(xz, xz - mid, cell, pick, ragged, dx, dy, px), plot, 0.6);
        }
    }
    if pave > FG_NONE {
        var s = fg_read(FG_CLANS_PAVING, xz, dx, dy, 0.0);
        s.col = s.col * mix(vec3<f32>(0.85), vec3<f32>(1.35, 1.27, 1.14), damp);
        k = fg_over(k, s, pave, 1.0);
    }
    return k;
}

// The plot at `cell`, `from_mid` off its middle, and what grows on it: young
// green, ripe gold, or nothing yet. `pick` and `ragged`: the plot's own number
// and the noise that frays it.
fn fg_plot(xz: vec2<f32>, from_mid: vec2<f32>, cell: vec2<f32>, pick: f32, ragged: f32, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    var p = from_mid;
    var ex = dx;
    var ey = dy;
    let turned = hash2(cell + vec2<f32>(19.0, 5.0)) > 0.5;
    if turned {
        p = vec2<f32>(p.y, -p.x);
        ex = vec2<f32>(dx.y, -dx.x);
        ey = vec2<f32>(dy.y, -dy.x);
    }
    var f = fg_read(FG_CLANS_PLOT, p + 0.5 * FG_PLOT, ex, ey, 0.0);
    if turned {
        f.tilt = vec2<f32>(-f.tilt.y, f.tilt.x);
    }
    let row = smoothstep(0.35, 0.75, f.h + (ragged - 0.5) * 0.6 * (1.0 - smoothstep(0.05, 0.2, px)));
    let stand = smoothstep(0.28, 0.5, vnoise(xz * 0.5 + pick * 40.0) + 0.12);
    let crop = select(vec3<f32>(0.255, 0.175, 0.058), vec3<f32>(0.060, 0.098, 0.018), pick > 0.45);
    let grown = select(0.0, 0.85, pick < 0.8);
    f.col = f.col * vec3<f32>(0.86, 0.72, 0.62);
    f.col = mix(f.col, crop * (0.55 + 0.9 * ragged), row * stand * grown);
    return f;
}

// The Brood: living flesh, veined and wet, with resin poured round the hives
// and pooled in places. Its fringe creeps out over the soil in tongues.
fn fg_brood(xz: vec2<f32>, reach: f32, dist: f32, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    let grown = smoothstep(0.42, 0.80, reach);
    let old = vnoise(xz * 0.23 + vec2<f32>(5.0, 17.0)) * 0.7 + vnoise(xz * 0.9) * 0.3;
    let pour = max(
        1.0 - smoothstep(0.5, 2.6, dist + (old - 0.5) * 3.0),
        smoothstep(0.58, 0.70, fg_patch(xz * 0.31 + 40.0)) * grown,
    );
    var k: FgKit;
    if pour < FG_ALL {
        let m = fg_turn(xz);
        if grown < FG_ALL {
            k = fg_read(FG_BROOD_EDGE, xz, dx, dy, m);
        }
        if grown > FG_NONE {
            let q = FG_FLESH;
            var f = fg_read(FG_BROOD_FLESH, xz * q, dx * q, dy * q, m);
            // Old, bruised and near black in places, raw in others.
            f.col = f.col * mix(vec3<f32>(0.20, 0.22, 0.27), vec3<f32>(0.66, 0.60, 0.56), smoothstep(0.25, 0.75, old));
            f.tilt = f.tilt * 0.75;
            k = fg_over(k, f, grown, 0.8);
        }
    }
    if pour > FG_NONE {
        var r = fg_read(FG_BROOD_RESIN, xz, dx, dy, 0.0);
        r.col = r.col * vec3<f32>(0.62, 0.50, 0.42);
        r.rough = r.rough * 0.8;
        k = fg_over(k, r, pour, 1.0);
    }
    return k;
}

// The Concord: dead ash, split where it dried, with the slabs of old graves
// round the buildings and bones lying in drifts.
fn fg_concord(xz: vec2<f32>, dist: f32, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    let q = FG_BONES;
    let paved = 1.0 - smoothstep(1.6, 4.0, dist + (fg_patch(xz * 0.5 + 21.0) - 0.5) * 4.0);
    var k: FgKit;
    if paved < FG_ALL {
        let bones = smoothstep(0.48, 0.60, fg_patch(xz * 0.27 + 70.0));
        if bones < FG_ALL {
            k = fg_read(FG_CONCORD_ASH, xz, dx, dy, fg_turn(xz));
            let burnt = fg_patch(xz * 0.23 + vec2<f32>(3.0, 29.0));
            k.col = k.col * mix(vec3<f32>(0.22, 0.22, 0.25), vec3<f32>(0.82, 0.80, 0.78), smoothstep(0.25, 0.75, burnt));
        }
        if bones > FG_NONE {
            var b = fg_read(FG_CONCORD_BONES, xz * q, dx * q, dy * q, 0.0);
            // The bones are the pale of it; the ash they lie in is as dark as
            // the rest.
            b.col = b.col * mix(vec3<f32>(0.50, 0.50, 0.54), vec3<f32>(1.45, 1.38, 1.22), smoothstep(0.15, 0.27, b.col.g));
            k = fg_over(k, b, bones, 1.0);
        }
    }
    if paved > FG_NONE {
        k = fg_over(k, fg_read(FG_CONCORD_SLABS, xz * q, dx * q, dy * q, 0.0), paved, 1.0);
    }
    return k;
}

// How much of the Choir's ground is plates of crystal, 0 to 1; the rest of it
// is frost.
fn fg_plated(xz: vec2<f32>, dist: f32) -> f32 {
    return 1.0 - smoothstep(3.5, 7.5, dist + (fg_patch(xz * 0.35 + 9.0) - 0.5) * 7.0);
}

// The Choir: frost creeping out over the soil, plates of dark crystal round
// what sings, and loose shards.
fn fg_choir(xz: vec2<f32>, dist: f32, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    let plated = fg_plated(xz, dist);
    let hoar = vnoise(xz * 0.21 + vec2<f32>(31.0, 2.0)) * 0.6 + vnoise(xz * 1.1) * 0.4;
    var k: FgKit;
    if plated < FG_ALL {
        k = fg_read(FG_CHOIR_FROST, xz, dx, dy, fg_turn(xz));
        k.col = k.col * mix(vec3<f32>(0.62, 0.66, 0.80), vec3<f32>(1.55, 1.60, 1.75), smoothstep(0.3, 0.7, hoar));
    }
    if plated > FG_NONE {
        let q = FG_PLATES;
        var c = fg_read(FG_CHOIR_PLATES, xz * q, dx * q, dy * q, 0.0);
        c.col = c.col * mix(vec3<f32>(0.22, 0.24, 0.36), vec3<f32>(0.80, 0.84, 1.00), smoothstep(0.25, 0.75, hoar));
        k = fg_over(k, c, plated, 0.8);
    }
    let shards = smoothstep(0.58, 0.70, fg_patch(xz * 0.33 + 55.0));
    if shards > FG_NONE {
        var s = fg_read(FG_CHOIR_SHARDS, xz, dx, dy, 0.0);
        s.col = s.col * vec3<f32>(0.62, 0.70, 0.80);
        k = fg_over(k, s, shards, 1.0);
    }
    return k;
}

fn fg_frayed(xz: vec2<f32>, spread: f32) -> f32 {
    // Tongues and bays of a few tiles, and tufts of the ground under it left
    // standing along the edge.
    return spread + (fbm(xz * 0.3) - 0.5) * 0.5 + (fg_patch(xz * 1.7) - 0.5) * 0.3;
}

// The land at `xz`, if any: `spread`, `dist` and `px` as `faction_land` has
// them, `dx` and `dy` the ground a pixel spans (x and z).
fn fg_land(xz: vec2<f32>, spread: f32, dist: f32, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> Land {
    // The edge: `faction_land`'s, and the kit's own height, so the land
    // breaks up into the grass by its stones and clods. Well inside, where
    // neither can show (`fg_covered`), only the Brood asks for the noise.
    let inside = spread > FG_INSIDE;
    var reach = spread;
    if !inside {
        reach = fg_frayed(xz, spread);
        if reach <= 0.1 {
            return no_land();
        }
    }
    var k: FgKit;
    switch fg_kind(xz) {
        case LAND_CLANS: { k = fg_clans(xz, dist, dx, dy, px); }
        case LAND_CHOIR: { k = fg_choir(xz, dist, dx, dy); }
        case LAND_CONCORD: { k = fg_concord(xz, dist, dx, dy); }
        default: {
            if inside {
                reach = fg_frayed(xz, spread);
            }
            k = fg_brood(xz, reach, dist, dx, dy);
        }
    }
    var l = no_land();
    l.cover = smoothstep(0.2, 0.42, reach + (k.h - 0.5) * 0.2);
    l.albedo = k.col * mix(1.0, k.ao, 0.7);
    l.tilt = k.tilt * l.cover;
    l.rough = clamp(k.rough, 0.2, 1.0);
    return l;
}

// A kit's height at `p` (scaled as the kit is drawn) for the glow: a level
// lookup, with none of the anisotropic taps a colour needs. `m` as `ug_color`
// has it.
fn fg_height(layer: i32, p: vec2<f32>, px: f32, m: f32) -> f32 {
    let inv = 1.0 / gm_tile(u32(layer));
    let d = vec2<f32>(px * inv, 0.0);
    return ug_height(layer, p * vec2<f32>(1.0, -1.0) * inv, ug_lod_iso(d, d), m);
}

// The light a faction's land gives off, worked out where the ground is lit:
// a slow pulse along the Brood's veins, and the Choir's cracks, brightest
// where its rings pass. This runs every frame, kept ground or not, so it asks
// the cheapest question first: whose land (its tile's kind, without the
// wandering border), whether the pulse is there now, and only then the kit.
fn fg_glow(xz: vec2<f32>, px: f32) -> vec3<f32> {
    let tiles = f32(textureDimensions(land_map).x);
    let kind = u32(round(textureLoad(land_map, vec2<i32>(clamp(xz, vec2<f32>(0.0), vec2<f32>(tiles - 1.0))), 0).g * 255.0));
    if kind != LAND_BROOD && kind != LAND_CHOIR {
        return vec3<f32>(0.0);
    }
    let land = textureSampleLevel(land_map, soft_sampler, xz / tiles, 0.0);
    let cover = smoothstep(0.45, 0.8, land.r);
    if cover <= 0.0 {
        return vec3<f32>(0.0);
    }
    let dist = land.b * 63.75;
    if kind == LAND_CHOIR {
        let crack = 1.0 - smoothstep(0.12, 0.38, fg_height(FG_CHOIR_PLATES, xz * FG_PLATES, px * FG_PLATES, 0.0));
        if crack <= 0.0 {
            return vec3<f32>(0.0);
        }
        let ring = smoothstep(0.80, 1.0, sin(dist * 1.1 - g.misc.y * 1.6)) * (1.0 - smoothstep(0.0, 10.0, dist));
        return vec3<f32>(0.20, 0.42, 1.0) * crack * fg_plated(xz, dist) * cover * (0.75 + 1.6 * ring);
    }
    let beat = smoothstep(0.55, 1.0, 0.5 + 0.5 * sin(g.misc.y * 1.7 - dist * 0.9));
    if beat <= 0.0 {
        return vec3<f32>(0.0);
    }
    let vein = smoothstep(0.62, 0.85, fg_height(FG_BROOD_FLESH, xz * FG_FLESH, px * FG_FLESH, fg_turn(xz)));
    return vec3<f32>(0.55, 0.07, 0.05) * vein * cover * beat * 0.35;
}
