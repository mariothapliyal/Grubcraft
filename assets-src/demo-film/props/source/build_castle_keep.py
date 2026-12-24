"""Castle keep (tenshu) on a curved stone base (ishigaki), for the middle and far distance. About 30 x 24 m footprint at the
foot of the base, 25 m tall. Three tiers with hip roofs of grey tiles, white plaster walls, a small corner turret, gilt ridge
ends. Y-up metres, closed solids; the keep faces +Z. Usage: python build_castle_keep.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, TILE, trans, roty

TILE.update({"ishigaki": 14.0, "stone": 14.0})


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


def base_dims(t, A0=15.0, B0=12.0, A1=11.4, B1=8.4):
    f = (1 - t) ** 2.4
    return A1 + (A0 - A1) * f, B1 + (B0 - B1) * f, 0.5 + 1.2 * f


def ishigaki(S, A0=15.0, B0=12.0, A1=11.4, B1=8.4, H=10.0):
    """Stone base whose walls curve: nearly vertical at the top, flaring out at the foot (sori), fitted blocks with big corner stones."""
    secs = []
    for k in range(25):
        t = k / 24
        a, b, r = base_dims(t, A0, B0, A1, B1)
        secs.append(ring_for(a, b, r, t * H, n=3))
    S.loft("ishigaki", np.array(secs), label="ishigaki", smooth_deg=70)
    # long-and-short cornerstones (sanzumi): alternating courses along the four curved corners
    rng = np.random.default_rng(5)
    n_course = 17
    for i in range(n_course):
        t = (i + 0.5) / n_course
        a, b, r = base_dims(t, A0, B0, A1, B1)
        hy = H / n_course / 2 * 0.93
        for sx, sz, ang in ((1, 1, 45), (-1, 1, 135), (-1, -1, 225), (1, -1, 315)):
            ca = np.radians(ang)
            c = np.array([sx * (a - r) + r * np.cos(ca) * 0.97, t * H, sz * (b - r) + r * np.sin(ca) * 0.97])
            long_x = (i + (sx > 0)) % 2 == 0
            hx, hz = (1.05, 0.55) if long_x else (0.55, 1.05)
            hx *= rng.uniform(0.9, 1.1); hz *= rng.uniform(0.9, 1.1)
            c = c + np.array([(sx * (hx - 0.5) * 0.5) if long_x else 0, 0, 0 if long_x else sz * (hz - 0.5) * 0.5]) * 0.0
            S.rbox("ishigaki", (c[0], c[1], c[2]), (hx, hy, hz), r=0.09, seed=i * 4 + int(sx + 2 * sz + 3), label="cornerstone", tile=5.0)
    # low plastered parapet wall round the rim (the platform stays stone)
    top = H
    for sz in (1, -1):
        S.rbox("plaster_white", (0, top + 0.5, sz * (B1 - 0.35)), (A1 - 0.3, 0.5, 0.26), r=0.04, label="parapet", tile=3.0)
        S.rbox("tiles", (0, top + 1.08, sz * (B1 - 0.35)), (A1 - 0.2, 0.1, 0.42), r=0.04, label="parapet cap", tile=1.5)
    for sx in (1, -1):
        S.rbox("plaster_white", (sx * (A1 - 0.35), top + 0.5, 0), (0.26, 0.5, B1 - 0.3), r=0.04, label="parapet", tile=3.0)
        S.rbox("tiles", (sx * (A1 - 0.35), top + 1.08, 0), (0.42, 0.1, B1 - 0.2), r=0.04, label="parapet cap", tile=1.5)


def hip_roof(S, y0, a, b, over, h, eave_up=0.0, label="roof"):
    """Hip roof of tiles. Eaves reach (a+over, b+over) at y0; ridge at y0+h. Concave slope (steeper toward the ridge), corners that
    lift up, thin eaves."""
    A0 = a + over; B0 = b + over
    secs = []
    K = 18
    for k in range(K + 1):
        t = k / K
        A = A0 - B0 * t * 0.995; B = max(B0 * (1 - t * 0.995), 0.04)
        A = max(A, B + 0.02)
        y = y0 + h * (t ** 1.1)
        ring = ring_for(A, B, 0.25 * (1 - t) + 0.02, y, n=3)
        # lift the four corners of the eave, fading toward the ridge
        d = np.minimum(np.hypot(np.abs(ring[:, 0]) - A, np.abs(ring[:, 2]) - B), 99.0)
        ring[:, 1] += (0.55 + eave_up) * np.exp(-(d / 2.2) ** 2) * (1 - t) ** 1.6
        secs.append(ring)
    # thin eave face
    low = ring_for(A0, B0, 0.27, y0 - 0.16, n=3)
    d = np.hypot(np.abs(low[:, 0]) - A0, np.abs(low[:, 2]) - B0)
    low[:, 1] += (0.55 + eave_up) * np.exp(-(d / 2.2) ** 2)
    secs.insert(0, low)
    S.loft("tiles", np.array(secs), label=label, smooth_deg=60)
    return y0 + h


def gable(S, y_base, z_front, L, w, h, label="gable"):
    """Triangular gable (chidori/irimoya) facing +Z: white plaster end with a tiled roof over it."""
    with S.at(trans(0, y_base, z_front) @ roty(-np.pi / 2)):
        # local +x runs toward -z (into the roof); prism profile in (y, z) is the triangle seen from the front
        S.prism("plaster_white", [(0.0, -w), (0.0, w), (h, 0.0)], -0.25, L, label=label + " wall")
        for sg in (-1, 1):
            d = np.array([-h, sg * w]); d = d / np.linalg.norm(d)      # down the slope in (y,z)
            n = np.array([w, sg * h]); n = n / np.linalg.norm(n)       # outward normal
            ln = np.hypot(h, w) + 0.5
            mid = np.array([h / 2, sg * w / 2]) + n * 0.14 - d * 0.0
            ax = np.array([[1, 0, 0], [0, n[0], n[1]], [0, d[0], d[1]]], float)
            S.rbox("tiles", (L / 2 - 0.05, mid[0], mid[1]), ((L + 0.9) / 2, 0.11, ln / 2), r=0.04, axes=ax, label=label + " roof", tile=2.0)


def tier(S, y0, a, b, h, windows=3, sink=0.0):
    yb = y0; hh = h; y0 -= sink; h += sink
    """White plaster tier with dark base board, timber frames and shuttered windows."""
    S.rbox("plaster_white", (0, y0 + h / 2, 0), (a, h / 2, b), r=0.12, label="tier wall", tile=3.0)
    S.rbox("wood_frame", (0, yb + 0.35, 0), (a + 0.12, 0.35, b + 0.12), r=0.05, label="base board", tile=2.0)
    S.rbox("wood_frame", (0, y0 + h - 0.2, 0), (a + 0.1, 0.2, b + 0.1), r=0.05, label="eave beam", tile=2.0)
    wh = 0.5 * hh
    for side, (ax, half_along, depth) in enumerate(((0, a, b), (1, b, a))):
        for sg in (1, -1):
            for i in range(windows if ax == 0 else max(2, windows - 1)):
                c = (i - (windows - 1) / 2 if ax == 0 else i - (max(2, windows - 1) - 1) / 2) * (2 * half_along / (windows + 0.4))
                p = (c, yb + hh * 0.55, sg * (depth + 0.02)) if ax == 0 else (sg * (depth + 0.02), yb + hh * 0.55, c)
                half = (0.55, wh * 0.38, 0.07) if ax == 0 else (0.07, wh * 0.38, 0.55)
                S.box("wood_frame", p, half, label="window")
                # shutter slats (dark vertical bars)
    return y0 + h


def fish(S, x, y, sgn):
    """Small roof-fish ornament (shachihoko): a gilt fish standing on its head with the tail curling up and outward."""
    K = 26
    ts = np.linspace(0, 1, K)
    pts = np.array([[x + sgn * (0.12 * t + 0.95 * t ** 3), y + 1.9 * t, 0.0] for t in ts])
    rad = 0.40 * np.sin(np.pi * np.clip(0.18 + 0.9 * ts, 0, 1)) ** 0.5 + 0.03
    rad[0] = 0.26
    T = np.gradient(pts, axis=0); T /= np.linalg.norm(T, axis=1, keepdims=True)
    N = np.cross(T[0], [0, 0, 1.0]); N /= np.linalg.norm(N)
    secs = []
    for k in range(K):
        N = N - T[k] * (N @ T[k]); N /= np.linalg.norm(N)
        B = np.cross(T[k], N)
        ang = np.linspace(0, 2 * np.pi, 10, endpoint=False)
        secs.append(pts[k] + N[None] * (rad[k] * 0.8 * np.cos(ang))[:, None] + B[None] * (rad[k] * np.sin(ang))[:, None])
    S.loft("gilt", np.array(secs), label="roof fish", smooth_deg=75)
    # dorsal fins
    for k in (5, 9, 13):
        S.tube("gilt", pts[k] + [0, 0, 0.28], pts[k] + [sgn * 0.2, 0.28, 0.34], [0.07, 0.007], seg=6, label="fin")


def build():
    S = Scene("castle_keep")
    H = 10.0
    ishigaki(S, H=H)
    y = H + 1.0
    y1 = tier(S, y, 8.4, 6.4, 4.6, windows=5)
    top1 = hip_roof(S, y1, 8.4, 6.4, 2.0, 3.9, label="roof 1")
    # front gable on the lower roof
    gable(S, y1 + 0.6, 6.4 + 2.0 - 0.9, 7.6, 2.6, 2.9, label="gable 1")
    y2 = tier(S, top1 - 2.0, 5.7, 4.3, 4.0, windows=4, sink=1.2)
    top2 = hip_roof(S, y2, 5.7, 4.3, 1.7, 3.2, label="roof 2")
    y3 = tier(S, top2 - 1.6, 3.6, 2.7, 3.2, windows=3, sink=1.2)
    top3 = hip_roof(S, y3, 3.6, 2.7, 1.5, 2.9, label="roof 3")
    gable(S, y3 + 0.45, 2.7 + 1.5 - 0.6, 3.6, 1.5, 1.9, label="gable 3")
    rl = 3.6 - 2.7
    fish(S, -(rl + 0.35), top3 - 0.25, -1); fish(S, rl + 0.35, top3 - 0.25, 1)
    # corner turret on the platform
    cx, cz = -9.0, 5.9
    S.rbox("plaster_white", (cx, H + 1.0 + 1.8, cz), (2.1, 1.8, 1.8), r=0.1, label="turret wall", tile=3.0)
    S.rbox("wood_frame", (cx, H + 1.0 + 0.3, cz), (2.2, 0.3, 1.9), r=0.05, label="turret board", tile=2.0)
    A0, B0 = 2.1 + 1.2, 1.8 + 1.2
    secs = []
    for k in range(15):
        t = k / 14
        A = A0 - B0 * t * 0.995; B = max(B0 * (1 - t * 0.995), 0.04)
        ring = ring_for(max(A, B + 0.02), B, 0.2 * (1 - t) + 0.02, H + 1.0 + 3.6 + 1.7 * t ** 1.25, n=2, cx=cx, cz=cz)
        d = np.hypot(np.abs(ring[:, 0] - cx) - A, np.abs(ring[:, 2] - cz) - B)
        ring[:, 1] += 0.8 * np.exp(-(d / 2.0) ** 2) * (1 - t) ** 1.6
        secs.append(ring)
    secs.insert(0, ring_for(A0, B0, 0.22, H + 1.0 + 3.6 - 0.15, n=2, cx=cx, cz=cz))
    S.loft("tiles", np.array(secs), label="turret roof", smooth_deg=60)
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build()
    size = S.write(os.path.join(out, "castle_keep.glb"))
    print(S.report(), f"{size/1e6:.2f} MB")
