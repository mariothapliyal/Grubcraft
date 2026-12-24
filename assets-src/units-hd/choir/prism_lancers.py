from body import *
def prism_head(m, s=1., seed=301, B='Float.Head'):
    """a tall three-sided violet prism, point forward, leaded like a lantern"""
    h, z = 1.66, .045; q = lambda x, y, w: V(0, h, z) + V(x, y, w) * s
    P = [q(0, .06, .125), q(0, .20, .095), q(.086, -.015, -.045), q(-.086, -.015, -.045), q(.072, .205, -.05), q(-.072, .205, -.05), q(0, .345, -.015), q(0, -.085, -.005)]
    m.gem(hull(P, seed, axis=V(0, 1, 0)), 'violet', B, bev=.004, glow=1.2, crack=6, dens=1.5)
    for a, b in ((7, 0), (0, 1), (1, 6), (7, 2), (7, 3), (2, 4), (3, 5), (4, 6), (5, 6), (1, 4), (1, 5), (0, 2), (0, 3)):
        came(m, B, [P[a], P[b]], r=.0042 if (a, b) not in ((0, 1), (1, 6)) else .0055, seed=seed + 9 + a * 9 + b)
    for k in (-1, 1): m.gem(crystal(q(k * .112, .02, -.03), (k * .16, 1, -.12), .19 * s, .017, sides=5, tip=.4, base_tip=.3, seed=seed + 29 + k), 'frost', B, bev=.002, lod=2, glow=1., crack=2)
    m.gem(crystal(q(0, .10, .108), (0, .25, 1), .034, .020, sides=6, tip=.6, base_tip=.0, seed=seed + 39), 'glowviolet', B, bev=.002, lod=2); rose(m, B, q(0, .105, .118), V(0, .25, 1), .030, seed=seed + 44, petals=3)
if __name__ == '__main__':
    m = Model('prism-lancers', OLD + 'prism-lancers/prism-lancers.glb')
    torso(m, .19, .125, seed=13, heart='glowviolet'); arms(m, (.050, .045), seed=110); legs(m, (.070, .055), seed=210); yoke(m)
    prism_head(m)
    team_shard(m)
    # beam lance
    W = 'Wrist.R'; g0, g1 = V(-.52, 1.44, .13), V(-.84, 1.39, -.10); d = unit(g1 - g0); G = g0 + d * .08; f = wframe(G, G + d, V(0, 1, 0))
    m.patch(lathe(f(0, 0), d, [(.0, -.75), (.016, -.75), (.020, -.70), (.020, -.16), (.024, -.155), (.024, -.135), (.021, -.13), (.021, .13), (.025, .135), (.025, .16), (.021, .165), (.0195, .60), (.027, .61), (.027, .64), (.020, .66), (.019, .90), (.030, .93), (.026, .97), (.0, .97)]),
            [(12, 18), (8, 18), (4, 6), (3, 1)], 'iron', W, seed=400, dens=.55)
    for y0, y1 in ((-.115, -.045), (.045, .115), (.22, .38)):     # team bands; the middle is left for the fist
        m.patch(lathe(f(0, 0), d, [(.020, y0), (.0265, y0 + .004), (.0265, y1 - .004), (.020, y1)]), [(12, 3), (8, 3), (4, 1), (3, 1)], 'team', W, seed=int(410 + y0 * 100), dens=.8)
        for y in (y0, y1): m.ring(f(0, y), d, .0262, W, w=.007, t=.006, lod=1, n=14, seed=int(430 + y * 100), dens=.5)
    q = np.linspace(0, 6 * math.pi, 40); m.bar([f(math.cos(a) * .0225, .66 + a / q[-1] * .22, math.sin(a) * .0225) for a in q], .0035, W, segs=((60, 5), (24, 3)), mat='pewter', seed=440, dens=.5)
    fork_prongs(m, W, f, .93, .40, .058, r=.0105, base=.06, seed=450)
    fork_prongs(m, W, lambda a, b, c=0.: f(c, b, a), .93, .24, .040, r=.007, base=.05, seed=452, lod=1)
    m.gem(crystal(f(0, 1.00), d, .34, .033, sides=6, tip=.42, base_tip=.2, seed=460, ref=V(0, 1, 0)), 'violet', W, bev=.003, glow=1.5, crack=4, dens=1.2)
    m.gem(crystal(f(0, 1.12), d, .15, .013, sides=4, tip=.5, base_tip=.4, seed=461), 'glowviolet', W, bev=.002, lod=0)
    for s in (-1, 1): m.gem(crystal(f(s * .072, 1.10), d + unit(f(s, 0) - f(0, 0)) * .10, .17, .013, sides=5, tip=.4, base_tip=.3, seed=465 + s), 'frost', W, bev=.002, lod=1, glow=1.)
    m.gem(crystal(f(0, -.735), -d, .15, .029, sides=6, tip=.5, base_tip=.25, seed=470), 'shadow', W, bev=.003, lod=3, glow=.8)
    fist(m, W, G, d, .021, V(-1, 0, 0), 'shadow', seed=480)
    finish(m)
