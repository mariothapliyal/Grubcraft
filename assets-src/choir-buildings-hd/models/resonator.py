"""Resonator (2 x 2): a great pewter tuning fork grown into by crystal, a cyan gem humming between its tines, the tuned seep at its foot."""
from cparts import *


def fork_body(B, H=3.05, core='core', pool='pool', wave=0.30):
    base(B, 0.98, 0.32, 0, 0.17, seed=1, per=0.55)
    base(B, 0.72, 0.24, 0.17, 0.36, seed=2, per=0.45, band=False, looks='234', inset=0.24)
    # collar and socket
    B.add(ring_blocks(octo(0.36, 0.13), octo(0.12, 0.04), 0.35, 0.47, 'pewter_dark', seed=4, per=0.3, bev=0.02, brk='break_metal'), '234')
    B.add(lathe((0, 0, 0.47), [(0.29, 0), (0.29, 0.04), (0.23, 0.09), (0.19, 0.15), (0.17, 0.20)], 'pewter', n=20), '234')
    p, tops = fork((0, 0, 0.50), H - 0.50, 0.94, 0.18, 0.27, 'pewter', stem=0.05, n=16, flare=0.03, wave=wave, nodes=4, step=(2, 3, 6))
    B.add(p, '2341'[:3], keep=3, cut={'2': ((0, 0, 1), 1.55)}, hard=False)
    for i, t in enumerate(tops):
        s = -1 if i == 0 else 1
        B.add(crystal(t - V(0, 0, 0.05), (0.02 * s, 0, 1), 0.42, 0.115, 11 + i, 'frost'), '34', keep=1)
        for z, w in ((H * 0.42, 0.24), (H * 0.72, 0.22), (H * 0.955, 0.20)):      # collars gripping the tine
            x = s * (0.47 + 0.03 * ((z - 1.0) / (H - 1.0)) ** 2)
            B.add(ring_bars([(x - w / 2, -0.165), (x + w / 2, -0.165), (x + w / 2, 0.165), (x - w / 2, 0.165)], z, 0.045, 0.075, 'pewter_dark', seed=20), '34')
        x = s * 0.592; B.add(bar((x, 0, H * 0.46), (x + s * 0.012, 0, H * 0.69), 0.15, 0.035, 'team', up=(s, 0, 0), bev=0.006), '34', keep=2)
        # crystal that has taken hold of the metal
        cluster(B, (s * 0.44, 0.10, 0.62), 1.15, 0.11, out=(s, 0.7), n=8, seed=70 + i * 9, tilt=0.12, looks='34')


def build():
    B = Building('resonator', 'main', 2048, chunks=8)
    fork_body(B)
    gz = 1.86
    B.add(shard((0, 0, gz), (0, 0, 1), 0.96, 0.25, 5, 'core', sides=6, up=0.52, chips=2), '4x', keep=3)
    B.add(shard((0, 0, gz - 0.3), (0.5, 0.2, 1), 0.62, 0.17, 5, 'dead', sides=6, up=0.52), 'd', hard=True)
    B.add(shard((0, 0, gz), (0, 0, 1), 0.86, 0.19, 5, 'unlit', sides=6, up=0.52), '3', keep=2)
    for r, ax, m in ((0.35, (0.15, 1, 0.2), 'pewter'), (0.40, (-0.5, 0.8, -0.35), 'pewter_dark')):
        B.add(hoop((0, 0, gz), r, 0.03, 0.045, m, axis=ax, n=32, step=(2, 4, 4)), '4', keep=1)
    # the tuned seep
    B.add(lathe((0, -0.60, 0.17), [(0.27, 0), (0.33, 0.10), (0.345, 0.27), (0.32, 0.305), (0.275, 0.295), (0.25, 0.2), (0.02, 0.17)], 'pewter', n=28), '1234', keep=1)
    B.add(block(ngon(0.262, 14, 0, (0, -0.60)), 0.17, 0.425, 'pool', bev=0), '234', keep=2)
    # growth round the foot
    for k, (x, y, l) in enumerate(((-0.66, 0.60, 1.55), (0.66, 0.62, 1.25), (0.78, -0.28, 0.62), (-0.78, -0.34, 0.52))):
        cluster(B, (x, y, 0.16), l, 0.18 if l > 0.7 else 0.11, out=(x, y), n=12, seed=100 + 20 * k, tilt=0.12, cut={'3': ((0, 0, 1), 0.16 + l * 0.45)})
    cluster(B, (0.02, 0.36, 0.36), 1.0, 0.13, out=(0, 1), n=10, seed=190, tilt=0.12, looks='34', cut={'3': ((0, 0, 1), 0.7)})
    g = np.random.RandomState(3)
    for i in range(60):     # small points seeded along the joints
        a = g.uniform(0, TAU); r = g.uniform(0.62, 0.9); x, y = r * math.cos(a), r * math.sin(a)
        if y < -0.25 and abs(x) < 0.45: continue
        B.add(crystal((x, y, 0.16), (g.normal(0, .3), g.normal(0, .3), 1), g.uniform(0.08, 0.22), g.uniform(0.02, 0.04), 300 + i, 'frost', chips=0), '4')
    hover(B, 0.80, 1.45, n=6, size=0.36, looks='4x', seed=8, dz=0.55, mat='frost', w=0.17)
    for s in (-1, 1): B.add(team_tri((s * 0.80, -0.78, 0.72), 0.16, (s * 0.35, -0.75, 0.75)), '4x', keep=1)
    # being sung into shape
    for x, y in ((-0.84, -0.84), (0.84, -0.84), (0.84, 0.84), (-0.84, 0.84)):
        B.add(fork((x, y, 0.0), 0.62, 0.13, 0.03, 0.03, 'pewter', yaw=math.atan2(y, x) + math.pi / 2, stem=0.12, n=5, dens=0.6)[0], '1', keep=2)
    growing(B, (0, 0, 0.16), 0.9, 0.12, n=6, seed=7, looks='1', frac=0.4)
    heap(B, (-0.58, 0.52, 0.17), seed=40, looks='12'); ingots(B, (0.62, 0.55, 0.17), 0.5, looks='12')
    lattice(B, 0.86, 0.35, 2.7, n=3, looks='2', hoops=(1.1, 1.95)); lattice(B, 0.86, 0.35, 3.3, n=3, looks='3', hoops=(1.5, 2.4, 3.0))
    hover(B, 0.50, 1.95, n=7, size=0.30, looks='2', seed=50); hover(B, 0.6, 2.5, n=5, size=0.26, looks='3', seed=60)
    # struck
    B.hit((0.62, -0.1, 2.75), 0.95); B.hit((-0.85, 0.75, 1.0), 0.55); B.hit((0.9, -0.75, 0.3), 0.42)
    rubble(B, [(0.75, -0.6, 0.35), (-0.6, 0.75, 0.3), (0.35, 0.5, 0.3)], seed=5, n=9, size=0.24)
    p, _ = fork((-0.35, -0.86, 0.30), 1.25, 0.01, 0.17, 0.25, 'pewter', stem=0, n=2, ax=align((1, 0.22, 0.12)))
    B.add(p[1], 'd', hard=True)
    return B
