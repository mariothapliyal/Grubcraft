"""Battlefield props: nobori banner on its pole, bamboo fence section, wooden handcart, straw bales.
Y-up, metres, origin on the ground. Usage: python build_props.py OUTDIR [name ...]"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from glb_lib import Scene, unit


def roty(a):
    c, s = np.cos(a), np.sin(a)
    return np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])


# ------------------------------------------------------------------ nobori
def nobori(lod):
    d = {"lod0": 2, "lod1": 1, "lod2": 0}[lod]
    S = Scene("nobori_" + lod)
    H = 5.3
    ny = {2: 70, 1: 30, 0: 10}[d]
    ys = np.linspace(0, H, ny)
    node = np.arange(0.45, H, 0.52)
    base = np.interp(ys, [0, H], [0.046, 0.026])
    bump = np.zeros_like(ys)
    for n in node: bump += 0.16 * np.exp(-((ys - n) / 0.022) ** 2)
    radii = [(r * (1 + b), r * (1 + b)) for r, b in zip(base, bump)]
    S.tube("bamboo", (0, 0, 0), (0, H, 0), radii, seg={2: 12, 1: 8, 0: 5}[d], up=(1, 0, 0), label="pole", tile=0.6)
    S.rbox("wood_frame", (0, H + 0.03, 0), (0.035, 0.05, 0.035), r=0.03, label="finial")
    # crossbar the cloth hangs from, pointing +X, tied to the pole
    top = H - 0.45
    S.tube("bamboo", (0, top, 0), (0.76, top, 0), [0.017, 0.015], seg={2: 8, 1: 6, 0: 4}[d], up=(0, 1, 0), label="crossbar", tile=0.6)
    S.rbox("wood_frame", (0.77, top, 0), (0.02, 0.02, 0.02), r=0.015, label="crossbar cap")
    S.box("linen", (0, top, 0), (0.06, 0.03, 0.06), label="crossbar tie")
    W, HC = 0.62, 2.5
    top_y = top - 0.04; x0 = 0.055

    def surf(U, V):
        x = x0 + U * W * (1 - 0.025 * V)
        y = top_y - V * HC
        z = 0.12 * (V ** 1.15) * (U ** 1.1) * np.sin(2 * np.pi * (1.35 * V - 0.15)) + 0.04 * V * U
        return np.stack([x, y, z], -1)
    S.sheet("banner", surf, {2: 16, 1: 8, 0: 3}[d], {2: 72, 1: 30, 0: 8}[d], 0.014, label="cloth")
    if d >= 1:  # loops (chichi) that hold the cloth edge to the pole
        for k in range(8 if d >= 2 else 4):
            y = top_y - 0.1 - k * (HC - 0.2) / (7 if d >= 2 else 3)
            S.box("linen", (0.0, y, 0), (0.062, 0.022, 0.062), label="loop")
    # stones wedged round the foot
    rng = np.random.default_rng(3)
    for k in range(5 if d >= 1 else 3):
        a = k * 2 * np.pi / (5 if d >= 1 else 3) + 0.3
        r = rng.uniform(0.12, 0.2)
        S.rbox("stone", (0.14 * np.cos(a) * 1.4, r * 0.55, 0.14 * np.sin(a) * 1.4), (r, r * 0.6, r * 0.9), r=0.05, axes=roty(a), seed=k, label="foot stone", tile=0.8)
    return S


# ------------------------------------------------------------------ fence
def fence(lod):
    d = {"lod0": 2, "lod1": 1, "lod2": 0}[lod]
    S = Scene("fence_" + lod)
    L = 3.0
    rng = np.random.default_rng(4)
    for k, x in enumerate((-L / 2 + 0.07, 0.0, L / 2 - 0.07)):
        h = 1.38 + rng.uniform(-0.03, 0.03)
        if d >= 1:
            S.tube("wood_grey", (x, 0, 0), (x, h, 0), [(0.062, 0.058), (0.06, 0.056), (0.055, 0.05)], seg={2: 10, 1: 6}[d], up=(1, 0, 0), label="post", tile=0.7)
        else:
            S.box("wood_grey", (x, h / 2, 0), (0.055, h / 2, 0.055), grain=(0, 1, 0), label="post")
    for k, y in enumerate((0.32, 0.76, 1.2)):
        if d >= 1:
            S.tube("bamboo", (-L / 2, y, -0.075), (L / 2, y, -0.075), [0.026, 0.026], seg={2: 8, 1: 5}[d], up=(0, 1, 0), label="rail", tile=0.6, rings=2)
        else:
            S.box("bamboo", (0, y, -0.075), (L / 2, 0.026, 0.026), label="rail")
    nsl = {2: 28, 1: 14, 0: 8}[d]
    for k in range(nsl):
        x = -L / 2 + 0.1 + k * (L - 0.2) / (nsl - 1)
        top = 1.30 + rng.uniform(-0.04, 0.03)
        rr = {2: 0.019, 1: 0.024, 0: 0.05}[d]
        if d >= 1:
            S.tube("bamboo", (x, 0.02, 0.0), (x, top, 0.0), [rr, rr * 0.95, rr * 0.9] if d >= 2 else [rr, rr * 0.9], seg={2: 8, 1: 5}[d], up=(0, 0, 1), label="slat", tile=0.6)
        else:
            S.box("bamboo", (x, top / 2, 0.0), (rr, top / 2, 0.02), grain=(0, 1, 0), label="slat")
    if d >= 2:
        for y in (0.32, 0.76, 1.2):
            for k in range(0, nsl, 3):
                x = -L / 2 + 0.1 + k * (L - 0.2) / (nsl - 1)
                S.box("linen", (x, y, -0.035), (0.03, 0.03, 0.045), label="lashing")
        S.tube("bamboo", (-L / 2 + 0.02, 1.345, 0.0), (L / 2 - 0.02, 1.345, 0.0), [0.03, 0.03], seg=8, up=(0, 1, 0), label="cap rail", tile=0.6, rings=2)
        for x in (-L / 2 + 0.07, 0.0, L / 2 - 0.07):
            S.rbox("stone", (x, 0.04, 0.0), (0.12, 0.05, 0.12), r=0.03, label="base stone", seed=int(x * 7 + 9), tile=0.6)
    return S


# ------------------------------------------------------------------ handcart
def handcart(lod):
    d = {"lod0": 2, "lod1": 1, "lod2": 0}[lod]
    S = Scene("handcart_" + lod)
    R = 0.52; AX = 0.5          # wheel radius, axle height
    wx = 0.84
    seg = {2: 40, 1: 24, 0: 12}[d]; nsp = {2: 12, 1: 8, 0: 6}[d]
    S.tube("wood_frame", (-wx - 0.12, AX, 0), (wx + 0.12, AX, 0), [0.045, 0.045], seg=10 if d else 6, up=(0, 1, 0), label="axle", tile=0.5, rings=2)
    for sx in (-1, 1):
        x = sx * wx
        S.torus("wood_frame", (x, AX, 0), (1, 0, 0), R - 0.07, 0.045, seg=seg, rseg={2: 8, 1: 6, 0: 4}[d], label="felloe", tile=0.8)
        S.torus("iron", (x, AX, 0), (1, 0, 0), R - 0.02, 0.028, seg=seg, rseg={2: 8, 1: 6, 0: 4}[d], label="tyre", tile=0.5)
        S.tube("wood_frame", (x - 0.1, AX, 0), (x + 0.1, AX, 0), [0.075, 0.09, 0.09, 0.075], seg=10 if d else 6, up=(0, 1, 0), label="hub", tile=0.5)
        for k in range(nsp):
            a = 2 * np.pi * k / nsp + 0.1
            p0 = (x, AX + 0.07 * np.cos(a), 0.07 * np.sin(a)); p1 = (x, AX + (R - 0.1) * np.cos(a), (R - 0.1) * np.sin(a))
            S.tube("wood_frame", p0, p1, [0.022, 0.017], seg=6 if d else 4, up=(1, 0, 0), label="spoke", tile=0.5)
        S.tube("iron", (x + sx * 0.1, AX, 0), (x + sx * 0.135, AX, 0), [0.05, 0.05], seg=10 if d else 6, up=(0, 1, 0), label="axle nut", tile=0.3)
    # bed
    by = 0.74
    S.box("planks", (0, by, 0.35), (0.78, 0.025, 0.95), grain=(0, 0, 1), label="floor", tile=1.2)
    for sx in (-1, 1):
        S.box("wood_frame", (sx * 0.62, by - 0.08, 0.35), (0.045, 0.06, 1.05), grain=(0, 0, 1), label="bed beam")
        S.box("wood_frame", (sx * 0.5, AX + 0.14, 0), (0.05, 0.08, 0.3), grain=(0, 0, 1), label="axle block")
        S.box("planks", (sx * 0.8, by + 0.15, 0.35), (0.022, 0.13, 0.95), grain=(0, 0, 1), label="side board", tile=1.2)
    S.box("planks", (0, by + 0.15, -0.6), (0.8, 0.13, 0.022), grain=(1, 0, 0), label="tail board", tile=1.2)
    S.box("planks", (0, by + 0.12, 1.3), (0.8, 0.10, 0.022), grain=(1, 0, 0), label="front board", tile=1.2)
    for x in (-0.8, 0.8):
        for z in (-0.6, 1.3):
            S.box("wood_frame", (x, by + 0.12, z), (0.035, 0.14, 0.035), grain=(0, 1, 0), label="corner post")
    # shafts and cross grip
    for sx in (-1, 1):
        S.tube("wood_frame", (sx * 0.56, by - 0.08, -0.5), (sx * 0.5, 1.02, 2.75), [0.036, 0.03], seg=10 if d else 5, up=(1, 0, 0), label="shaft", tile=0.6, rings=2)
        S.box("wood_frame", (sx * 0.54, by - 0.17, 0.35), (0.04, 0.025, 0.35), label="shaft block")
    S.tube("wood_frame", (-0.5, 1.02, 2.75), (0.5, 1.02, 2.75), [0.03, 0.03], seg=8 if d else 4, up=(0, 1, 0), label="grip", tile=0.5, rings=2)
    S.tube("wood_frame", (-0.55, 0.9, 1.75), (0.55, 0.9, 1.75), [0.024, 0.024], seg=8 if d else 4, up=(0, 1, 0), label="spreader", tile=0.5, rings=2)
    # rear prop leg
    S.tube("wood_frame", (0.45, by - 0.1, -0.55), (0.52, 0.0, -0.95), [0.03, 0.03], seg=8 if d else 4, up=(1, 0, 0), label="prop leg", tile=0.5, rings=2)
    # cargo: straw rice bales (komedawara) and ropes
    for k, (x, z, yaw) in enumerate([(-0.42, 0.0, 0.0), (0.42, 0.0, 0.0), (-0.42, 0.7, 0.0), (0.42, 0.7, 0.0), (0.0, 0.34, 0.0)]):
        yb = by + 0.025 + (0.32 if k == 4 else 0.0)
        if k == 4 and d == 0: continue
        rad = [(0.19, 0.19), (0.215, 0.215), (0.225, 0.225), (0.215, 0.215), (0.19, 0.19)]
        S.tube("straw", (x, yb, z), (x, yb + 0.58, z), rad, seg=16 if d else 8, up=(1, 0, 0), grain_along=False, tile=0.7, label="rice bale")
        if d >= 1:
            for yy in (0.12, 0.29, 0.46):
                S.tube("linen", (x, yb + yy - 0.02, z), (x, yb + yy + 0.02, z), [(0.224, 0.224)] * 2, seg=16 if d else 8, up=(1, 0, 0), label="band")
    if d >= 2:
        for z in (-0.1, 0.8):
            S.box("linen", (0, by + 0.97, z), (0.8, 0.015, 0.02), label="rope")
    return S


# ------------------------------------------------------------------ straw bales
def bales(lod):
    d = {"lod0": 2, "lod1": 1, "lod2": 0}[lod]
    S = Scene("straw_bales_" + lod)
    hx, hy, hz = 0.46, 0.2, 0.23
    layout = [(-0.5, 0, -0.2, 0.0), (0.5, 0, -0.18, 0.05), (0.0, 0, 0.5, 1.5708), (-0.2, 0.4, -0.2, 0.04), (0.32, 0.4, 0.05, -0.2)]
    for k, (x, y, z, yaw) in enumerate(layout):
        A = roty(yaw).T
        S.rbox("straw", (x, y + hy, z), (hx, hy, hz), r=0.06, axes=A, seed=k, label="bale", tile=0.9)
        if d >= 1:
            for t in (-0.22, 0.22):
                c = np.array([x, y + hy, z]) + A[0] * t
                S.box("linen", c, (0.012, hy + 0.012, hz + 0.012), axes=A, label="twine")
    # two upright rice-straw bales (komedawara) beside the stack
    for k, (x, z) in enumerate([(1.1, 0.55), (0.8, 0.95)]):
        rad = [(0.19, 0.19), (0.215, 0.215), (0.225, 0.225), (0.215, 0.215), (0.19, 0.19)]
        S.tube("straw", (x, 0, z), (x, 0.58, z), rad, seg=16 if d else 8, up=(1, 0, 0), grain_along=False, tile=0.7, label="rice bale")
        if d >= 1:
            for yy in (0.12, 0.29, 0.46):
                S.tube("linen", (x, yy - 0.02, z), (x, yy + 0.02, z), [(0.224, 0.224)] * 2, seg=16 if d else 8, up=(1, 0, 0), label="band")
    return S


ASSETS = {"nobori": nobori, "fence": fence, "handcart": handcart, "straw_bales": bales}

if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    names = sys.argv[2:] or list(ASSETS)
    for n in names:
        for lod in ("lod0", "lod1", "lod2"):
            S = ASSETS[n](lod)
            size = S.write(os.path.join(out, f"{n}_{lod}.glb"))
            print(n, lod, S.report(), f"{size/1e6:.1f} MB", flush=True)
