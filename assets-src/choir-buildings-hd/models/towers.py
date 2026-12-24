"""The six Choir towers (2 x 2): Bell Tower and Great Bell Tower, Prism Lance and Prism Spire, Chord and Choral Obelisk."""
from cparts import *
UPG = (('4', ''), ('3', '_stage3'), ('d', '_damaged'), ('p', '_pieces'))


def footing(B, up, seed=0, z=0.44):
    base(B, 0.98, 0.32, 0, 0.18, seed=seed + 1, per=0.55); base(B, 0.74, 0.25, 0.18, z, seed=seed + 2, per=0.45, inset=0.26, team=False); steps(B, 0.6, -0.80, z, n=2, run=0.1, seed=seed)
    for k, (x, y, l) in enumerate(((-0.76, 0.74, 1.35), (0.78, 0.76, 1.0), (0.82, -0.74, 0.55), (-0.82, -0.74, 0.62))): cluster(B, (x, y, 0.16), l * (1.25 if up else 1), 0.15 if l > 0.7 else 0.10, out=(x, y), n=11, seed=seed + 100 + 20 * k, tilt=0.08, cut=None if up else {'3': ((0, 0, 1), 0.16 + l * 0.45)}, keep=1 if l > 0.7 else 0)
    seeds(B, 0.9, 0.18, n=90, seed=seed + 4, lo=0.8, size=0.17, looks='34' if up else '4', keepout=lambda x, y: y < -0.6 and abs(x) < 0.4)
    if not up:
        site(B, 0.95, 0.18, seed=seed, sc=0.55); growing(B, (0, 0, z - 0.05), 0.9, 0.15, n=6, seed=seed + 7, looks='1')
    for s in (-1, 1): B.add(team_tri((s * 0.84, -0.80, 1.0), 0.17, (s * 0.35, -0.75, 0.75)), '4x', keep=1)


def shaft(B, z0, z1, r, r1, seed, up, top=0.0, win=True, bands=3, mat='frost', grow=0.55):
    """The quartz shaft of a tower: one great crystal, pewter ribs and girdles, companions fused round its foot."""
    lk = '34'; B.add(body(z0, z0, z1, z1 + top, r, seed, mat, r1=r1, chips=5), lk, keep=3); 
    if not up: B.add(body(z0, z0, z1, z1 + top, r * 0.99, seed, 'unlit', r1=r1 * 0.99, chips=0), '2', cut={'2': ((0, 0, 1), z0 + (z1 - z0) * grow)}, keep=2)
    B.add(ribs(z0, z1, r, r1, w=0.045), lk, keep=1)
    for k in range(bands):
        f = (k + 0.12) / bands if k else 0.04; a, b = girdle(z0 + (z1 - z0) * f, r + (r1 - r) * f + 0.005, w=0.065, h=0.10); B.add(a + b, lk, keep=1)
    for i in range(7):
        a = 0.35 + i * TAU / 7
        if win and math.sin(a) < -0.75: continue
        h = (z1 - z0) * (0.30 + 0.09 * ((i * 3) % 5)); B.add(crystal((r * 0.98 * math.cos(a), r * 0.98 * math.sin(a), z0 - 0.02), (-0.03 * math.cos(a), -0.03 * math.sin(a), 1), h, 0.11 + 0.02 * (i % 3), seed + 10 + i, 'smoke' if i % 2 else 'frost'), lk)
    if win: lancet(B, (0, -r * math.cos(math.pi / 6) - 0.012, z0 + 0.22), (0, -(z1 - z0), (r - r1) * 1.0 * math.cos(math.pi / 6) * 1.0), 0.32, min(1.0, (z1 - z0) * 0.55), looks=lk, seed=seed + 40)


def belfry(B, z, r, h, up, looks='34', bellr=None, seed=0, spire=1.2, sp_looks=None):
    """An open pewter belfry: deck, six posts with arches, bell, and a crystal spire on it."""
    B.add(block(ngon(r * 1.12, 6), z, z + 0.12, 'pewter', bev=0.025, seed=seed, brk='break_metal'), looks, keep=3); B.add(ring_bars(ngon(r * 1.13, 6), z + 0.06, 0.05, 0.055, 'team', bev=0.004), looks, keep=2)
    for i in range(6):
        a = i * TAU / 6; d = V(math.cos(a), math.sin(a), 0); B.add(bar(d * r + V(0, 0, z + 0.1), d * r + V(0, 0, z + h), 0.085, 0.10, 'pewter', up=d, bev=0.012), looks, keep=2); a2 = a + TAU / 6; e = V(math.cos(a2), math.sin(a2), 0)
        A, E = d * r, e * r; t = np.linspace(0.04, 0.96, 9); B.add(sweep([A * (1 - q) + E * q + V(0, 0, z + h * (0.62 + 0.30 * (1 - abs(2 * q - 1) ** 1.6))) for q in t], prof(0.045, 0.06), 'pewter_dark', up=unit(A + E), step=(2, 4, 8)), looks)
        B.add(bar(A * 0.97 + V(0, 0, z + 0.34), E * 0.97 + V(0, 0, z + 0.34), 0.03, 0.045, 'pewter_dark'), looks); B.add(crystal(d * r * 1.04 + V(0, 0, z + h + 0.08), d * 0.12 + V(0, 0, 1), 0.34, 0.065, seed + 60 + i, 'frost', chips=1), looks)
    B.add(ring_bars(ngon(r * 1.06, 6), z + h + 0.02, 0.17, 0.12, 'pewter', bev=0.02), looks, keep=3); bell(B, (0, 0, z + 0.30), bellr or r * 0.66, h * 0.62, looks=looks, seed=seed + 5); B.add(bar((-r * 0.9, 0, z + h * 0.985), (r * 0.9, 0, z + h * 0.985), 0.07, 0.09, 'pewter_dark'), looks)
    zz = z + h + 0.06; sl = sp_looks if sp_looks is not None else '4'
    if sl:
        B.add(body(zz, zz, zz + 0.14, zz + spire, r * 1.0, seed + 70, 'frost', chips=4), sl, keep=3); B.add(ribs(zz + 0.14, zz + spire * 0.93, r * 1.0, r * 0.085, w=0.035), sl)
        for i in range(6): a = (i + 0.5) * TAU / 6; B.add(crystal((r * 0.72 * math.cos(a), r * 0.72 * math.sin(a), zz), (0.05 * math.cos(a), 0.05 * math.sin(a), 1), spire * (0.52 + 0.1 * (i % 2)), 0.085, seed + 80 + i, 'smoke' if i % 2 else 'frost'), sl)
        B.add(body(zz, zz, zz + 0.14, zz + spire, r * 0.98, seed + 70, 'unlit', chips=0), '3' if '3' not in sl else '', cut={'3': ((0, 0, 1), zz + spire * 0.45)}, keep=2)
    return zz + spire


def lens(B, z, r, seed=0, big=False):
    B.add(shard((0, 0, z), (0, 0, 1), r * 2.6, r, seed, 'core', sides=6, up=0.5, chips=1), '4x', keep=2); B.add(hoop((0, 0, z), r * 1.55, 0.035, 0.05, 'pewter', axis=(0.2, 0.1, 1), n=28, step=(2, 4, 4)), '4x', keep=1)
    if big: B.add(hoop((0, 0, z), r * 2.0, 0.035, 0.06, 'pewter_dark', axis=(0.3, 1, 0.2), n=32, step=(2, 4, 4)), '4x', keep=1)


def damage(B, H, seed=0):
    B.hit((0.45, -0.15, H * 0.86), H * 0.135 + 0.1); B.hit((-0.42, -0.2, H * 0.55), 0.42); B.hit((-0.8, 0.78, 1.1), 0.5); B.hit((0.92, -0.75, 0.35), 0.45); B.hit((0.45, 0.35, H * 0.35), 0.35)
    rubble(B, [(0.7, -0.65, 0.35), (-0.65, 0.7, 0.3), (-0.7, -0.5, 0.25), (0.5, 0.6, 0.3)], seed=seed + 5, n=12, size=0.26); fallen(B, (0.1, -0.88, 0.32), (0.88, -0.35, 0.34), 0.13, seed=seed + 81); fallen(B, (-0.88, -0.5, 0.3), (-0.75, 0.35, 0.34), 0.11, seed=seed + 82, mat='smoke')


def scaffold(B, z0, z1, up, H):
    if not up: lattice(B, 0.80, 0.3, H * 0.62, n=3, looks='2', hoops=(H * 0.25, H * 0.42, H * 0.58)); hover(B, 0.55, H * 0.45, n=8, size=0.32, looks='2', seed=50, dz=0.5)
    lattice(B, 0.72, z0, z1, n=3, looks='3', hoops=tuple(np.linspace(z0 + 0.4, z1 - 0.2, 3)), ph=0.9); hover(B, 0.55, (z0 + z1) / 2, n=7, size=0.28, looks='3', seed=60, dz=0.5)


def bell_tower(up):
    B = Building('great-bell-tower' if up else 'bell-tower', 'tower', 2048, chunks=9); footing(B, up); shaft(B, 0.42, 2.45, 0.50, 0.42, 30, up)
    if not up: t = belfry(B, 2.45, 0.50, 1.15, up, seed=200, spire=1.35); lens(B, t + 0.38, 0.17, 90)
    else:
        belfry(B, 2.45, 0.54, 1.25, up, looks='34', seed=200, sp_looks=''); z = 2.45 + 1.25 + 0.06; B.add(block(ngon(0.56, 6), z, z + 0.14, 'pewter_dark', bev=0.02), '34', keep=2)
        t = belfry(B, z + 0.14, 0.40, 0.85, up, looks='34', seed=400, spire=1.35); lens(B, t + 0.42, 0.21, 90, True)
        for s in (-1, 1): B.add(fork((s * 0.80, 0.05, 0.18), 2.7, 0.22, 0.06, 0.10, 'pewter', stem=0.3, n=8, yaw=math.pi / 2, wave=0.2)[0], '34', keep=2); B.add(shard((s * 0.80, 0.05, 3.15), (0, 0, 1), 0.4, 0.08, 95 + s, 'core'), '4x', keep=1)
        hover(B, 0.62, 5.5, n=6, size=0.34, looks='4x', seed=8, dz=0.5, mat='frost', w=0.17)
    scaffold(B, 3.6 if not up else 4.9, 5.2 if not up else 6.7, up, 5.5 if not up else 7.0); damage(B, 5.4 if not up else 6.9)
    if up: B.states = UPG
    return B


def prism(B, c, axis, r, L, seed, looks='4x', unl=True):
    """The firing prism: a long three-sided glass bar in a pewter cage, its lit face forward."""
    c = np.asarray(c, float); f = unit(axis); R = align(f, math.pi / 2)
    B.add(Convex(xf_planes([(V(math.cos(a), math.sin(a), 0), r * 0.5, 3) for a in (0.0, TAU / 3, 2 * TAU / 3)] + [(V(math.cos(a), math.sin(a), 0), r * 0.92, 0) for a in (math.pi, math.pi / 3, -math.pi / 3)] + [(unit(V(0.25, 0, 1)), L / 2, 3), (unit(V(0, 0.2, -1)), L / 2, 3)], R, c), 'frost', axis=f, seed=seed, mats={3 + 0: 'core', 4: 'core'}), looks, keep=3)
    for s in (-1, 0, 1):
        q = c + f * L * 0.36 * s; tri = [(1.08 * r * math.cos(a), 1.08 * r * math.sin(a)) for a in (math.pi / 3, math.pi, -math.pi / 3)]; P = [q + R @ V(x, y, 0) for x, y in tri]
        for i in range(3): B.add(bar(P[i], P[(i + 1) % 3], 0.05, 0.07, 'pewter', up=f), looks, keep=1 if s else 0)
    for a in (math.pi / 3, math.pi, -math.pi / 3): d = R @ V(math.cos(a), math.sin(a), 0) * 1.06 * r; B.add(bar(c + d - f * L * 0.42, c + d + f * L * 0.42, 0.045, 0.045, 'pewter_dark', up=d), looks)
    B.add(hoop(c + f * L * 0.62, r * 0.92, 0.04, 0.06, 'pewter', axis=f, n=26, step=(2, 4, 4)), looks, keep=1); B.add(hoop(c + f * L * 0.80, r * 0.66, 0.035, 0.05, 'team', axis=f, n=22, step=(2, 4, 4)), looks, keep=1); B.add(shard(c + f * L * 0.86, f, r * 1.2, r * 0.14, seed + 3, 'core'), looks)


def prism_tower(up):
    B = Building('prism-spire' if up else 'prism-lance', 'tower', 2048, chunks=9); footing(B, up, seed=20); shaft(B, 0.42, 2.3, 0.46, 0.38, 130, up, top=0.35, bands=3)
    B.add(shard((0, 0, 3.02), (0, 0, 1), 0.72, 0.25, 7, 'core', sides=6, up=0.5, chips=1), '4x', keep=3); B.add(shard((0, 0, 3.02), (0, 0, 1), 0.7, 0.24, 7, 'dead', sides=6, up=0.5), '3d', keep=1)
    for i in range(3): a = -math.pi / 2 + (i + 0.5) * TAU / 3; d = V(math.cos(a), math.sin(a), 0); B.add(sweep([d * r + V(0, 0, z) for r, z in ((0.42, 2.12), (0.50, 2.4), (0.53, 2.75), (0.53, 3.15), (0.48, 3.5), (0.36, 3.78))], prof(0.08, 0.12), 'pewter', up=d, step=(1, 2, 3), wave=0.2), '34', keep=2)
    B.add(body(3.42, 3.78, 4.75, 5.35, 0.33, 140, 'frost', r1=0.24, chips=4), '4' if not up else '34', keep=3)
    if not up: B.add(body(3.42, 3.78, 4.75, 5.35, 0.32, 140, 'unlit', r1=0.235, chips=0), '3', cut={'3': ((0, 0, 1), 4.3)}, keep=2)
    lk = '34' if up else '4'; B.add(ribs(3.80, 4.75, 0.335, 0.245, w=0.035), lk)
    for z, r in ((3.82, 0.335), (4.70, 0.25)): a, b = girdle(z, r, w=0.055, h=0.08); B.add(a + b, lk, keep=1)
    B.add(fork((0, 0, 5.02), 0.95, 0.86, 0.07, 0.11, 'pewter', stem=0.02, n=12, yaw=0.0)[0], lk, keep=2); prism(B, (0, -0.02, 6.05), (0, -1, -0.10), 0.36, 1.0, 150, '4x' if not up else '34x')
    for s in (-1, 1):
        B.add(fork((s * 0.80, 0.05, 0.18), 2.35, 0.2, 0.055, 0.09, 'pewter', stem=0.3, n=8, yaw=math.pi / 2)[0], '34', keep=2); B.add(shard((s * 0.80, 0.05, 2.78), (0, 0, 1), 0.34, 0.07, 95 + s, 'core'), '4x')
    hover(B, 0.55, 4.6, n=6, size=0.32, looks='4x', seed=8, dz=0.6, mat='frost', w=0.17)
    if up:
        B.add(hoop((0, 0.0, 6.1), 0.78, 0.07, 0.10, 'pewter', axis=(0, 1, 0.1), n=40, step=(2, 4, 5), wave=0.2), '4x', keep=2); B.add(hoop((0, 0.0, 6.1), 0.82, 0.015, 0.05, 'team', axis=(0, 1, 0.1), n=40, step=(2, 4, 5)), '4x', keep=1); B.add(crystal((0, 0, 6.88), (0, 0, 1), 0.72, 0.11, 160, 'core'), '4x', keep=2)
        for s in (-1, 1):
            prism(B, (s * 0.68, -0.02, 4.55), (0, -1, -0.1), 0.20, 0.62, 170 + s, '4x'); B.add(shard((s * 0.68, 0, 4.55), (0, 1, 0), 0.6, 0.15, 171, 'unlit'), '3'); B.add(sweep([(s * q, 0.05, z) for q, z in ((0.28, 3.9), (0.5, 3.95), (0.66, 4.1), (0.68, 4.3))], prof(0.06, 0.09), 'pewter', up=(0, 1, 0), step=(1, 2, 3)), '34', keep=1)
        B.add(fork((0, 0.78, 0.18), 3.3, 0.24, 0.065, 0.1, 'pewter', stem=0.3, n=8, wave=0.2)[0], '34', keep=1)
    scaffold(B, 3.7, 6.3 if not up else 6.9, up, 6.0); damage(B, 6.2, 20); B.hit((0.0, 0.0, 6.3), 0.75)
    if up: B.states = UPG
    return B


def obelisk(up):
    B = Building('choral-obelisk' if up else 'chord-obelisk', 'tower', 2048, chunks=9); footing(B, up, seed=40); e = 1.0 if up else 0.0
    ph = math.pi / 4; ob = lambda r0, r1, z0, z1, s, m='frost': body(z0, z0, z1, z1, r0, s, m, r1=r1, sides=4, ph=ph, chips=5)
    for i, (z0, z1, r0, r1) in enumerate(((0.42, 1.55, 0.72, 0.60), (1.60, 2.70, 0.58, 0.47), (2.75, 3.75, 0.45, 0.35)) + (((3.80, 4.75, 0.40, 0.32),) if up else ())):
        lk = '34' if (i < 2 or up and i < 3) else '4'; B.add(ob(r0, r1, z0, z1, 230 + i, 'frost' if i % 2 == 0 else 'smoke'), lk, keep=3); B.add(ribs(z0, z1, r0, r1, sides=4, ph=ph, w=0.055), lk, keep=1)
        if lk == '4': B.add(ob(r0, r1, z0, z1, 230 + i, 'unlit'), '3', cut={'3': ((0, 0, 1), (z0 + z1) / 2)}, keep=2)
        if i < 2 and not up: B.add(ob(r0, r1, z0, z1, 230 + i, 'unlit'), '2', cut={'2': ((0, 0, 1), z0 + (z1 - z0) * (1.0 if i == 0 else 0.4) - 0.02)}, keep=2)
        q = (r1 + 0.03); B.add(ring_bars(ngon(q, 4, ph), z1 + 0.025, 0.13, 0.13, 'pewter', bev=0.02), lk, keep=2); B.add(ring_bars(ngon(q + 0.085, 4, ph), z1 + 0.025, 0.03, 0.055, 'core', bev=0, brk='break_glass'), lk.replace('3', ''), keep=1)
        for k in range(4):      # lit chord lines let into each face
            a = k * TAU / 4; n = V(math.cos(a), math.sin(a), 0); ap = math.cos(math.pi / 4); s = np.cross((0, 0, 1), n)
            for j in (-1, 0, 1): B.add(bar(n * r0 * ap + s * j * r0 * 0.28 + V(0, 0, z0 + 0.14), n * r1 * ap + s * j * r1 * 0.28 + V(0, 0, z1 - 0.12 - 0.14 * abs(j)), 0.03, 0.03, 'core' if j else 'team', up=n, bev=0, brk='break_glass'), lk.replace('3', '') if j else lk)
    zt = 3.80 + e; B.add(block(rect(0.56, 0.56), zt - 0.02, zt + 0.12, 'pewter', bev=0.03, brk='break_metal'), '4' if not up else '34', keep=2)
    f = unit(V(0, -0.75, 0.62)); c = V(0, 0.05, zt + 0.95); B.add(fork((0, 0.05, zt + 0.10), 0.95, 1.36, 0.09, 0.14, 'pewter', stem=0.03, n=14)[0], '4' if not up else '34', keep=3); dish(B, c - f * 0.12, f, 0.62 if not up else 0.70, 0.30, looks='4x' if not up else '34x', seed=260)
    for s in (-1, 1): B.add(lathe(c + V(s * 0.60, 0, 0), [(0.02, 0), (0.09, 0), (0.09, 0.12), (0.02, 0.13)], 'pewter_dark', n=12, axis=(s, 0, 0)), '4' if not up else '34')
    for i in range(4):      # resonating plates in forks
        a = math.pi / 4 + i * TAU / 4; d = V(math.cos(a), math.sin(a), 0); p = d * 1.02; s = np.cross((0, 0, 1), d); k = i > 1
        B.add(fork(d * 0.98 + V(0, 0, 0.18), 2.0 + 0.5 * (i % 2), 0.42, 0.055, 0.08, 'pewter', yaw=a + math.pi / 2, stem=0.45, n=9)[0], '34', keep=2); B.add(block(rect(0.075, 0.075), 0.14, 0.7, 'pewter', bev=0.01, t=d * 0.98), '34')
        R = np.stack([s, V(0, 0, 1), d], 1); z = 1.55 + 0.4 * (i % 2); w = 0.145; hh = 0.52; B.add(block([(-w, -hh), (w, -hh), (w, hh * 0.72), (0, hh), (-w, hh * 0.72)], -0.035, 0.035, 'frost', bev=0.012, R=R, t=d * 0.98 + V(0, 0, z), seed=270 + i, brk='break_glass'), '4', keep=2); B.add(block([(-w * .5, -hh * .8), (w * .5, -hh * .8), (w * .5, hh * 0.55), (-w * .5, hh * .55)], -0.045, 0.045, 'core', bev=0, R=R, t=d * 0.98 + V(0, 0, z), seed=280 + i), '4')
    if up:
        for s in (-1, 1): c2 = V(s * 0.78, -0.12, 2.95); B.add(sweep([(s * q, 0, z) for q, z in ((0.34, 2.5), (0.55, 2.52), (0.7, 2.66), (0.74, 2.9))], prof(0.07, 0.10), 'pewter', up=(0, 1, 0), step=(1, 2, 3)), '34', keep=1); dish(B, c2, V(s * 0.75, -0.6, 0.25), 0.30, 0.16, looks='4', seed=300 + s)
        for i, ax in enumerate(((0.2, 0.1, 1), (-0.25, 0.2, 1), (0.1, -0.3, 1))): B.add(hoop((0, 0, 4.0 + 0.3 * i), 0.62 - 0.05 * i, 0.035, 0.05, 'core' if i == 1 else 'pewter', axis=ax, n=32, step=(2, 4, 4), brk='break_glass' if i == 1 else 'break_metal'), '4x', keep=1)
    scaffold(B, 2.8 + e, 5.0 + e, up, 5.0); damage(B, 5.0 + e, 40); B.hit((0.45, -0.3, zt + 1.0), 0.5)
    if up: B.states = UPG
    return B
