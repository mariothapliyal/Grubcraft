"""Sanctum of Echoes (3 x 3): a ring of tall mirror shards leaning over a low crystal shrine; above its pewter dais floats the crown
gem that is a hero's echo."""
from cparts import *
from models.harmonics_lab import shrine


def build():
    B = Building('sanctum-of-echoes', 'main', 4096, chunks=10); base(B, 1.46, 0.45, 0, 0.22, seed=1, per=0.55, inset=0.38); steps(B, 0.95, -1.2, 0.22, n=2, run=0.15, seed=5)
    zt = shrine(B, 0.70, 0.29, 0.22, 1.18, seed=510, door='violet', dw=0.46, dh=0.96, windows=True, roof=0.34)
    B.add(ring_blocks(ngon(0.42, 8), ngon(0.2, 8), zt, zt + 0.12, 'pewter_dark', seed=4, per=0.4, bev=0.02, brk='break_metal'), '34', keep=1); B.add(ring_bars(ngon(0.36, 8), zt + 0.13, 0.10, 0.05, 'team'), '34', keep=2); B.add(block(ngon(0.31, 8), zt, zt + 0.115, 'violet', bev=0), '4', keep=1)
    z = zt + 0.85
    B.add(shard((0, 0, z), (0, 0, 1), 0.95, 0.30, 5, 'violet', sides=7, up=0.42, chips=3), '4x', keep=3); B.add(shard((0, 0, z), (0, 0, 1), 0.9, 0.28, 5, 'unlit', sides=7, up=0.42), '3d', keep=1)
    B.add(hoop((0, 0, z - 0.03), 0.43, 0.06, 0.12, 'pewter', n=36, step=(2, 4, 6), wave=0.18), '4x', keep=2)
    for i in range(8): a = i * TAU / 8; d = V(math.cos(a), math.sin(a), 0); B.add(crystal(d * 0.43 + V(0, 0, z + 0.02), d * 0.35 + V(0, 0, 1), 0.36 if i % 2 else 0.24, 0.05, 70 + i, 'violet' if i % 2 else 'frost', chips=0), '4x')
    n = 8
    for i in range(n):      # the mirrors
        a = -math.pi / 2 + 0.62 + (TAU - 1.24) * i / (n - 1); d = V(math.cos(a), math.sin(a), 0); s = np.cross((0, 0, 1), d); p = d * 1.20 + V(0, 0, 0.18); h = 2.55 + 0.35 * math.sin(a) + 0.25 * (i % 2); ax = unit(V(0, 0, 1) - d * 0.075)
        R = np.stack([s, d - ax * (d @ ax), ax], 1); R[:, 1] = unit(R[:, 1]); w = 0.21
        pl = [(V(0, 1, 0), 0.065, 3), (V(0, -1, 0), 0.065, 3), (unit((1, 0.0, 0.03)), w, 3), (unit((-1, 0, 0.05)), w, 3), (V(0, 0, -1), 0, 3)]
        for sx, q in ((1, 0.42 + 0.1 * (i % 3)), (-1, 0.75)): m = unit(V(sx, 0, q)); pl.append((m, m @ V(0, 0, h), 3))
        for sx in (-1, 1):
            for sy in (-1, 1): m = unit(V(sx, sy * 1.2, 0)); pl.append((m, m @ V(sx * w, sy * 0.065, 0) - 0.035, 1))
        for k in range(3): g = np.random.RandomState(i * 7 + k); m = unit(V(g.choice([-1, 1]), g.uniform(-.4, .4), g.uniform(-.05, .05))); pl.append((m, m @ V(np.sign(m[0]) * w, 0, g.uniform(0.6, 2.0)) - 0.03, 0))
        B.add(Convex(xf_planes(pl, R, p), 'frost', axis=ax, seed=600 + i), '34', keep=3 if i % 2 == 0 else 2, cut={'3': (ax, ax @ p + h * (0.5 + 0.08 * (i % 3)))})
        B.add(block(rect(0.52, 0.26), 0, 0.30, 'pewter_dark', bev=0.03, R=R, t=p - V(0, 0, 0.02), brk='break_metal', seed=i), '234', keep=1); B.add(bar(p + d * 0.12 - s * 0.2 + V(0, 0, 0.14), p + d * 0.12 + s * 0.2 + V(0, 0, 0.14), 0.09, 0.03, 'team', up=d), '234', keep=1)
        B.add(sweep([p + R @ V(sx * (w + 0.03), 0, zz) for sx, zz in ((-1, 0.2), (-1, 0.6), (-1, 1.0), (-1, 1.3))], prof(0.05, 0.09), 'pewter', up=d, step=(1, 3, 3)), '34'); B.add(sweep([p + R @ V((w + 0.03), 0, zz) for zz in (0.2, 0.6, 1.0, 1.3)], prof(0.05, 0.09), 'pewter', up=d, step=(1, 3, 3)), '34')
        B.add(shard(p + ax * (h + 0.42), (0, 0, 1), 0.32, 0.07, 640 + i, 'violet'), '4x')
        cluster(B, d * 1.33 + s * 0.24 + V(0, 0, 0.2), 0.42, 0.07, out=d, n=6, seed=700 + i * 9, looks='34')
    for k, (x, y, l) in enumerate(((1.26, 1.26, 0.8), (1.28, -1.24, 0.5), (-1.26, -1.22, 0.55), (-1.25, 1.25, 0.95))): cluster(B, (x, y, 0.2), l, 0.13, out=(x, y), n=11, seed=100 + 20 * k, tilt=0.12, cut={'3': ((0, 0, 1), 0.2 + l * 0.45)}, mat='frost' if k % 2 else 'violet' if k == 2 else 'smoke')
    seeds(B, 1.36, 0.22, n=110, seed=9, keepout=lambda x, y: y < -1.0 and abs(x) < 0.6, lo=0.84); tray(B, -0.62, -1.34, 0.22, h=0.62); tray(B, 0.62, -1.34, 0.22, h=0.62, seed=2)
    site(B, 1.35, 0.22, seed=1, sc=0.8); growing(B, (0, 0, 0.2), 0.9, 0.17, n=7, seed=7, looks='1'); lattice(B, 1.1, 0.3, 2.3, n=3, looks='2', hoops=(1.3, 2.0)); lattice(B, 0.7, 1.7, 3.6, n=3, looks='3', hoops=(2.5, 3.2)); hover(B, 0.7, 1.8, n=9, size=0.4, looks='2', seed=50, mat='unlit')
    B.hit((0.95, -0.8, 2.3), 0.85); B.hit((-1.1, 0.7, 2.5), 0.75); B.hit((0.4, 0.1, 1.9), 0.5); B.hit((1.35, 1.3, 0.8), 0.5)
    rubble(B, [(0.95, -1.05, 0.35), (-1.2, 0.6, 0.3), (1.2, 0.9, 0.3), (0.0, -1.2, 0.3)], seed=5, n=12, size=0.3); fallen(B, (0.15, -1.25, 0.32), (1.25, -0.75, 0.38), 0.17, seed=81); fallen(B, (-1.3, -0.5, 0.36), (-1.2, 0.5, 0.5), 0.15, seed=83)
    return B
