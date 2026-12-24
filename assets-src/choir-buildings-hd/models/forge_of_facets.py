"""Forge of Facets (4 x 4): a broad hall walled with fused quartz columns under a sawtooth roof of glowing vents, a tall quartz
stack, a great lit door, and in the yard a pewter fork cradling the gem being cut."""
from cparts import *


def build():
    B = Building('forge-of-facets', 'main', 4096, chunks=12)
    base(B, 1.94, 0.45, 0, 0.24, seed=1, per=0.62, inset=0.42)
    steps(B, 1.7, -1.62, 0.24, n=2, run=0.18, seed=5)
    X0, X1, Y0, Y1, Z, H = -1.55, 1.55, -0.72, 1.55, 0.24, 1.72; c = 0.34
    pl = [(X0 + c, Y0), (X1 - c, Y0), (X1, Y0 + c), (X1, Y1 - c), (X1 - c, Y1), (X0 + c, Y1), (X0, Y1 - c), (X0, Y0 + c)]
    ctr = V((X0 + X1) / 2, (Y0 + Y1) / 2); shr = lambda k: [tuple(ctr + (np.array(p) - ctr) * k) for p in pl]
    B.add(block(shr(0.95), Z - 0.02, Z + H - 0.05, 'smoke', seed=7, bev=0), '34', keep=3); B.add(block(shr(0.95), Z - 0.02, Z + H - 0.05, 'unlit', seed=7, bev=0), '2', cut={'2': ((0, 0, 1), 0.7)}, keep=2)
    B.add(ring_blocks(shr(1.06), shr(0.93), Z, Z + 0.26, 'stone', seed=12, per=0.5, bev=0.03, chips=1), '1234', keep=1)
    door = lambda x, y: y < Y0 + 0.1 and abs(x) < 0.52
    for i in range(8):
        a, b = np.array(pl[i]), np.array(pl[(i + 1) % 8])
        if i == 0:
            palisade(B, a, (-0.55, Y0), Z, 1, 0.155, seed=20, cap=H, looks='234', cut={'2': ((0, 0, 1), 1.05)}); palisade(B, (0.55, Y0), b, Z, 1, 0.155, seed=30, cap=H, looks='234', cut={'2': ((0, 0, 1), 1.2)})
        else: palisade(B, a, b, Z, 1, 0.155, seed=40 + i * 20, cap=H, looks='234', cut={'2': ((0, 0, 1), 1.0 + 0.12 * (i % 3))})
    B.add(block([(-0.6, Y0 - 0.1), (0.6, Y0 - 0.1), (0.6, Y0 + 0.2), (-0.6, Y0 + 0.2)], Z + 1.35, Z + H, 'frost', seed=3), '34')
    for k, (z, w, h, m) in enumerate(((Z + H + 0.03, 0.42, 0.13, 'pewter'), (Z + 0.98, 0.0, 0.0, ''))):
        if m:
            q = shr(1.045); B.add(ring_bars(q, z, w, h, m, bev=0.02, seed=2), '34', keep=3); B.add(ring_bars(shr(1.145), z, 0.03, 0.07, 'team', bev=0.004, gap=0.05), '34', keep=2)
    for i, p in enumerate(pl):      # pewter forks as corner buttresses
        d = np.array(p) - ctr; d = d / np.linalg.norm(d); q = np.array(p) + d * 0.10
        B.add(bar((q[0], q[1], Z), (q[0] - d[0] * 0.03, q[1] - d[1] * 0.03, Z + H + 0.22), 0.15, 0.17, 'pewter', up=(d[0], d[1], 0), bev=0.02, seed=i), '34', keep=1)
        B.add(crystal((q[0] - d[0] * 0.03, q[1] - d[1] * 0.03, Z + H + 0.2), (d[0] * .1, d[1] * .1, 1), 0.38, 0.09, 60 + i, 'frost', chips=1), '34')
    # roof: a flat deck, then saw teeth, each a sloped glass slab with a lit vent face
    zr = Z + H + 0.02; B.add(block(shr(1.0), zr - 0.12, zr + 0.06, 'pewter_dark', bev=0, brk='break_metal'), '34', keep=3)
    n = 4; dy = (Y1 - Y0 - 0.24) / n
    for i in range(n):
        y = Y0 + 0.12 + dy * i; hh = 0.66; hw = X1 - (0.42 if i in (0, n - 1) else 0.14); lk = '4' if i > 1 else '34'
        nrm = unit(V(0, hh - 0.08, dy * 0.92)); R = np.eye(3)
        planes = [(V(-1, 0, 0), hw, 3), (V(1, 0, 0), hw, 3), (V(0, 0, -1), -zr, 3), (unit(V(0, -1, 0.10)), unit(V(0, -1, 0.10)) @ V(0, y, zr), 3), (nrm, nrm @ V(0, y + 0.10, zr + hh), 3), (V(0, 1, 0), y + dy * 0.97, 3)]
        B.add(Convex(planes, 'frost' if i % 2 else 'smoke', seed=300 + i, axis=(0, 1, -0.6)), lk, keep=3)
        m = 9; f = unit(V(0, -1, 0.10))
        for k in range(m):      # the vent: lit panes between mullions
            x0, x1 = -hw + 0.08 + (2 * hw - 0.16) * k / m, -hw + 0.08 + (2 * hw - 0.16) * (k + 1) / m
            R = np.stack([V(1, 0, 0), np.cross(f, V(1, 0, 0)), f], 1); B.add(block([(x0 + 0.03, 0.08), (x1 - 0.03, 0.08), (x1 - 0.03, hh - 0.12), (x0 + 0.03, hh - 0.12)], -0.01, 0.015, 'core', bev=0, R=R, t=(0, y, zr), seed=k + i * 9), lk.replace('3', '') , keep=1)
            if k: B.add(bar(V(x0, y, zr + 0.05) + f * 0.02, V(x0, y + 0.06, zr + hh - 0.06) + f * 0.02, 0.045, 0.05, 'pewter_dark', up=f), lk)
        B.add(bar((-hw - 0.03, y + 0.075, zr + hh - 0.02), (hw + 0.03, y + 0.075, zr + hh - 0.02), 0.10, 0.09, 'pewter', bev=0.015), lk, keep=2)
        for s in (-1, 1): B.add(bar((s * (hw + 0.01), y + 0.08, zr + hh - 0.02), (s * (hw + 0.01), y + dy * 0.95, zr + 0.1), 0.06, 0.07, 'pewter'), lk)
        if i in (0, 2): B.add(crystal((0.9 * (1 if i else -1), y + 0.1, zr + hh - 0.05), (0, 0, 1), 0.42, 0.08, 330 + i, 'frost'), '4')
    # the door
    lancet(B, (0, Y0 - 0.10, Z), (0, -1, 0), 0.94, 1.38, looks='34', mat='core', frame=0.10, depth=0.09, seed=80)
    B.add(team_tri((0, Y0 - 0.20, Z + 1.62), 0.17, (0, -1, 0.1)), '34', keep=1)
    for s in (-1, 1): lancet(B, (s * 1.02, Y0 - 0.17, Z + 0.62), (0, -1, 0), 0.26, 0.74, looks='34', seed=90 + s, frame=0.04)
    for s in (-1, 1):
        for y in (-0.05, 0.5, 1.05): lancet(B, (s * (X1 + 0.16), y, Z + 0.62), (s, 0, 0), 0.26, 0.74, looks='34', seed=95 + s, frame=0.04)
    for x in (-0.75, 0.0, 0.75): lancet(B, (x, Y1 + 0.16, Z + 0.62), (0, 1, 0), 0.26, 0.74, looks='34', seed=99, frame=0.04)
    # the stack: one great point and its companions, at the back
    B.add(body(1.9, 1.9, 3.55, 4.35, 0.34, 50, 'frost', c=(1.02, 1.08), chips=4), '4', keep=3); B.add(body(1.9, 1.9, 3.55, 4.35, 0.33, 50, 'unlit', c=(1.02, 1.08)), '3', cut={'3': ((0, 0, 1), 2.8)}, keep=2)
    for i, (x, y, r, z) in enumerate(((0.70, 1.22, 0.18, 3.2), (1.30, 0.92, 0.17, 3.05), (0.92, 0.76, 0.14, 2.85), (1.28, 1.28, 0.15, 2.95))): B.add(body(1.9, 1.9, z, z + 0.45, r, 53 + i, 'smoke' if i % 2 else 'frost', c=(x, y)), '4')
    a, b = girdle(3.3, 0.345, c=(1.02, 1.08)); B.add(a + b, '4', keep=1); a, b = girdle(2.6, 0.345, c=(1.02, 1.08)); B.add(a + b, '4', keep=1)
    B.add(shard((1.02, 1.08, 4.72), (0, 0, 1), 0.46, 0.11, 58, 'core'), '4x', keep=1)
    B.add(body(1.9, 1.9, 2.45, 3.0, 0.26, 59, 'smoke', c=(-1.12, 1.1)), '4', keep=1)
    # the yard: fork, gem, cutting rail
    B.add(block(octo(0.30, 0.1), 0.2, 0.36, 'pewter_dark', bev=0.02, t=(1.15, -1.34, 0)), '234')
    B.add(fork((1.15, -1.34, 0.34), 1.45, 0.62, 0.11, 0.17, 'pewter', stem=0.03, n=12, wave=0.22)[0], '34', keep=3)
    B.add(shard((1.15, -1.34, 1.12), (0.1, 0, 1), 0.72, 0.21, 70, 'core', sides=8, up=0.42, chips=2), '4x', keep=3); B.add(shard((1.15, -1.34, 1.12), (0.1, 0, 1), 0.72, 0.2, 70, 'unlit', sides=6), '3')
    for z in (0.95, 1.55):
        for s in (-1, 1): x = 1.15 + s * 0.31; B.add(ring_bars([(x - .08, -1.45), (x + .08, -1.45), (x + .08, -1.23), (x - .08, -1.23)], z, 0.035, 0.05, 'team', bev=0.004), '34')
    heap(B, (-1.25, -1.28, 0.24), r=0.32, n=12, L=0.55, looks='4d', seed=77, mat='frost'); ingots(B, (-0.70, -1.40, 0.24), 0.3, looks='4d', L=0.5)
    for k, (x, y, l) in enumerate(((-1.62, 1.62, 1.3), (1.66, 1.64, 1.0), (1.72, -1.62, 0.6), (-1.70, -1.64, 0.85), (-1.75, 0.3, 0.6), (1.78, 0.2, 0.55))):
        cluster(B, (x, y, 0.22), l, 0.18 if l > 0.8 else 0.10, out=(x, y), n=12, seed=100 + 20 * k, tilt=0.12, cut={'3': ((0, 0, 1), 0.22 + l * 0.45)}, keep=1 if l > 0.8 else 0)
    seeds(B, 1.8, 0.24, n=150, seed=9, keepout=lambda x, y: y < -1.1 and abs(x) < 1.0, lo=0.86)
    for k, (x, y) in enumerate(((-1.6, -1.35), (1.75, -0.7))): B.add(team_tri((x, y, 1.5), 0.24, (x * 0.4, -0.8, 0.8)), '4x', keep=1)
    hover(B, 1.3, 3.2, n=6, size=0.40, looks='4x', seed=8, dz=0.4, mat='frost', w=0.17, c=(0, 0.4))
    site(B, 1.75, 0.24, seed=1); growing(B, (0, 0.3, 0.2), 1.0, 0.2, n=7, seed=7, looks='1'); growing(B, (-1.0, 1.0, 0.2), 0.8, 0.15, n=5, seed=17, looks='1')
    lattice(B, 1.65, 0.25, 2.5, n=4, looks='2', hoops=(1.5, 2.2), ph=math.pi / 4, w=0.045, sp=0.28, c=(0, 0.2)); lattice(B, 0.55, 2.0, 4.4, n=3, looks='3', hoops=(3.1, 3.8), c=(1.02, 1.08), w=0.04); hover(B, 1.0, 2.2, n=10, size=0.42, looks='2', seed=50, c=(0, 0.4)); hover(B, 1.1, 2.9, n=8, size=0.36, looks='3', seed=60, c=(-0.3, 0.5))
    B.hit((-1.1, -0.5, 2.3), 0.95); B.hit((1.3, 1.0, 3.6), 0.8); B.hit((1.7, 0.1, 1.5), 0.7); B.hit((0.2, 0.9, 2.7), 0.6); B.hit((1.6, -1.5, 0.8), 0.6)
    rubble(B, [(-1.2, -1.1, 0.5), (1.65, 0.2, 0.3), (1.3, -1.4, 0.35), (0.2, -1.2, 0.4)], seed=5, n=15, size=0.36); fallen(B, (-1.5, -1.0, 0.36), (-0.35, -1.45, 0.36), 0.2, seed=81)
    return B
