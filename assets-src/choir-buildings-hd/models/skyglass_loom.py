"""Skyglass Loom (3 x 3): two tall fork uprights strung with threads of light, glass cloth growing on the lower beam, a pair of glass
wings hovering above, newly woven; a crystal mill house behind, spools in front."""
from cparts import *


def build():
    B = Building('skyglass-loom', 'main', 4096, chunks=10); base(B, 1.46, 0.36, 0, 0.22, seed=1, per=0.55, inset=0.38); steps(B, 0.9, -1.22, 0.22, n=2, run=0.14, seed=5)
    yb = -0.30; X = 1.02
    for s in (-1, 1):
        B.add(block(rect(0.40, 0.62, s * X, yb), 0.2, 0.42, 'pewter_dark', bev=0.03), '234', keep=1); R = rot((0, 0, 1), math.pi / 2)
        B.add(fork((s * X, yb, 0.40), 3.0, 0.34, 0.11, 0.17, 'pewter', yaw=math.pi / 2, stem=0.06, n=10, wave=0.26, step=(2, 3, 6))[0], '234', keep=3, cut={'2': ((0, 0, 1), 1.6)})
        for t in (-0.17, 0.17): B.add(crystal((s * X, yb + t, 3.36), (0, 0, 1), 0.34, 0.085, 20 + s, 'frost'), '34')
        for z in (1.25, 2.1, 3.1): B.add(ring_bars(rect(0.22, 0.52, s * X, yb), z, 0.045, 0.08, 'pewter_dark'), '34')
        B.add(bar((s * (X + 0.10), yb, 1.4), (s * (X + 0.10), yb, 2.0), 0.24, 0.035, 'team', up=(s, 0, 0)), '34', keep=2)
        B.add(shard((s * X, yb, 3.95), (0, 0, 1), 0.38, 0.09, 24 + s, 'core'), '4x', keep=1)
    for z, r in ((1.02, 0.15), (3.0, 0.11)):      # beams
        B.add(lathe((-X - 0.16, yb, z), [(0.02, 0), (r * 0.7, 0.01), (r * 0.7, 0.10), (r * 1.35, 0.12), (r * 1.35, 0.2), (r, 0.24), (r, 0.7), (r, 1.18), (r, 1.66), (r, 2.12), (r * 1.35, 2.16), (r * 1.35, 2.24), (r * 0.7, 2.26), (r * 0.7, 2.35), (0.02, 2.36)], 'pewter', n=14, axis=(1, 0, 0), step=(1, 1, 2)), '34', keep=3)
    B.add(bar((-0.92, yb - 0.02, 2.35), (0.92, yb - 0.02, 2.35), 0.07, 0.10, 'pewter_dark'), '34', keep=1)      # reed
    for i in range(19):
        x = -0.84 + 1.68 * i / 18; B.add(bar((x, yb, 1.6), (x, yb, 2.95), 0.022, 0.022, 'core', up=(0, 1, 0), bev=0, brk='break_glass'), '4', keep=2 if i % 3 == 0 else 0)
        if i % 3 == 0: B.add(bar((x, yb, 1.05), (x, yb, 2.95), 0.02, 0.02, 'pewter', up=(0, 1, 0), bev=0), '3')
    g = np.random.RandomState(3)
    for i in range(6):      # the cloth: overlapping panes with a ragged growing edge
        x0, x1 = -0.86 + 1.72 * i / 6, -0.86 + 1.72 * (i + 1) / 6 + 0.01; h0, h1 = 0.62 + 0.18 * g.uniform(-1, 1), 0.62 + 0.18 * g.uniform(-1, 1)
        R = np.stack([V(1, 0, 0), V(0, 0, 1), V(0, -1, 0)], 1); B.add(block([(x0, 0), (x1, 0), (x1, h1), (x0, h0)], -0.03, 0.035 + 0.01 * (i % 2), 'curtain', bev=0.008, R=R, t=(0, yb - 0.02, 1.10), seed=i, brk='break_glass'), '4', keep=3)
        B.add(block([(x0, 0), (x1, 0), (x1, 0.42), (x0, 0.42)], -0.025, 0.035, 'violet' if i % 2 else 'frost', bev=0.008, R=rot((1, 0, 0), 0.0) @ R, t=(0, yb - 0.14, 0.62), seed=i + 9, brk='break_glass'), '4', keep=1)
    B.add(sweep([(-0.6, yb - 0.12, 2.35), (-0.2, yb - 0.12, 2.42), (0.25, yb - 0.12, 2.38)], prof(0.06, 0.10), 'pewter', up=(0, 0, 1), scale=[0.4, 1, 0.4], step=(1, 2, 2)), '4')
    for s in (-1, 1):       # wings: fans of long thin shards
        for k in range(6):
            a = 0.10 + 0.24 * k; d = V(s * math.cos(a), 0.20, math.sin(a) * 0.9 + 0.05); l = 1.35 - 0.13 * k
            B.add(shard(V(s * 0.10, yb, 3.62) + d * l * 0.52, d, l, 0.115, 200 + k + 10 * s, 'frost' if k % 2 else 'core' if k == 2 else 'frost', sides=6, up=0.42, flat=0.4, roll=0.3), '4x', keep=2 if k % 2 == 0 else 1)
    B.add(shard((0, yb, 3.72), (0, 0.1, 1), 0.85, 0.15, 230, 'core', sides=6), '4x', keep=2)
    # mill house
    X0, X1, Y0, Y1, Z, H = -1.12, 1.12, 0.36, 1.30, 0.22, 1.45; pl = rect(X1 - X0, Y1 - Y0, 0, (Y0 + Y1) / 2)
    B.add(block(rect(2.16, 0.86, 0, 0.83), Z - 0.02, Z + H - 0.02, 'smoke', bev=0, seed=3), '34', keep=3); B.add(block(rect(2.16, 0.86, 0, 0.83), Z - 0.02, Z + H, 'unlit', bev=0, seed=3), '2', cut={'2': ((0, 0, 1), 0.75)}, keep=2)
    B.add(ring_blocks(rect(2.42, 1.12, 0, 0.83), rect(2.0, 0.7, 0, 0.83), Z, Z + 0.2, 'stone', seed=8, per=0.45, bev=0.025, chips=1), '1234')
    for i in range(4): palisade(B, pl[i], pl[(i + 1) % 4], Z, 1, 0.13, seed=30 + 20 * i, cap=H, looks='234', cut={'2': ((0, 0, 1), 0.85 + 0.12 * i)})
    for i, (x, y) in enumerate(pl): sx, sy = np.sign(x), 1 if y > 0.8 else -1; B.add(bar((x + sx * 0.05, y + sy * 0.05, Z), (x + sx * 0.05, y + sy * 0.05, Z + H + 0.1), 0.14, 0.14, 'pewter', up=(0, 1, 0), bev=0.02), '34', keep=1)
    B.add(ring_bars(rect(2.36, 1.06, 0, 0.83), Z + H + 0.03, 0.26, 0.10, 'pewter', bev=0.015), '34', keep=3); B.add(ring_bars(rect(2.62, 1.32, 0, 0.83), Z + H + 0.03, 0.03, 0.055, 'team', bev=0.004), '34', keep=2)
    zr = Z + H + 0.03
    for s in (-1, 1):       # steep gabled roof in leaves of glass
        n = unit(V(0, s * 0.62, 0.60)); m = 6
        for k in range(m):
            x0, x1 = -1.2 + 2.4 * k / m, -1.2 + 2.4 * (k + 1) / m; e = 0.012 * (k % 2); pln = [(V(-1, 0, 0), -x0, 3), (V(1, 0, 0), x1, 3), (n, n @ V(0, 0.83 + s * 0.60, zr) + e, 3), (-n, -n @ V(0, 0.83 + s * 0.60, zr) + 0.09, 3), (V(0, -s, 0), -s * 0.83, 3), (V(0, 0, -1), -zr, 3)]
            B.add(Convex(pln, 'frost' if (k + (s > 0)) % 2 else 'smoke', axis=(0, -s, 1), seed=300 + k + 10 * s), '4' if k in (2, 3) else '34', keep=2)
            if k: B.add(bar((x0, 0.83 + s * 0.60, zr + 0.02), (x0, 0.83, zr + 0.64), 0.045, 0.06, 'pewter_dark', up=(0, s, 1)), '34')
    B.add(bar((-1.28, 0.83, zr + 0.63), (1.28, 0.83, zr + 0.63), 0.10, 0.10, 'pewter', bev=0.015), '34', keep=2)
    for s in (-1, 1):
        B.add(block([(-0.55, 0), (0.55, 0), (0, 0.55)], -0.05, 0.05, 'smoke', bev=0, R=np.stack([V(0, s, 0), V(0, 0, 1), V(s, 0, 0)], 1), t=(s * 1.13, 0.83, zr), seed=4), '34', keep=1); B.add(crystal((s * 1.28, 0.83, zr + 0.6), (s * 0.12, 0, 1), 0.5, 0.09, 40 + s, 'frost'), '34'); lancet(B, (s * 1.27, 0.83, 0.68), (s, 0, 0), 0.30, 0.72, looks='34', seed=50 + s, frame=0.04)
    for x in (-0.75, 0, 0.75): lancet(B, (x, Y1 + 0.13, 0.68), (0, 1, 0), 0.30, 0.72, looks='34', seed=60, frame=0.04)
    lancet(B, (0, Y0 - 0.13, 0.24), (0, -1, 0), 0.5, 1.05, looks='34', mat='violet', seed=70, frame=0.06)
    for i, (x, y, a) in enumerate(((-0.62, -0.98, 0.25), (0.66, -0.95, -0.35), (0.20, -0.92, 1.3))):      # spools
        ax = V(math.cos(a), math.sin(a), 0); L = 0.52; c = V(x, y, 0.22 + 0.235)
        B.add(lathe(c - ax * L / 2, [(0.02, 0), (0.22, 0), (0.235, 0.02), (0.235, 0.05), (0.22, 0.07), (0.17, 0.075), (0.165, L / 2), (0.17, L - 0.075), (0.22, L - 0.07), (0.235, L - 0.05), (0.235, L - 0.02), (0.22, L), (0.02, L)], 'pewter', n=18, axis=ax, step=(1, 2, 3)), '34', keep=1)
        B.add(lathe(c - ax * L / 2, [(0.205, 0.075), (0.21, L * 0.35), (0.21, L * 0.65), (0.205, L - 0.075)], 'core' if i != 1 else 'violet', n=18, axis=ax, step=(1, 2, 3)), '4', keep=1)
    for k, (x, y, l) in enumerate(((-1.3, 1.34, 0.95), (1.3, 1.34, 0.75), (1.28, -1.26, 0.65), (-1.28, -1.26, 0.8), (-1.36, 0.1, 0.5), (1.36, 0.1, 0.45))): cluster(B, (x, y, 0.2), l, 0.13 if l > 0.6 else 0.08, out=(x, y), n=11, seed=100 + 20 * k, tilt=0.1, cut={'3': ((0, 0, 1), 0.2 + l * 0.45)})
    seeds(B, 1.36, 0.22, n=110, seed=9, keepout=lambda x, y: y < -1.0 and abs(x) < 0.6, lo=0.84)
    for s in (-1, 1): B.add(team_tri((s * 1.32, -0.9, 1.35), 0.20, (s * 0.4, -0.8, 0.8)), '4x', keep=1)
    site(B, 1.35, 0.22, seed=1, sc=0.8); growing(B, (0, -0.4, 0.2), 0.8, 0.15, n=6, seed=7, looks='1'); lattice(B, 1.2, 0.25, 2.4, n=4, looks='2', hoops=(1.4, 2.1), ph=math.pi / 4); lattice(B, 1.25, 0.6, 3.7, n=4, looks='3', hoops=(2.8, 3.5), ph=math.pi / 4); hover(B, 0.7, 2.2, n=9, size=0.36, looks='2', seed=50); hover(B, 0.6, 3.4, n=6, size=0.36, looks='3', seed=60)
    B.hit((0.75, -0.4, 2.7), 0.95); B.hit((-0.6, 0.9, 2.2), 0.7); B.hit((-1.1, 1.2, 0.9), 0.5); B.hit((1.35, -1.2, 0.6), 0.45)
    rubble(B, [(0.8, -0.8, 0.45), (-0.8, 1.2, 0.3), (-0.3, -0.75, 0.4), (1.2, 0.3, 0.2)], seed=5, n=12, size=0.3, mats=('frost', 'frost', 'smoke')); fallen(B, (0.0, -0.85, 0.36), (1.2, -0.7, 0.5), 0.10, seed=81, mat='pewter')
    return B
