// The ground of each faction's land, from textures (faction_ground.rs).
//
// Each faction has three kits, at FG_FIRST + 3 * its place here: the Clans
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

// Whether a faction's land hides all of the ground under it at `xz`, whatever
// its noise and its height do at the edge (`fg_land`'s cover is 1).
fn fg_covered(xz: vec2<f32>) -> bool {
    return textureSampleLevel(land_map, soft_sampler, xz / f32(textureDimensions(land_map).x), 0.0).r > 0.82;
}

// The kind of land at `xz`: that of the most covered of the four nearest
// tiles, as `faction_land` has it.
fn fg_kind(xz: vec2<f32>) -> u32 {
    let uv = xz / f32(textureDimensions(land_map).x);
    let covers = textureGather(0, land_map, soft_sampler, uv);
    let ids = textureGather(1, land_map, soft_sampler, uv);
    var id = ids.x;
    var most = covers.x;
    if covers.y > most { most = covers.y; id = ids.y; }
    if covers.z > most { most = covers.z; id = ids.z; }
    if covers.w > most { id = ids.w; }
    return u32(round(id * 255.0));
}

// The Clans: a yard of trodden earth, stone paving against the walls, and
// farm plots with their banks where the land is wide enough to hold them.
fn fg_clans(xz: vec2<f32>, dist: f32, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    var k = fg_read(FG_FIRST, xz, dx, dy, ug_blend(xz));
    // Damp, dark earth and dry dust, over several tiles.
    let damp = vnoise(xz * 0.19 + vec2<f32>(11.0, 3.0)) * 0.65 + vnoise(xz * 0.7) * 0.35;
    k.col = k.col * mix(vec3<f32>(0.56, 0.50, 0.45), vec3<f32>(1.08, 1.03, 0.94), smoothstep(0.25, 0.75, damp));

    // A plot stands whole or not at all: its middle says.
    let cell = floor(xz / FG_PLOT);
    let mid = (cell + 0.5) * FG_PLOT;
    let at = textureSampleLevel(land_map, soft_sampler, mid / f32(textureDimensions(land_map).x), 0.0);
    let pick = hash2(cell + vec2<f32>(7.0, 3.0));
    if at.r > 0.6 && at.b * 63.75 > 3.6 && pick > 0.12 {
        var p = xz - mid;
        var ex = dx;
        var ey = dy;
        let turned = hash2(cell + vec2<f32>(19.0, 5.0)) > 0.5;
        if turned {
            p = vec2<f32>(p.y, -p.x);
            ex = vec2<f32>(dx.y, -dx.x);
            ey = vec2<f32>(dy.y, -dy.x);
        }
        var f = fg_read(FG_FIRST + 2, p + 0.5 * FG_PLOT, ex, ey, 0.0);
        if turned {
            f.tilt = vec2<f32>(-f.tilt.y, f.tilt.x);
        }
        // What grows on it: young green, ripe gold, or nothing yet.
        let ragged = vnoise(xz * 6.0) * 0.6 + vnoise(xz * 13.0) * 0.4;
        let row = smoothstep(0.35, 0.75, f.h + (ragged - 0.5) * 0.6 * (1.0 - smoothstep(0.05, 0.2, px)));
        let stand = smoothstep(0.28, 0.5, vnoise(xz * 0.5 + pick * 40.0) + 0.12);
        let green = vec3<f32>(0.060, 0.098, 0.018);
        let gold = vec3<f32>(0.255, 0.175, 0.058);
        let crop = select(gold, green, pick > 0.45);
        let grown = select(0.0, 0.85, pick < 0.8);
        f.col = f.col * vec3<f32>(0.86, 0.72, 0.62);
        f.col = mix(f.col, crop * (0.55 + 0.9 * ragged), row * stand * grown);
        // Its edge breaks up into the paths between the plots.
        let edge = 0.5 * FG_PLOT - max(abs(p.x), abs(p.y));
        k = fg_over(k, f, smoothstep(0.0, 0.5, edge + (ragged - 0.5) * 0.25), 0.6);
    }

    // Paving round the walls, worn away in places.
    let pave = 1.0 - smoothstep(0.7, 2.3, dist + (vnoise(xz * 0.6 + 21.0) - 0.4) * 2.2 + (vnoise(xz * 2.3) - 0.5) * 0.9);
    if pave > 0.0 {
        var s = fg_read(FG_FIRST + 1, xz, dx, dy, 0.0);
        s.col = s.col * mix(vec3<f32>(0.85), vec3<f32>(1.35, 1.27, 1.14), damp);
        k = fg_over(k, s, pave, 1.0);
    }
    return k;
}

// The Brood: living flesh, veined and wet, with resin poured round the hives
// and pooled in places. Its fringe creeps out over the soil in tongues.
fn fg_brood(xz: vec2<f32>, reach: f32, dist: f32, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    let m = ug_blend(xz);
    let old = vnoise(xz * 0.23 + vec2<f32>(5.0, 17.0)) * 0.7 + vnoise(xz * 0.9) * 0.3;
    var k: FgKit;
    // The fringe alone, the flesh alone, or both where they meet.
    let grown = smoothstep(0.42, 0.80, reach);
    if grown < 1.0 {
        k = fg_read(FG_FIRST + 5, xz, dx, dy, m);
    }
    if grown > 0.0 {
        var f = fg_read(FG_FIRST + 3, xz, dx, dy, m);
        f.col = f.col * mix(vec3<f32>(0.45, 0.36, 0.40), vec3<f32>(1.0, 0.82, 0.78), smoothstep(0.25, 0.75, old));
        f.rough = f.rough * 0.75;
        if grown < 1.0 {
            k = fg_over(k, f, grown, 0.8);
        } else {
            k = f;
        }
    }
    let pour = max(
        1.0 - smoothstep(0.5, 2.6, dist + (old - 0.5) * 3.0),
        smoothstep(0.60, 0.74, vnoise(xz * 0.31 + 40.0)) * grown,
    );
    if pour > 0.0 {
        var r = fg_read(FG_FIRST + 4, xz, dx, dy, 0.0);
        r.col = r.col * vec3<f32>(1.25, 1.05, 0.85);
        k = fg_over(k, r, pour, 1.0);
    }
    return k;
}

// The Concord: dead ash, split where it dried, with the slabs of old graves
// round the buildings and bones lying in drifts.
fn fg_concord(xz: vec2<f32>, dist: f32, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    var k = fg_read(FG_FIRST + 6, xz, dx, dy, ug_blend(xz));
    let burnt = vnoise(xz * 0.17 + vec2<f32>(3.0, 29.0)) * 0.7 + vnoise(xz * 0.8) * 0.3;
    k.col = k.col * mix(vec3<f32>(0.42, 0.42, 0.46), vec3<f32>(1.45, 1.42, 1.36), smoothstep(0.25, 0.75, burnt));
    let bones = smoothstep(0.54, 0.70, vnoise(xz * 0.27 + 70.0) + (vnoise(xz * 1.3) - 0.5) * 0.2);
    if bones > 0.0 {
        k = fg_over(k, fg_read(FG_FIRST + 8, xz, dx, dy, 0.0), bones, 1.0);
    }
    let paved = 1.0 - smoothstep(0.9, 3.0, dist + (vnoise(xz * 0.5 + 21.0) - 0.45) * 2.6);
    if paved > 0.0 {
        k = fg_over(k, fg_read(FG_FIRST + 7, xz, dx, dy, 0.0), paved, 1.0);
    }
    return k;
}

// How much of the Choir's ground is plates of crystal, 0 to 1; the rest of it
// is frost.
fn fg_plated(xz: vec2<f32>, dist: f32) -> f32 {
    return 1.0 - smoothstep(3.5, 7.5, dist + (vnoise(xz * 0.35 + 9.0) - 0.5) * 6.0);
}

// The Choir: frost creeping out over the soil, plates of dark crystal round
// what sings, and loose shards.
fn fg_choir(xz: vec2<f32>, dist: f32, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    let plated = fg_plated(xz, dist);
    let hoar = vnoise(xz * 0.21 + vec2<f32>(31.0, 2.0)) * 0.6 + vnoise(xz * 1.1) * 0.4;
    var k: FgKit;
    if plated < 1.0 {
        k = fg_read(FG_FIRST + 9, xz, dx, dy, ug_blend(xz));
        k.col = k.col * mix(vec3<f32>(0.62, 0.66, 0.80), vec3<f32>(1.55, 1.60, 1.75), smoothstep(0.3, 0.7, hoar));
    }
    if plated > 0.0 {
        var c = fg_read(FG_FIRST + 10, xz, dx, dy, 0.0);
        c.col = c.col * mix(vec3<f32>(0.62, 0.60, 0.80), vec3<f32>(1.05, 1.05, 1.20), hoar);
        if plated < 1.0 {
            k = fg_over(k, c, plated, 0.8);
        } else {
            k = c;
        }
    }
    let shards = smoothstep(0.58, 0.72, vnoise(xz * 0.33 + 55.0) + (vnoise(xz * 1.7) - 0.5) * 0.25);
    if shards > 0.0 {
        k = fg_over(k, fg_read(FG_FIRST + 11, xz, dx, dy, 0.0), shards, 1.0);
    }
    return k;
}

// The land at `xz`, if any: `spread`, `dist` and `px` as `faction_land` has
// them, `dx` and `dy` the ground a pixel spans (x and z).
fn fg_land(xz: vec2<f32>, spread: f32, dist: f32, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> Land {
    // The edge: `faction_land`'s, and the kit's own height, so the land
    // breaks up into the grass by its stones and clods.
    let reach = spread + (fbm(xz * 0.3) - 0.5) * 0.5;
    if reach <= 0.1 {
        return no_land();
    }
    var k: FgKit;
    switch fg_kind(xz) {
        case LAND_CLANS: { k = fg_clans(xz, dist, dx, dy, px); }
        case LAND_CHOIR: { k = fg_choir(xz, dist, dx, dy); }
        case LAND_CONCORD: { k = fg_concord(xz, dist, dx, dy); }
        default: { k = fg_brood(xz, reach, dist, dx, dy); }
    }
    var l = no_land();
    l.cover = smoothstep(0.2, 0.42, reach + (k.h - 0.5) * 0.2);
    l.albedo = k.col * mix(1.0, k.ao, 0.7);
    l.tilt = k.tilt * l.cover;
    l.rough = clamp(k.rough, 0.2, 1.0);
    return l;
}

// The light a faction's land gives off, worked out where the ground is lit:
// a slow pulse along the Brood's veins, and the Choir's cracks, brightest
// where its rings pass. Nothing for the others, and one texture read at most.
fn fg_glow(xz: vec2<f32>, px: f32) -> vec3<f32> {
    let land = textureSampleLevel(land_map, soft_sampler, xz / f32(textureDimensions(land_map).x), 0.0);
    let cover = smoothstep(0.45, 0.8, land.r);
    if cover <= 0.0 {
        return vec3<f32>(0.0);
    }
    let kind = fg_kind(xz);
    if kind == LAND_CLANS || kind == LAND_CONCORD {
        return vec3<f32>(0.0);
    }
    let dist = land.b * 63.75;
    let dx = vec2<f32>(px, 0.0);
    let dy = vec2<f32>(0.0, px);
    if kind == LAND_CHOIR {
        let plated = fg_plated(xz, dist);
        if plated <= 0.0 {
            return vec3<f32>(0.0);
        }
        let h = ug_color(FG_FIRST + 10, xz, dx, dy, 0.0).w;
        let crack = 1.0 - smoothstep(0.12, 0.38, h);
        let ring = smoothstep(0.80, 1.0, sin(dist * 1.1 - g.misc.y * 1.6)) * (1.0 - smoothstep(0.0, 10.0, dist));
        return vec3<f32>(0.20, 0.42, 1.0) * crack * plated * cover * (0.30 + 1.1 * ring);
    }
    let vein = smoothstep(0.62, 0.85, ug_color(FG_FIRST + 3, xz, dx, dy, ug_blend(xz)).w);
    let beat = pow(0.5 + 0.5 * sin(g.misc.y * 1.7 - dist * 0.9), 4.0);
    return vec3<f32>(0.55, 0.07, 0.05) * vein * cover * (0.05 + 0.30 * beat);
}
