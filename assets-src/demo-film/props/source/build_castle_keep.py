"""Castle keep (tenshu) on a curved stone base (ishigaki), for the middle and far distance. About 30 x 24 m footprint at the
foot of the base, 25 m tall. Three tiers with hip roofs of grey tiles, white plaster walls, a small corner turret, gilt ridge
ends. Y-up metres, closed solids; the keep faces +Z. Usage: python build_castle_keep.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, TILE

TILE.update({"stone": 2.4})


def rring(a, b, r, y, n=4, cx=0.0, cz=0.0):
    """Rounded-rectangle ring (counter-clockwise seen from above) of half extents a (x), b (z)."""
    pts = []
    r = min(r, a * 0.99, b * 0.99)
    for (sx, sz, a0) in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)):
        for k in range(n + 1):
            t = np.radians(a0 + 90 * k / n)
            pts.append((cx + sx * (a - r) + r * np.cos(t) * 1 - (0 if True else 0) * 0, cz + sz * (b - r) + r * np.sin(t)))
    return np.array([[x, y, z] for x, z in pts])


def ring_for(a, b, r, y, n=4, cx=0.0, cz=0.0):
    pts = []
    r = min(r, a * 0.99, b * 0.99)
    centres = [(a - r, b - r, 0), (-(a - r), b - r, 90), (-(a - r), -(b - r), 180), (a - r, -(b - r), 270)]
    for ccx, ccz, a0 in centres:
        for k in range(n + 1):
            t = np.radians(a0 + 90 * k / n)
            pts.append((cx + ccx + r * np.cos(t), cz + ccz + r * np.sin(t)))
    return np.array([[x, y, z] for x, z in pts])


def ishigaki(S, A0=15.0, B0=12.0, A1=11.4, B1=8.4, H=10.0):
    """Stone base whose walls curve: nearly vertical at the top, flaring out at the foot (sori)."""
    secs = []
    for k in range(17):
        t = k / 16
        f = (1 - t) ** 2.4
        a = A1 + (A0 - A1) * f; b = B1 + (B0 - B1) * f
        r = 0.5 + 1.2 * f
        secs.append(ring_for(a, b, r, t * H, n=3))
    S.loft("stone", np.array(secs), label="ishigaki", smooth_deg=70)
    # parapet wall round the top of the base
    S.loft("plaster_white", np.array([ring_for(A1 - 0.1, B1 - 0.1, 0.6, H - 0.2, n=3), ring_for(A1 - 0.1, B1 - 0.1, 0.6, H + 0.9, n=3)]), label="parapet", smooth_deg=70)


def hip_roof(S, y0, a, b, over, h, eave_up=0.0, label="roof"):
    """Hip roof of tiles. Eaves reach (a+over, b+over) at y0; ridge at y0+h. Slightly concave with an upturned corner."""
    A0 = a + over; B0 = b + over
    s = B0 / h                                   # ridge when B reaches ~0
    secs = []
    for k in range(15):
        t = k / 14
        A = A0 - B0 * t * 0.995; B = max(B0 * (1 - t * 0.995), 0.04)
        y = y0 + h * (t ** 0.8) * 0.95 + (eave_up * (1 - t) ** 3)
        secs.append(ring_for(max(A, B + 0.02), B, 0.25 * (1 - t) + 0.02, y, n=2))
    # a short vertical eave face so the roof has thickness
    secs.insert(0, ring_for(A0, B0, 0.27, y0 - 0.45, n=2))
    S.loft("tiles", np.array(secs), label=label, smooth_deg=60)
    return y0 + h * 0.95


def tier(S, y0, a, b, h, windows=3):
    """White plaster tier with dark base board, timber frames and shuttered windows."""
    S.rbox("plaster_white", (0, y0 + h / 2, 0), (a, h / 2, b), r=0.12, label="tier wall", tile=3.0)
    S.rbox("wood_frame", (0, y0 + 0.35, 0), (a + 0.12, 0.35, b + 0.12), r=0.05, label="base board", tile=2.0)
    S.rbox("wood_frame", (0, y0 + h - 0.2, 0), (a + 0.1, 0.2, b + 0.1), r=0.05, label="eave beam", tile=2.0)
    wh = 0.5 * h
    for side, (ax, half_along, depth) in enumerate(((0, a, b), (1, b, a))):
        for sg in (1, -1):
            for i in range(windows if ax == 0 else max(2, windows - 1)):
                c = (i - (windows - 1) / 2 if ax == 0 else i - (max(2, windows - 1) - 1) / 2) * (2 * half_along / (windows + 0.4))
                p = (c, y0 + h * 0.55, sg * (depth + 0.02)) if ax == 0 else (sg * (depth + 0.02), y0 + h * 0.55, c)
                half = (0.55, wh * 0.38, 0.07) if ax == 0 else (0.07, wh * 0.38, 0.55)
                S.box("wood_frame", p, half, label="window")
                # shutter slats (dark vertical bars)
    return y0 + h


def shachi(S, x, y):
    """Gilt ridge-end ornament: a tapering fish-like finial."""
    prof = [(0.0, 0.0), (0.28, 0.0), (0.34, 0.25), (0.26, 0.7), (0.18, 1.1), (0.22, 1.45), (0.10, 1.75), (0.012, 1.95), (0.0, 1.95)]
    prof = [(max(r, 0.012), yy) for r, yy in prof][:-1]
    poly = [(r, yy) for r, yy in prof] + [(0.012, 0.0)]
    S.lathe("gilt", poly, seg=16, label="shachihoko", tile=0.8) if False else None
    S.tube("gilt", (x, y, 0), (x, y + 0.9, 0), [(0.26, 0.26), (0.34, 0.34), (0.2, 0.2)], seg=12, label="shachi body")
    S.tube("gilt", (x, y + 0.9, 0), (x + (0.35 if x > 0 else -0.35), y + 1.9, 0), [0.2, 0.01], seg=10, label="shachi tail")


def build():
    S = Scene("castle_keep")
    H = 10.0
    ishigaki(S, H=H)
    y = H + 0.9
    # first tier (large), roof
    y = tier(S, y, 7.0, 5.4, 4.6, windows=4)
    y = hip_roof(S, y, 7.0, 5.4, 2.0, 2.6, eave_up=0.5, label="roof 1")
    y -= 0.6
    y = tier(S, y, 5.0, 3.7, 4.0, windows=3)
    y = hip_roof(S, y, 5.0, 3.7, 1.7, 2.2, eave_up=0.45, label="roof 2")
    y -= 0.5
    y = tier(S, y, 3.1, 2.3, 3.2, windows=2)
    ytop = hip_roof(S, y, 3.1, 2.3, 1.5, 2.0, eave_up=0.4, label="roof 3")
    rl = 3.1 - 2.3
    shachi(S, -(rl + 0.4), ytop - 0.1); shachi(S, rl + 0.4, ytop - 0.1)
    # corner turret (yagura) on the base
    cx, cz = -9.0, 6.2
    S.rbox("plaster_white", (cx, H + 0.9 + 1.8, cz), (2.1, 1.8, 1.8), r=0.1, label="turret wall", tile=3.0)
    S.rbox("wood_frame", (cx, H + 0.9 + 0.3, cz), (2.2, 0.3, 1.9), r=0.05, label="turret board", tile=2.0)
    # turret roof: build around origin and place by shifting the rings
    A0, B0 = 2.1 + 1.2, 1.8 + 1.2
    secs = []
    for k in range(13):
        t = k / 12
        A = A0 - B0 * t * 0.995; B = max(B0 * (1 - t * 0.995), 0.04)
        yy = H + 0.9 + 3.6 + 1.7 * (t ** 0.8) * 0.95 + 0.35 * (1 - t) ** 3
        secs.append(ring_for(max(A, B + 0.02), B, 0.2 * (1 - t) + 0.02, yy, n=2, cx=cx, cz=cz))
    secs.insert(0, ring_for(A0, B0, 0.22, H + 0.9 + 3.6 - 0.4, n=2, cx=cx, cz=cz))
    S.loft("tiles", np.array(secs), label="turret roof", smooth_deg=60)
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build()
    size = S.write(os.path.join(out, "castle_keep.glb"))
    print(S.report(), f"{size/1e6:.2f} MB")
