// A bridge's piece bent along its bridge (bridge_bend.rs): a tile of deck, a
// length of rail or a pier, modelled straight, laid along a stretch of the
// bridge's curve and arch. Joined to the world shader, `cs_skin` calls it for
// every vertex of a model whose instance carries a `Bend`.

struct BridgeBend {
    // Sideways place of the piece on its bridge, and the stretch's length.
    aside: f32,
    long: f32,
    // The deck's height over the piece's feet at the stretch's two ends.
    high: vec2<f32>,
    // How much wider the piece is than its model, and how much further what
    // is below the deck reaches down.
    wide: f32,
    deep: f32,
    // Which way the stretch turns (sideways over along) and how it climbs, at
    // its two ends.
    turn: vec2<f32>,
    climb: vec2<f32>,
};

// Whether the instance at word `i` is bent.
fn bridge_bent(i: u32) -> bool {
    return ((instances[i + 10u] >> 25u) & 1u) != 0u;
}

fn bend_pair(word: u32) -> vec2<f32> {
    return vec2<f32>(f32(bitcast<i32>(word << 16u) >> 16u), f32(bitcast<i32>(word) >> 16u)) / 2048.0;
}

fn bend_small(word: u32) -> vec2<f32> {
    return vec2<f32>(f32(bitcast<i32>(word << 20u) >> 20u), f32(bitcast<i32>(word << 8u) >> 20u)) / 1024.0;
}

fn bridge_bend_of(i: u32) -> BridgeBend {
    var b: BridgeBend;
    let place = bend_pair(instances[i + 9u]);
    b.aside = place.x;
    b.long = place.y;
    b.high = bend_pair(instances[i + 11u]);
    let size = bend_pair(instances[i + 13u]);
    b.wide = size.x;
    b.deep = size.y;
    b.turn = bend_small(instances[i + 10u]);
    b.climb = bend_small(instances[i + 12u]);
    return b;
}

// The stretch's direction (sideways and up over along) at share `t` of it.
fn bend_way(b: BridgeBend, t: f32) -> vec2<f32> {
    let start = 1.0 - 4.0 * t + 3.0 * t * t;
    let finish = 3.0 * t * t - 2.0 * t;
    let rise = 6.0 * t * (1.0 - t);
    return vec2<f32>(
        b.turn.x * start + b.turn.y * finish,
        (b.high.y - b.high.x) / b.long * rise + b.climb.x * start + b.climb.y * finish,
    );
}

// Point `p` of the straight model, bent: still in the piece's own space.
fn bridge_bend_point(b: BridgeBend, p: vec3<f32>) -> vec3<f32> {
    let t = p.z + 0.5;
    // Past the stretch's ends (a post at a joint) it runs straight on.
    let k = clamp(t, 0.0, 1.0);
    let v = 1.0 - k;
    let start = k * v * v;
    let finish = -k * k * v;
    let way = bend_way(b, k);
    let on = (t - k) * b.long;
    let mid = b.long * (b.turn.x * start + b.turn.y * finish) + on * way.x;
    let high = b.high.x * v * v * (1.0 + 2.0 * k) + b.high.y * k * k * (3.0 - 2.0 * k)
        + b.long * (b.climb.x * start + b.climb.y * finish) + on * way.y;
    let side = normalize(vec2<f32>(1.0, -way.x)) * (b.aside + p.x * b.wide);
    return vec3<f32>(
        mid + side.x,
        high + select(p.y, p.y * b.deep, p.y < 0.0),
        (t - 0.5) * b.long + side.y,
    );
}

// Turned as the stretch turns there, in the plane of the map.
fn bend_turned(way: vec2<f32>, d: vec3<f32>) -> vec3<f32> {
    let on = normalize(vec2<f32>(way.x, 1.0));
    return vec3<f32>(d.x * on.y + d.z * on.x, d.y, d.z * on.y - d.x * on.x);
}

fn bridge_bend_normal(b: BridgeBend, p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let way = bend_way(b, clamp(p.z + 0.5, 0.0, 1.0));
    return bend_turned(way, vec3<f32>(n.x, n.y, n.z - way.y * n.y));
}

fn bridge_bend_tangent(b: BridgeBend, p: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    let way = bend_way(b, clamp(p.z + 0.5, 0.0, 1.0));
    return bend_turned(way, vec3<f32>(d.x, d.y + way.y * d.z, d.z));
}

// `cs_skin`'s work for vertex `n` of a bent piece, the instance at word `i`.
fn skin_bridge(n: u32, i: u32, sv: SetVertex, posed: vec3<f32>, m: mat3x4<f32>) {
    let b = bridge_bend_of(i);
    let pos = vec2<f32>(bitcast<f32>(instances[i]), bitcast<f32>(instances[i + 1u]));
    let facing = vec2<f32>(bitcast<f32>(instances[i + 2u]), bitcast<f32>(instances[i + 3u]));
    let lift = bitcast<f32>(instances[i + 7u]);
    // (Tipped only when it is coming down.)
    let tip = instance_tip(instances[i + 5u]);
    // The piece stands at its own place, and is bent about the middle line's.
    let mid = pos - vec2<f32>(facing.y, -facing.x) * b.aside;
    let world = placed(bridge_bend_point(b, posed), mid, facing, tip, ground_at(pos) + lift, 1.0);
    let bend_normal = bridge_bend_normal(b, posed, still_dir(m, sv.normal));
    let normal = normalize(turned_dir(bend_normal, facing, tip) + vec3<f32>(0.0, 1e-4, 0.0));
    let bend_tangent = bridge_bend_tangent(b, posed, still_dir(m, sv.tangent));
    let along = turned_dir(bend_tangent, facing, tip);
    let tangent = along / max(length(along), 1e-6);

    out_pos[n * 3u] = world.x;
    out_pos[n * 3u + 1u] = world.y;
    out_pos[n * 3u + 2u] = world.z;
    out_shade[n * 3u] = pack2x16snorm(normal.xy);
    out_shade[n * 3u + 1u] = pack2x16snorm(vec2<f32>(normal.z, tangent.x));
    out_shade[n * 3u + 2u] = pack2x16snorm(tangent.yz);
}
