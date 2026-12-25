"""Crystal Levee and Mirror Channel, to the tile layout all four factions share (/mnt/project-files/plans/bank-and-channel-layout.md).
Everything is a strip of an exact cross-section: a height for each distance d from the middle line, laid along straight sides, round the
quarter circle of a corner, or round an end. Open sides are flat cuts at half a tile with no bevel, so any two pieces meet exactly.
Model z = -y here: the corner opens to -y and +x, the end to +y."""
from cparts import *
from models.works import kit, broken
Z = V(0, 0, 1); PIECES = (('4', ''), ('c', '_corner'), ('t', '_tee'), ('x', '_cross'), ('e', '_end'), ('o', '_lone'))


def hexa(plan, z, zb, mat, seed, gaps=(), lift=0.0, bev=0.0, brk='break_glass', gap=0.006, far=None):
    """A convex plan polygon whose corners carry the top heights z (all in one plane), standing on zb. `gaps` = plan edges to draw in."""
    P = [np.array(p, float) for p in plan]; keep = [i for i in range(len(P)) if np.linalg.norm(P[i] - P[i - 1]) > 1e-6]; ed = [i for i in range(len(P))]
    inner = tuple(gaps) + (0,) if far == 'bed' else ()      # sides against a neighbouring strip
    if len(keep) < len(P):
        inner = tuple(k for k, i in enumerate(keep) if i in inner); q = [P[i] for i in keep]; zz = [z[i] for i in keep]; gaps = tuple(k for k, i in enumerate(keep) if (i in gaps)); P, z = q, zz
    m = len(P); area = sum(P[i][0] * P[(i + 1) % m][1] - P[(i + 1) % m][0] * P[i][1] for i in range(m))
    if area < 0: P = P[::-1]; z = list(z)[::-1]; gaps = tuple((m - 2 - k) % m for k in gaps); inner = tuple((m - 2 - k) % m for k in inner)
    T = [V(p[0], p[1], h + lift) for p, h in zip(P, z)]; n = unit(np.cross(T[1] - T[0], T[2] - T[0])); d = max(n @ t for t in T); pl = [(n, d, 3), (V(0, 0, -1), -zb, 3)]
    if far == 'bed': gaps = ()
    hid = [pl[1]]
    for i in range(m):
        e = P[(i + 1) % m] - P[i]; s = unit(V(e[1], -e[0], 0)); o = s[:2] @ P[i] - (gap if i in gaps else 0); pl.append((s, o, 3)); hid += [pl[-1]] if i in inner or far == 'slab' else []
        if bev and i in gaps: q = unit(s + n); a = V(*(s[:2] * o), 0); t = a + Z * ((d - n @ a) / n[2]); pl.append((q, q @ t - bev * .6, 1))
    c = Convex(pl, mat, seed=seed, brk=brk); key = lambda q: (tuple(map(float, q[0])), float(q[1]), q[2])
    if far:      # far away the bed alone carries the shape, whole, inside the budget; the slabs only colour it
        h = {key(q) for q in hid}; al = {key(q) for q in pl}; c.far_hidden = {('whole', 2): h, ('whole', 3): h, ('struck', 2): {key(pl[1])}, ('struck', 3): h} if far == 'bed' else {('whole', 2): h, ('whole', 3): al, ('struck', 2): al, ('struck', 3): al, 'slab': True}
    return c


def lay(shape):
    """The parts of a piece as functions of d: each gives plan corners (in at start, in at end, out at end, out at start) for a strip."""
    out = []
    def side(sx, y0, y1, n, m0=False, m1=False):      # straight run along y, on the side sx; m0/m1 = that end is a mitre at |y| = d
        for k in range(n):
            a, b = y0 + (y1 - y0) * k / n, y0 + (y1 - y0) * (k + 1) / n
            out.append((lambda d0, d1, a=a, b=b, f0=m0 and k == 0, f1=m1 and k == n - 1: [(sx * d0, d0 if f0 else a), (sx * d0, d0 if f1 and b < 0 else b), (sx * d1, d1 if f1 and b < 0 else b), (sx * d1, d1 if f0 else a)], k > 0, k < n - 1))
    def quad(s1, s2, n=2):       # one inner corner of a tee or cross: two arms meeting on the diagonal
        for swap in (0, 1):
            for k in range(n):
                cut = .30 if n > 1 else .5
                def f(d0, d1, k=k, swap=swap, cut=cut):
                    def u(d): return d if k == 0 else max(cut, d)
                    def v(d): return max(cut, d) if (k == 0 and n > 1) else .5
                    q = [(d0, u(d0)), (d0, v(d0)), (d1, v(d1)), (d1, u(d1))]
                    return [((s1 * a, s2 * b) if not swap else (s1 * b, s2 * a)) for a, b in q]
                out.append((f, True, k < n - 1))
    def fan(c, a0, a1, n, r0=0.0, sg=1, ends=(False, False)):      # round a point: radius r0 + sg * d
        for k in range(n):
            t0, t1 = a0 + (a1 - a0) * k / n, a0 + (a1 - a0) * (k + 1) / n
            def f(d0, d1, t0=t0, t1=t1):
                p = lambda t, d: (c[0] + max(0, r0 + sg * d) * math.cos(t), c[1] + max(0, r0 + sg * d) * math.sin(t))
                return [p(t0, d0), p(t1, d0), p(t1, d1), p(t0, d1)]
            out.append((f, k > 0 or ends[0], k < n - 1 or ends[1]))
    H = math.pi / 2
    if shape == 'straight': side(1, -.5, .5, 3); side(-1, -.5, .5, 3)
    if shape == 'corner': fan((.5, -.5), H, 2 * H, 4, .5, 1); fan((.5, -.5), H, 2 * H, 4, .5, -1)
    if shape == 'tee': side(-1, -.5, .5, 3); quad(1, 1); quad(1, -1)
    if shape == 'cross': [quad(a, b) for a in (1, -1) for b in (1, -1)]
    if shape == 'end': side(1, 0, .5, 2); side(-1, 0, .5, 2); fan((0, 0), -2 * H, 0, 5, ends=(True, True))
    def across(x0, x1, n):      # an end wall straight across, its section running out along -y
        for k in range(n): out.append((lambda d0, d1, a=x0 + (x1 - x0) * k / n, b=x0 + (x1 - x0) * (k + 1) / n: [(a, -d0), (b, -d0), (b, -d1), (a, -d1)], k > 0, k < n - 1))
    if shape == 'side-end': side(-1, 0, .5, 2); fan((0, 0), 2 * H, 3 * H, 3, ends=(True, True)); across(0, .5, 2)
    if shape == 'side-end-b': side(1, 0, .5, 2); fan((0, 0), 3 * H, 4 * H, 3, ends=(True, True)); across(-.5, 0, 2)
    if shape == 'middle-end': across(-.5, .5, 3)
    if shape in ('bed', 'bed-b'): side(1 if shape == 'bed' else -1, 0, .5, 2)
    if shape == 'lone': fan((0, 0), 0, 4 * H, 9, ends=(True, True))
    return out


def strips(B, lk, shape, prof, zb, seed, scale=1.0, only=None, keep=2):
    """prof: (d0, d1, z0, z1, material, backing). A backing bed without gaps lies a hair below the slabs and carries the far detail levels."""
    g = np.random.RandomState(seed)
    for j, (f, g0, g1) in enumerate(lay(shape)):
        for i, (d0, d1, z0, z1, mat, back) in enumerate(prof):
            if only and not only(j, i): continue
            if (shape == 'tee' and j >= 3) or shape == 'cross':      # between two arms the strip stops at the tile's corner; the neighbours carry it on
                if d0 >= .5: continue
                if d1 > .5: z1 = z0 + (z1 - z0) * (.5 - d0) / (d1 - d0); d1 = .5
            q = f(d0, d1)
            if poly_area(q) < 1e-5: continue
            zz = [z0, z0, z1, z1]
            if shape == 'corner':      # inside the bend the strip runs out at the tile corner: keep the slope true there
                zz = [z0, z0, z1, z1] if (d1 <= .5 or j < 4) else [z0, z0] + [z0 + (z1 - z0) * (.5 - d0) / (d1 - d0)] * 2
                if d0 >= .5 and j >= 4: continue
            m = mat if isinstance(mat, str) else mat[(j * 2 + i + (g.rand() < .3)) % len(mat)]
            br = 'break_stone' if m in ('stone', 'paving') else 'break_metal' if m.startswith('pewter') else 'break_glass'
            lo = zb if np.isscalar(zb) else min(z0, z1) - zb[0]
            gp = [k for k, on in ((0, i > 0), (1, g1), (2, i < len(prof) - 1), (3, g0)) if on]
            far = lk not in ('1', '2') and not (shape == 'corner' and j >= 4)
            B.add(hexa(q, zz, lo, back, seed + 5, gaps=gp, lift=-.014, brk=br, far='bed' if far else None), lk, keep=3)
            B.add(hexa(q, zz, min(z0, z1) - .05, m, seed + j * 9 + i, gaps=gp, bev=.007, brk=br, gap=.004, far='slab' if far else None), lk, keep=keep)


def poly_area(q): return abs(sum(q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1] for i in range(4))) / 2


def sl(a, b, za, zb):
    return lambda d: za + (zb - za) * (d - a) / (b - a)


GL = ('frost', 'frost', 'smoke')


def pegs(B, lk, pts, h=.42):
    for i, (x, y) in enumerate(pts): B.add(bar((x, y, -.1), (x, y, h), .035, .035, 'pewter', up=(1, 0, 0)), lk, keep=1); B.add(shard((x, y, h + .09), Z, .16, .032, 7 + i, 'unlit'), lk, keep=1)


def crystal_levee():
    """Fused glass on a dark stone foot, half a tile high, smooth enough to march over; a line of light runs along the crest."""
    B = kit('crystal-levee', PIECES + (('b', '_b'), ('1', '_stage1'), ('2', '_stage2'), ('d', '_damaged'), ('p', '_pieces')), 4096)
    B.budget = (1350, 950, 500, 290); B.piece_budget = (1350, 950, 300, 80); s = sl(.18, .58, .5, 0.0); P = [(0, .03, .5, .5, 'core', 'core'), (.03, .18, .5, .5, GL, 'smoke'), (.18, .215, .5, s(.215), 'pewter', 'pewter'), (.215, .45, s(.215), s(.45), GL, 'smoke'), (.45, .58, s(.45), 0.0, 'stone', 'stone')]
    for (l, _), shape in zip(PIECES, ('straight', 'corner', 'tee', 'cross', 'end', 'lone')): strips(B, l, shape, P, -.15, 10 + ord(l))
    strips(B, 'b', 'straight', P, -.15, 77)
    strips(B, '1', 'straight', [(.30, .45, .02, .02, 'stone', 'stone'), (.45, .58, s(.45), 0.0, 'stone', 'stone')], -.15, 90); pegs(B, '1', ((-.2, -.35), (.2, -.35), (-.2, .35), (.2, .35)))
    strips(B, '2', 'straight', [(0, .30, .22, .22, 'unlit', 'unlit'), (.30, .45, .24, s(.45), 'unlit', 'unlit'), (.45, .58, s(.45), 0.0, 'stone', 'stone')], -.15, 91); pegs(B, '2', ((-.2, -.35), (.2, -.35), (-.2, .35), (.2, .35)), .62)
    B.derived = {'d': ('4', [(V(.12, .02, .56), .27), (V(.42, -.05, .34), .22)])}; g = np.random.RandomState(4)
    for i in range(12): a = g.uniform(-.34, .34); x = g.uniform(.02, .78); B.add(shard((x, a, max(.03, .20 - .28 * abs(x - .1))), (g.normal(), g.normal(), .2), g.uniform(.12, .24), g.uniform(.03, .05), 60 + i, 'frost' if i % 3 else 'smoke'), 'd', keep=1 if i < 4 else 0)
    return B


def mirror_channel():
    """A ditch lined with polished glass: pale plates down both sides, a dark bed with a line of light, a pewter lip."""
    F = dict(zip('4ctxeo', 'FCTXEO')); B = kit('mirror-channel', PIECES + tuple((F[l], (n + '-full') if n else '_full') for l, n in PIECES) + (('s', '_side'), ('S', '_side-full'), ('m', '_middle'), ('M', '_middle-full'), ('u', '_side-end'), ('U', '_side-end-full'), ('v', '_side-end-b'), ('V', '_side-end-b-full'), ('n', '_middle-end'), ('N', '_middle-end-full'), ('w', '_causeway'), ('W', '_causeway-side'), ('1', '_stage1'), ('2', '_stage2'), ('d', '_damaged'), ('D', '_damaged-full'), ('p', '_pieces')), 4096)
    B.budget = (1350, 950, 500, 290); B.piece_budget = (1350, 950, 300, 80); s = sl(.24, .44, -.5, 0.0); zw = -.12; dw = .24 + .2 * .38 / .5
    P = [(0, .025, -.5, -.5, 'core', 'core'), (.025, .24, -.5, -.5, ('smoke', 'smoke', 'stone'), 'stone'), (.24, .44, -.5, 0.0, GL, 'smoke'), (.44, .52, 0.0, .05, 'pewter', 'pewter'), (.52, .60, .05, 0.0, 'stone', 'stone')]
    for (l, _), shape in zip(PIECES, ('straight', 'corner', 'tee', 'cross', 'end', 'lone')):
        strips(B, l + F[l], shape, P, -.6, 10 + ord(l)); strips(B, F[l], shape, [(0, dw, zw, zw, 'pool', 'pool')], (.03,), 40)
    # lines dug side by side: one wall left off, or both, the bed running flat to the tile's edge
    flat = P[:2] + [(.24, .5, -.5, -.5, ('stone', 'smoke', 'stone'), 'stone')]; near, far = (lambda j, i: j < 3), (lambda j, i: j >= 3)
    strips(B, 'sS', 'straight', flat, -.6, 50, only=near); strips(B, 'sS', 'straight', P, -.6, 51, only=far); strips(B, 'mM', 'straight', flat, -.6, 52)
    strips(B, 'S', 'straight', [(0, .5, zw, zw, 'pool', 'pool')], (.03,), 41, only=near); strips(B, 'S', 'straight', [(0, dw, zw, zw, 'pool', 'pool')], (.03,), 42, only=far); strips(B, 'M', 'straight', [(0, .5, zw, zw, 'pool', 'pool')], (.03,), 43)
    for l, wall, beds in (('u', 'side-end', ('bed',)), ('v', 'side-end-b', ('bed-b',)), ('n', 'middle-end', ('bed', 'bed-b'))):      # the closed ends of a wide moat
        L = l.upper(); strips(B, l + L, wall, P, -.6, 60); strips(B, L, wall, [(0, dw, zw, zw, 'pool', 'pool')], (.03,), 61)
        for b in beds: strips(B, l + L, b, flat, -.6, 62); strips(B, L, b, [(0, .5, zw, zw, 'pool', 'pool')], (.03,), 63)
    # causeway: glass slabs over a culvert, flat across; both ends closed but for the water's way
    Yb = [(-.5, -.17), (-.17, .17), (.17, .5)]
    for l, xr in (('w', .62), ('W', .5)):
        B.add(block([(-.62, -.5), (xr, -.5), (xr, .5), (-.62, .5)], -.09, .012, 'smoke', bev=0, brk='break_glass'), l, keep=3); w = (xr + .62) / 4
        for i, (a, b) in enumerate(Yb):
            for j in range(4): x0 = -.62 + w * j; B.add(hexa([(x0, a), (x0 + w, a), (x0 + w, b), (x0, b)], [.03] * 4, -.04, GL[(i + j) % 3], 200 + i * 4 + j, gaps=[k for k, on in ((0, i > 0), (1, j < 3), (2, i < 2), (3, j > 0)) if on], bev=.008), l, keep=2)
    for e in (-1, 1):
        for sx in (-1, 1):
            for l, x1 in (('w', .62), ('W', .62 if sx < 0 else .5)): B.add(block([(min(sx * .32, sx * x1), e * .44 - .06), (max(sx * .32, sx * x1), e * .44 - .06), (max(sx * .32, sx * x1), e * .44 + .06), (min(sx * .32, sx * x1), e * .44 + .06)], -.6, -.09, 'stone', bev=.012, seed=9), l, keep=3)
            B.add(bar((sx * .305, e * .44, -.6), (sx * .305, e * .44, -.09), .05, .10, 'pewter', up=(0, 1, 0), bev=.008), 'wW', keep=2)
        B.add(bar((-.3, e * .44, -.125), (.3, e * .44, -.125), .10, .06, 'pewter', bev=.01), 'wW', keep=2)
    B.add(block(rect(.64, 1.0), -.6, -.5, 'stone', bev=0), 'wW', keep=2); B.add([block(rect(.04, .78, sx * .34), -.6, -.09, 'smoke', bev=0, brk='break_glass') for sx in (-1, 1)], 'wW', keep=2)
    strips(B, '1', 'straight', [(0, .30, -.14, -.14, 'stone', 'stone'), (.30, .44, -.14, 0.0, 'stone', 'stone')], -.6, 90); strips(B, '1', 'straight', [(.52, .60, .05, 0.0, 'stone', 'stone')], -.1, 92); pegs(B, '1', ((-.56, -.4), (.56, -.4), (-.56, .4), (.56, .4)), .34)
    strips(B, '2', 'straight', [(0, .24, -.5, -.5, 'stone', 'stone'), (.24, .44, -.5, 0.0, ('unlit', 'stone'), 'stone'), (.44, .52, 0.0, .05, 'pewter', 'pewter'), (.52, .60, .05, 0.0, 'stone', 'stone')], -.6, 91); pegs(B, '2', ((-.56, -.4), (.56, .4)), .34)
    hits = [(V(.36, .04, .02), .20), (V(-.40, -.08, .04), .14)]; B.derived = {'d': ('4', hits), 'D': ('F', hits)}; g = np.random.RandomState(8)
    for i in range(16):
        y = g.normal(0, .13); x = g.uniform(-.24, .30); z = -.44 + .34 * max(0, 1 - abs(y) / .36) * g.uniform(.3, 1); L = g.uniform(.16, .30)
        B.add(shard((x, np.clip(y, -.34, .34), z), (g.normal(), g.normal(), .3), L, L * .28, 60 + i, 'frost' if i % 3 else 'smoke') if i % 3 else block(ngon(L * .55, 6, i, (x, np.clip(y, -.3, .3))), -.6, z + .06, 'stone', bev=.02, chips=2, seed=i), 'dD', keep=2 if i % 3 == 0 else 1 if i < 8 else 0)
    return B
