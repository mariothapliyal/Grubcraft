"""Battle debris, part 1: broken spears (broken_spears.glb) and arrows stuck in the ground (arrows_in_ground.glb).
Y-up metres, ground at y = 0, closed solids. Usage: python build_spears_arrows.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, rotx, roty, rotz, trans

SEC8 = np.linspace(0, 2 * np.pi, 8, endpoint=False)


def head_sections(zs, rx, ry):
    """Spear/arrow head: rings (K, 8, 3) along +Y with elliptical radii (rx across the blade, ry thickness)."""
    out = []
    for z, a, b in zip(zs, rx, ry):
        out.append(np.stack([a * np.cos(SEC8), np.full(8, z), b * np.sin(SEC8)], -1))
    return np.array(out)


def yari_head(S, base_y=0.0):
    """Straight-bladed spear head with socket, 0.345 m, local axis +Y from base_y."""
    zs = base_y + np.array([0.0, 0.07, 0.08, 0.10, 0.16, 0.24, 0.30, 0.345])
    rx = [.0215, .0215, .019, .015, .020, .022, .012, .0005]
    ry = [.0215, .0215, .012, .007, .0075, .0075, .0055, .0005]
    S.loft("iron", head_sections(zs, rx, ry), label="yari_head")
    S.tube("iron", (0, base_y - 0.02, 0), (0, base_y + 0.075, 0), (0.0235, 0.0235), seg=14, label="socket_band")


def shard(S, base, axis, tang, ln, w, bend, label="shard"):
    """One wide, flat shard of snapped wood: continues the shaft, tapers to a point, bends away a little."""
    base = np.asarray(base, float); axis = np.asarray(axis, float); tang = np.asarray(tang, float)
    rad = np.cross(axis, tang); rad /= np.linalg.norm(rad)
    K = 12; ts = np.linspace(0, 1, K)
    pts = np.array([base + axis * ln * t + rad * bend * t ** 2 for t in ts])
    wide = w * (1 - 0.93 * ts ** 2.4) + 0.0006
    thick = 0.0045 * (1 - 0.75 * ts) + 0.0005
    T = np.gradient(pts, axis=0); T /= np.linalg.norm(T, axis=1, keepdims=True)
    secs = []
    for k in range(K):
        N = tang - T[k] * (tang @ T[k]); N /= np.linalg.norm(N)
        B = np.cross(T[k], N)
        ang = np.linspace(0, 2 * np.pi, 6, endpoint=False)
        secs.append(pts[k] + N[None] * (wide[k] * np.cos(ang))[:, None] + B[None] * (thick[k] * np.sin(ang))[:, None])
    S.loft("wood_fresh", np.array(secs), label=label, smooth_deg=75)


def splinter_end(S, p, axis, r, n=4, seed=0):
    """Snapped shaft end at p: a few wide, flat, tapering shards of different lengths that continue the shaft (pale fresh wood),
    a short pale stump, and only a few loose fibres."""
    rg = np.random.default_rng(abs(int(seed)))
    axis = np.asarray(axis, float); axis /= np.linalg.norm(axis)
    up = np.array([0, 1.0, 0]) if abs(axis[1]) < 0.9 else np.array([1.0, 0, 0])
    u = np.cross(axis, up); u /= np.linalg.norm(u); v = np.cross(axis, u)
    p = np.asarray(p, float)
    S.tube("wood_fresh", p - axis * 0.012, p + axis * rg.uniform(0.01, 0.03), (r * 0.98, r * 0.92), seg=10, label="fresh stump")
    nsh = rg.integers(3, 5)
    for i in range(nsh):
        a = 2 * np.pi * i / nsh + rg.uniform(-.35, .35)
        d = np.cos(a) * u + np.sin(a) * v; tang = -np.sin(a) * u + np.cos(a) * v
        base = p + d * r * 0.55 - axis * 0.004
        ln = rg.uniform(0.10, 0.34)
        shard(S, base, axis, tang, ln, r * rg.uniform(0.85, 1.25), rg.uniform(-0.01, 0.05))
    for i in range(3):                                            # a few fibres
        a = rg.uniform(0, 2 * np.pi); d = np.cos(a) * u + np.sin(a) * v
        base = p + d * r * rg.uniform(0.1, 0.8)
        tip = base + axis * rg.uniform(0.1, 0.25) + d * rg.uniform(0.01, 0.05)
        S.tube("wood_grey", base - axis * 0.01, tip, (0.002, 0.0005), seg=4, label="fibre")


def mud_sleeve(S, p0, p1, r, seed=0):
    """Dried mud caked on a shaft between p0 and p1 (irregular radius), with a mound at the top end."""
    rg = np.random.default_rng(abs(int(seed)))
    rings = [(r * (1.05 + rg.uniform(0.0, 0.35)), r * (1.05 + rg.uniform(0.0, 0.35))) for _ in range(7)]
    rings[-1] = (r * 1.02, r * 1.02)
    S.tube("mud", p0, p1, rings, seg=10, rings=7, label="mud sleeve")


def spear_lying(S, M, shaft_len=1.05, with_head=True, seed=1):
    """Spear lying on the ground, axis +Y in local space (the caller lays it down with M). Shaft radius .014."""
    r = 0.014
    with S.at(M):
        S.tube("wood_grey", (0, 0, 0), (0, shaft_len, 0), (r, r * 0.95), seg=10, label="shaft")
        if with_head:
            yari_head(S, shaft_len - 0.06)
            S.tube("rope", (0, shaft_len - 0.2, 0), (0, shaft_len - 0.1, 0), (r + 0.003, r + 0.003), seg=10, label="binding")
        splinter_end(S, (0, 0, 0), (0, -1, 0), r, seed=seed)


def lay(x, z, yaw, roll=0.0, r=0.0125):
    """Matrix laying a local +Y-axis object flat on the ground at (x, z) pointing along yaw."""
    return trans(x, r, z) @ roty(yaw) @ rotz(-np.pi / 2 + roll)


def build_spears():
    S = Scene("broken_spears")
    # A: yari with head, snapped shaft, lying
    spear_lying(S, lay(0.0, 0.0, 0.35), 1.05, True, seed=1)
    # B: a snapped shaft piece with a splintered end each side, crossing A
    spear_lying(S, lay(0.35, 0.28, -0.9), 0.62, False, seed=2)
    with S.at(lay(0.35, 0.28, -0.9) @ trans(0, 0.62, 0)):
        splinter_end(S, (0, 0, 0), (0, 1, 0), 0.014, seed=5)
    # C: spear stuck in the ground, leaning, splintered top (the lower part is buried)
    with S.at(trans(-0.9, 0, 0.5) @ rotx(0.28) @ rotz(-0.18)):
        S.tube("wood_grey", (0, -0.25, 0), (0, 0.95, 0), (0.014, 0.013), seg=10, label="shaft")
        mud_sleeve(S, (0, -0.25, 0), (0, 0.13, 0), 0.014, seed=4)
        splinter_end(S, (0, 0.95, 0), (0, 1, 0), 0.0135, n=5, seed=9)
    with S.at(trans(-0.9, -0.004, 0.5)):
        S.lathe("mud", [(0.0, 0.0), (0.09, 0.0), (0.075, 0.012), (0.04, 0.024), (0.015, 0.03), (0.0, 0.031)], seg=18, label="mud mound")
    # D: a head-less spear butt with iron ferrule lying near
    with S.at(lay(-0.5, -0.45, 2.4)):
        S.tube("wood_grey", (0, 0, 0), (0, 0.8, 0), (0.014, 0.0145), seg=10, label="shaft")
        S.tube("iron", (0, 0, 0), (0, 0.06, 0), (0.0165, 0.0165), seg=10, label="ferrule")
        splinter_end(S, (0, 0.8, 0), (0, 1, 0), 0.0145, seed=3)
    return S


def arrow(S, M, seed=0, length=0.70, bury=0.14, base_xz=None):
    """Arrow in local +Y: tip at y=-bury, nock at y=length-bury. Bamboo shaft, three curved vanes of split feather, rusty head,
    mud caked on the part that went into the ground."""
    rg = np.random.default_rng(seed)
    r = 0.0035
    y0, y1 = -bury, length - bury
    with S.at(M):
        S.tube("bamboo", (0, y0 + 0.05, 0), (0, y1, 0), (r, r * 0.9), seg=8, label="shaft")
        S.tube("bamboo", (0, y1 - 0.004, 0), (0, y1 + 0.008, 0), (r * 1.6, r * 1.1), seg=8, label="nock")
        zs = y0 + np.array([0.0, 0.012, 0.03, 0.05, 0.058])
        S.loft("rust", head_sections(zs, [.0004, .0085, .0095, .0035, .0035], [.0004, .0013, .0013, .0035, .0035]), label="head")
        if bury > 0.01:
            rings = [(r * (1.25 + rg.uniform(0, 0.8)),) * 2 for _ in range(6)]
            rings[-1] = (r * 1.1, r * 1.1)
            S.tube("mud", (0, y0 + 0.004, 0), (0, min(0.06 + rg.uniform(0, 0.05), y1 - 0.2), 0), rings, seg=8, rings=6, label="mud on shaft")
        fl = rg.uniform(0.095, 0.115)
        for k in range(3):
            a0 = 2 * np.pi * k / 3 + rg.uniform(-.1, .1)
            curl = rg.uniform(0.6, 1.0) * (1 if k != 1 else -1)
            nk = rg.uniform(0.2, 0.8, 2); nd = rg.uniform(0.35, 0.6, 2)

            def surf(U, V, a0=a0, curl=curl, nk=nk, nd=nd):
                prof = np.sin(np.pi * np.clip(0.10 + 0.88 * U, 0, 1)) ** 0.6
                for uk, dk in zip(nk, nd):                      # two or three narrow splits cut into the vane edge
                    prof = prof * (1 - dk * np.exp(-((U - uk) / 0.014) ** 2))
                h = 0.0105 * prof
                rr = r * 0.8 + V * np.maximum(h, 0.0008)
                ang = a0 + 0.10 * curl * U * V
                yy = (y1 - 0.02) - U * fl
                side = 0.0035 * curl * V ** 2 * (0.5 + U) + 0.0012 * np.sin(2 * np.pi * (U * 1.3 + k * 0.3))
                c, s_ = np.cos(ang), np.sin(ang)
                return np.stack([c * rr - s_ * side, yy, s_ * rr + c * side], -1)

            def uvf(U, V):
                return np.stack([0.06 + V * 0.88, U], -1)
            S.sheet("feather", surf, 44, 6, 0.0007, label="vane", uvfn=uvf)
        S.tube("rope", (0, y1 - 0.03, 0), (0, y1 - 0.018, 0), (r * 1.4, r * 1.4), seg=8, label="bind")
        S.tube("rope", (0, y1 - 0.02 - fl, 0), (0, y1 - 0.01 - fl, 0), (r * 1.3, r * 1.3), seg=8, label="bind")
    if base_xz is not None and bury > 0.01:
        x, z = base_xz
        m = rg.uniform(0.9, 1.4)
        with S.at(trans(x, -0.003, z)):
            S.lathe("mud", [(0.0, 0.0), (0.032 * m, 0.0), (0.028 * m, 0.006), (0.016 * m, 0.011), (0.006 * m, 0.0125), (0.0, 0.0125)], seg=14, label="mud at entry")


def build_arrows():
    S = Scene("arrows_in_ground")
    rg = np.random.default_rng(4)
    pts = [(0.00, 0.00), (0.09, 0.05), (-0.08, 0.07), (0.17, -0.06), (-0.17, -0.03), (0.05, -0.12), (0.30, 0.10), (-0.30, 0.08), (0.12, 0.18), (-0.06, -0.24)]
    for i, (x, z) in enumerate(pts):
        lean = rg.uniform(0.18, 0.62)
        face = rg.uniform(0, 2 * np.pi)
        M = trans(x, 0, z) @ roty(face) @ rotz(lean)          # incoming flight direction leans the same way in a volley
        arrow(S, M, seed=i, length=rg.uniform(0.62, 0.72), bury=rg.uniform(0.17, 0.27), base_xz=(x, z))
    # one arrow that has fallen over, lying on the ground
    arrow(S, trans(0.5, 0.0045, -0.1) @ roty(0.7) @ rotz(-np.pi / 2), seed=42, length=0.7, bury=0.0)
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    for S in (build_spears(), build_arrows()):
        size = S.write(os.path.join(out, S.name + ".glb"))
        print(S.name, S.report(), f"{size/1e6:.2f} MB")
