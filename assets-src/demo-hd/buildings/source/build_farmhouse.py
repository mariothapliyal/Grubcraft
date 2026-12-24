"""Weathered Japanese farmhouse (minka), about 12 x 8 m walls, hip roof of thatch with real thickness.
Y-up, metres, front (veranda) faces +Z. Usage: python build_farmhouse.py OUTDIR [lod ...]"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from glb_lib import Scene, TILE, unit, smooth_noise

WX, WZ = 6.0, 4.0           # half extents of the wall line (12 x 8 m)
PLINTH = 0.40               # stone footing height
WALL_TOP = 2.90
EAVE_BOT = 2.45             # underside of the thatch at the eaves
THICK = 0.72                # thatch thickness at the eaves
HX, HZ = 7.5, 5.3           # roof outline half extents (eaves overhang 1.2 / 1.6 m)
SLOPE = 0.80
LODS = {  # roof grid cells, detail level
    "lod0": dict(nx=144, nz=100, detail=2, seg=10),
    "lod1": dict(nx=72, nz=50, detail=1, seg=6),
    "lod2": dict(nx=28, nz=20, detail=0, seg=4),
}


def roof_z(X, Z, hx=HX, hz=HZ, zb=EAVE_BOT, thick=THICK, slope=SLOPE, ridge_r=0.35, soft=0.55, seed=1, noise=1.0, roll=0.20, gable=False):
    dl = hz - (np.sqrt(Z ** 2 + ridge_r ** 2) - ridge_r)
    de = hx - np.abs(X)
    if gable:
        de = de * 0 + 1e3
    t = -soft * np.log(np.exp(-dl / soft) + np.exp(-de / soft))
    t = np.maximum(t, 0.0)
    z = zb + thick + slope * (t - 0.42 * (1 - np.exp(-t / 1.2)))
    z = z - roll * np.clip(1 - t / 0.45, 0, 1) ** 2   # soft rolled shoulder at the eaves
    if noise:
        z = z + noise * (0.07 * smooth_noise((X, Z), 0.35, seed) + 0.03 * smooth_noise((X, Z), 1.4, seed + 5)) * np.clip(t / 0.6, 0.1, 1)
    return z, dl, de


def roof_solid(S, hx, hz, zb, thick, slope, nx, nz, seed, tile=4.0, label="thatch roof", noise=1.0, roll=0.20, mat="thatch", gable=False, slab=None, ridge_r=0.35, soft=0.55):
    xs = np.linspace(-hx, hx, nx + 1); zs = np.linspace(-hz, hz, nz + 1)
    X, Z = np.meshgrid(xs, zs)
    Y, dl, de = roof_z(X, Z, hx, hz, zb, thick, slope, seed=seed, noise=noise, roll=roll, gable=gable, ridge_r=ridge_r, soft=soft)
    # analytic-ish normals from the grid
    dYdx = np.gradient(Y, xs, axis=1); dYdz = np.gradient(Y, zs, axis=0)
    Nn = unit(np.stack([-dYdx, np.ones_like(Y), -dYdz], -1))
    k = np.sqrt(1 + slope ** 2)
    P = []; NN = []; UV = []; TT = []; F = []
    j = np.arange(nz)[:, None] * np.ones((1, nx), int); i = np.ones((nz, 1), int) * np.arange(nx)[None, :]
    corners = [(j, i), (j, i + 1), (j + 1, i + 1), (j + 1, i)]
    long_ = (dl[j, i] + dl[j + 1, i + 1]) < (de[j, i] + de[j + 1, i + 1])   # regime by cell centre
    rng = np.random.default_rng(seed)
    offL, offE = rng.random(2) * 5, rng.random(2) * 5
    cp = []; cn = []; cuv = []; ct = []
    for (jj, ii) in corners:
        x = X[jj, ii]; z = Z[jj, ii]; y = Y[jj, ii]; n = Nn[jj, ii]
        u = np.where(long_, x / tile + offL[0], z / tile + offE[0])
        v = np.where(long_, (hz - np.abs(z)) * k / tile + offL[1], (hx - np.abs(x)) * k / tile + offE[1])
        # tangent follows u; w picks handedness against the downhill direction
        ax = np.where(long_[..., None], np.array([1.0, 0, 0]), np.array([0, 0, 1.0]))
        tvec = ax - n * (ax * n).sum(-1, keepdims=True); tvec = unit(tvec)
        up_h = np.where(long_[..., None], np.stack([0 * z, 0 * z, -np.sign(z)], -1), np.stack([-np.sign(x), 0 * z, 0 * z], -1))
        w = np.where((np.cross(n, tvec) * (-up_h)).sum(-1) >= 0, 1.0, -1.0)
        cp.append(np.stack([x, y, z], -1)); cn.append(n); cuv.append(np.stack([u, v], -1)); ct.append(np.concatenate([tvec, w[..., None]], -1))
    ncell = nz * nx
    Pc = np.stack(cp, 2).reshape(ncell * 4, 3); Nc = np.stack(cn, 2).reshape(ncell * 4, 3)
    Uc = np.stack(cuv, 2).reshape(ncell * 4, 2); Tc = np.stack(ct, 2).reshape(ncell * 4, 4)
    base = (np.arange(ncell) * 4)[:, None]
    Fc = np.concatenate([base + [0, 3, 1], base + [1, 3, 2]]).reshape(-1, 3)
    P.append(Pc); NN.append(Nc); UV.append(Uc); TT.append(Tc); F.append(Fc)
    off = len(Pc)
    # ring of the outline, going round once
    ring = [(0, ii) for ii in range(nx)] + [(jj, nx) for jj in range(nz)] + [(nz, ii) for ii in range(nx, 0, -1)] + [(jj, 0) for jj in range(nz, 0, -1)]
    side = np.array([0] * nx + [1] * nz + [2] * nx + [3] * nz)
    rj = np.array([r[0] for r in ring]); ri = np.array([r[1] for r in ring])
    top = np.stack([X[rj, ri], Y[rj, ri], Z[rj, ri]], -1)
    M = len(ring)
    jit = 0.045 * smooth_noise((top[:, 0], top[:, 2]), 1.3, seed + 11)
    yb = np.clip(zb + jit, zb - 0.08, top[:, 1] - 0.35)
    bot = top.copy(); bot[:, 1] = yb
    nxt = (np.arange(M) + 1) % M
    prv = (np.arange(M) - 1) % M
    tan = top[nxt] - top[prv]
    outn = unit(np.stack([tan[:, 2], 0 * tan[:, 0], -tan[:, 0]], -1))     # smooth outward direction (corners averaged)
    seglen = np.linalg.norm(top[nxt] - top, axis=1); s0 = np.concatenate([[0], np.cumsum(seglen)[:-1]])
    # three rings: the edge of the top surface, a slightly bulged middle, and a tucked-in lower lip
    ytop = top[:, 1]
    rings = []
    spec = ((0.0, 0.0, 0.55), (slab, 0.0, -0.55)) if slab else ((0.0, 0.0, 0.55), (0.24, 0.035, 0.0), (None, -0.13, -0.7))
    for dy, push, tilt in spec:
        pts = top.copy(); pts[:, 0] += outn[:, 0] * push; pts[:, 2] += outn[:, 2] * push
        pts[:, 1] = ytop - dy if dy is not None else yb
        nrm = unit(outn + np.array([0, 1.0, 0]) * tilt)
        rings.append((pts, nrm))
    bot = rings[-1][0]
    nq = len(rings) - 1
    sp = np.zeros((M * 4 * nq, 3)); su = np.zeros((M * 4 * nq, 2)); sn = np.zeros((M * 4 * nq, 3))
    for r in range(nq):
        A, B = rings[r], rings[r + 1]
        for q, (pp, nn, uu) in enumerate([(A[0], A[1], s0), (A[0][nxt], A[1][nxt], s0 + seglen), (B[0][nxt], B[1][nxt], s0 + seglen), (B[0], B[1], s0)]):
            idx = r * M * 4 + np.arange(M) * 4 + q
            sp[idx] = pp; sn[idx] = nn; su[idx] = np.stack([uu / tile, pp[:, 1] / tile], -1)
    sbase = off + (np.arange(M * nq) * 4)[:, None]
    sF = np.concatenate([sbase + [0, 1, 3], sbase + [1, 2, 3]]).reshape(-1, 3)
    P.append(sp); NN.append(sn); UV.append(su); F.append(sF)
    off += M * 4 * nq
    TT.append(None)
    if slab:   # underside follows the top surface: a second grid facing down
        bpos = np.stack([X, Y - slab, Z], -1).reshape(-1, 3)
        bn = -Nn.reshape(-1, 3); buv = bpos[:, [0, 2]] / tile
        ii = np.arange((nz + 1) * (nx + 1)).reshape(nz + 1, nx + 1)
        q0, q1, q2, q3 = ii[:-1, :-1], ii[:-1, 1:], ii[1:, 1:], ii[1:, :-1]
        bF = np.concatenate([np.stack([q0, q1, q3], -1).reshape(-1, 3), np.stack([q1, q2, q3], -1).reshape(-1, 3)]) + off
        P.append(bpos); NN.append(bn); UV.append(buv); F.append(bF)
    else:      # underside: fan from the centre
        cen = np.array([[0, zb, 0]])
        bp = np.concatenate([cen, bot]); bn = np.tile([0, -1.0, 0], (M + 1, 1)); buv = bp[:, [0, 2]] / tile
        bF = np.stack([np.zeros(M, int), 1 + np.arange(M), 1 + nxt], 1) + off
        P.append(bp); NN.append(bn); UV.append(buv); F.append(bF)
    Pall = np.concatenate(P); Nall = np.concatenate(NN); UVall = np.concatenate(UV); Fall = np.concatenate(F)
    from glb_lib import calc_tangents
    Tall = calc_tangents(Pall, Fall, Nall, UVall)
    Tall[:len(Pc)] = Tc  # hand-made tangents for the top surface
    S.add_solid(mat, Pall, Fall, Nall, UVall, Tall, label=label)
    return Y


def build(lod):
    cfg = LODS[lod]; d = cfg["detail"]; seg = cfg["seg"]
    S = Scene("farmhouse_" + lod)
    # ---- roof ----
    Y = roof_solid(S, HX, HZ, EAVE_BOT, THICK, SLOPE, cfg["nx"], cfg["nz"], seed=3)
    peak = float(roof_z(np.array([0.0]), np.array([0.0]), noise=0)[0][0])
    rl = HX - HZ
    # ridge bundle
    taper = [0.72, 0.9, 1.0, 1.0, 1.0, 1.0, 1.0, 0.9, 0.72]
    radii = [(0.26 * s, 0.50 * s) for s in taper]
    S.tube("thatch", (-rl - 0.3, peak - 0.11, 0), (rl + 0.3, peak - 0.11, 0), radii, seg=max(8, seg * 2), up=(0, 1, 0), label="ridge", tile=1.4)
    if d >= 1:
        for sx in (-1, 1):
            for sz in (-1, 1):
                p0 = np.array([sx * rl, 0, 0]); p1 = np.array([sx * (HX - 0.4), 0, sz * (HZ - 0.4)])
                y0 = float(roof_z(np.array([p0[0]]), np.array([0.0]), noise=0)[0][0]) - 0.0
                y1 = float(roof_z(np.array([p1[0]]), np.array([p1[2]]), noise=0)[0][0])
                p0[1] = y0 + 0.02; p1[1] = y1 + 0.02
                S.tube("thatch", p0, p1, [(0.2, 0.28), (0.22, 0.3), (0.14, 0.2)], seg=seg + 2, up=(0, 1, 0), label="hip", tile=1.4)
    if d >= 2:  # ridge ties
        for x in (-1.5, -0.5, 0.5, 1.5):
            S.tube("linen", (x - 0.04, peak - 0.11, 0), (x + 0.04, peak - 0.11, 0), [(0.275, 0.515)] * 2, seg=18, up=(0, 1, 0), label="tie")
    if d >= 1:
        # smoke vent (kemuridashi) on the ridge: dark slatted box under a small thatched hip roof
        vy0 = peak - 0.55
        S.box("wood_frame", (0, vy0 + 0.6, 0), (0.6, 0.6, 0.4), grain=(1, 0, 0), label="vent")
        roof_solid(S, 1.0, 0.75, vy0 + 1.15, 0.42, 0.8, 18 if d >= 2 else 8, 14 if d >= 2 else 6, seed=9, tile=2.5, label="vent roof", noise=0.6, roll=0.08)

    # ---- stone plinth ----
    S.rbox("stone", (0, PLINTH / 2, 0), (WX + 0.22, PLINTH / 2, WZ + 0.22), r=0.04, grain=(1, 0, 0), label="plinth", tile=1.4)
    if d >= 2:
        rng = np.random.default_rng(5)
        for k in range(26):
            side = k % 4
            if side == 0: p = (rng.uniform(-WX, WX), 0, -WZ - 0.3)
            elif side == 1: p = (rng.uniform(-WX, WX), 0, WZ + 0.3)
            elif side == 2: p = (-WX - 0.3, 0, rng.uniform(-WZ, WZ))
            else: p = (WX + 0.3, 0, rng.uniform(-WZ, WZ))
            if side == 1 and abs(p[0]) < 5.8: p = (p[0], 0, WZ + 1.45)
            s = rng.uniform(0.12, 0.22)
            S.rbox("stone", (p[0], s * 0.55, p[2]), (s * 1.2, s * 0.6, s), r=0.05, seed=k, label="footstone", tile=1.0)
    # core (opaque body behind the panels)
    S.box("plaster", (0, (PLINTH + WALL_TOP) / 2, 0), (WX - 0.05, (WALL_TOP - PLINTH) / 2, WZ - 0.05), label="core")

    # ---- frame ----
    PW = 0.09  # half post section
    xs = [-6, -4, -2, 0, 2, 4, 6]; zs = [-4, -2, 0, 2, 4]
    ph = (WALL_TOP - PLINTH) / 2; pc = (WALL_TOP + PLINTH) / 2
    posts = {(x, z) for x in xs for z in (-4, 4)} | {(x, z) for x in (-6, 6) for z in zs}
    for k, (x, z) in enumerate(sorted(posts)):
        S.box("wood_frame", (x, pc, z), (PW, ph, PW), grain=(0, 1, 0), seed=k, label="post")
    sy = PLINTH + 0.08
    for z in (-4, 4):
        S.box("wood_frame", (0, sy, z), (WX + PW, 0.08, PW), grain=(1, 0, 0), seed=50 + z, label="sill")
        S.box("wood_frame", (0, WALL_TOP - 0.10, z), (WX + PW, 0.10, PW + 0.01), grain=(1, 0, 0), seed=60 + z, label="top beam")
    for x in (-6, 6):
        S.box("wood_frame", (x, sy, 0), (PW, 0.08, WZ + PW), grain=(0, 0, 1), seed=70 + x, label="sill")
        S.box("wood_frame", (x, WALL_TOP - 0.10, 0), (PW + 0.01, 0.10, WZ + PW), grain=(0, 0, 1), seed=80 + x, label="top beam")
    # walls bay by bay. wall = (axis, fixed coord, sign)
    plank_y0, plank_y1 = PLINTH + 0.16, 1.20
    rail_y = 1.26
    pl_c = (plank_y0 + plank_y1) / 2; pl_h = (plank_y1 - plank_y0) / 2
    pa_y0, pa_y1 = 1.32, WALL_TOP - 0.20
    pa_c = (pa_y0 + pa_y1) / 2; pa_h = (pa_y1 - pa_y0) / 2
    rng = np.random.default_rng(12)

    def wall(side):
        # side: 'front' z=+4, 'back' z=-4, 'left' x=-6, 'right' x=+6; returns list of (center_along, half_len), mapper
        if side in ("front", "back"):
            sg = 1 if side == "front" else -1
            cs = [-5, -3, -1, 1, 3, 5]
            def pos(c, off): return (c, 0, sg * (4.0 + off))
            def axes(): return None
            return cs, 0.91, sg, "x", pos
        sg = 1 if side == "right" else -1
        cs = [-3, -1, 1, 3]
        def pos(c, off): return (sg * (6.0 + off), 0, c)
        return cs, 0.91, sg, "z", pos

    def hx_of(axis, along, depth):  # half sizes for box: 'along' the wall, 'depth' through the wall
        return (along, 0, depth) if axis == "x" else (depth, 0, along)

    def bx(mat, axis, sg, c, off, yc, hy, along, depth, grain=None, seed=0, label="b"):
        p = list(wall_pos(axis, sg, c, off)); p[1] = yc
        h = (along, hy, depth) if axis == "x" else (depth, hy, along)
        g = grain or ((1, 0, 0) if axis == "x" else (0, 0, 1))
        S.box(mat, p, h, grain=g, seed=seed, label=label)

    def wall_pos(axis, sg, c, off):
        return (c, 0, sg * (4.0 + off)) if axis == "x" else (sg * (6.0 + off), 0, c)

    # which bay is what
    kinds = {}
    for side in ("front", "back", "left", "right"):
        cs = wall(side)[0]
        for c in cs:
            kinds[(side, c)] = "plaster"
    kinds[("front", -5)] = "window"; kinds[("front", -3)] = "shoji"; kinds[("front", -1)] = "door"; kinds[("front", 1)] = "door"
    kinds[("front", 3)] = "shoji"; kinds[("front", 5)] = "shoji"
    for c in (-3, 3): kinds[("back", c)] = "window"
    kinds[("back", 1)] = "brace"; kinds[("back", -5)] = "brace"; kinds[("back", 5)] = "brace"
    kinds[("left", 1)] = "window"; kinds[("right", -1)] = "window"; kinds[("right", 3)] = "brace"; kinds[("left", -3)] = "brace"

    for side in (("front", "back", "left", "right") if d >= 1 else ()):
        cs, half, sg, axis, pos = wall(side)
        for c in cs:
            kind = kinds[(side, c)]; sd = __import__("zlib").crc32(f"{side}{c}".encode()) % 997
            ln = 0.91
            if kind in ("plaster", "brace", "window"):
                bx("planks", axis, sg, c, 0.02, pl_c, pl_h, ln, 0.04, grain=(1, 0, 0) if axis == "x" else (0, 0, 1), seed=sd, label="planking")
                bx("wood_frame", axis, sg, c, 0.0, rail_y, 0.06, ln, 0.06, seed=sd + 1, label="rail")
            if kind in ("plaster", "brace"):
                bx("plaster", axis, sg, c, -0.07, pa_c, pa_h, ln, 0.07, seed=sd + 2, label="panel")
            if kind == "brace" and d >= 1:
                L = np.hypot(2 * ln, 2 * pa_h); th = np.arctan2(2 * pa_h, 2 * ln) * (1 if (c // 2) % 2 else -1)
                if axis == "x":
                    A = [[np.cos(th), np.sin(th), 0], [-np.sin(th), np.cos(th), 0], [0, 0, 1]]
                else:
                    A = [[0, np.sin(th), np.cos(th)], [0, np.cos(th), -np.sin(th)], [1, 0, 0]]
                A = np.array(A, float)
                A[2] = np.cross(A[0], A[1])
                p = list(wall_pos(axis, sg, c, 0.03)); p[1] = pa_c
                S.box("wood_frame", p, (L / 2 - 0.05, 0.05, 0.035), axes=A, grain=A[0], seed=sd, label="brace")
            if kind == "window":
                bx("plaster", axis, sg, c, -0.07, (pa_y0 + 1.72) / 2, (1.72 - pa_y0) / 2, ln, 0.07, seed=sd + 3, label="panel low")
                bx("plaster", axis, sg, c, -0.07, (2.36 + pa_y1) / 2, (pa_y1 - 2.36) / 2, ln, 0.07, seed=sd + 4, label="panel up")
                bx("wood_frame", axis, sg, c, -0.09, 2.04, 0.32, ln, 0.03, seed=sd + 5, label="dark opening")
                if d >= 1:
                    for yy in (1.72, 2.36):
                        bx("wood_frame", axis, sg, c, -0.02, yy, 0.035, ln, 0.05, seed=sd + 6, label="sill/lintel")
                    nb = 7 if d >= 2 else 3
                    for q in range(nb):
                        cc = c + (q - (nb - 1) / 2) * (2 * ln - 0.2) / max(nb - 1, 1)
                        bx("bamboo", axis, sg, cc, -0.03, 2.04, 0.34, 0.016, 0.016, grain=(0, 1, 0), seed=sd + q, label="bar")
            if kind == "shoji":
                bx("wood_frame", axis, sg, c, -0.04, 1.70, 0.97, ln, 0.03, seed=sd, label="shoji back")
                bx("linen", axis, sg, c, -0.005, 1.70, 0.93, ln - 0.04, 0.012, seed=sd + 1, label="shoji paper")
                if d >= 1:
                    for yy in (0.77, 1.19, 1.61, 2.03, 2.45, 2.63):
                        bx("wood_frame", axis, sg, c, 0.02, yy, 0.016, ln - 0.03, 0.022, seed=sd, label="kumiko h")
                    nv = 9 if d >= 2 else 4
                    for q in range(nv + 1):
                        cc = c - ln + 0.05 + q * (2 * ln - 0.1) / nv
                        bx("wood_frame", axis, sg, cc, 0.02, 1.70, 0.93, 0.016, 0.022, grain=(0, 1, 0), seed=sd + q, label="kumiko v")
            if kind == "door":
                bx("planks", axis, sg, c, -0.04, 1.64, 1.04, ln - 0.02, 0.04, grain=(0, 1, 0), seed=sd, label="door")
                if d >= 1:
                    for yy in (0.95, 1.65, 2.35):
                        bx("wood_frame", axis, sg, c, 0.03, yy, 0.06, ln - 0.06, 0.02, seed=sd, label="door rail")
                    bx("iron", axis, sg, c + (0.8 if c < 0 else -0.8), 0.05, 1.5, 0.14, 0.02, 0.02, grain=(0, 1, 0), seed=sd, label="handle")

    # ---- veranda (engawa) on the front ----
    S.box("planks", (0, 0.47, 4.72), (5.75, 0.23, 0.62), grain=(1, 0, 0), label="deck", tile=1.2)
    S.box("wood_frame", (0, 0.62, 5.36), (5.75, 0.10, 0.04), grain=(1, 0, 0), label="deck edge")
    xs6 = np.linspace(-5.4, 5.4, 6)
    for k, x in enumerate(xs6):
        S.rbox("stone", (x, 0.14, 5.1), (0.2, 0.15, 0.2), r=0.04, seed=k, label="pier", tile=0.8)
        S.tube("wood_frame", (x, 0.7, 5.2), (x, EAVE_BOT + 0.05, 5.2), [0.085, 0.075], seg=seg + 2, up=(1, 0, 0), grain_along=True, label="veranda post", tile=0.7)
    S.box("wood_frame", (0, EAVE_BOT - 0.12, 5.2), (5.6, 0.11, 0.1), grain=(1, 0, 0), label="veranda beam")
    S.box("stone", (0, 0.1, 5.9), (0.8, 0.1, 0.35), label="step", tile=1.0)
    if d >= 2:  # rafter tails under the eaves
        for z in (-1, 1):
            for x in np.arange(-6.8, 6.9, 0.55):
                zc = z * (4.0 + 0.55 + (0.5 if z > 0 else 0)) if False else z * 4.55
                S.box("wood_frame", (x, EAVE_BOT - 0.05, z * 4.85), (0.045, 0.045, 0.85), grain=(0, 0, 1), seed=int(x * 10), label="rafter")
        for x in (-1, 1):
            for z in np.arange(-3.5, 3.6, 0.55):
                S.box("wood_frame", (x * 6.7, EAVE_BOT - 0.05, z), (0.6, 0.045, 0.045), grain=(1, 0, 0), seed=int(z * 10), label="rafter")
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    for lod in (sys.argv[2:] or LODS):
        S = build(lod)
        size = S.write(os.path.join(out, f"farmhouse_{lod}.glb"))
        print(lod, S.report(), f"{size/1e6:.1f} MB", flush=True)
