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


def cord(S, start, end, seed, r=0.0042, wig=0.05):
    """Soft cord: starts at `start`, settles onto the ground (y ~ r) and wanders to `end` in a lazy curve."""
    rg = np.random.default_rng(seed)
    start = np.asarray(start, float); end = np.asarray(end, float)
    d = end - start; d[1] = 0
    perp = np.array([-d[2], 0, d[0]]); perp /= (np.linalg.norm(perp) + 1e-9)
    ph = rg.uniform(0, 6.28)
    pts = []
    for k in range(19):
        t = k / 18
        p = start + d * t + perp * wig * np.sin(2 * np.pi * 1.4 * t + ph) * np.sin(np.pi * t)
        p[1] = r + max(start[1] - r, 0) * (1 - smooth(min(1.0, t * 2.2)))
        pts.append(p)
    for a, b in zip(pts[:-1], pts[1:]):
        S.tube("rope", a, b, (r, r), seg=6, label="cord")


def jingasa(S, M, cords):
    prof = [(0.215, 0.0), (0.185, 0.012), (0.12, 0.045), (0.06, 0.078), (0.025, 0.094), (0.003, 0.099)]
    with S.at(M):
        S.lathe("lacquer", shell(prof, 0.004), seg=64, label="jingasa")
        S.lathe("iron", [(0.205, -0.002), (0.217, -0.002), (0.217, 0.007), (0.205, 0.007)], seg=64, label="rim")
        S.lathe("gilt", [(0.003, 0.097), (0.032, 0.092), (0.032, 0.098), (0.014, 0.108), (0.003, 0.112)], seg=24, label="crest")
    for (loc, end, sd) in cords:
        w = M @ np.array([loc[0], loc[1], loc[2], 1.0])
        cord(S, w[:3], end, sd)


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
        prev = None
        for k in range(11):
            t = k / 10
            p = np.array([mx + 0.018 + 0.05 * t, my + 0.03 + 0.19 * (1 - np.cos(1.25 * t * np.pi / 2)) + 0.03 * t, sg * (0.012 + 0.185 * np.sin(1.15 * t * np.pi / 2))])
            if prev is not None:
                S.tube("gilt", prev[0], p, (0.0125 * (1 - 0.85 * prev[1]) + 0.002, 0.0125 * (1 - 0.85 * t) + 0.002), seg=8, label="horn")
            prev = (p, t)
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


def build():
    S = Scene("helmets_hats")
    # jingasa lying right way up, cords trailing onto the ground
    jingasa(S, trans(0.0, 0.0, 0.0), [((0.0, 0.03, 0.17), (0.0, 0.0, 0.62), 1), ((0.03, 0.03, -0.16), (0.30, 0.0, -0.40), 2)])
    # second jingasa upside down on its crest disc (tipped, one rim edge on the ground)
    M2 = trans(0.58, 0.108, -0.10) @ rotx(0.12) @ rotz(np.pi)
    jingasa(S, M2, [((0.20, 0.004, 0.0), (0.98, 0.0, -0.22), 3)])
    # kabuto tipped on its side: lowest sampled point rests on y = 0
    with_rot = roty(0.5) @ rotx(-1.30)
    # find the lift needed
    tmp = Scene("tmp"); pts = kabuto_parts(tmp)
    w = (with_rot @ np.c_[pts, np.ones(len(pts))].T).T[:, :3]
    lift = -w[:, 1].min() + 0.002
    Mk = trans(-0.42, lift, 0.40) @ with_rot
    with S.at(Mk):
        kabuto_parts(S)
    for sd, loc in ((4, (-0.118, -0.01, 0.0)),):
        wpos = Mk @ np.array([loc[0], loc[1], loc[2], 1.0])
        cord(S, wpos[:3], (-0.95, 0.0, 0.1), sd)
    sugegasa(S, trans(0.15, 0.0, -0.62) @ roty(0.3), [((0.26, 0.02, 0.0), (0.82, 0.0, -0.50), 5)])
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build(); size = S.write(os.path.join(out, "helmets_hats.glb"))
    print(S.report(), f"{size/1e6:.2f} MB")
