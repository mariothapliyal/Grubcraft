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


def rod(S, p0, p1, hw, hh=None, mat="char", seed=0, label="beam"):
    """Square-section beam between two points (half sections hw, hh)."""
    p0 = np.asarray(p0, float); p1 = np.asarray(p1, float)
    L = np.linalg.norm(p1 - p0)
    if L < 1e-3:
        return
    a = (p1 - p0) / L
    up = np.array([0, 1.0, 0]) if abs(a[1]) < 0.95 else np.array([1.0, 0, 0])
    u = np.cross(a, up); u /= np.linalg.norm(u); v = np.cross(a, u)
    S.box(mat, (p0 + p1) / 2, (L / 2, hw, hh or hw), axes=np.array([a, u, v]), grain=a, seed=seed, label=label)


def splinters(S, p, axis, r, n=5, seed=0):
    rg = np.random.default_rng(seed)
    axis = unit(np.asarray(axis, float))
    up = np.array([0, 1.0, 0]) if abs(axis[1]) < 0.9 else np.array([1.0, 0, 0])
    u = unit(np.cross(axis, up)); v = np.cross(axis, u)
    for i in range(n):
        a = 2 * np.pi * i / n + rg.uniform(-.3, .3)
        d = np.cos(a) * u + np.sin(a) * v
        base = np.asarray(p, float) + d * r * 0.5
        S.tube("char", base - axis * 0.02, base + axis * rg.uniform(0.06, 0.28) + d * rg.uniform(0.0, 0.04),
               (r * 0.42, r * 0.05), seg=5, label="splinter")


def build():
    S = Scene("burnt_farmhouse")
    rg = np.random.default_rng(7)

    # ---- stone plinth and footstones (stone survives; soot on top comes from the maps) ----
    S.rbox("stone", (0, PLINTH / 2, 0), (WX + 0.22, PLINTH / 2, WZ + 0.22), r=0.04, grain=(1, 0, 0), label="plinth", tile=1.4)
    for k in range(26):
        side = k % 4
        if side == 0: p = (rg.uniform(-WX, WX), 0, -WZ - 0.3)
        elif side == 1: p = (rg.uniform(-WX, WX), 0, WZ + 0.3)
        elif side == 2: p = (-WX - 0.3, 0, rg.uniform(-WZ, WZ))
        else: p = (WX + 0.3, 0, rg.uniform(-WZ, WZ))
        if side == 1 and abs(p[0]) < 5.8: p = (p[0], 0, WZ + 1.45)
        s = rg.uniform(0.12, 0.22)
        S.rbox("stone", (p[0], s * 0.55, p[2]), (s * 1.2, s * 0.6, s), r=0.05, seed=k, label="footstone", tile=1.0)

    # ---- ash and rubble floor inside the walls ----
    def floor(U, V):
        x = -WX + 0.2 + U * (2 * WX - 0.4); z = -WZ + 0.2 + V * (2 * WZ - 0.4)
        y = PLINTH + 0.03 + 0.07 * smooth_noise((x, z), 0.5, 3) + 0.05 * smooth_noise((x, z), 1.7, 4)
        return np.stack([x, y, z], -1)
    S.sheet("soot_plaster", floor, 60, 40, 0.06, label="ash floor")

    # ---- frame: posts standing or snapped ----
    xs = [-6, -4, -2, 0, 2, 4, 6]; zs = [-4, -2, 0, 2, 4]
    posts = sorted({(x, z) for x in xs for z in (-4, 4)} | {(x, z) for x in (-6, 6) for z in zs})
    standing = {(-6, 4), (-4, 4), (-2, 4), (-6, 2), (-6, 0), (-6, -2), (-6, -4), (-4, -4), (4, -4), (6, -4), (6, 4), (0, -4)}
    for k, (x, z) in enumerate(posts):
        top = WALL_TOP if (x, z) in standing else rg.uniform(0.8, 2.3)
        if (6, 4) == (x, z): top = 1.9
        if (0, -4) == (x, z): top = 2.2
        S.box("char", (x, (PLINTH + top) / 2, z), (PW, (top - PLINTH) / 2, PW), grain=(0, 1, 0), seed=k, label="post")
        if top < WALL_TOP - 0.01:
            splinters(S, (x, top, z), (0, 1, 0), PW, seed=k)
    # beams that survive on the standing sides
    sy = PLINTH + 0.08
    for z in (-4, 4):
        S.box("char", (0, sy, z), (WX + PW, 0.08, PW), grain=(1, 0, 0), seed=50 + z, label="sill")
    for x in (-6, 6):
        S.box("char", (x, sy, 0), (PW, 0.08, WZ + PW), grain=(0, 0, 1), seed=70 + x, label="sill")
    rod(S, (-6.1, WALL_TOP - 0.10, 4), (-1.7, WALL_TOP - 0.10, 4), 0.10, 0.10, seed=61, label="top beam")
    rod(S, (-6.1, WALL_TOP - 0.10, -4), (-3.2, WALL_TOP - 0.10, -4), 0.10, 0.10, seed=62, label="top beam")
    rod(S, (3.8, WALL_TOP - 0.10, -4), (6.1, WALL_TOP - 0.10, -4), 0.10, 0.10, seed=63, label="top beam")
    rod(S, (-6, WALL_TOP - 0.10, -4.1), (-6, WALL_TOP - 0.10, 4.1), 0.10, 0.10, seed=64, label="top beam")
    splinters(S, (-1.7, WALL_TOP - 0.10, 4), (1, 0, 0), 0.1, seed=3)
    splinters(S, (-3.2, WALL_TOP - 0.10, -4), (1, 0, 0), 0.1, seed=4)

    # ---- walls: soot-black plaster panels with ragged tops, laths showing where plaster fell ----
    def panel(x0, x1, z, thick, y0, ytops, seed):
        """Plaster panel from x0..x1 along X (or along Z if swapped by caller) as stepped columns of different height."""
        n = len(ytops)
        for i, yt in enumerate(ytops):
            a = x0 + (x1 - x0) * i / n; b = x0 + (x1 - x0) * (i + 1) / n
            if yt - y0 < 0.05: continue
            S.box("soot_plaster", ((a + b) / 2, (y0 + yt) / 2, z), ((b - a) / 2, (yt - y0) / 2, thick), seed=seed + i, label="panel")

    def lath(x0, x1, z, y0, y1, vertical_axis_x=True, seed=0):
        for k, y in enumerate(np.arange(y0, y1, 0.17)):
            p0 = (x0, y, z) if vertical_axis_x else (z, y, x0); p1 = (x1, y, z) if vertical_axis_x else (z, y, x1)
            S.tube("char", p0, p1, 0.011, seg=6, label="lath")
        for xx in np.linspace(x0 + 0.1, x1 - 0.1, 6):
            p0 = (xx, y0, z) if vertical_axis_x else (z, y0, xx); p1 = (xx, y1, z) if vertical_axis_x else (z, y1, xx)
            S.tube("char", p0, p1, 0.016, seg=6, label="lath")

    R = np.random.default_rng(15)
    bays_x = [-6, -4, -2, 0, 2, 4, 6]
    for z, sg, keep in ((4, 1, (0, 1, 2)), (-4, -1, (0, 1, 3, 5))):
        for b in range(6):
            x0, x1 = bays_x[b] + 0.09, bays_x[b + 1] - 0.09
            S.box("char", ((x0 + x1) / 2, 0.76, z + sg * 0.02), ((x1 - x0) / 2, 0.36, 0.03), grain=(1, 0, 0), seed=b + z, label="planking") if (b in keep or R.random() < 0.4) else None
            if b in keep:
                top = 2.7 - 0.3 * R.random()
                panel(x0, x1, z - sg * 0.04, 0.06, 1.26, list(np.clip(top - R.random(5) * (1.25 if b % 2 else 0.5), 1.4, 2.7)), seed=b * 7)
            elif R.random() < 0.7:
                lath(x0, x1, z - sg * 0.02, 1.3, 1.3 + R.uniform(0.7, 1.5), True)
    for x, sg in ((-6, -1), (6, 1)):
        for b, zc in enumerate((-3, -1, 1, 3)):
            z0, z1 = zc - 0.91, zc + 0.91
            if x == -6 or b in (0, 3):
                top = 2.7 - 0.3 * R.random()
                for i in range(5):
                    a = z0 + (z1 - z0) * i / 5; bb = z0 + (z1 - z0) * (i + 1) / 5
                    yt = float(np.clip(top - R.random() * (1.25 if (b + i) % 2 else 0.4), 1.4 if x == -6 else 1.3, 2.7))
                    S.box("soot_plaster", (x - sg * 0.04, (1.26 + yt) / 2, (a + bb) / 2), (0.06, (yt - 1.26) / 2, (bb - a) / 2), seed=b * 5 + i, label="panel")
            else:
                lath(z0, z1, x - sg * 0.02, 1.3, 1.3 + R.uniform(0.6, 1.4), False)

    # ---- roof truss remnants and thatch scraps ----
    peak = float(roof_z(np.array([0.0]), np.array([0.0]))[0])
    ry = peak - THICK - 0.04                         # underside of the ridge
    rod(S, (-6.4, ry, 0), (3.3, ry, 0), 0.12, 0.15, seed=11, label="ridge beam")
    splinters(S, (3.3, ry, 0), (1, 0, 0), 0.13, n=6, seed=5)
    rr = np.random.default_rng(31)
    for i, x in enumerate(np.arange(-7.0, 7.1, 0.55)):
        for sz in (1, -1):
            keep = 0.92 if x < -0.5 else 0.22
            if rr.random() > keep: continue
            zE = 5.1 * sz; yE = EAVE_BOT - 0.04
            p0 = np.array([x, ry, 0.0]); p1 = np.array([x, yE, zE])
            f0, f1 = 0.0, 1.0
            if rr.random() < 0.45:
                f1 = rr.uniform(0.35, 0.8)                   # burnt through before the eave
            if rr.random() < 0.25:
                f0 = rr.uniform(0.2, 0.5)                    # and the ridge end gone
            a = p0 + (p1 - p0) * f0; b = p0 + (p1 - p0) * f1
            if x > -0.5 and f1 < 0.5: continue
            rod(S, a, b, 0.045, 0.06, seed=i * 3 + (sz > 0), label="rafter")
            if f1 < 1.0: splinters(S, b, unit(p1 - p0), 0.05, n=4, seed=i)
    for sz in (1, -1):
        for fz in (0.3, 0.55, 0.8):
            zz = 5.1 * fz * sz; yy = ry + (EAVE_BOT - 0.04 - ry) * fz
            rod(S, (-7.2, yy - 0.06, zz), (-0.8 if sz > 0 else -2.4, yy - 0.06, zz), 0.04, 0.04, seed=int(fz * 10), label="purlin")

    def patch(xa, xb, za, zb, seed, bite=0.9):
        nz_ = smooth_noise
        def xz(U, V):
            X = xa + U * (xb - xa)
            edge = bite * (0.5 + 0.5 * np.tanh(1.6 * nz_((X, X * 0 + seed), 0.6, seed)))
            zlow = za + edge * 0.5 * (zb - za) * (1.0 if za >= 0 else 0.0)
            Z = za + (zb - za) * V
            if za < 0:
                Z = (za + (zb - za) * (0.5 * edge)) + (zb - za) * (1 - 0.5 * edge) * V
            else:
                Z = (za) + (zb - za) * (1 - 0.5 * edge) * V
            return X, Z

        def surf(U, V):
            X, Z = xz(U, V)
            return np.stack([X, roof_z(X, Z) - 0.30 + 0.05 * smooth_noise((X, Z), 0.5, seed + 1), Z], -1)

        def uvf(U, V):
            X, Z = xz(U, V)
            return np.stack([X / 3.0, Z / 3.0], -1)
        S.sheet("burnt_thatch", surf, 40, 30, 0.50, label="thatch remnant", uvfn=uvf)
    patch(-7.4, -3.2, 0.6, 5.2, 21)
    patch(-7.4, -4.6, -5.2, -1.4, 22)
    patch(-2.4, 0.6, 0.0, 2.2, 23, 0.5)

    # ---- fallen beams and rubble inside ----
    rr = np.random.default_rng(99)
    for k in range(16):
        L = rr.uniform(1.3, 3.6); yaw = rr.uniform(0, np.pi); pitch = rr.choice([0.0, 0.0, rr.uniform(0.2, 0.55)])
        c = np.array([rr.uniform(-5, 5), PLINTH + 0.12, rr.uniform(-3, 3)])
        d = np.array([np.cos(yaw) * np.cos(pitch), np.sin(pitch), np.sin(yaw) * np.cos(pitch)])
        rod(S, c - d * L / 2 + [0, 0.05, 0], c + d * L / 2 + [0, 0.05 + L * 0.5 * np.sin(pitch), 0], 0.05 + 0.04 * rr.random(), 0.06 + 0.04 * rr.random(), seed=k, label="fallen beam")
    for k in range(7):
        s = rr.uniform(0.5, 1.1)
        S.rbox("burnt_thatch", (rr.uniform(-5, 5), PLINTH + 0.12, rr.uniform(-3, 3)), (s, 0.12, s * 0.7), r=0.06,
               axes=[[np.cos(k), 0, np.sin(k)], [0, 1, 0], [-np.sin(k), 0, np.cos(k)]], seed=k, label="thatch heap")
    # a fallen veranda beam and a leaning door post
    rod(S, (-1.2, 0.9, 5.4), (3.2, 0.45, 6.4), 0.11, 0.11, seed=77, label="fallen beam")

    # ---- veranda: deck partly burnt through, posts snapped to different heights ----
    for (xa, xb) in ((-5.75, -3.1), (-2.5, -0.6), (1.0, 3.2), (4.0, 5.75)):
        S.box("char", ((xa + xb) / 2, 0.47, 4.72), ((xb - xa) / 2, 0.23, 0.62), grain=(1, 0, 0), seed=int(xa * 7), label="deck", tile=1.2)
    for k, x in enumerate(np.linspace(-5.4, 5.4, 6)):
        S.rbox("stone", (x, 0.14, 5.1), (0.2, 0.15, 0.2), r=0.04, seed=k, label="pier", tile=0.8)
        top = [EAVE_BOT + 0.05, 1.6, 1.0, 1.3, 1.9, 0.95][k]
        S.tube("char", (x, 0.7, 5.2), (x, top, 5.2), [0.085, 0.075], seg=8, up=(1, 0, 0), label="veranda post")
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
