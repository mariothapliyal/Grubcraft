"""Battle debris, part 2: dropped kabuto helmet (ribbed bowl, laced neck guard, brim, crest mount with gilt horns), lacquered
jingasa conical hats, woven sugegasa straw hat, soft cords lying on the ground. Y-up metres, closed solids, items rest on y = 0.
Usage: python build_helmets_hats.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, rotx, roty, rotz, trans


def shell(outer, t):
    o = np.array(outer, float)
    inner = o.copy(); inner[:, 0] = np.maximum(inner[:, 0] - t * 1.2, 0.002); inner[:, 1] -= t
    return np.vstack([o, inner[::-1]])


def smooth(t): return t * t * (3 - 2 * t)


def sweep(S, mat, pts, rx, ry=None, seg=8, twist=0.0, label="sweep", smooth_deg=75):
    """One smooth tapering piece along a polyline: elliptical sections (rx, ry may be arrays per point), optionally twisted."""
    pts = np.asarray(pts, float); K = len(pts)
    rx = np.broadcast_to(np.asarray(rx, float), (K,)); ry = rx if ry is None else np.broadcast_to(np.asarray(ry, float), (K,))
    T = np.gradient(pts, axis=0); T /= np.linalg.norm(T, axis=1, keepdims=True)
    up = np.array([0, 1.0, 0]) if abs(T[0][1]) < 0.9 else np.array([1.0, 0, 0])
    N = np.cross(T[0], up); N /= np.linalg.norm(N)
    secs = []
    for k in range(K):
        if k:
            N = N - T[k] * (N @ T[k]); N /= np.linalg.norm(N)
        B = np.cross(T[k], N)
        ph = 2 * np.pi * twist * k / (K - 1)
        ang = np.linspace(0, 2 * np.pi, seg, endpoint=False) + ph
        secs.append(pts[k] + N[None] * (rx[k] * np.cos(ang))[:, None] + B[None] * (ry[k] * np.sin(ang))[:, None])
    S.loft(mat, np.array(secs), label=label, smooth_deg=smooth_deg)


def cord(S, start, end, seed, r=0.0030, wig=0.05, knot=False, fray=True):
    """Thin twisted cord. Starts at `start`, settles onto the ground (centre at y = r) and wanders to `end`; frayed end or a knot."""
    rg = np.random.default_rng(abs(int(seed)))
    start = np.asarray(start, float); end = np.asarray(end, float)
    d = end - start; d[1] = 0
    perp = np.array([-d[2], 0, d[0]]); perp /= (np.linalg.norm(perp) + 1e-9)
    ph = rg.uniform(0, 6.28)
    drop = max(start[1] - r, 0.0)
    pts = []
    for k in range(41):
        t = k / 40
        p = start + d * t + perp * wig * np.sin(2 * np.pi * 1.4 * t + ph) * np.sin(np.pi * t)
        p[1] = r + drop * (1 - smooth(min(1.0, t * 4.0)))
        pts.append(p)
    pts = np.array(pts)
    rr = np.full(len(pts), r)
    sweep(S, "rope", pts, rr * 1.35, rr * 0.8, seg=8, twist=14.0, label="cord")
    e = pts[-1]; tdir = pts[-1] - pts[-4]; tdir[1] = 0; tdir /= np.linalg.norm(tdir) + 1e-9
    if fray:
        for i in range(6):
            a = rg.uniform(-0.5, 0.5); c, s_ = np.cos(a), np.sin(a)
            dd = np.array([tdir[0] * c - tdir[2] * s_, 0, tdir[0] * s_ + tdir[2] * c])
            ln = rg.uniform(0.025, 0.06)
            q = e + dd * ln + np.array([0, 0, 0]); q[1] = 0.0012
            S.tube("rope", e + [0, -r + 0.0012 + 0.0008, 0], q, (0.0011, 0.0004), seg=4, label="fray")
    if knot:
        k_ = pts[28]
        S.rbox("rope", (k_[0], r + 0.002, k_[2]), (0.008, 0.007, 0.008), r=0.004, seed=seed, label="knot")


def jingasa(S, M, cords):
    prof = [(0.215, 0.0), (0.185, 0.012), (0.12, 0.045), (0.06, 0.078), (0.025, 0.094), (0.003, 0.099)]
    with S.at(M):
        S.lathe("lacquer", shell(prof, 0.004), seg=64, label="jingasa")
        S.lathe("iron", [(0.205, -0.002), (0.217, -0.002), (0.217, 0.007), (0.205, 0.007)], seg=64, label="rim")
        S.lathe("gilt", [(0.003, 0.097), (0.032, 0.092), (0.032, 0.098), (0.014, 0.108), (0.003, 0.112)], seg=24, label="crest")
    for c_ in cords:
        loc, end, sd = c_[:3]
        w = M @ np.array([loc[0], loc[1], loc[2], 1.0])
        cord(S, w[:3], end, sd, knot=(len(c_) > 3))


def kabuto_parts(S):
    """Kabuto in its own space: up = +Y, front (visor) = +X."""
    bowl = [(0.106, 0.0), (0.112, 0.03), (0.103, 0.07), (0.075, 0.105), (0.035, 0.124), (0.004, 0.128)]
    S.lathe("lacquer", shell(bowl, 0.004), seg=56, label="bowl")
    S.lathe("iron", [(0.104, 0.0), (0.118, 0.0), (0.119, -0.008), (0.104, -0.008)], seg=56, label="rim band")
    # radial ribs (rows of rivets seen from afar): 28 thin iron ridges following the bowl surface
    prof = np.array(bowl[:-1] + [(0.012, 0.127)], float)
    for i in range(28):
        a = 2 * np.pi * i / 28
        pts = [(rr * 1.02 * np.cos(a), yy, rr * 1.02 * np.sin(a)) for rr, yy in prof[1:]]
        for p, q in zip(pts[:-1], pts[1:]):
            S.tube("iron", p, q, (0.0034, 0.0034), seg=5, label="rib")
    S.lathe("iron", [(0.0, 0.126), (0.02, 0.123), (0.02, 0.131), (0.0, 0.136)], seg=16, label="tehen")
    # laced neck guard: four rows of overlapping plates that flare, wrapped round the back and sides; laces between rows
    rows = [(0.114, -0.008), (0.130, -0.044), (0.147, -0.080), (0.164, -0.116)]
    a0, a1 = 0.30 * np.pi, 1.70 * np.pi
    for i, (r0, y0) in enumerate(rows):
        S.lathe("lacquer", [(r0, y0), (r0 + 0.010, y0), (r0 + 0.026, y0 - 0.040), (r0 + 0.014, y0 - 0.042)], seg=44, arc=(a0, a1), label=f"shikoro{i}")
        if i < len(rows) - 1:
            for k in range(15):
                a = a0 + (a1 - a0) * (k + 0.5) / 15
                rr0 = r0 + 0.024; rr1 = rows[i + 1][0] + 0.004
                S.tube("rope", (rr0 * np.cos(a), y0 - 0.034, rr0 * np.sin(a)), (rr1 * np.cos(a), rows[i + 1][1] - 0.006, rr1 * np.sin(a)), (0.0035, 0.0035), seg=5, label="lacing")
    # wings turned back at the front sides
    for sg in (-1, 1):
        S.lathe("lacquer", [(0.118, -0.006), (0.124, -0.006), (0.16, -0.05), (0.152, -0.054)], seg=8, arc=((0.16 if sg > 0 else -0.30) * np.pi, (0.30 if sg > 0 else -0.16) * np.pi), label="fukigaeshi")
    # brim: upturned visor
    S.lathe("lacquer", [(0.108, 0.004), (0.108, 0.011), (0.168, 0.026), (0.172, 0.018)], seg=24, arc=(-0.62, 0.62), label="brim")
    # crest mount at the front of the bowl, horns seated in it
    mx, my = 0.088, 0.1
    with S.at(trans(mx, my, 0) @ rotz(-0.95)):
        S.lathe("gilt", [(0.0, 0.0), (0.026, 0.0), (0.026, 0.045), (0.03, 0.05), (0.03, 0.062), (0.0, 0.062)], seg=20, label="crest mount")
    for sg in (-1, 1):
        ts = np.linspace(0, 1, 28)
        pts = np.array([[mx + 0.018 + 0.05 * t, my + 0.03 + 0.19 * (1 - np.cos(1.25 * t * np.pi / 2)) + 0.03 * t, sg * (0.012 + 0.185 * np.sin(1.15 * t * np.pi / 2))] for t in ts])
        rad = 0.0125 * (1 - 0.88 * ts) + 0.0018
        sweep(S, "gilt", pts, rad, rad, seg=10, label="horn")
    # sample points (for resting on the ground)
    pts = []
    for sg in (-1, 1):
        pts.append((mx + 0.07, my + 0.25, sg * 0.2))
    for a in np.linspace(0, 2 * np.pi, 24):
        pts.append((0.17 * np.cos(a), -0.12, 0.17 * np.sin(a)))
        pts.append((0.119 * np.cos(a), -0.008, 0.119 * np.sin(a)))
        pts.append((0.0, 0.13, 0.0))
    return np.array(pts)


def sugegasa(S, M, cords):
    prof = [(0.30, 0.0), (0.26, 0.016), (0.17, 0.05), (0.08, 0.078), (0.03, 0.09), (0.004, 0.094)]
    with S.at(M):
        S.lathe("hat", shell(prof, 0.006), seg=72, tile=0.4, label="sugegasa")
    for (loc, end, sd) in cords:
        w = M @ np.array([loc[0], loc[1], loc[2], 1.0])
        cord(S, w[:3], end, sd)


def settled(fn, M0):
    """Matrix that rests the object built by fn(S, M) on y = 0: build once in a scratch scene, measure its lowest point."""
    t = Scene("tmp"); fn(t, M0)
    return trans(0, -t.min_y(), 0) @ M0


def build():
    S = Scene("helmets_hats")
    # jingasa lying right way up, cords trailing onto the ground
    M1 = settled(lambda T, M: jingasa(T, M, []), trans(0, 0, 0))
    jingasa(S, M1, [((0.0, 0.0, 0.13), (0.0, 0.0, 0.66), 1), ((0.03, 0.0, -0.13), (0.34, 0.0, -0.44), 2, True)])
    # second jingasa upside down: rests on its peak and one rim edge, tilted
    th = np.arctan2(0.099, 0.215)
    M2 = settled(lambda T, M: jingasa(T, M, []), trans(0.58, 0, -0.10) @ rotx(th) @ rotz(np.pi))
    jingasa(S, M2, [((0.20, 0.004, 0.0), (0.98, 0.0, -0.22), 3)])
    # kabuto tipped on its side
    R0 = trans(-0.42, 0, 0.40) @ roty(0.5) @ rotx(-1.30)
    def kab(T, M):
        with T.at(M):
            kabuto_parts(T)
    Mk = settled(kab, R0)
    with S.at(Mk):
        kabuto_parts(S)
    wpos = Mk @ np.array([-0.118, -0.01, 0.0, 1.0])
    cord(S, wpos[:3], (-0.95, 0.0, 0.1), 4)
    Ms = settled(lambda T, M: sugegasa(T, M, []), trans(0.15, 0.0, -0.62) @ roty(0.3))
    sugegasa(S, Ms, [((0.26, 0.02, 0.0), (0.82, 0.0, -0.50), 5)])
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build(); size = S.write(os.path.join(out, "helmets_hats.glb"))
    print(S.report(), f"{size/1e6:.2f} MB")
