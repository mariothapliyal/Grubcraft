"""Burnt-out version of the weathered farmhouse (same 12 x 8 m footprint, front/veranda faces +Z): roof mostly gone with a few
thatch remnants and charred rafters, snapped posts, soot-blackened plaster, exposed lath, fallen beams and ash inside.
Y-up metres, closed solids, one detail level (film). Usage: python build_burnt_farmhouse.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, TILE, unit, smooth_noise

WX, WZ = 6.0, 4.0
PLINTH = 0.40
WALL_TOP = 2.90
EAVE_BOT = 2.45
THICK = 0.72
HX, HZ = 7.5, 5.3
SLOPE = 0.80
PW = 0.09
RNG = np.random.default_rng(2024)


def roof_z(X, Z, hx=HX, hz=HZ, zb=EAVE_BOT, thick=THICK, slope=SLOPE, ridge_r=0.35, soft=0.55):
    dl = hz - (np.sqrt(Z ** 2 + ridge_r ** 2) - ridge_r)
    de = hx - np.abs(X)
    t = np.maximum(-soft * np.log(np.exp(-dl / soft) + np.exp(-de / soft)), 0.0)
    return zb + thick + slope * (t - 0.42 * (1 - np.exp(-t / 1.2)))


def rod(S, p0, p1, hw, hh=None, mat="char", seed=0, label="beam", ash=None, ember=False):
    """Square-section beam between two points (half sections hw, hh). ash: lay grey ash on an upward face (default: on
    near-horizontal beams, by chance). ember: the last 0.6 m is cut from the glowing-crack material."""
    p0 = np.asarray(p0, float); p1 = np.asarray(p1, float)
    L = np.linalg.norm(p1 - p0)
    if L < 1e-3:
        return
    a = (p1 - p0) / L
    hh = hh or hw
    up = np.array([0, 1.0, 0]) if abs(a[1]) < 0.95 else np.array([1.0, 0, 0])
    u = np.cross(a, up); u /= np.linalg.norm(u); v = np.cross(a, u)
    A = np.array([a, u, v])
    if ember and L > 1.2:
        pm = p1 - a * 0.6
        S.box(mat, (p0 + pm) / 2, ((L - 0.6) / 2, hw, hh), axes=A, grain=a, seed=seed, label=label)
        S.box("char_ember", (pm + p1) / 2, (0.3, hw * 1.01, hh * 1.01), axes=A, grain=a, seed=seed + 1, label=label + " end")
    else:
        S.box(mat, (p0 + p1) / 2, (L / 2, hw, hh), axes=A, grain=a, seed=seed, label=label)
    rs = np.random.default_rng(abs(int(seed)) + 500)
    if ash is None:
        ash = abs(a[1]) < 0.3 and rs.random() < 0.7
    if ash:
        n_up = -v if v[1] < 0 else v           # the face pointing up
        c = (p0 + p1) / 2 + n_up * (hh + 0.006)
        S.box("ash", c, (L * rs.uniform(0.25, 0.45), hw * 0.8, 0.007), axes=np.array([a, u, n_up if np.cross(a, u) @ n_up > 0 else -n_up]), grain=a, seed=seed + 2, label="ash layer")


def splinters(S, p, axis, r, n=5, seed=0):
    rg = np.random.default_rng(abs(int(seed)))
    axis = unit(np.asarray(axis, float))
    up = np.array([0, 1.0, 0]) if abs(axis[1]) < 0.9 else np.array([1.0, 0, 0])
    u = unit(np.cross(axis, up)); v = np.cross(axis, u)
    for i in range(n):
        a = 2 * np.pi * i / n + rg.uniform(-.3, .3)
        d = np.cos(a) * u + np.sin(a) * v
        base = np.asarray(p, float) + d * r * 0.5
        S.tube("char", base - axis * 0.02, base + axis * rg.uniform(0.06, 0.28) + d * rg.uniform(0.0, 0.04),
               (r * 0.42, r * 0.05), seg=5, label="splinter")


def ragged_top(U, T, seed, depth=0.8, cracks=2):
    """Irregular crumbling top edge: jagged noise, a diagonal break and a few narrow cracks that run down."""
    r = np.random.default_rng(abs(int(seed)))
    top = T - depth * np.abs(smooth_noise((U * 2.0, U * 0 + seed), 0.4, seed)) * 1.3
    top = top - 0.05 * np.abs(smooth_noise((U * 2.0, U * 0 + seed + 3), 2.5, seed + 3))
    top = top + r.uniform(-0.5, 0.5) * (U - 0.5)
    for _ in range(cracks):
        uk = r.uniform(0.1, 0.9); top = top - r.uniform(0.25, 0.7) * np.exp(-((U - uk) / 0.018) ** 2)
    return top


def build():
    S = Scene("burnt_farmhouse")
    rg = np.random.default_rng(7)

    # ---- stone plinth and footstones ----
    S.rbox("stone", (0, PLINTH / 2, 0), (WX + 0.22, PLINTH / 2, WZ + 0.22), r=0.04, grain=(1, 0, 0), label="plinth", tile=1.4)
    for k in range(26):
        side = k % 4
        if side == 0: p = (rg.uniform(-WX, WX), 0, -WZ - 0.3)
        elif side == 1: p = (rg.uniform(-WX, WX), 0, WZ + 0.3)
        elif side == 2: p = (-WX - 0.3, 0, rg.uniform(-WZ, WZ))
        else: p = (WX + 0.3, 0, rg.uniform(-WZ, WZ))
        if side == 1 and abs(p[0]) < 5.8: p = (p[0], 0, WZ + 1.45)
        s_ = rg.uniform(0.12, 0.22)
        S.rbox("stone", (p[0], s_ * 0.55, p[2]), (s_ * 1.2, s_ * 0.6, s_), r=0.05, seed=k, label="footstone", tile=1.0)

    # ---- ash floor inside the walls, with glowing heaps ----
    def floor(U, V):
        x = -WX + 0.2 + U * (2 * WX - 0.4); z = -WZ + 0.2 + V * (2 * WZ - 0.4)
        y = PLINTH + 0.03 + 0.07 * smooth_noise((x, z), 0.5, 3) + 0.05 * smooth_noise((x, z), 1.7, 4)
        return np.stack([x, y, z], -1)
    S.sheet("ash", floor, 60, 40, 0.06, label="ash floor")
    for k in range(9):
        s_ = rg.uniform(0.35, 0.9)
        S.rbox("ash_ember" if k < 4 else "ash", (rg.uniform(-5, 5), PLINTH + 0.12, rg.uniform(-3, 3)), (s_, 0.11, s_ * 0.7), r=0.07,
               axes=[[np.cos(k), 0, np.sin(k)], [0, 1, 0], [-np.sin(k), 0, np.cos(k)]], seed=k, label="ash heap")

    # ---- frame: posts standing or snapped; the foot of each post is only scorched brown timber ----
    xs = [-6, -4, -2, 0, 2, 4, 6]; zs = [-4, -2, 0, 2, 4]
    posts = sorted({(x, z) for x in xs for z in (-4, 4)} | {(x, z) for x in (-6, 6) for z in zs})
    standing = {(-6, 4), (-4, 4), (-2, 4), (-6, 2), (-6, 0), (-6, -2), (-6, -4), (-4, -4), (4, -4), (6, -4), (6, 4), (0, -4)}
    for k, (x, z) in enumerate(posts):
        top = WALL_TOP if (x, z) in standing else rg.uniform(0.9, 2.3)
        if (6, 4) == (x, z): top = 1.9
        if (0, -4) == (x, z): top = 2.2
        foot = min(top, PLINTH + rg.uniform(0.35, 0.8))
        S.box("wood_frame", (x, (PLINTH + foot) / 2, z), (PW, (foot - PLINTH) / 2, PW), grain=(0, 1, 0), seed=k, label="post foot")
        if top - foot > 0.02:
            S.box("char_ember" if k % 7 == 3 else "char", (x, (foot + top) / 2, z), (PW * 1.005, (top - foot) / 2, PW * 1.005), grain=(0, 1, 0), seed=k, label="post")
        if top < WALL_TOP - 0.01:
            splinters(S, (x, top, z), (0, 1, 0), PW, seed=k)
    sy = PLINTH + 0.08
    for z in (-4, 4):
        S.box("wood_frame", (0, sy, z), (WX + PW, 0.08, PW), grain=(1, 0, 0), seed=50 + z, label="sill")
    for x in (-6, 6):
        S.box("wood_frame", (x, sy, 0), (PW, 0.08, WZ + PW), grain=(0, 0, 1), seed=70 + x, label="sill")
    rod(S, (-6.1, WALL_TOP - 0.10, 4), (-1.7, WALL_TOP - 0.10, 4), 0.10, 0.10, seed=61, label="top beam", ember=True)
    rod(S, (-6.1, WALL_TOP - 0.10, -4), (-3.2, WALL_TOP - 0.10, -4), 0.10, 0.10, seed=62, label="top beam", ember=True)
    rod(S, (3.8, WALL_TOP - 0.10, -4), (6.1, WALL_TOP - 0.10, -4), 0.10, 0.10, seed=63, label="top beam")
    rod(S, (-6, WALL_TOP - 0.10, -4.1), (-6, WALL_TOP - 0.10, 4.1), 0.10, 0.10, seed=64, label="top beam")
    splinters(S, (-1.7, WALL_TOP - 0.10, 4), (1, 0, 0), 0.1, seed=3)
    splinters(S, (-3.2, WALL_TOP - 0.10, -4), (1, 0, 0), 0.1, seed=4)

    # ---- walls: crumbling soot-black plaster with irregular breaks, cracks and bare lath at the edges ----
    R = np.random.default_rng(15)

    def wall_panel(axis, c0, c1, fixed, sg, y0, T, seed):
        seed = abs(int(seed)) + 1
        def pos(U, V):
            al = c0 + U * (c1 - c0)
            top = ragged_top(U, T, seed)
            y = y0 + V * (np.maximum(top, y0 + 0.06) - y0)
            bulge = 0.012 * smooth_noise((al, y), 1.2, seed + 9)
            return al, y, fixed + sg * bulge

        def surf(U, V):
            al, y, f = pos(U, V)
            return np.stack([al, y, f * np.ones_like(al)], -1) if axis == "x" else np.stack([f * np.ones_like(al), y, al], -1)

        def uv(U, V):
            al, y, f = pos(U, V)
            return np.stack([al / 2.0, y / 2.0], -1)
        S.sheet("soot_plaster", surf, 90, 12, 0.12, label="plaster panel", uvfn=uv)
        # bare lath and a few broken stakes showing along the broken edge
        for k in range(5):
            u = R.uniform(0.05, 0.95)
            top = float(ragged_top(np.array([u]), T, seed)[0])
            al = c0 + u * (c1 - c0)
            q0 = (al, max(y0 + 0.2, top - 0.35), fixed - sg * 0.07); q1 = (al, top + R.uniform(0.05, 0.3), fixed - sg * 0.07)
            if axis == "z": q0 = (q0[2], q0[1], q0[0]); q1 = (q1[2], q1[1], q1[0])
            S.tube("char", q0, q1, (0.014, 0.008), seg=6, label="lath stake")
        for yy in (top - 0.1, top - 0.28):
            if yy < y0 + 0.2: continue
            a_ = c0 + R.uniform(0.0, 0.5) * (c1 - c0); b_ = a_ + R.uniform(0.3, 0.7)
            p0 = (a_, yy, fixed - sg * 0.07); p1 = (min(b_, c1), yy, fixed - sg * 0.07)
            if axis == "z": p0 = (p0[2], p0[1], p0[0]); p1 = (p1[2], p1[1], p1[0])
            S.tube("char", p0, p1, 0.011, seg=6, label="lath")

    def lath_field(axis, c0, c1, fixed, sg, y1):
        for y in np.arange(1.3, y1, 0.17):
            p0 = (c0, y, fixed - sg * 0.02); p1 = (c1, y, fixed - sg * 0.02)
            if axis == "z": p0 = (p0[2], p0[1], p0[0]); p1 = (p1[2], p1[1], p1[0])
            S.tube("char", p0, p1, 0.011, seg=6, label="lath")
        for xx in np.linspace(c0 + 0.1, c1 - 0.1, 6):
            p0 = (xx, 1.3, fixed - sg * 0.02); p1 = (xx, y1, fixed - sg * 0.02)
            if axis == "z": p0 = (p0[2], p0[1], p0[0]); p1 = (p1[2], p1[1], p1[0])
            S.tube("char", p0, p1, 0.016, seg=6, label="lath")

    bays_x = [-6, -4, -2, 0, 2, 4, 6]
    for z, sg, keep in ((4, 1, (0, 1, 2)), (-4, -1, (0, 1, 3, 5))):
        for b in range(6):
            x0, x1 = bays_x[b] + 0.09, bays_x[b + 1] - 0.09
            if b in keep or R.random() < 0.4:
                S.box("char", ((x0 + x1) / 2, 0.76, z + sg * 0.02), ((x1 - x0) / 2, 0.36, 0.03), grain=(1, 0, 0), seed=b + z, label="planking")
            if b in keep:
                wall_panel("x", x0, x1, z - sg * 0.04, sg, 1.26, 2.7 - 0.2 * R.random(), seed=b * 7 + z)
            elif R.random() < 0.7:
                lath_field("x", x0, x1, z, sg, 1.3 + R.uniform(0.7, 1.5))
    for x, sg in ((-6, -1), (6, 1)):
        for b, zc in enumerate((-3, -1, 1, 3)):
            z0, z1 = zc - 0.91, zc + 0.91
            if x == -6 or b in (0, 3):
                wall_panel("z", z0, z1, x - sg * 0.04, sg, 1.26, 2.7 - 0.2 * R.random(), seed=b * 5 + (3 if x > 0 else 0) + 100)
            else:
                lath_field("z", z0, z1, x, sg, 1.3 + R.uniform(0.6, 1.4))

    # ---- roof truss remnants: everything is held by the ridge beam, or lies on the floor ----
    peak = float(roof_z(np.array([0.0]), np.array([0.0]))[0])
    ry = peak - THICK - 0.04
    RIDGE_END = 3.3
    rod(S, (-6.4, ry, 0), (RIDGE_END, ry, 0), 0.12, 0.15, seed=11, label="ridge beam", ember=True)
    splinters(S, (RIDGE_END, ry, 0), (1, 0, 0), 0.13, n=6, seed=5)
    rr = np.random.default_rng(31)
    rafters = []
    for i, x in enumerate(np.arange(-7.0, 7.1, 0.55)):
        for sz in (1, -1):
            if x > 3.0 or x < -6.4 and False:
                continue
            keep = 0.92 if x < -0.5 else 0.25
            if rr.random() > keep: continue
            zE = 5.1 * sz; yE = EAVE_BOT - 0.04
            p0 = np.array([x, ry, 0.0]); p1 = np.array([x, yE, zE])
            f1 = rr.uniform(0.35, 0.8) if rr.random() < 0.45 else 1.0       # burnt through before the eave
            b = p0 + (p1 - p0) * f1
            rod(S, p0, b, 0.045, 0.06, seed=i * 3 + (sz > 0), label="rafter", ash=False, ember=(i % 6 == 0 and f1 < 1))
            rafters.append((p0, b))
            if f1 < 1.0: splinters(S, b, unit(p1 - p0), 0.05, n=4, seed=i)
    for sz in (1, -1):
        for fz in (0.3, 0.55, 0.8):
            zz = 5.1 * fz * sz; yy = ry + (EAVE_BOT - 0.04 - ry) * fz
            rod(S, (-7.2, yy - 0.06, zz), (-0.8 if sz > 0 else -2.4, yy - 0.06, zz), 0.04, 0.04, seed=int(fz * 10), label="purlin", ash=False)

    # thatch: sagging, frayed clumps of burnt straw with loose stalks
    def clump(cx, cz, rx, rz, seed, sag=0.25):
        ph = np.random.default_rng(abs(int(seed))).uniform(0, 6.28, 6)

        def qxy(U, V):
            p = np.stack([2 * U - 1, 2 * V - 1], -1) * 1.0
            u = p[..., 0] * np.sqrt(np.clip(1 - p[..., 1] ** 2 / 2, 0, 1)); v = p[..., 1] * np.sqrt(np.clip(1 - p[..., 0] ** 2 / 2, 0, 1))
            th = np.arctan2(v, u)
            rho = 0.62 + 0.20 * np.sin(3 * th + ph[0]) + 0.12 * np.sin(5 * th + ph[1]) + 0.10 * np.sin(11 * th + ph[2]) + 0.08 * np.sin(23 * th + ph[3]) + 0.07 * np.sin(41 * th + ph[4]) + 0.05 * np.sin(67 * th + ph[5])
            return u * rho, v * rho

        def surf(U, V):
            qx, qz = qxy(U, V)
            X = cx + qx * rx; Z = cz + qz * rz
            r2 = qx ** 2 + qz ** 2
            Y = roof_z(X, Z) - 0.14 - sag * r2 * (0.6 + 0.4 * smooth_noise((X, Z), 0.7, seed)) + 0.06 * smooth_noise((X, Z), 1.1, seed + 1)
            return np.stack([X, Y, Z], -1)

        def uvf(U, V):
            q = surf(U, V)
            return np.stack([q[..., 0] / 3.0, q[..., 2] / 3.0], -1)
        S.sheet("burnt_thatch", surf, 44, 44, 0.12, label="thatch clump", uvfn=uvf)
        # loose stalks hanging from the frayed rim and from the rafters beneath
        rs = np.random.default_rng(abs(int(seed)) + 7)
        th = np.linspace(0, 2 * np.pi, 260, endpoint=False)
        for t_ in th:
            if rs.random() < 0.25: continue
            U = 0.5 + 0.5 * np.cos(t_) * 0.999; V = 0.5 + 0.5 * np.sin(t_) * 0.999
            # edge point of the parameter square
            m = max(abs(np.cos(t_)), abs(np.sin(t_)))
            U = 0.5 + 0.5 * np.cos(t_) / m * 0.995; V = 0.5 + 0.5 * np.sin(t_) / m * 0.995
            pt = surf(np.array([U]), np.array([V]))[0]
            out = np.array([pt[0] - cx, 0, pt[2] - cz]); out = out / (np.linalg.norm(out) + 1e-6)
            ln = rs.uniform(0.2, 1.25)
            q = pt + out * rs.uniform(0.0, 0.12) + [0, -ln, 0] + out * rs.uniform(-0.05, 0.1)
            S.tube("burnt_thatch", pt - [0, 0.04, 0], q, (0.007, 0.0012), seg=4, label="stalk")
        for k in range(80):
            x = cx + rs.uniform(-0.8, 0.8) * rx; z = cz + rs.uniform(-0.8, 0.8) * rz
            q = np.array([x, roof_z(np.array([x]), np.array([z]))[0] - 0.6, z])
            S.tube("burnt_thatch", q, q + [rs.uniform(-0.1, 0.1), -rs.uniform(0.3, 0.9), rs.uniform(-0.1, 0.1)], (0.007, 0.0012), seg=4, label="stalk")
    clump(-5.3, 2.9, 2.6, 2.6, 21, 0.35)
    clump(-6.0, -3.2, 1.9, 2.3, 22, 0.35)
    clump(-0.9, 1.1, 1.8, 1.4, 23, 0.25)

    # ---- fallen beams lying on the ash, stacked ----
    rr = np.random.default_rng(99)
    for k in range(14):
        L = rr.uniform(1.3, 3.6); yaw = rr.uniform(0, np.pi)
        c = np.array([rr.uniform(-5, 5), PLINTH + 0.12 + 0.11 * (k % 3), rr.uniform(-3, 3)])
        d = np.array([np.cos(yaw), 0, np.sin(yaw)])
        rod(S, c - d * L / 2, c + d * L / 2, 0.05 + 0.04 * rr.random(), 0.05 + 0.04 * rr.random(), seed=k, label="fallen beam", ember=(k % 4 == 1))
    for k in range(5):     # thatch heaps
        s_ = rr.uniform(0.5, 1.0)
        S.rbox("burnt_thatch", (rr.uniform(-5, 5), PLINTH + 0.14, rr.uniform(-3, 3)), (s_, 0.10, s_ * 0.7), r=0.05,
               axes=[[np.cos(k), 0, np.sin(k)], [0, 1, 0], [-np.sin(k), 0, np.cos(k)]], seed=k, label="thatch heap")
    rod(S, (-1.2, 0.18, 5.6), (3.2, 0.15, 6.4), 0.11, 0.11, seed=77, label="fallen beam", ember=True)

    # ---- veranda: loose boards, some missing or burnt through, joists below, posts snapped ----
    jx = np.linspace(-5.75, 5.75, 9)
    for k, x in enumerate(jx):
        z1 = 5.34 if rg.random() > 0.3 else rg.uniform(4.5, 5.0)
        rod(S, (x, 0.60, 4.08), (x, 0.60, z1), 0.04, 0.05, seed=300 + k, label="joist", ash=False)
    rod(S, (-5.75, 0.50, 5.12), (-0.4, 0.50, 5.12), 0.06, 0.06, seed=310, label="deck beam", ash=False)
    rbd = np.random.default_rng(55)
    for r_ in range(7):
        z = 4.20 + 0.18 * r_
        for sgm in range(8):
            xa, xb = jx[sgm] + 0.015, jx[sgm + 1] - 0.015
            miss = 0.40 + 0.04 * r_
            if rbd.random() < miss: continue
            mat = "wood_frame" if rbd.random() < 0.25 else ("char_ember" if rbd.random() < 0.08 else "char")
            if rbd.random() < 0.18:
                drop = rbd.uniform(0.1, 0.45)
                rod(S, (xa, 0.66, z), (xb, 0.66 - drop, z), 0.085, 0.018, mat=mat, seed=r_ * 9 + sgm, label="deck board", ash=False)
            else:
                lo = xa + rbd.uniform(0.0, 0.35) if rbd.random() < 0.3 else xa
                S.box(mat, ((lo + xb) / 2, 0.66, z), ((xb - lo) / 2, 0.018, 0.085), grain=(1, 0, 0), seed=r_ * 9 + sgm, label="deck board")
    for k, x in enumerate(np.linspace(-5.4, 5.4, 6)):
        S.rbox("stone", (x, 0.14, 5.1), (0.2, 0.15, 0.2), r=0.04, seed=k, label="pier", tile=0.8)
        top = [EAVE_BOT + 0.05, 1.6, 1.0, 1.3, 1.9, 0.95][k]
        S.tube("wood_frame", (x, 0.28, 5.2), (x, 0.9, 5.2), [0.085, 0.08], seg=8, up=(1, 0, 0), label="veranda post foot")
        S.tube("char", (x, 0.9, 5.2), (x, top, 5.2), [0.08, 0.075], seg=8, up=(1, 0, 0), label="veranda post")
        if top < 2.4: splinters(S, (x, top, 5.2), (0, 1, 0), 0.08, seed=k)
    rod(S, (-5.6, EAVE_BOT - 0.12, 5.2), (-3.0, EAVE_BOT - 0.12, 5.2), 0.1, 0.1, seed=88, label="veranda beam")
    S.box("stone", (0, 0.1, 5.9), (0.8, 0.1, 0.35), label="step", tile=1.0)
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build()
    tex = {m: m for m in S.mats}
    size = S.write(os.path.join(out, "burnt_farmhouse.glb"), textures=tex)
    print(S.report(), f"{size/1e6:.2f} MB")
