"""Spire, Cathedral and Grand Organ (4 x 4): one hall growing through three tiers. A split crystal spire floating in a pewter
tuning-fork cradle over a stepped base; then flying buttresses and a rose window; then ranks of organ pipes and a crown."""
from cparts import *

UP = {1: (4.75, 4.98, 5.55, 6.75), 2: (4.75, 5.0, 5.75, 6.95), 3: (4.75, 5.0, 5.95, 7.0)}


def hall(name, tier):
    B = Building(name, 'main', 4096, chunks=12); up = tier > 1
    old = '34' if up else None      # upgrades: what stood before stands in both looks
    F = old or '234'; N = '34'
    base(B, 1.94, 0.58, 0, 0.24, seed=1, per=0.62, inset=0.42)
    base(B, 1.56, 0.50, 0.24, 0.54, seed=2, per=0.52, team=False, inset=0.36); base(B, 1.20, 0.42, 0.54, 0.84, seed=3, per=0.5, inset=0.34, looks='234', team=True)
    steps(B, 1.1, -1.24, 0.84, n=4, run=0.185, seed=5)
    # cradle
    B.add(ring_blocks(octo(0.52, 0.18), octo(0.18, 0.06), 0.83, 0.98, 'pewter_dark', seed=4, per=0.4, bev=0.025, brk='break_metal'), F)
    B.add(lathe((0, 0, 0.98), [(0.44, 0), (0.44, 0.06), (0.34, 0.12), (0.28, 0.2), (0.25, 0.28)], 'pewter', n=24), F)
    p, tops = fork((0, 0, 1.0), 3.45, 2.0, 0.21, 0.32, 'pewter', stem=0.08, n=20, flare=0.05, wave=0.42, nodes=5, step=(2, 3, 6))
    B.add(p, F, keep=3, cut=None if up else {'2': ((0, 0, 1), 2.7)})
    for s, t in zip((-1, 1), tops):
        B.add(crystal(t - V(0, 0, 0.06), (0.02 * s, 0, 1), 0.62, 0.15, 11 + s, 'frost'), N, keep=2)
        for z in (2.45, 3.5, 4.32):
            x = s * (1.0 + 0.05 * ((z - 2.08) / 2.37) ** 2); w = 0.30 - 0.02 * (z - 2.4)
            B.add(ring_bars([(x - w / 2, -0.2), (x + w / 2, -0.2), (x + w / 2, 0.2), (x - w / 2, 0.2)], z, 0.055, 0.10, 'pewter_dark', seed=20), N)
        x = s * 1.135; B.add(bar((x, 0, 2.6), (x + s * 0.02, 0, 3.36), 0.18, 0.04, 'team', up=(s, 0, 0), bev=0.008), N, keep=2)
        cluster(B, (s * 0.82, 0.12, 1.15), 1.25, 0.11, out=(s, 0.8), n=8, seed=70 + s * 9, tilt=0.10, looks=N)
        B.add(shard((t[0], 0, t[2] + 0.92), (0, 0, 1), 0.42, 0.09, 17 + s, 'core', sides=5), '4x')
    # lower half: a double-pointed quartz with smaller ones grown along it, ribbed in pewter
    LB = body(1.32, 2.0, 3.45, 3.78, 0.66, 31, 'frost'); B.add(LB, N, keep=3); B.add(body(1.32, 2.0, 3.45, 3.78, 0.655, 31, 'unlit', chips=0), '2' if not up else '', cut={'2': ((0, 0, 1), 2.6)}, keep=2)
    for i, (a, r, z0, z1) in enumerate(((0.52, 0.21, 1.9, 3.35), (2.62, 0.19, 1.75, 3.0), (3.67, 0.23, 2.0, 3.5), (5.76, 0.2, 1.85, 3.2), (1.57, 0.26, 1.8, 3.6))):
        B.add(body(z0 - 0.35, z0, z1, z1 + 0.42, r, 40 + i, 'frost' if i % 2 else 'smoke', c=(0.60 * math.cos(a), 0.60 * math.sin(a)), ph=a), N)
    B.add(ribs(2.05, 3.42, 0.665, w=0.045), N)
    for z in (2.12, 3.36):
        a, b = girdle(z, 0.665); B.add(a + b, N, keep=1)
    fy = -0.66 * math.cos(math.pi / 6)
    if tier == 1: lancet(B, (0, fy - 0.01, 2.24), (0, -1, 0), 0.40, 1.02, looks=N, seed=9)
    # the core in the gap
    B.add(shard((0, 0, 4.24), (0, 0, 1), 0.86, 0.33, 55, 'core', sides=7, up=0.5, chips=2), '4x', keep=3); B.add(shard((0, 0, 4.24), (0, 0, 1), 0.80, 0.30, 55, 'dead' if up else 'unlit', sides=7, up=0.5), '3d', keep=1)
    for r, ax, m in ((0.50, (0.2, 0.25, 1), 'pewter'), (0.60, (-0.5, 0.3, 0.8), 'pewter_dark')): B.add(hoop((0, 0, 4.24), r, 0.04, 0.06, m, axis=ax, n=36, step=(2, 4, 4)), '4', keep=1)
    # upper half
    b0, z0, z1, zt = UP[tier]; r = 0.52 if tier == 1 else 0.60; cut3 = {'3': ((0, 0, 1), z0 + (z1 - z0) * 0.5)}
    B.add(body(b0, z0, z1, zt, r, 32, 'frost', chips=4), '4', keep=3); B.add(body(b0, z0, z1, zt, r * 0.99, 32, 'unlit', chips=0), '3', cut=cut3, keep=2)
    B.add(ribs(z0 + 0.03, z1, r + 0.005, w=0.04), '4')
    for z in ((z0 + 0.07, z1 - 0.04) if tier == 1 else (z0 + 0.07, (z0 + z1) / 2, z1 - 0.04)):
        a, b = girdle(z, r + 0.005, w=0.06, h=0.08); B.add(a + b, '4', keep=1)
    for i in range(3 + tier):
        a = 0.5 + i * TAU / (3 + tier); B.add(body(z0 - 0.15, z0 + 0.1, z0 + 0.35 + 0.12 * (i % 3), z0 + 0.95 + 0.2 * (i % 3), 0.15, 60 + i, 'smoke' if i % 2 else 'frost', c=(0.56 * math.cos(a), 0.56 * math.sin(a))), '4')
    # corners
    for k, (x, y) in enumerate(((-1.42, -1.42), (1.42, -1.42), (1.42, 1.42), (-1.42, 1.42))):
        l = (1.35 if y < 0 else 1.9) if tier == 1 else 2.75 if y > 0 else 2.35
        cluster(B, (x, y, 0.22), l, 0.21 if tier == 1 else 0.27, out=(x, y), n=13, seed=100 + 20 * k, tilt=0.10 if tier == 1 else 0.02, cut=None if up and tier == 3 else {'3': ((0, 0, 1), 0.22 + l * 0.5)}, keep=2)
        for i, (dx, dy) in enumerate(((0.62, 0), (0, 0.62))):
            sx, sy = -1 if x > 0 else 1, -1 if y > 0 else 1
            if y < 0 and dx: continue
            cluster(B, (x + sx * dx, y + sy * dy + (0.1 if y > 0 and dx else 0), 0.23), 0.8 + 0.3 * (y > 0), 0.12, out=(x, y), n=9, seed=200 + 20 * k + i, tilt=0.2, looks=N, cut=None if up else {'3': ((0, 0, 1), 0.6)})
        if up:      # flying buttress: a pewter arc from the corner pier to the spire, hung with shards
            d = unit(V(x, y, 0)); A = V(x, y, 0.22 + l * 0.62); E = d * 0.62 + V(0, 0, 3.4 if tier == 2 else 3.45); t = np.linspace(0, 1, 13)
            path = [A * (1 - s_) + E * s_ + V(0, 0, 0.55 * math.sin(math.pi * s_ * 0.9)) for s_ in t]; side = np.cross(d, (0, 0, 1))
            B.add(sweep(path, prof(0.10, 0.17), 'pewter', up=(0, 0, 1), step=(2, 3, 6), seed=k, wave=0.25), '4' if tier == 2 else '34', keep=2)
            for i in (3, 5, 7, 9): B.add(shard(path[i] + V(0, 0, 0.30), d * 0.4 + V(0, 0, 1), 0.46 + 0.05 * i, 0.075, 400 + k * 10 + i, 'frost'), '4')
            B.add(bar(E - d * 0.25, E + d * 0.1, 0.2, 0.26, 'pewter_dark', bev=0.02), '34')
    seeds(B, 1.75, 0.24, n=130, seed=9, keepout=lambda x, y: y < -1.1 and abs(x) < 0.7, lo=0.84)
    for s in (-1, 1): tray(B, s * 0.72, -1.72, 0.24, seed=s + 5, looks='34', h=0.85)
    for k, (x, y) in enumerate(((-1.55, -1.1), (1.55, -1.1), (1.6, 0.9), (-1.6, 0.9))): B.add(team_tri((x, y, 2.0 + 0.9 * (up and y > 0) + 0.7 * up), 0.24, (x * 0.4, y * 0.5 - 0.2, 0.8)), '4x', keep=1)
    hover(B, 1.05, 4.9, n=7, size=0.42, looks='4x', seed=8, dz=0.8, mat='frost', w=0.17)
    if up:
        rose(B, (0, -0.98, 2.62), (0, -1, 0.10), 0.62, looks=N, seed=500)
        for s in (-1, 1): B.add(sweep([(s * 0.5, -1.02, 0.86), (s * 0.62, -1.02, 1.5), (s * 0.66, -1.0, 2.2), (s * 0.5, -0.97, 3.15), (0.0, -0.93, 3.62)], prof(0.08, 0.13), 'pewter', up=(0, 1, 0), step=(1, 2, 2), seed=s + 3), N, keep=1)
        B.add(crystal((0, -0.93, 3.55), (0, 0, 1), 0.5, 0.09, 71, 'frost'), N)
    if tier == 3:
        # ranks of pipes: glass, with pewter feet, mouths of light
        k = 0
        for side in (-1, 0, 1):
            for i in range(7 if side == 0 else 6):
                if side == 0: x, y, h = -0.96 + 0.32 * i, 1.30, 2.9 + 1.5 * (1 - abs(i - 3) / 3.2)
                else: x, y, h = side * 1.42, 0.92 - 0.30 * i, 3.6 - 0.36 * i
                r = 0.135 if side == 0 else 0.125; k += 1; zf = 0.54 if side == 0 else 0.24
                B.add(lathe((x, y, zf), [(0.05, 0), (r * 0.7, 0.18), (r, 0.42), (r, 0.5)], 'pewter', n=12, seed=k, step=(1, 3, 3), vstep=(2, 3, 4)), N)
                B.add(body(zf + 0.5, zf + 0.5, zf + h, zf + h + 0.32, r * 1.04, 600 + k, 'frost' if k % 3 else 'smoke', c=(x, y), sides=8, chips=2), N, cut={'3': ((0, 0, 1), zf + h * 0.55)}, keep=2 if i % 2 == 0 else 0)
                f = V(0, -1, 0) if side == 0 else V(-side * 0.0, -1, 0) if False else (V(0, 1, 0) if side == 0 else V(side, 0, 0))
                B.add(block(rect(r * 1.1, 0.10), 0, 0.03, 'core', bev=0, R=align(f, math.pi / 2 if abs(f[0]) < 0.5 else 0), t=V(x, y, zf + 0.64) + f * r * 0.92, brk='break_glass'), '4')
                for z in (0.46, 0.9, h * 0.8): B.add(ring_bars(ngon(r * 1.12, 8, 0, (x, y)), zf + z, 0.03, 0.045, 'pewter', bev=0.004), N if z < 1 else '4')
            if side == 0: B.add([bar((-1.15, 1.30 + q, 2.2), (1.15, 1.30 + q, 2.2), 0.05, 0.12, 'pewter', seed=9) for q in (-0.17, 0.17)] + [bar((-1.15, 1.48, 2.2), (1.15, 1.48, 2.2), 0.02, 0.06, 'team')], N)
            else: B.add([bar((side * 1.42 + q, 1.05, 1.5), (side * 1.42 + q, -0.75, 1.5), 0.05, 0.11, 'pewter', seed=9) for q in (-0.16, 0.16)] + [bar((side * 1.61, 1.0, 1.5), (side * 1.61, -0.7, 1.5), 0.02, 0.05, 'team')], N)
        for i in range(8):      # the floating crown
            a = TAU * (i + 0.5) / 8; d = V(math.cos(a), math.sin(a), 0); B.add(shard(d * 0.72 + V(0, 0, 6.55), d * 0.45 + V(0, 0, 1), 0.95, 0.10, 700 + i, 'frost' if i % 2 else 'violet', sides=5, up=0.7), '4x', keep=1)
        B.add(hoop((0, 0, 6.28), 0.68, 0.05, 0.09, 'pewter', n=32, step=(2, 4, 4)), '4x', keep=1); B.add(hoop((0, 0, 6.28), 0.71, 0.012, 0.045, 'team', n=32, step=(2, 4, 4)), '4x')
    # growing
    if not up:
        site(B, 1.75, 0.24, seed=1); growing(B, (0, 0, 0.5), 1.4, 0.2, n=7, seed=7, looks='1', frac=0.4)
        for k, (x, y) in enumerate(((-1.42, 1.42), (1.42, 1.42), (1.42, -1.42), (-1.42, -1.42))): growing(B, (x, y, 0.2), 1.3, 0.17, n=5, seed=30 + k, looks='2', frac=0.35)
        lattice(B, 1.35, 0.5, 4.2, n=4, looks='2', hoops=(1.6, 2.8, 3.9), ph=math.pi / 4, w=0.045, sp=0.28); hover(B, 0.8, 3.1, n=9, size=0.45, looks='2', seed=50, dz=0.5)
    lattice(B, 1.0, 3.6, UP[tier][3] + 0.1, n=4, looks='3', hoops=(4.6, 5.4, 6.0), ph=math.pi / 4, w=0.045, sp=0.28); hover(B, 0.8, 5.7, n=8, size=0.38, looks='3', seed=60, dz=0.5)
    # struck
    B.hit((0.85, -0.2, 5.3), 1.25); B.hit((-1.5, 1.45, 1.6), 0.9); B.hit((1.5, -1.5, 1.0), 0.75); B.hit((1.9, 0.3, 0.3), 0.5); B.hit((-0.95, -0.2, 4.3), 0.55)
    if up: B.hit((0.45, -1.1, 3.1), 0.45); B.hit((1.35, 1.35, 3.6), 1.0)
    rubble(B, [(1.35, -1.3, 0.45), (-1.4, 1.3, 0.5), (1.6, 0.3, 0.35), (-0.9, -1.2, 0.4), (0.4, 1.4, 0.4)], seed=5, n=14, size=0.36)
    fallen(B, (1.25, -1.55, 0.36), (0.1, -1.1, 0.95), 0.26, seed=81); fallen(B, (-1.7, 0.2, 0.42), (-1.2, 1.2, 0.5), 0.2, seed=82, mat='smoke')
    if up: B.states = (('4', ''), ('3', '_stage3'), ('d', '_damaged'), ('p', '_pieces'))
    return B


def build(): return hall('spire', 1)
