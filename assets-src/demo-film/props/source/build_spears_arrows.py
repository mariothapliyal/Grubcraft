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


def splinter_end(S, p, axis, r, n=6, seed=0):
    """Snapped shaft end at p (the break), splinters pointing along axis (unit)."""
    rg = np.random.default_rng(seed)
    axis = np.asarray(axis, float)
    up = np.array([0, 1.0, 0]) if abs(axis[1]) < 0.9 else np.array([1.0, 0, 0])
    u = np.cross(axis, up); u /= np.linalg.norm(u); v = np.cross(axis, u)
    for i in range(n):
        a = 2 * np.pi * i / n + rg.uniform(-.2, .2)
        rad = r * 0.55
        base = np.asarray(p) + (np.cos(a) * u + np.sin(a) * v) * rad
        ln = rg.uniform(0.04, 0.13)
        out = (np.cos(a) * u + np.sin(a) * v) * rg.uniform(0.01, 0.03)
        tip = base + axis * ln + out
        S.tube("wood_grey", base - axis * 0.01, tip, (r * 0.38, r * 0.04), seg=5, label="splinter")


def spear_lying(S, M, shaft_len=1.05, with_head=True, seed=1):
    """Spear lying on the ground, axis +Y in local space (the caller lays it down with M). Shaft radius .014."""
    r = 0.014
    with S.at(M):
        S.tube("wood_grey", (0, 0, 0), (0, shaft_len, 0), (r, r * 0.95), seg=10, label="shaft")
        if with_head:
            yari_head(S, shaft_len - 0.06)
            S.tube("rope", (0, shaft_len - 0.2, 0), (0, shaft_len - 0.1, 0), (r + 0.003, r + 0.003), seg=10, label="binding")
        splinter_end(S, (0, 0, 0), (0, -1, 0), r, seed=seed)


def lay(x, z, yaw, roll=0.0, r=0.0145):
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
        splinter_end(S, (0, 0.95, 0), (0, 1, 0), 0.0135, n=7, seed=9)
    # D: a head-less spear butt with iron ferrule lying near
    with S.at(lay(-0.5, -0.45, 2.4)):
        S.tube("wood_grey", (0, 0, 0), (0, 0.8, 0), (0.014, 0.0145), seg=10, label="shaft")
        S.tube("iron", (0, 0, 0), (0, 0.06, 0), (0.0165, 0.0165), seg=10, label="ferrule")
        splinter_end(S, (0, 0.8, 0), (0, 1, 0), 0.0145, seed=3)
    return S


def arrow(S, M, seed=0, length=0.70, bury=0.14):
    """Arrow in local +Y: tip at y=-bury, nock at y=length-bury. Shaft bamboo, three feather vanes, rusty head."""
    rg = np.random.default_rng(seed)
    r = 0.0035
    y0, y1 = -bury, length - bury
    with S.at(M):
        S.tube("bamboo", (0, y0 + 0.05, 0), (0, y1, 0), (r, r * 0.9), seg=8, label="shaft")
        S.tube("bamboo", (0, y1 - 0.004, 0), (0, y1 + 0.008, 0), (r * 1.6, r * 1.1), seg=8, label="nock")
        zs = y0 + np.array([0.0, 0.012, 0.03, 0.05, 0.058])
        S.loft("rust", head_sections(zs, [.0004, .0085, .0095, .0035, .0035], [.0004, .0013, .0013, .0035, .0035]), label="head")
        fl = rg.uniform(0.09, 0.11)
        for k in range(3):
            a = 2 * np.pi * k / 3 + rg.uniform(-.1, .1)
            c, s = np.cos(a), np.sin(a)
            ys = y1 - 0.02

            def surf(U, V, c=c, s=s, ys=ys, fl=fl):
                h = 0.016 * (1 - 0.5 * U) * np.sin(np.pi * np.clip(0.15 + 0.85 * (1 - U), 0, 1) ** 0.6) ** 0.5
                rr = r * 0.8 + V * (0.0035 + 0.0055 * np.sin(np.pi * np.clip(U, 0, 1) * 0.85 + 0.2))
                yy = ys - U * fl
                wob = 0.0012 * np.sin(U * 9 + V * 3)
                return np.stack([c * rr - s * wob, yy, s * rr + c * wob], -1)
            S.sheet("feather", surf, 18, 6, 0.0009, label="vane")
        S.tube("rope", (0, y1 - 0.03, 0), (0, y1 - 0.018, 0), (r * 1.4, r * 1.4), seg=8, label="bind")


def build_arrows():
    S = Scene("arrows_in_ground")
    rg = np.random.default_rng(4)
    pts = [(0.00, 0.00), (0.09, 0.05), (-0.08, 0.07), (0.17, -0.06), (-0.17, -0.03), (0.05, -0.12), (0.30, 0.10), (-0.30, 0.08), (0.12, 0.18), (-0.06, -0.24)]
    for i, (x, z) in enumerate(pts):
        lean = rg.uniform(0.18, 0.62)
        face = rg.uniform(0, 2 * np.pi)
        M = trans(x, 0, z) @ roty(face) @ rotz(lean)          # incoming flight direction leans the same way in a volley
        arrow(S, M, seed=i, length=rg.uniform(0.62, 0.72), bury=rg.uniform(0.08, 0.2))
    # one arrow that has fallen over, lying on the ground
    arrow(S, trans(0.5, 0.0045, -0.1) @ roty(0.7) @ rotz(-np.pi / 2), seed=42, length=0.7, bury=0.0)
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    for S in (build_spears(), build_arrows()):
        size = S.write(os.path.join(out, S.name + ".glb"))
        print(S.name, S.report(), f"{size/1e6:.2f} MB")
