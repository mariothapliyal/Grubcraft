"""The Choir's bridge, dam, siege stair and field works, each a kit to the rules the game's old kits state (assets-src/buildings/
bridges.ron, dams.ron, siege-ramps.ron): one tile is one unit, runs lie along the model's z (here y), outer sides face +x, every piece
keeps its place. Uphill on the stair is -z (here +y)."""
from cparts import *
X, Y, Z = V(1, 0, 0), V(0, 1, 0), V(0, 0, 1)


def kit(name, states, atlas=2048, kind='wall', derived=None):
    B = Building(name, kind, atlas); B.states = states; B.derived = derived or {}; return B


def slabs(B, lk, x0, x1, y0, y1, z, th, seed, nx, ny, mat='frost', drop=(), gap=0.012, jit=0.006, chips=2, keep=2):
    """A floor of fused glass slabs, staggered row by row."""
    g = np.random.RandomState(seed); dy = (y1 - y0) / ny
    if not drop: B.add(block([(x0 + .01, y0 + .004), (x1 - .01, y0 + .004), (x1 - .01, y1 - .004), (x0 + .01, y1 - .004)], z - th * .9, z - .022, 'smoke', bev=0, seed=seed, brk='break_glass'), lk, keep=3)      # a bed, so a deck seen from afar has no holes
    for j in range(ny):
        cut = np.linspace(x0, x1, nx + 1); cut[1:-1] += g.uniform(-.18, .18, nx - 1) * (x1 - x0) / nx + (0.22 if j % 2 else -0.22) * (x1 - x0) / nx
        for i in range(nx):
            if (j, i) in drop: continue
            a, b = cut[i] + (gap if i else 0), cut[i + 1] - (gap if i < nx - 1 else 0); c, d = y0 + dy * j + (gap if j else 0), y0 + dy * (j + 1) - (gap if j < ny - 1 else 0)
            B.add(block([(a, c), (b, c), (b, d), (a, d)], z - th, z - abs(g.normal(0, jit)), mat if g.rand() < 0.72 else 'smoke', bev=0.012, chips=chips, seed=seed * 31 + j * 9 + i, brk='break_glass'), lk, keep=keep)


def broken(B, lk, x0, x1, y0, y1, z, seed, n=7):
    g = np.random.RandomState(seed)
    for i in range(n): B.add(shard((g.uniform(x0, x1), g.uniform(y0, y1), z), (g.normal(), g.normal(), g.uniform(-.2, .5)), g.uniform(.14, .30), g.uniform(.03, .06), seed + i, 'frost' if i % 3 else 'smoke', sides=5), lk, keep=1 if i < 3 else 0)


def seams(B, lk, x0, x1, y0, y1, z, seed, n=5):
    """Cracks across a deck: thin zigzags of broken glass just proud of it."""
    g = np.random.RandomState(seed)
    for k in range(n):
        p = V(g.uniform(x0, x1), g.uniform(y0, y1), z)
        for j in range(5):
            q = p + V(g.uniform(-.16, .16), g.uniform(.04, .2) * (1 if k % 2 else -1), 0)
            if not (x0 < q[0] < x1 and y0 < q[1] < y1): break
            B.add(bar(p, q, 0.022 * (1 - .13 * j), 0.012, 'break_glass', bev=0, brk='break_glass', seed=j), lk, keep=1 if j < 2 else 0); p = q


def glass_span():
    S = [('A', ''), ('B', '_deck_b'), ('C', '_deck_c'), ('D', '_deck_broken'), ('E', '_deck_cracked'), ('F', '_stage1'), ('G', '_stage2'), ('H', '_stringer'), ('I', '_rail'), ('J', '_rail_post'), ('K', '_lantern_post'), ('L', '_abutment')]
    P = [(l, h) for l in (1, 2, 3) for h in ('short', 'mid', 'tall')]; ch = 'MNOPQRSTU'; S += [(ch[i], f'_pier_l{l}_{h}') for i, (l, h) in enumerate(P)] + [(c, f'_cutwater_{h}') for c, h in zip('VWY', ('short', 'mid', 'tall'))]
    B = kit('glass-span', tuple(S), 4096); B.budget = (640, 330, 190, 78); z = 0.28
    for k, l in enumerate('ABC'):
        slabs(B, l, -.5, .5, -.5, .5, z, 0.10, 10 + k, 2 + k % 2, 3 + (k == 2)); 
        for y in (-0.5 + 0.02, 0.0, 0.5 - 0.02): B.add(bar((-.5, y, 0.165), (.5, y, 0.165), 0.05, 0.05, 'pewter', bev=0.008, seed=k), l, keep=1)
        for x in (-.3, .3): B.add(bar((x, -.5, 0.20), (x, .5, 0.20), 0.05, 0.012, 'core', bev=0, brk='break_glass'), l)
    slabs(B, 'D', -.5, .5, -.5, .5, z, 0.10, 14, 3, 3, drop=((1, 1), (1, 2), (2, 1))); slabs(B, 'E', -.5, .5, -.5, .5, z, 0.10, 15, 2, 3); seams(B, 'E', -.46, .46, -.46, .46, z + 0.001, 5); broken(B, 'D', -.3, .4, -.2, .4, 0.23, 16, 6)
    for l in 'DE':
        for y in (-0.48, 0.48) + ((0.0,) if l == 'E' else ()): B.add(bar((-.5, y, 0.165), (.5, y, 0.165), 0.05, 0.05, 'pewter', bev=0.008), l, keep=1)
    for l in 'FG':
        for x in (-.42, 0, .42): B.add(bar((x, -.5, 0.15), (x, .5, 0.15), 0.07, 0.09, 'pewter', bev=0.01, seed=3), l, keep=2)
        for y in (-.48, 0, .48): B.add(bar((-.5, y, 0.205), (.5, y, 0.205), 0.05, 0.03, 'pewter_dark', bev=0.006), l, keep=1)
        for s in (-1, 1): B.add(bar((s * .5, -.42, -.3), (s * .5, -.42, 0.62), 0.05, 0.05, 'pewter', up=Y), l); B.add(shard((s * .5, -.42, 0.72), Z, 0.2, 0.04, 4 + s, 'unlit'), l)
    slabs(B, 'G', -.5, .5, -.5, .0, z, 0.08, 17, 3, 2, mat='unlit'); B.add([bar((-.44 + .3 * i, .05, z - .04), (-.18 + .3 * i, .09, z - .04), 0.05, 0.06, 'break_growth', brk='break_growth', bev=0) for i in range(3)], 'G')
    B.add(bar((0, -.5, 0.155), (0, .5, 0.155), 0.14, 0.13, 'pewter', bev=0.02), 'H', keep=3); B.add([bar((s * 0.071, -.5, 0.155), (s * 0.071, .5, 0.155), 0.03, 0.008, 'core', up=(s, 0, 0), bev=0) for s in (-1, 1)], 'H', keep=1)
    # edge: a glass parapet of thin panes between forks
    for k in range(4):
        a, b = -.5 + .25 * k + .006, -.25 + .25 * k - .006; R = np.stack([Y, Z, X], 1); B.add(block([(a, .27), (b, .27), (b, .56), ((a + b) / 2, .60), (a, .56)], -.018, .018, 'frost' if k % 2 else 'smoke', bev=0.008, R=R, t=(.55, 0, 0), seed=30 + k, brk='break_glass'), 'I', keep=2)
    B.add(bar((.55, -.5, .66), (.55, .5, .66), 0.07, 0.055, 'pewter', bev=0.012), 'I', keep=3); B.add(bar((.55, -.5, .285), (.55, .5, .285), 0.08, 0.05, 'pewter', bev=0.01), 'I', keep=2); B.add(bar((.592, -.47, .66), (.592, .47, .66), 0.028, 0.012, 'team', up=X, bev=0), 'I', keep=1)
    for l, h, g_ in (('J', .82, .26), ('K', 1.05, .34)):
        B.add(block(rect(.13, .15, .56, 0), .04, .30, 'pewter_dark', bev=0.015, brk='break_metal'), l, keep=3); B.add(fork((.56, 0, .28), h - .28, .13, .035, .055, 'pewter', yaw=math.pi / 2, stem=.12, n=6, step=(1, 2, 3))[0], l, keep=2); B.add(shard((.56, 0, h + (0.0 if l == 'J' else .05)), Z, g_, .05 if l == 'J' else .075, 41, 'core'), l, keep=2); B.add(block(rect(.05, .06, .56, 0), .3, .44, 'pewter', bev=0), l, keep=1); B.add(ring_bars(rect(.14, .16, .56, 0), .2, .012, .035, 'team', bev=0), l, keep=1)
    # abutment and piers
    B.add([block(rect(1.0, .48, 0, y), -.53, .08 + .02 * (y > 0), 'stone', bev=.03, chips=3, seed=50 + int(y > 0)) for y in (-.255, .255)], 'L', keep=3); B.add(bar((-.5, 0, .085), (.5, 0, .085), .08, .03, 'pewter', bev=.006), 'L', keep=1)
    for i in range(6): B.add(crystal((-.42 + .17 * i, .50 if i % 2 else -.50, -.35), (0, .15 if i % 2 else -.15, 1), .34, .055, 55 + i, 'frost' if i % 3 else 'smoke', chips=1), 'L', keep=1 if i < 2 else 0)
    for i, (lv, h) in enumerate(P):
        d = {'short': -.6, 'mid': -1.1, 'tall': -1.7}[h]; l = ch[i]; g = np.random.RandomState(60 + i)
        if lv < 3:
            w = .16 if lv == 1 else .22
            for j, x in enumerate((-.34, 0, .34) if lv == 1 else (-.36, -.12, .12, .36)):
                sp = (.10 + .10 * abs(d)) * (1 if j % 2 else -1) if lv == 2 else 0; c = crystal((x, sp, d - .02), (0, -sp, .1 - d) if lv == 2 else (g.normal(0, .02), 0, 1), .16 - d + .6, .10 if lv == 1 else .085, 70 + i * 9 + j, 'smoke' if j % 2 else 'frost', chips=2, taper=.03, sink=0)
                pl = [(V(*q[0]), q[1], q[2]) for q in c.planes] + [(Z, .06, 3)]; B.add(Convex(pl, c.mat, axis=c.axis, seed=c.seed, foot=d, brk='break_glass'), l, keep=3)
                for q in range(2 if lv == 1 else 1): a_ = g.uniform(0, TAU); B.add(crystal((x + .09 * math.cos(a_), sp + .09 * math.sin(a_), d), (0, 0, 1), -d * g.uniform(.3, .6), .05, 200 + i * 20 + j * 3 + q, 'frost', chips=1), l)
            if lv == 2:
                for zz in np.arange(-.35, d + .2, -.55): t = (zz - .1) / (d - .1); s = (.10 + .10 * abs(d)) * t; B.add([bar((-.46, q * s, zz), (.46, q * s, zz), .05, .06, 'pewter', bev=.01, seed=5) for q in (-1, 1)], l, keep=1); B.add([bar((x, -s, zz), (x, s, zz), .035, .045, 'pewter_dark', bev=.005) for x in (-.36, .36)], l)
        else:
            m = max(2, int(round((.05 - d) / .34)))
            for j in range(m): a, b = d + (.03 - d) * j / m, d + (.03 - d) * (j + 1) / m - .006; q = .40 - .05 * j / m; B.add(block([(-.5, -q), (.5, -q), (.5, q), (-.5, q)], a, b, 'stone', bev=.025, chips=2, seed=300 + i * 8 + j), l, keep=3 if m < 4 else 2)
            for s in (-1, 1):
                for x in (-.25, .25): B.add(crystal((x, s * .36, d), (0, -s * .04, 1), .02 - d, .085, 340 + i * 4 + int(x > 0) + (s > 0) * 2, 'frost', chips=1), l, keep=1)
                B.add(bar((-.5, s * .40, -.16), (.5, s * .40, -.16), .02, .05, 'core', up=(0, s, 0), bev=0, brk='break_glass'), l)
        B.add(bar((-.5, 0, .07), (.5, 0, .07), .30 if lv < 3 else .5, .06, 'pewter', bev=.012, seed=lv), l, keep=3)
    for i, (l, d) in enumerate(zip('VWY', (-.6, -1.1, -1.7))):
        m = max(2, int(round(-d / .34)))
        for j in range(m): a, b = d + (0 - d) * j / m, d + (0 - d) * (j + 1) / m - .006; q = .40 - .05 * j / m; B.add(block([(0, -q), (.26, -q), (.61, 0), (.26, q), (0, q)], a, b, 'stone', bev=.025, chips=2, seed=400 + i * 8 + j), l, keep=3 if m < 4 else 2)
        B.add(sweep([(.03, -.36, .01), (.25, -.36, .01), (.56, 0, .01), (.25, .36, .01), (.03, .36, .01)], prof(.05, .05), 'pewter', up=Z, step=(1, 1, 1)), l, keep=1); B.add(crystal((.30, 0, -.12), (.3, 0, 1), .34, .09, 420 + i, 'violet', chips=1), l, keep=1)
    return B


def glass_sluice():
    B = kit('glass-sluice', (('A', ''), ('F', '_stage1'), ('G', '_stage2'), ('H', '_stage3'), ('B', '_deck'), ('C', '_parapet'), ('D', '_upstream'), ('E', '_downstream'), ('I', '_sluice'), ('J', '_deck_cracked'), ('K', '_deck_broken')), 4096); T = 1.0
    def mass(l, z0, z1, seed, mat='frost', rows=5, hole=False):
        dz = (z1 - z0) / rows
        for j in range(rows):
            a, b = z0 + dz * j + (.006 if j else 0), z0 + dz * (j + 1) - .006; cut = (-.5, -.02 + .16 * (1 if j % 2 else -1), .5)
            if hole and a > -.75 and b < .35: B.add(block([(-.5, -.5), (.5, -.5), (.5, -.27), (-.5, -.27)], a, b, 'smoke', bev=.02, seed=seed + j, brk='break_glass'), l, keep=2); B.add(block([(-.5, .27), (.5, .27), (.5, .5), (-.5, .5)], a, b, 'smoke', bev=.02, seed=seed + j + 40, brk='break_glass'), l, keep=2); continue
            for i in range(2): B.add(block([(-.51, cut[i] + (.006 if i else 0)), (.51, cut[i] + (.006 if i else 0)), (.51, cut[i + 1] - (.006 if not i else 0)), (-.51, cut[i + 1] - (.006 if not i else 0))], a, b, (mat if (i + j + seed) % 3 else 'smoke') if j else 'stone', bev=.025, chips=2, seed=seed * 13 + j * 3 + i, brk='break_glass' if j else 'break_stone'), l, keep=3)
    def deck(l, seed, **k): slabs(B, l, -.5, .5, -.5, .5, T, .10, seed, 2, 3, **k); B.add([bar((s * .49, -.5, .86), (s * .49, .5, .86), .06, .07, 'pewter', bev=.012, seed=2) for s in (-1, 1)], l, keep=2)
    def para(l, s, seed):
        for k in range(3):
            a, b = -.5 + k / 3 + .006, -.5 + (k + 1) / 3 - .006; B.add(block([(s * .54 - .04, a), (s * .54 + .04, a), (s * .54 + .04, b), (s * .54 - .04, b)] if True else 0, .92, 1.36, 'frost' if (k + seed) % 2 else 'smoke', bev=.018, chips=1, seed=seed * 7 + k, brk='break_glass'), l, keep=2)
        x = s * .60; B.add(bar((s * .56, -.5, 1.385), (s * .56, .5, 1.385), .17, .06, 'pewter', bev=.014, seed=seed), l, keep=3); B.add(bar((s * .65, -.46, 1.385), (s * .65, .46, 1.385), .035, .014, 'team', up=(s, 0, 0), bev=0), l, keep=1); B.add(bar((s * .60, -.5, .95), (s * .60, .5, .95), .10, .10, 'pewter_dark', bev=.012), l, keep=2)
        for y in (-.33, 0, .33): B.add(crystal((s * .56, y, 1.38), (0, 0, 1), .14, .035, seed * 5 + int(y * 10) + 9, 'core' if y == 0 else 'frost', chips=0), l)
        for y in (-.49, .49): B.add(crystal((s * .62, y * .92, -1.0), (0, 0, 1), 1.75, .085, seed * 9 + (y > 0), 'frost', chips=1), l, keep=1)
    for k, l in enumerate('ABCDE'): mass(l, -1.5, .89, 10 + k); deck(l, 20 + k)
    mass('I', -1.5, .89, 17, hole=True); deck('I', 27); mass('J', -1.5, .89, 18); deck('J', 28); seams(B, 'J', -.46, .46, -.46, .46, T + .001, 6, 6); mass('K', -1.5, .5, 19, rows=4); slabs(B, 'K', -.5, .5, -.5, .5, T - .40, .10, 29, 2, 3, drop=((1, 1),)); broken(B, 'K', -.4, .4, -.4, .4, .66, 30, 9)
    for l, s, q in (('A', 1, 1), ('A', -1, 2), ('C', 1, 3), ('D', 1, 4), ('E', 1, 5), ('I', 1, 6)): para(l, s, q)
    for i, y in enumerate((-.34, 0, .34)):      # upstream: battered buttresses that part the water
        B.add(block([(0, 0), (.48, 0), (.10, 2.1), (0, 2.1)], -.12, .12, 'stone' if i != 1 else 'smoke', bev=.03, chips=2, R=np.stack([X, Z, -Y], 1), t=(.51, y, -1.5), seed=40 + i, brk='break_stone' if i != 1 else 'break_glass'), 'D', keep=2)
    for i in range(4):      # downstream: a stepped apron
        w = .16 * (4 - i); B.add(block([(.5, -.5), (.5 + w, -.5), (.5 + w, .5), (.5, .5)], -1.5 + .45 * i, -1.06 + .45 * i, 'frost' if i % 2 else 'smoke', bev=.025, chips=2, seed=50 + i, brk='break_glass'), 'E', keep=2)
        for s in (-1, 1): B.add(block([(.5, s * .385 - .115), (.5 + w, s * .385 - .115), (.5 + w, s * .385 + .115), (.5, s * .385 + .115)], -1.5 + .45 * i, -1.06 + .45 * i, 'smoke' if i % 2 else 'frost', bev=.02, seed=60 + i + s, brk='break_glass'), 'I', keep=2)
    B.add(block(rect(.9, .56, 0, 0), -1.5, -.74, 'smoke', bev=.02, brk='break_glass', seed=71), 'I', keep=3); B.add(block(rect(.10, .56, .10, 0), -.76, .42, 'core', bev=0, brk='break_glass', seed=70), 'I', keep=3); B.add(block(rect(.5, .54, .72, 0), -1.5, -.72, 'pool', bev=.015, brk='break_glass', seed=72), 'I', keep=2)
    o = arch(.56, 1.10, .62); B.add(sweep([V(.55, px, -.74 + py) for px, py in o], prof(.09, .16), 'pewter', up=X, step=(1, 2, 3)), 'I', keep=2)
    for y in (-.16, 0, .16): B.add(bar((.46, y, -.74), (.46, y, .30 - abs(y)), .035, .035, 'pewter_dark', up=X), 'I', keep=1)
    B.add(shard((.62, 0, .62), Z, .36, .085, 73, 'violet'), 'I', keep=2); B.add(hoop((.62, 0, .62), .14, .025, .03, 'pewter', axis=X, n=14, step=(1, 2, 2)), 'I')
    mass('F', -1.5, .1, 74, mat='unlit', rows=3); mass('G', -1.5, .5, 75, mat='unlit', rows=4); mass('H', -1.5, .89, 76); slabs(B, 'H', -.5, .5, -.5, .1, T, .10, 77, 2, 2, mat='unlit')
    for l, h in (('F', .5), ('G', 1.36), ('H', 1.6)):
        for x in (-.55, .55):
            for y in (-.45, .45): B.add(bar((x, y, -.6), (x, y, h), .045, .045, 'pewter', up=X), l, keep=1)
            if l != 'F': B.add([bar((x, -.47, z), (x, .47, z), .035, .035, 'pewter_dark') for z in (.6, h - .1)], l)
        for i in range(3): B.add(shard((-.3 + .3 * i, .2 - .2 * i, {'F': .32, 'G': .8, 'H': 1.4}[l]), (.1, 0, 1), .26, .05, 80 + i, 'unlit'), l)
    return B


def glass_stair():
    B = kit('glass-stair', (('A', ''), ('B', '_deck_b'), ('C', '_deck_broken'), ('D', '_deck_cracked'), ('E', '_footing'), ('F', '_frame'), ('G', '_kerb'), ('H', '_kerb_post'), ('I', '_foot'), ('J', '_head'), ('K', '_buttress')), 4096); B.budget = (2100, 900, 300, 80); z = .30
    def deck(l, y0, y1, seed, ny=4, **k):
        slabs(B, l, -2.5, 2.5, y0, y1, z, .12, seed, 6, ny, gap=.014, jit=.004, keep=1, **k)
        for y in np.linspace(y0 + .12, y1 - .12, max(2, int((y1 - y0) * 2))): B.add(bar((-2.5, y, .10), (2.5, y, .10), .10, .16, 'pewter', bev=.02, seed=seed), l, keep=2)
        n = int(round((y1 - y0) * 4))
        for i in range(n): y = y0 + (y1 - y0) * (i + .5) / n; B.add(bar((-2.4, y, z + .004), (2.4, y, z + .004), .022, .012, 'pewter' if i % 2 else 'core', bev=0, brk='break_glass'), l)      # treads: rough ribs to grip
    deck('A', -.5, .5, 10); deck('B', -.5, .5, 11, ny=3); deck('D', -.5, .5, 12); seams(B, 'D', -2.4, 2.4, -.46, .46, z + .006, 7, 14); deck('C', -.5, .5, 13, drop=((1, 1), (1, 2), (2, 1), (2, 2), (0, 2), (1, 4), (3, 4))); broken(B, 'C', -1.8, 1.6, -.4, .4, .2, 14, 14)
    for i in range(12): a = -2.3 + 4.6 * i / 11; B.add(crystal((a, .22 * (1 if i % 2 else -1), -.30), (0, 0, 1), .70 + .1 * (i % 3), .085, 20 + i, 'unlit' if i % 3 else 'smoke', chips=1), 'E', keep=2 if i % 3 == 0 else 1)
    B.add([bar((-2.45, y, .04), (2.45, y, .04), .09, .09, 'pewter', bev=.015) for y in (-.42, .42)], 'E', keep=2)
    B.add([bar((-2.5, y, .10), (2.5, y, .10), .10, .14, 'pewter', bev=.02) for y in (-.38, .38)], 'F', keep=3); B.add([bar((x, -.5, .205), (x, .5, .205), .06, .06, 'pewter_dark', bev=.01) for x in np.linspace(-2.4, 2.4, 9)], 'F', keep=1); slabs(B, 'F', -2.5, -.6, -.5, .5, .29, .06, 34, 3, 3, mat='unlit', keep=1)
    for i in range(6): B.add(shard((-.3 + .5 * i, .2 * (-1) ** i, .42), (.1, .1, 1), .20, .045, 40 + i, 'unlit'), 'F')
    def kerb(l, y0, y1, s=1, seed=50):
        n = max(2, int(round((y1 - y0) * 4)))
        for k in range(n): a, b = y0 + (y1 - y0) * k / n + .006, y0 + (y1 - y0) * (k + 1) / n - .006; h = .86 + .12 * ((k * 3 + seed) % 4) / 3; B.add(block([(s * 2.52 - .045, a), (s * 2.52 + .045, a), (s * 2.52 + .045, b), (s * 2.52 - .045, b)], .02, h, 'frost' if k % 2 else 'smoke', bev=.02, chips=2, seed=seed + k, brk='break_glass'), l, keep=2)
        B.add(bar((s * 2.52, y0, .40), (s * 2.52, y1, .40), .17, .08, 'pewter', bev=.014, seed=seed), l, keep=3); B.add(bar((s * 2.609, y0 + .04, .40), (s * 2.609, y1 - .04, .40), .04, .012, 'team', up=(s, 0, 0), bev=0), l, keep=1); B.add(bar((s * 2.52, y0, .06), (s * 2.52, y1, .06), .18, .10, 'pewter_dark', bev=.014), l, keep=2)
    def kpost(l, y, s=1, h=1.35, seed=60):
        B.add(block(rect(.24, .26, s * 2.53, y), 0, .42, 'pewter_dark', bev=.02, brk='break_metal'), l, keep=3); B.add(fork((s * 2.53, y, .40), h - .40, .20, .05, .08, 'pewter', yaw=math.pi / 2, stem=.10, n=7, step=(1, 2, 3))[0], l, keep=2); B.add(shard((s * 2.53, y, h + .02), Z, .50, .085, seed, 'core'), l, keep=2); B.add(ring_bars(rect(.26, .28, s * 2.53, y), .34, .014, .04, 'team', bev=0), l, keep=1)
    kerb('G', -.5, .5); kpost('H', 0)
    deck('I', -1.0, 1.0, 70, ny=5, chips=0); deck('J', -.75, .75, 71, ny=4, chips=0)
    for i in range(10): B.add(block([(-2.5 + .5 * i + .006, -1.0), (-2.0 + .5 * i - .006, -1.0), (-2.0 + .5 * i - .006, -.70), (-2.5 + .5 * i + .006, -.70)], 0, .42 + .02 * (i % 2), 'stone' if i % 2 else 'smoke', bev=.03, chips=2, seed=80 + i), 'I', keep=2)
    for s in (-1, 1): kpost('I', -.82, s, .95 - .3 + .35, 90 + s); kerb('I', -.62, .98, s, 100 + s); kpost('J', -.5, s, 1.12, 94 + s); kerb('J', -.32, .74, s, 110 + s)
    B.add(bar((-2.5, .72, .26), (2.5, .72, .26), .10, .12, 'pewter', bev=.02), 'J', keep=3)
    for i, x in enumerate((-.24, .24)): B.add(crystal((x, 0, -.56), (-x * .25, 0, 1), .95, .16, 120 + i, 'frost' if i else 'smoke', chips=2, sink=0), 'KZ'[0], keep=3)
    for q in B.parts[-2:]: q.keep = 3
    B.parts[-2:] = [Convex([(V(*p[0]), p[1], p[2]) for p in q.planes] + [(Z, .06, 3)], q.mat, axis=q.axis, seed=q.seed, foot=-.56, brk='break_glass') for q in B.parts[-2:]]
    for q in B.parts[-2:]: q.looks, q.keep, q.cut, q.hard = 'K', 3, {}, False
    B.add(bar((-.46, 0, .085), (.46, 0, .085), .70, .07, 'pewter', bev=.015), 'K', keep=3); B.add(bar((-.36, 0, -.25), (.36, 0, -.25), .07, .08, 'pewter', bev=.012), 'K', keep=1)
    for i in range(5): a = i * TAU / 5; B.add(crystal((.33 * math.cos(a), .24 * math.sin(a), -.57), (math.cos(a) * .15, math.sin(a) * .15, 1), .36, .06, 130 + i, 'frost', chips=1), 'K', keep=1 if i < 2 else 0)
    return B


def shard_stakes():
    B = kit('shard-stakes', (('A', ''), ('B', '_run_b'), ('C', '_broken')), 2048)
    for l, sd in (('A', 1), ('B', 21), ('C', 41)):
        g = np.random.RandomState(sd); B.add(bar((-.10, -.5, .05), (-.10, .5, .05), .12, .08, 'pewter_dark', bev=.015, seed=sd), l, keep=3); B.add(bar((-.035, -.46, .06), (-.035, .46, .06), .03, .012, 'team', up=X, bev=0), l, keep=1)
        for i in range(5):
            y = -.4 + .2 * i; L = g.uniform(.72, .90); br = l == 'C' and i in (1, 2, 4); B.add(crystal((-.10, y, .0), (.62, g.normal(0, .07), .9), L * (.42 if br else 1), g.uniform(.055, .07), sd * 7 + i, 'frost' if i % 3 else 'smoke', tip=2.4 if not br else .4, chips=2, sink=.08), l, keep=3); B.add(ring_bars(ngon(.075, 6, 0, (0, 0)), 0, .02, .05, 'pewter', bev=.004), '')
            for j in range(2): B.add(crystal((-.10 + g.uniform(-.08, .12), y + g.uniform(-.09, .09), 0), (g.uniform(.0, .5), g.normal(0, .3), 1), g.uniform(.18, .34), .032, sd * 9 + i * 3 + j, 'frost', chips=0), l, keep=1 if j == 0 and i % 2 else 0)
    broken(B, 'C', 0, .5, -.42, .42, .035, 60, 9); return B


def glass_barricade():
    B = kit('glass-barricade', (('A', ''), ('B', '_run_b'), ('C', '_end'), ('D', '_cracked'), ('E', '_broken')), 2048); B.budget = (780, 480, 290, 78); R = np.stack([Y, Z, X], 1)
    for l, sd in (('A', 1), ('B', 21), ('D', 1), ('E', 61)):
        g = np.random.RandomState(sd)
        for i in range(3):
            a, b = -.5 + i / 3 + .008, -.5 + (i + 1) / 3 - .008; h0, h1 = g.uniform(.72, .90), g.uniform(.72, .90); low = l == 'E' and i == 1; h0, h1 = (.22, .34) if low else (h0, h1); B.add(block([(a, -.05), (b, -.05), (b, h1), ((a + b) / 2, max(h0, h1) + (.05 if not low else -.12)), (a, h0)], -.10, .10, 'frost' if (i + sd) % 3 else 'smoke', bev=.028, chips=3, R=R, t=(.02 * (-1) ** i, 0, 0), seed=sd + i, brk='break_glass'), l, keep=3)
        for z in (.26, .60):
            for s in (-1, 1): B.add(bar((s * .135, -.5, z), (s * .135, .5 if l != 'E' or z < .5 else -.1, z), .035, .07, 'pewter', bev=.01, seed=3), l, keep=2 if s > 0 else 1)
            B.add(bar((.156, -.46, z), (.156, .46 if l != 'E' or z < .5 else -.13, z), .028, .012, 'team', up=X, bev=0), l, keep=1)
        for i, y in enumerate((-.33, 0, .33)): B.add(bar((-.13, y, .52), (-.44, y, .0), .055, .055, 'pewter_dark', up=X, bev=.008), l, keep=1); B.add(crystal((.16, y + .1, -.02), (.35, 0, 1), .36, .05, sd + 9 + i, 'frost', chips=1), l, keep=1 if i == 1 else 0)
    B.add(block(rect(.30, .30), -.05, .30, 'pewter_dark', bev=.025, brk='break_metal'), 'C', keep=3); B.add(crystal((0, 0, .2), Z, 1.0, .13, 90, 'frost', chips=3), 'C', keep=3); B.add(ring_bars(ngon(.14, 6), .72, .035, .07, 'pewter', bev=.008), 'C', keep=1); B.add(ring_bars(rect(.31, .31), .22, .014, .045, 'team', bev=0), 'C', keep=1)
    for i in range(4): a = i * TAU / 4 + .6; B.add(crystal((.17 * math.cos(a), .17 * math.sin(a), 0), (math.cos(a) * .25, math.sin(a) * .25, 1), .42, .05, 92 + i, 'smoke', chips=1), 'C', keep=1)
    seams_ = np.random.RandomState(5)
    for k in range(4):
        p = V(.128, seams_.uniform(-.4, .4), .10)
        for j in range(5):
            q = p + V(0, seams_.uniform(-.12, .12), seams_.uniform(.07, .14))
            if abs(q[1]) > .46 or q[2] > .74: break
            B.add([bar(V(s * p[0], p[1], p[2]), V(s * q[0], q[1], q[2]), .02, .014, 'break_glass', up=(s, 0, 0), bev=0, brk='break_glass') for s in (-1, 1)], 'D', keep=1 if j < 2 else 0); p = q
    broken(B, 'E', -.35, .4, -.3, .35, .05, 70, 9); broken(B, 'D', .15, .4, -.4, .4, .04, 75, 4); return B


def shard_mine():
    """Hidden: only the owner sees the tuned shard's crown through the disturbed ground. Sprung: a star of glass thrown up."""
    B = kit('shard-mine', (('A', ''), ('B', '_sprung')), 1024); g = np.random.RandomState(4)
    B.add(lathe((0, 0, -.12), [(.02, 0), (.36, 0), (.40, .10), (.34, .16), (.26, .17), (.02, .17)], 'stone', n=16, step=(1, 2, 2), brk='break_stone'), 'AB', keep=3); B.add(hoop((0, 0, .055), .29, .05, .04, 'pewter', n=18, step=(1, 2, 3)), 'AB', keep=2); B.add(hoop((0, 0, .062), .22, .02, .03, 'team', n=18, step=(1, 2, 3)), 'A', keep=1)
    B.add(shard((0, 0, .10), Z, .26, .13, 5, 'violet', sides=7, up=.5), 'A', keep=3)
    for i in range(7): a = i * TAU / 7; d = V(math.cos(a), math.sin(a), 0); B.add(crystal(d * .19 + V(0, 0, .02), d * .9 + V(0, 0, .5), .22, .035, 10 + i, 'frost', chips=0), 'A', keep=1 if i % 2 else 2)
    for i in range(15): a = i * TAU / 15 + g.uniform(-.1, .1); d = V(math.cos(a), math.sin(a), 0); B.add(crystal(d * g.uniform(.05, .2), d * g.uniform(.3, 1.1) + V(0, 0, 1), g.uniform(.35, .85), g.uniform(.04, .07), 30 + i, 'violet' if i % 4 == 0 else 'frost', tip=2.2, chips=1), 'B', keep=2 if i % 3 == 0 else 1)
    broken(B, 'B', -.45, .45, -.45, .45, .03, 50, 10); return B
