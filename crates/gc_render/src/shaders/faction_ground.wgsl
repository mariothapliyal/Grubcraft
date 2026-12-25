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
// Over them go what is done there: the yard each building keeps (`fg_yard`,
// from the land grid), the paths feet have worn (the marks' wear, which each
// faction shows as its own kind of path), scorch, and the withering of land
// that was lost.
//
// Nothing here depends on the time, so the kept ground holds it all; what
// glows or pulses is `fg_glow`'s, called where the ground is lit.

// How far apart the fields' middles lie, tiles.
const FG_FIELD: f32 = 6.4;
// A repeat of their texture, tiles: furrows along x, with a bank at each end,
// which is folded away (`FG_ROWS`: where the furrows are clean).
const FG_PLOT: f32 = 5.0;
const FG_ROWS: vec2<f32> = vec2<f32>(1.0, 4.0);
// The flesh is drawn this much bigger than its texture's own size.
const FG_FLESH: f32 = 0.55;
// And the Choir's plates.
const FG_PLATES: f32 = 0.6;
// And the Concord's bones and slabs.
const FG_BONES: f32 = 0.65;

// What a yard is (`land::yard`).
const FG_YARD_STORE: u32 = 1u;
const FG_YARD_FORGE: u32 = 2u;
const FG_YARD_DRILL: u32 = 3u;
const FG_YARD_COURT: u32 = 4u;
const FG_YARD_GARDEN: u32 = 5u;
const FG_YARD_SITE: u32 = 6u;
const FG_YARD_RUIN: u32 = 7u;

// What is done on the ground at a point: its yard and how much of it, and how
// worn a path crosses it, each 0 to 1.
struct FgWork {
    yard: u32,
    much: f32,
    path: f32,
};

// How much of yard `kind` is here.
fn fg_of(w: FgWork, kind: u32) -> f32 {
    return select(0.0, w.much, w.yard == kind);
}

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
    // (Grass comes back through abandoned land.)
    return land_at(xz).r > FG_INSIDE && u32(fg_yard(xz).x) != FG_YARD_RUIN;
}

// The yard at `xz` and how much of it is there. Its edge wanders off the
// tiles' lines; where two meet, the one there is more of has the ground.
fn fg_yard(xz: vec2<f32>) -> vec2<f32> {
    let off = vec2<f32>(vnoise(xz * 1.4 + vec2<f32>(3.0, 9.0)), vnoise(xz * 1.4 + vec2<f32>(23.0, 1.0))) - 0.5;
    let uv = fold(xz + off * 1.3) / f32(textureDimensions(land_map).x);
    let much = textureGather(3, land_map, soft_sampler, uv);
    let most = max(max(much.x, much.y), max(much.z, much.w));
    if most <= 0.0 {
        return vec2<f32>(0.0);
    }
    let ids = textureGather(1, land_map, soft_sampler, uv);
    var k = ids.w;
    if much.z == most { k = ids.z; }
    if much.y == most { k = ids.y; }
    if much.x == most { k = ids.x; }
    return vec2<f32>(f32(u32(round(k * 255.0)) >> 3u), textureSampleLevel(land_map, soft_sampler, uv, 0.0).a);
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
    return u32(round(k.y * 255.0)) & 7u;
}

// Straw, chips and litter lying every way, 0 to 1, gone from afar.
fn fg_litter(xz: vec2<f32>, px: f32) -> f32 {
    let a = vnoise(vec2<f32>(xz.x * 2.2 + xz.y * 1.1, xz.y * 13.0 - xz.x * 6.0));
    let b = vnoise(vec2<f32>(xz.y * 2.4 - xz.x * 0.7, xz.x * 12.0 + xz.y * 3.5) + 31.0);
    return mix(smoothstep(0.52, 0.78, max(a, b)), 0.35, smoothstep(0.08, 0.25, px));
}

// Beds (`size` tiles each) in rows, as a garden or a graveyard is laid out:
// x how far inside a bed (0 on the way between), y the bed's own number.
fn fg_beds(xz: vec2<f32>, size: vec2<f32>) -> vec2<f32> {
    let row = floor(xz.y / size.y);
    let p = vec2<f32>(xz.x / size.x + 0.5 * hash2(vec2<f32>(row, 4.0)), xz.y / size.y);
    let f = abs(fract(p) - 0.5);
    let gap = (0.5 - f) * size + (vnoise(xz * 5.0) - 0.5) * 0.12;
    return vec2<f32>(smoothstep(0.10, 0.24, min(gap.x, gap.y)), hash2(floor(p) + vec2<f32>(3.0, 61.0)));
}

// The field at `xz`: its middle, how far the point is inside its edge in
// tiles, and its own number. The fields are no grid: each is the ground
// nearer its middle than any other's, and the middles stand unevenly.
struct FgField {
    mid: vec2<f32>,
    inside: f32,
    pick: f32,
};

fn fg_field(xz: vec2<f32>) -> FgField {
    let p = xz / FG_FIELD;
    let cell = floor(p);
    var d1 = 1e9;
    var d2 = 1e9;
    var m1 = vec2<f32>(0.0);
    var m2 = vec2<f32>(0.0);
    var c1 = vec2<f32>(0.0);
    for (var i = 0; i < 9; i++) {
        let c = cell + vec2<f32>(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let m = c + 0.5 + 0.72 * (vec2<f32>(hash2(c + vec2<f32>(7.0, 3.0)), hash2(c + vec2<f32>(41.0, 19.0))) - 0.5);
        let d = dot(p - m, p - m);
        if d < d1 {
            d2 = d1; m2 = m1;
            d1 = d; m1 = m; c1 = c;
        } else if d < d2 {
            d2 = d; m2 = m;
        }
    }
    let inside = (d2 - d1) / (2.0 * max(distance(m1, m2), 0.01)) * FG_FIELD;
    return FgField(m1 * FG_FIELD, inside, hash2(c1 + vec2<f32>(29.0, 53.0)));
}

// The Clans: a yard of trodden earth, stone paving against the walls, and
// fields with grass ways between them where the land is wide enough.
fn fg_clans(xz: vec2<f32>, dist: f32, w: FgWork, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    // Damp, dark earth and dry dust, over several tiles.
    let damp = vnoise(xz * 0.19 + vec2<f32>(11.0, 3.0)) * 0.65 + vnoise(xz * 0.7) * 0.35;
    // Paving round the walls, worn away in places, over a hall's court, and
    // stepping stones down the middle of the paths.
    let bare = max(fg_of(w, FG_YARD_DRILL), max(fg_of(w, FG_YARD_SITE), fg_of(w, FG_YARD_RUIN)));
    var pave = 1.0 - smoothstep(0.7, 2.3, dist + (fg_patch(xz * 0.6 + 21.0) - 0.42) * 3.4 + bare * 3.0);
    pave = max(pave, smoothstep(0.25, 0.7, fg_of(w, FG_YARD_COURT) + (fg_patch(xz * 0.8 + 3.0) - 0.5) * 0.5));
    pave = max(pave, 0.62 * smoothstep(0.55, 1.0, w.path) * (1.0 - bare));
    var k: FgKit;
    if pave < FG_ALL {
        var plot = 0.0;
        var field: FgField;
        let free = (1.0 - smoothstep(0.15, 0.5, w.much)) * smoothstep(2.2, 3.4, dist);
        if free > 0.0 {
            field = fg_field(xz);
            // A field is there whole or not at all: its middle says.
            let at = land_at(field.mid);
            if at.r > 0.4 && at.b * 63.75 > 2.6 && field.pick > 0.12 {
                let ragged = vnoise(xz * 3.1) - 0.5;
                plot = smoothstep(0.25, 0.75, field.inside + ragged * 0.35) * free * (1.0 - w.path);
            }
        }
        if plot < FG_ALL {
            k = fg_read(FG_CLANS_YARD, xz, dx, dy, fg_turn(xz));
            k.col = k.col * mix(vec3<f32>(0.42, 0.48, 0.55), vec3<f32>(0.80, 0.96, 1.20), smoothstep(0.25, 0.75, damp));
            k = fg_clans_yard(k, xz, w, px);
        }
        if plot > FG_NONE {
            k = fg_over(k, fg_plot(xz, field, dx, dy, px), plot, 0.6);
        }
    }
    if pave > FG_NONE {
        var s = fg_read(FG_CLANS_PAVING, xz, dx, dy, 0.0);
        s.col = s.col * mix(vec3<f32>(0.85), vec3<f32>(1.35, 1.27, 1.14), damp);
        // Soot-black before a forge. A path over it lies deep in trodden dust.
        s.col = s.col * mix(1.0, 0.35, fg_of(w, FG_YARD_FORGE));
        let dust = w.path * (0.15 + 0.8 * smoothstep(0.65, 0.35, s.h));
        s.col = mix(s.col, vec3<f32>(0.37, 0.27, 0.165) * (0.8 + 0.4 * vnoise(xz * 2.3)), dust);
        s.tilt = s.tilt * (1.0 - 0.5 * w.path);
        k = fg_over(k, s, pave, 1.0);
    }
    return k;
}

// The Clans' trodden earth `k`, worked as the yard there is.
fn fg_clans_yard(yard: FgKit, xz: vec2<f32>, w: FgWork, px: f32) -> FgKit {
    var k = yard;
    // A path is packed hard and pale, its dust ground fine.
    k.col = mix(k.col, vec3<f32>(0.37, 0.28, 0.175) * (0.8 + 0.4 * vnoise(xz * 2.3)), 0.85 * w.path);
    k.tilt = k.tilt * (1.0 - 0.6 * w.path);
    if w.much <= 0.0 {
        return k;
    }
    let m = smoothstep(0.12, 0.6, w.much + (vnoise(xz * 1.9) - 0.5) * 0.35);
    switch w.yard {
        case FG_YARD_STORE: {
            // Straw and sawdust, thick in drifts.
            let straw = fg_litter(xz, px) * smoothstep(0.25, 0.65, fg_patch(xz * 0.7 + 13.0) + 0.12);
            k.col = mix(k.col, vec3<f32>(0.27, 0.185, 0.085), 0.6 * m);
            k.col = mix(k.col, vec3<f32>(0.62, 0.45, 0.17), straw * m * 0.9);
        }
        case FG_YARD_FORGE: {
            // Cinders, with grey ash raked out over them.
            let ash = smoothstep(0.5, 0.66, fg_patch(xz * 0.8 + 47.0));
            let grit = 0.7 + 0.6 * vnoise(xz * 7.0);
            k.col = mix(k.col, mix(vec3<f32>(0.022, 0.020, 0.019), vec3<f32>(0.15, 0.14, 0.13), ash) * grit, 0.94 * m);
        }
        case FG_YARD_DRILL: {
            // Sand, raked, and scuffed where they stand.
            let q = xz.x * 0.94 + xz.y * 0.34 + 0.25 * vnoise(xz * 0.8);
            let line = sin(q * 11.0) * (1.0 - smoothstep(0.03, 0.09, px));
            let scuff = smoothstep(0.5, 0.7, fg_patch(xz * 1.3 + 5.0));
            let sand = vec3<f32>(0.44, 0.34, 0.205) * (1.0 + 0.10 * line * (1.0 - scuff) - 0.28 * scuff);
            k.col = mix(k.col, sand * (0.88 + 0.24 * vnoise(xz * 9.0)), 0.9 * m);
            k.tilt = mix(k.tilt, vec2<f32>(0.94, 0.34) * 0.16 * line * (1.0 - scuff), 0.8 * m);
        }
        case FG_YARD_GARDEN: {
            // Kitchen beds: turned black soil, green in rows.
            let bed = fg_beds(xz, vec2<f32>(2.3, 1.15));
            let leaf = smoothstep(0.42, 0.62, vnoise(xz * 6.5 + bed.y * 90.0)) * step(0.2, bed.y);
            let green = mix(vec3<f32>(0.045, 0.105, 0.018), vec3<f32>(0.115, 0.135, 0.022), fract(bed.y * 7.0));
            let soil = vec3<f32>(0.050, 0.032, 0.018) * (0.7 + 0.6 * vnoise(xz * 4.0));
            k.col = mix(k.col, mix(soil, green * (1.0 - 0.8 * fg_bare_season()), leaf), bed.x * m);
        }
        case FG_YARD_SITE: { k = fg_site(k, xz, m); }
        default: {}
    }
    return k;
}

// Ground broken for a building going up: dark, wet clods.
fn fg_site(ground: FgKit, xz: vec2<f32>, m: f32) -> FgKit {
    var k = ground;
    let clod = vec2<f32>(vnoise(xz * 3.7) - 0.5, vnoise(xz * 3.7 + vec2<f32>(6.0, 2.0)) - 0.5);
    k.col = mix(k.col, k.col * (0.35 + 0.5 * vnoise(xz * 2.9)), m);
    k.tilt = k.tilt + clod * 0.8 * m;
    return k;
}

// How far the season has emptied the beds and fields, 0 to 1: autumn half,
// under winter's snow wholly.
fn fg_bare_season() -> f32 {
    return max(0.5 * smoothstep(0.3, 0.8, g.air.w), smoothstep(0.1, 0.5, g.light_meta.y));
}

// Field `f` and what grows in it. Its furrows run along the slope, not down it,
// and on the flat as the fields round it do, or across them. Through the year:
// young green, or ripe, or nothing yet; gold in summer; stubble in autumn;
// bare earth in winter.
fn fg_plot(xz: vec2<f32>, f: FgField, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    let slope = slope_at(f.mid);
    let steep = length(slope);
    let over = hash2(floor(f.mid / 27.0) + vec2<f32>(19.0, 5.0)) * 3.14 + select(0.0, 1.571, f.pick > 0.6) + (f.pick - 0.5) * 0.5;
    var way = vec2<f32>(cos(over), sin(over));
    if steep > 0.035 {
        way = vec2<f32>(-slope.y, slope.x) / steep;
    }
    // Along the furrows and across them, bending a little as a plough does.
    let off = xz - f.mid;
    let along = dot(off, way);
    let across = dot(off, vec2<f32>(-way.y, way.x)) + 0.22 * sin(along * 0.55 + f.pick * 20.0);
    let span = FG_ROWS.y - FG_ROWS.x;
    let t = fract(along / (2.0 * span)) * 2.0;
    let back = t > 1.0;
    let flip = select(1.0, -1.0, back);
    let p = vec2<f32>(FG_ROWS.x + span * select(t, 2.0 - t, back), across + f.pick * FG_PLOT);
    let ex = vec2<f32>(dot(dx, way) * flip, dot(dx, vec2<f32>(-way.y, way.x)));
    let ey = vec2<f32>(dot(dy, way) * flip, dot(dy, vec2<f32>(-way.y, way.x)));
    var k = fg_read(FG_CLANS_PLOT, p, ex, ey, 0.0);
    k.tilt = way * (k.tilt.x * flip) + vec2<f32>(-way.y, way.x) * k.tilt.y;

    let fine = vnoise(xz * 6.0) * 0.6 + vnoise(xz * 13.0) * 0.4;
    let row = smoothstep(0.35, 0.75, k.h + (fine - 0.5) * 0.6 * (1.0 - smoothstep(0.05, 0.2, px)));
    let stand = smoothstep(0.28, 0.5, vnoise(xz * 0.5 + f.pick * 40.0) + 0.12);
    let summer = smoothstep(0.35, 0.8, g.haze.w) * (1.0 - g.air.w);
    let autumn = smoothstep(0.3, 0.8, g.air.w);
    let kind = fract(f.pick * 7.31);
    let green = mix(vec3<f32>(0.055, 0.105, 0.016), vec3<f32>(0.095, 0.120, 0.022), fract(f.pick * 13.7));
    let gold = mix(vec3<f32>(0.330, 0.215, 0.060), vec3<f32>(0.255, 0.175, 0.058), fract(f.pick * 5.3));
    let ripe = select(0.0, 1.0, kind > 0.62);
    var crop = mix(green, gold, max(ripe, summer * step(0.2, kind)));
    var grown = select(0.0, 0.88, kind > 0.22 || summer > 0.5);
    // Stubble: straw left standing in the rows, thin.
    crop = mix(crop, vec3<f32>(0.300, 0.215, 0.105) * (0.6 + 0.8 * fine), autumn);
    grown = mix(grown, 0.45, autumn) * (1.0 - smoothstep(0.1, 0.5, g.light_meta.y));
    k.col = k.col * vec3<f32>(0.86, 0.72, 0.62);
    // Ripe corn closes over its rows.
    let closed = mix(row, 1.0, 0.45 * max(ripe, summer) * (1.0 - autumn));
    k.col = mix(k.col, crop * (0.55 + 0.9 * fine), closed * stand * grown);
    return k;
}

// The Brood: living flesh, veined and wet, with resin poured round the hives
// and pooled in places. Its fringe creeps out over the soil in tongues.
fn fg_brood(xz: vec2<f32>, reach: f32, dist: f32, w: FgWork, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    let grown = smoothstep(0.42, 0.80, reach) * (1.0 - 0.75 * fg_of(w, FG_YARD_GARDEN));
    let old = vnoise(xz * 0.23 + vec2<f32>(5.0, 17.0)) * 0.7 + vnoise(xz * 0.9) * 0.3;
    var pour = max(
        1.0 - smoothstep(0.5, 2.6, dist + (old - 0.5) * 3.0 + 2.0 * fg_of(w, FG_YARD_DRILL)),
        smoothstep(0.58, 0.70, fg_patch(xz * 0.31 + 40.0)) * grown,
    );
    // Its feet wear the skin to a trail of hardened resin; a digesting pit
    // and a hive stand in it.
    let pits = max(fg_of(w, FG_YARD_STORE), max(fg_of(w, FG_YARD_COURT), fg_of(w, FG_YARD_FORGE)));
    pour = max(pour, smoothstep(0.35, 0.8, pits + (fg_patch(xz * 0.9 + 8.0) - 0.5) * 0.7));
    pour = max(pour, 0.95 * w.path);
    var k: FgKit;
    if pour < FG_ALL {
        let m = fg_turn(xz);
        if grown < FG_ALL {
            k = fg_read(FG_BROOD_EDGE, xz, dx, dy, m);
            // A fungus garden, dotted with pale caps.
            let caps = smoothstep(0.66, 0.78, vnoise(xz * 5.3 + 77.0)) * (1.0 - smoothstep(0.1, 0.3, px));
            k.col = mix(k.col, vec3<f32>(0.42, 0.40, 0.17), caps * fg_of(w, FG_YARD_GARDEN));
        }
        if grown > FG_NONE {
            let q = FG_FLESH;
            var f = fg_read(FG_BROOD_FLESH, xz * q, dx * q, dy * q, m);
            // Old, bruised and near black in places, raw in others: rawest
            // where the brood is hatched and drilled.
            f.col = f.col * mix(vec3<f32>(0.20, 0.22, 0.27), vec3<f32>(0.66, 0.60, 0.56), smoothstep(0.25, 0.75, old));
            let raw = smoothstep(0.15, 0.7, fg_of(w, FG_YARD_DRILL));
            f.col = mix(f.col, vec3<f32>(0.21, 0.050, 0.040) * (0.5 + 1.0 * f.h), 0.75 * raw);
            f.rough = mix(f.rough, 0.35, raw);
            f.tilt = f.tilt * 0.75;
            k = fg_over(k, f, grown, 0.8);
        }
    }
    if pour > FG_NONE {
        var r = fg_read(FG_BROOD_RESIN, xz, dx, dy, 0.0);
        r.col = r.col * vec3<f32>(0.62, 0.50, 0.42);
        r.rough = r.rough * 0.8;
        // Trodden smooth and amber; bubbling amber in the pits.
        let boil = smoothstep(0.50, 0.68, fg_patch(xz * 1.5 + 19.0)) * fg_of(w, FG_YARD_STORE);
        r.col = mix(r.col, vec3<f32>(0.150, 0.072, 0.026) * (0.6 + 0.8 * r.h), 0.75 * w.path);
        r.col = mix(r.col, vec3<f32>(0.36, 0.170, 0.030), 0.85 * boil);
        r.col = r.col * mix(1.0, 0.4, fg_of(w, FG_YARD_FORGE));
        r.tilt = r.tilt * (1.0 - 0.5 * w.path);
        r.rough = mix(r.rough, 0.24, max(0.6 * w.path, boil));
        k = fg_over(k, r, pour, 1.0);
    }
    return k;
}

// The Concord: dead ash, split where it dried, with the slabs of old graves
// round the buildings and bones lying in drifts.
fn fg_concord(xz: vec2<f32>, dist: f32, w: FgWork, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> FgKit {
    let q = FG_BONES;
    let graves = fg_of(w, FG_YARD_GARDEN);
    let swept = max(fg_of(w, FG_YARD_DRILL), max(fg_of(w, FG_YARD_STORE), graves));
    var paved = 1.0 - smoothstep(1.6, 4.0, dist + (fg_patch(xz * 0.5 + 21.0) - 0.5) * 4.0 + 3.0 * swept);
    paved = max(paved, smoothstep(0.25, 0.7, fg_of(w, FG_YARD_COURT) + (fg_patch(xz * 0.8 + 3.0) - 0.5) * 0.5));
    var k: FgKit;
    if paved < FG_ALL {
        // Bones in drifts, heaped where they are sorted, trodden to a pale
        // gravel along the paths.
        var bones = smoothstep(0.48, 0.60, fg_patch(xz * 0.27 + 70.0)) * (1.0 - max(graves, fg_of(w, FG_YARD_DRILL)));
        bones = max(bones, smoothstep(0.2, 0.6, fg_of(w, FG_YARD_STORE) + (fg_patch(xz * 1.1 + 6.0) - 0.5) * 0.6));
        bones = max(bones, 0.6 * w.path);
        if bones < FG_ALL {
            k = fg_read(FG_CONCORD_ASH, xz, dx, dy, fg_turn(xz));
            let burnt = fg_patch(xz * 0.23 + vec2<f32>(3.0, 29.0));
            k.col = k.col * mix(vec3<f32>(0.22, 0.22, 0.25), vec3<f32>(0.82, 0.80, 0.78), smoothstep(0.25, 0.75, burnt));
            // Embalming fires' soot, and pale ash raked for drill.
            k.col = k.col * mix(1.0, 0.25, smoothstep(0.15, 0.6, fg_of(w, FG_YARD_FORGE)));
            let line = sin((xz.x * 0.34 + xz.y * 0.94) * 9.0) * (1.0 - smoothstep(0.03, 0.09, px));
            k.col = mix(k.col, vec3<f32>(0.30, 0.285, 0.255) * (0.85 + 0.12 * line + 0.2 * vnoise(xz * 5.0)), 0.85 * smoothstep(0.15, 0.6, fg_of(w, FG_YARD_DRILL)));
            let site = smoothstep(0.12, 0.6, fg_of(w, FG_YARD_SITE));
            if site > 0.0 {
                k = fg_site(k, xz, site);
            }
            if graves > 0.0 {
                // Graves in rows, turned earth heaped on each.
                let bed = fg_beds(xz, vec2<f32>(1.25, 2.3));
                let heap = bed.x * step(0.15, bed.y) * smoothstep(0.15, 0.5, graves);
                k.col = mix(k.col, vec3<f32>(0.046, 0.036, 0.031) * (0.6 + 0.9 * vnoise(xz * 4.4)), 0.9 * heap);
                k.h = k.h + 0.3 * heap;
            }
        }
        if bones > FG_NONE {
            var b = fg_read(FG_CONCORD_BONES, xz * q, dx * q, dy * q, 0.0);
            // The bones are the pale of it; the ash they lie in is as dark as
            // the rest.
            b.col = b.col * mix(vec3<f32>(0.50, 0.50, 0.54), vec3<f32>(1.45, 1.38, 1.22), smoothstep(0.15, 0.27, b.col.g));
            b.col = mix(b.col, vec3<f32>(0.33, 0.305, 0.25) * (0.7 + 0.6 * vnoise(xz * 8.0)), 0.7 * w.path);
            b.tilt = b.tilt * (1.0 - 0.5 * w.path);
            k = fg_over(k, b, bones, 1.0);
        }
    }
    if paved > FG_NONE {
        var s = fg_read(FG_CONCORD_SLABS, xz * q, dx * q, dy * q, 0.0);
        s.col = s.col * mix(1.0, 1.7, 0.7 * w.path);
        k = fg_over(k, s, paved, 1.0);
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
fn fg_choir(xz: vec2<f32>, dist: f32, w: FgWork, dx: vec2<f32>, dy: vec2<f32>) -> FgKit {
    // A path is plate, polished; so is a drill yard. A garden is hoar.
    let hard = max(fg_of(w, FG_YARD_COURT), max(fg_of(w, FG_YARD_DRILL), fg_of(w, FG_YARD_FORGE)));
    let garden = fg_of(w, FG_YARD_GARDEN);
    var plated = fg_plated(xz, dist + 6.0 * garden);
    plated = max(plated, max(smoothstep(0.2, 0.7, hard), 0.92 * w.path));
    let hoar = max(vnoise(xz * 0.21 + vec2<f32>(31.0, 2.0)) * 0.6 + vnoise(xz * 1.1) * 0.4, 0.8 * garden);
    var k: FgKit;
    if plated < FG_ALL {
        k = fg_read(FG_CHOIR_FROST, xz, dx, dy, fg_turn(xz));
        k.col = k.col * mix(vec3<f32>(0.62, 0.66, 0.80), vec3<f32>(1.55, 1.60, 1.75), smoothstep(0.3, 0.7, hoar));
    }
    if plated > FG_NONE {
        let q = FG_PLATES;
        var c = fg_read(FG_CHOIR_PLATES, xz * q, dx * q, dy * q, 0.0);
        c.col = c.col * mix(vec3<f32>(0.22, 0.24, 0.36), vec3<f32>(0.80, 0.84, 1.00), smoothstep(0.25, 0.75, hoar));
        let worn = max(w.path, 0.8 * fg_of(w, FG_YARD_DRILL));
        c.col = mix(c.col, vec3<f32>(0.24, 0.27, 0.40) * (0.45 + 0.8 * c.h), 0.75 * worn);
        c.rough = mix(c.rough, 0.22, worn);
        c.col = c.col * mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.30, 0.62), fg_of(w, FG_YARD_FORGE));
        k = fg_over(k, c, plated, 0.8);
    }
    let strewn = fg_of(w, FG_YARD_STORE) + 0.7 * garden;
    let shards = smoothstep(0.58, 0.70, fg_patch(xz * 0.33 + 55.0) + 0.22 * smoothstep(0.1, 0.6, strewn)) * (1.0 - max(w.path, fg_of(w, FG_YARD_DRILL)));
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

// The land at `xz`, if any: `land` is the land grid's there and `scar` the
// marks', `px` as `faction_land` has it, `dx` and `dy` the ground a pixel
// spans (x and z).
fn fg_land(xz: vec2<f32>, land: vec4<f32>, scar: vec4<f32>, dx: vec2<f32>, dy: vec2<f32>, px: f32) -> Land {
    let spread = land.r;
    let dist = land.b * 63.75;
    let yard = fg_yard(xz);
    let rough = fg_patch(xz * 1.3 + 61.0) - 0.5;
    var w = FgWork(u32(yard.x), yard.y, smoothstep(0.16, 0.5, scar.b + rough * 0.25));
    let ruin = smoothstep(0.1, 0.7, fg_of(w, FG_YARD_RUIN));
    // The edge: `faction_land`'s, and the kit's own height, so the land
    // breaks up into the grass by its stones and clods. Well inside, where
    // neither can show (`fg_covered`), only the Brood asks for the noise.
    let inside = spread > FG_INSIDE && ruin <= 0.0;
    var reach = spread;
    if !inside {
        reach = fg_frayed(xz, spread);
        // Grass comes back through abandoned land in tufts, then patches.
        reach = reach - ruin * smoothstep(0.44, 0.62, fg_patch(xz * 0.9 + 77.0)) * 0.9;
        if reach <= 0.1 {
            return no_land();
        }
    }
    let whose = fg_kind(xz);
    var k: FgKit;
    switch whose {
        case LAND_CLANS: { k = fg_clans(xz, dist, w, dx, dy, px); }
        case LAND_CHOIR: { k = fg_choir(xz, dist, w, dx, dy); }
        case LAND_CONCORD: { k = fg_concord(xz, dist, w, dx, dy, px); }
        default: {
            if inside {
                reach = fg_frayed(xz, spread);
            }
            k = fg_brood(xz, reach, dist, w, dx, dy, px);
        }
    }
    if ruin > 0.0 {
        // Dead: the colour gone out of it, dry.
        let grey = vec3<f32>(luma(k.col)) * vec3<f32>(0.78, 0.70, 0.60);
        k.col = mix(k.col, grey * (0.65 + 0.7 * vnoise(xz * 1.7)), 0.85 * ruin);
        k.rough = mix(k.rough, 0.95, ruin);
    }
    let burnt = smoothstep(0.2, 0.55, scar.g + rough * 0.6) * smoothstep(0.0, 0.1, scar.g);
    if burnt > 0.0 {
        // Char, with drifts of grey ash over it.
        let ash = smoothstep(0.48, 0.66, fg_patch(xz * 0.7 + 21.0));
        let black = mix(vec3<f32>(0.011, 0.010, 0.009), vec3<f32>(0.090, 0.080, 0.068), ash);
        k.col = mix(k.col, black * (0.6 + 0.8 * vnoise(xz * 3.1)), 0.94 * burnt);
        k.rough = mix(k.rough, 0.95, burnt);
    }
    // Snow on men's land lies in its hollows and furrows, swept from the walls
    // and trodden off the paths, and is thinner than on the grass, so the
    // land still shows. It melts on the Brood's flesh, and the Choir's crystal
    // sheds it.
    let lying = snow_lying(look_on(xz));
    if lying > 0.0 && (whose == LAND_CLANS || whose == LAND_CONCORD) {
        let drift = snow_blanket(xz, min(lying * 1.15, 1.0)) * smoothstep(0.75, 0.40, k.h + 0.4 * (vnoise(xz * 2.1) - 0.5))
            * smoothstep(0.6, 2.4, dist) * (1.0 - w.path) * (1.0 - 0.7 * burnt);
        k.col = mix(k.col, SNOW_ALBEDO, 0.8 * drift);
        k.rough = mix(k.rough, 1.0, drift);
        k.tilt = k.tilt * (1.0 - 0.5 * drift);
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
    let id = u32(round(textureLoad(land_map, fold_tile(vec2<i32>(floor(xz)), vec2<i32>(i32(tiles))), 0).g * 255.0));
    // (Abandoned land, a yard over the kind, gives no light.)
    let kind = select(id & 7u, 0u, id >> 3u == FG_YARD_RUIN);
    if kind != LAND_BROOD && kind != LAND_CHOIR {
        return vec3<f32>(0.0);
    }
    let land = land_at(xz);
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
