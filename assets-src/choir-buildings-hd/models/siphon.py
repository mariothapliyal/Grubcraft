"""Siphon (2 x 2): a pewter tripod over a violet Marrow well, a long quartz needle hanging into the vein, a violet canister above the hub."""
from cparts import *


def build():
    B = Building('siphon', 'main', 2048, chunks=8)
    base(B, 0.98, 0.32, 0, 0.17, seed=1, per=0.55)
    B.add(ring_blocks(ngon(0.70, 10, 0.3), ngon(0.50, 10, 0.3), 0.16, 0.42, 'stone', seed=8, per=0.45, bev=0.03, chips=2), '1234', keep=1)
    B.add(ring_bars(ngon(0.60, 10, 0.3), 0.43, 0.10, 0.045, 'pewter', seed=3), '234'); B.add(ring_bars(ngon(0.60, 10, 0.3), 0.448, 0.05, 0.03, 'team', seed=3), '234', keep=2)
    B.add(block(ngon(0.51, 10, 0.3), 0.16, 0.36, 'violet', bev=0), '234', keep=3); B.add(block(ngon(0.51, 10, 0.3), 0.16, 0.24, 'smoke', bev=0), '1', keep=2)
    for i in range(3):
        a = -math.pi / 2 + TAU * (i + 0.5) / 3; d = V(math.cos(a), math.sin(a), 0); P = [d * r + V(0, 0, z) for r, z in ((0.80, 0.14), (0.78, 0.5), (0.68, 1.05), (0.50, 1.65), (0.30, 2.15), (0.16, 2.42))]
        t = np.linspace(0, 5, 16); path = [np.array([np.interp(q, range(6), [p[k] for p in P]) for k in range(3)]) for q in t]
        path = [path[0]] + [(path[k - 1] + 2 * path[k] + path[k + 1]) / 4 for k in range(1, 15)] + [path[-1]]
        B.add(sweep(path, prof(0.16, 0.20), 'pewter', up=d, wave=0.26, nodes=3, scale=np.linspace(1.15, 0.8, 16), seed=i, step=(2, 4, 8)), '234', keep=3, cut={'2': ((0, 0, 1), 1.3)})
        s = np.cross(d, (0, 0, 1)); B.add(block(rect(0.34, 0.34), 0.12, 0.30, 'pewter_dark', bev=0.04, R=rot((0, 0, 1), a), t=d * 0.80), '234')
        B.add(bar(d * 0.79 + V(0, 0, 0.72), d * 0.72 + V(0, 0, 1.18), 0.11, 0.035, 'team', up=d, bev=0.006), '34', keep=2)
        a2 = a + TAU / 3; d2 = V(math.cos(a2), math.sin(a2), 0); B.add(bar(d * 0.66 + V(0, 0, 1.1), d2 * 0.66 + V(0, 0, 1.1), 0.05, 0.07, 'pewter_dark'), '34', keep=1)
        cluster(B, d * 0.90 + V(0, 0, 0.16), 0.62, 0.095, out=d, n=9, seed=30 + i * 9, tilt=0.1, looks='34')
    B.add(lathe((0, 0, 2.30), [(0.05, -0.04), (0.24, 0), (0.28, 0.08), (0.28, 0.24), (0.2, 0.32), (0.13, 0.36), (0.02, 0.37)], 'pewter', n=20), '34', keep=2)
    B.add(hoop((0, 0, 2.46), 0.29, 0.03, 0.07, 'team', n=20), '34', keep=1)
    B.add(body(0.42, 1.25, 2.1, 2.4, 0.15, 21, 'frost', r1=0.12), '4', keep=2); B.add(body(0.9, 1.4, 2.1, 2.4, 0.13, 21, 'unlit'), '3')
    for i in range(5):
        a = i * TAU / 5; B.add(body(1.0 + 0.1 * (i % 2), 1.4, 1.95, 2.3, 0.05, 25 + i, 'smoke', c=(0.15 * math.cos(a), 0.15 * math.sin(a))), '4')
    for z, r in ((1.0, 0.26), (1.45, 0.24)): B.add(hoop((0, 0, z), r, 0.03, 0.045, 'pewter', axis=(0.15, 0.1, 1), n=24, step=(2, 4, 4)), '4')
    B.add(shard((0, 0, 3.12), (0, 0, 1), 0.72, 0.21, 40, 'violet', sides=6, up=0.5, chips=2), '4x', keep=3)
    for ax, r in (((0.2, 0.2, 1), 0.31), ((-0.5, 0.3, 0.9), 0.38)): B.add(hoop((0, 0, 3.12), r, 0.028, 0.04, 'pewter', axis=ax, n=28, step=(2, 4, 4)), '4x', keep=1)
    for k, (x, y, l) in enumerate(((-0.74, 0.70, 1.35), (0.78, 0.66, 0.95), (0.80, -0.72, 0.5), (-0.80, -0.70, 0.55))):
        cluster(B, (x, y, 0.16), l, 0.15 if l > 0.7 else 0.09, out=(x, y), n=11, seed=100 + 20 * k, tilt=0.10, cut={'3': ((0, 0, 1), 0.16 + l * 0.45)}, mat='frost' if k % 2 else 'smoke', small='frost')
    seeds(B, 0.9, 0.17, n=90, seed=4, lo=0.8, size=0.17)
    hover(B, 0.72, 2.1, n=6, size=0.32, looks='4x', seed=8, dz=0.6, mat='violet', w=0.17)
    for s in (-1, 1): B.add(team_tri((s * 0.80, -0.84, 0.95), 0.16, (s * 0.35, -0.75, 0.75)), '4x', keep=1)
    site(B, 0.95, 0.17, seed=3, sc=0.6); lattice(B, 0.86, 0.2, 2.6, n=3, looks='2', hoops=(1.1, 1.95), ph=0.5); lattice(B, 0.86, 0.35, 3.3, n=3, looks='3', hoops=(2.0, 2.9)); hover(B, 0.45, 1.9, n=7, size=0.3, looks='2', seed=50)
    B.hit((0.55, 0.1, 2.3), 0.8); B.hit((-0.8, 0.75, 1.0), 0.5); B.hit((0.9, -0.75, 0.3), 0.42)
    rubble(B, [(0.7, -0.6, 0.35), (-0.6, 0.75, 0.3), (0.45, 0.6, 0.3)], seed=5, n=10, size=0.25); fallen(B, (0.45, -0.95, 0.32), (0.88, 0.1, 0.35), 0.11, seed=8, mat='violet'); fallen(B, (-0.5, -0.85, 0.27), (0.25, -0.80, 0.30), 0.10, seed=9)
    return B
