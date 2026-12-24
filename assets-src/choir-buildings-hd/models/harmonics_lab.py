"""Harmonics Lab (3 x 3): a chamfered crystal study with a graded rack of tuning forks along one side, a quartz mast behind, and on
the roof an armillary of three rings round a humming gem."""
from cparts import *


def shrine(B, hw, ch, z0, h, seed=0, r=0.13, door='violet', dw=0.5, dh=1.05, windows=True, roof=0.42, c=(0, 0)):
    """An eight-sided chamber walled in fused quartz, with a pewter eave and a low glass roof."""
    o = octo(hw, ch); q = lambda k: octo(hw * k, ch * k); T = lambda P: [(x + c[0], y + c[1]) for x, y in P]
    B.add(block(T(q(0.94)), z0 - 0.02, z0 + h - 0.04, 'smoke', seed=seed, bev=0), '34', keep=3); B.add(block(T(q(0.94)), z0 - 0.02, z0 + h - 0.04, 'unlit', seed=seed, bev=0), '2', cut={'2': ((0, 0, 1), z0 + h * 0.4)}, keep=2)
    B.add(ring_blocks(T(q(1.08)), T(q(0.9)), z0, z0 + 0.2, 'stone', seed=seed + 3, per=0.42, bev=0.025, chips=1), '1234', keep=1)
    O = T(o)
    for i in range(8):
        a, b = np.array(O[i]), np.array(O[(i + 1) % 8]); k = {'2': ((0, 0, 1), z0 + h * (0.45 + 0.1 * (i % 3)))}
        if i == 0:
            x = c[0]; palisade(B, a, (x - dw / 2 - 0.04, a[1]), z0, 1, r, seed=seed + 20, cap=h, looks='234', cut=k); palisade(B, (x + dw / 2 + 0.04, a[1]), b, z0, 1, r, seed=seed + 30, cap=h, looks='234', cut=k)
        else: palisade(B, a, b, z0, 1, r, seed=seed + 40 + i * 20, cap=h, looks='234', cut=k)
        d = unit(V(*(a - np.array(c)), 0)); p = V(a[0], a[1], 0) + d * 0.08
        B.add(bar(p + V(0, 0, z0), p + V(0, 0, z0 + h + 0.18), 0.12, 0.14, 'pewter', up=d, bev=0.016, seed=i), '34', keep=1); B.add(crystal(p + V(0, 0, z0 + h + 0.16), d * 0.1 + V(0, 0, 1), 0.3, 0.07, seed + 300 + i, 'frost', chips=1), '34')
    y = c[1] - hw; B.add(block(T([(-dw / 2 - 0.1, -hw - 0.09), (dw / 2 + 0.1, -hw - 0.09), (dw / 2 + 0.1, -hw + 0.15), (-dw / 2 - 0.1, -hw + 0.15)]), z0 + dh - 0.05, z0 + h, 'frost', seed=seed + 5), '34')
    lancet(B, (c[0], y - 0.09, z0 + 0.02), (0, -1, 0), dw, dh, looks='34', mat=door, frame=0.07, depth=0.08, seed=seed + 80)
    if windows:
        for f in ((1, 0, 0), (-1, 0, 0), (0, 1, 0)): lancet(B, V(c[0], c[1], z0 + 0.45) + V(*f) * (hw + 0.14), f, 0.28, h * 0.48, looks='34', mat=door, frame=0.04, seed=seed + 90)
        for sx in (-1, 1):
            for sy in (-1, 1): f = unit((sx, sy, 0)); lancet(B, V(c[0], c[1], z0 + 0.5) + f * ((hw * 2 - ch) / math.sqrt(2) + 0.14), f, 0.2, h * 0.42, looks='34', mat=door, frame=0.035, seed=seed + 91)
    z = z0 + h + 0.03; B.add(ring_bars(T(q(1.05)), z, 0.34, 0.11, 'pewter', bev=0.018), '34', keep=3); B.add(ring_bars(T(octo(hw * 1.05 + 0.17, ch * 1.05 + 0.07)), z, 0.03, 0.06, 'team', bev=0.004, gap=0.04), '34', keep=2)
    # roof: eight leaves of glass between pewter ribs, up to a flat crown
    t = q(0.42); zr = z0 + h + 0.04; zt = zr + roof; e = q(1.0); E, U = T(e), T(t)
    for i in range(8):
        a, b, u, w = [V(*p, zz) for p, zz in ((E[i], zr), (E[(i + 1) % 8], zr), (U[(i + 1) % 8], zt), (U[i], zt))]; n = unit(np.cross(b - a, w - a)); m = (a + b + u + w) / 4
        pl = [(n, n @ m, 3), (-n, -n @ m + 0.10, 3)]
        for p, s in ((a, b), (b, u), (u, w), (w, a)): k = unit(np.cross(s - p, n)); pl.append((k, k @ p, 3))
        B.add(Convex(pl, 'frost' if i % 2 else 'smoke', axis=unit((u + w) / 2 - (a + b) / 2), seed=seed + 200 + i), '34' if i not in (0, 1, 7) else '4', keep=2)
        B.add(bar(a + V(0, 0, 0.02), w + V(0, 0, 0.02), 0.06, 0.07, 'pewter', seed=i), '34', keep=1)
    B.add(block(U, zr - 0.05, zt + 0.02, 'pewter_dark', bev=0.02, brk='break_metal'), '34', keep=3); return zt + 0.02


def build():
    B = Building('harmonics-lab', 'main', 4096, chunks=10); base(B, 1.46, 0.42, 0, 0.22, seed=1, per=0.55, inset=0.38); steps(B, 0.95, -1.2, 0.22, n=2, run=0.15, seed=5)
    zt = shrine(B, 0.92, 0.34, 0.22, 1.35, seed=10, door='violet', c=(-0.10, 0.02)); C = V(-0.10, 0.02, 0)
    B.add(lathe(C + V(0, 0, zt), [(0.34, 0), (0.34, 0.07), (0.22, 0.13), (0.16, 0.22), (0.24, 0.32), (0.25, 0.36), (0.02, 0.37)], 'pewter', n=20), '34', keep=1)
    z = zt + 1.02
    B.add(shard(C + V(0, 0, z), (0, 0, 1), 0.74, 0.22, 5, 'core', sides=6, up=0.5, chips=2), '4x', keep=3); B.add(shard(C + V(0, 0, z), (0, 0, 1), 0.70, 0.2, 5, 'unlit', sides=6, up=0.5), '3d', keep=1)
    for i, (r, ax) in enumerate(((0.72, (0.25, 1, 0.1)), (0.60, (1, -0.3, 0.35)), (0.49, (0.2, 0.4, 1)))):
        B.add(hoop(C + V(0, 0, z), r, 0.06, 0.09, 'pewter' if i != 1 else 'pewter_dark', axis=ax, n=44, step=(2, 4, 6), wave=0.2 if i == 0 else 0), '4', keep=2); B.add(hoop(C + V(0, 0, z), r + 0.032, 0.012, 0.045, 'team', axis=ax, n=44, step=(2, 4, 6)), '4')
        a = i * 2.1; R = align(ax); B.add(shard(C + V(0, 0, z) + R @ V(r * math.cos(a), r * math.sin(a), 0), (0, 0, 1), 0.26, 0.07, 80 + i, 'violet'), '4')
    B.add(fork(C + V(0, 0, zt + 0.33), 0.55, 1.5, 0.06, 0.10, 'pewter', stem=0.02, n=14, yaw=0.3)[0], '4' , keep=1)
    for i in range(6):      # graded forks
        y = -0.78 + 0.32 * i; h = 0.75 + 0.27 * i; B.add(block(rect(0.26, 0.24, 1.22, y), 0.18, 0.34, 'pewter_dark', bev=0.02), '234'); p, _ = fork((1.22, y, 0.33), h, 0.17, 0.05, 0.08, 'pewter', stem=0.10, n=8, yaw=0.0)
        B.add(p, '34', keep=2 if i % 2 else 0); B.add(shard((1.22, y, 0.33 + h + 0.18), (0, 0, 1), 0.26, 0.055, 60 + i, 'core'), '4x')
    B.add([bar((1.22 + s * 0.11, -0.95, 0.62), (1.22 + s * 0.11, 1.0, 0.62), 0.03, 0.05, 'pewter') for s in (-1, 1)], '34')
    B.add(body(0.2, 0.2, 2.65, 3.45, 0.24, 50, 'frost', c=(-1.12, 1.10), chips=4), '34', keep=3, cut={'3': ((0, 0, 1), 1.9)}); a, b = girdle(2.3, 0.245, c=(-1.12, 1.10)); B.add(a + b, '4', keep=1)
    for i, (x, y, l, r) in enumerate(((-0.86, 1.25, 1.9, 0.13), (-1.28, 0.85, 1.6, 0.13), (-1.32, 1.28, 1.2, 0.12), (-1.0, 0.95, 2.2, 0.12))): B.add(crystal((x, y, 0.2), (0.02, 0, 1), l, r, 53 + i, 'smoke' if i % 2 else 'frost'), '34', cut={'3': ((0, 0, 1), 1.2)})
    B.add(shard((-1.12, 1.10, 3.78), (0, 0, 1), 0.40, 0.09, 58, 'core'), '4x', keep=1)
    for k, (x, y, l) in enumerate(((1.2, 1.24, 0.9), (1.26, -1.22, 0.55), (-1.24, -1.22, 0.75), (-1.34, 0.1, 0.5))): cluster(B, (x, y, 0.2), l, 0.14 if l > 0.7 else 0.09, out=(x, y), n=12, seed=100 + 20 * k, tilt=0.12, cut={'3': ((0, 0, 1), 0.2 + l * 0.45)})
    seeds(B, 1.36, 0.22, n=110, seed=9, keepout=lambda x, y: y < -1.0 and abs(x) < 0.6, lo=0.84); tray(B, -0.72, -1.26, 0.22, h=0.7); tray(B, 0.56, -1.26, 0.22, h=0.7, seed=2)
    for x, y in ((-1.3, -0.9), (1.3, -1.15)): B.add(team_tri((x, y, 1.55), 0.20, (x * 0.4, -0.8, 0.8)), '4x', keep=1)
    hover(B, 1.05, 2.8, n=6, size=0.34, looks='4x', seed=8, dz=0.4, mat='frost', w=0.17)
    site(B, 1.35, 0.22, seed=1, sc=0.8); growing(B, (0, 0, 0.2), 0.9, 0.17, n=7, seed=7, looks='1'); lattice(B, 1.2, 0.25, 2.1, n=4, looks='2', hoops=(1.2, 1.9), ph=math.pi / 4); lattice(B, 0.95, 1.4, 3.6, n=3, looks='3', hoops=(2.6, 3.2), c=(-0.1, 0)); hover(B, 0.7, 1.9, n=8, size=0.36, looks='2', seed=50); hover(B, 0.6, 2.9, n=7, size=0.3, looks='3', seed=60)
    B.hit((0.5, -0.4, 2.6), 0.95); B.hit((-1.2, 1.1, 2.6), 0.7); B.hit((0.9, -0.7, 1.2), 0.6); B.hit((1.35, 0.6, 1.4), 0.5)
    rubble(B, [(0.9, -1.1, 0.35), (-1.1, 0.9, 0.35), (1.2, 0.5, 0.25), (0.1, -1.25, 0.3)], seed=5, n=12, size=0.3); fallen(B, (-1.35, 0.7, 0.38), (-1.2, -0.7, 0.36), 0.17, seed=81)
    return B
