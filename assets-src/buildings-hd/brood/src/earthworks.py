"""Brood Spoil Bank and Gnawed Ditch, one tile a piece, on the layout all factions share (plans/bank-and-channel-layout.md).
Game z is -y while modelling: the straight runs along y. At an open side the section is exact and bare of bumps, and the
colour there depends only on the place along the section, so any two pieces meet without a seam.
    earthworks.py OUT [size] [spoil-bank|gnawed-ditch]"""
import sys
from brood_parts import *
from structure_kit import cells, srgb, out
from halls import PLAIN, DARK
from walls import nubs
from gates import beam
A = np.abs; hyp = np.hypot
BANK = ([0, .18, .27, .42, .54, .58, .62], [.50, .50, .435, .165, .02, 0, -.15]); DITCH = ([0, .24, .30, .38, .44, .52, .60, .63], [-.50, -.50, -.44, -.17, 0, .05, 0, -.10])
PIECE = {     # distance to the middle line; open sides as (x0, x1, y0, y1) flags
    'straight': (lambda x, y: A(x), (0, 0, 1, 1)), 'corner': (lambda x, y: A(hyp(x - .5, y + .5) - .5), (0, 1, 1, 0)), 'tee': (lambda x, y: np.minimum(A(x), np.where(x > 0, A(y), 9)), (0, 1, 1, 1)),
    'cross': (lambda x, y: np.minimum(A(x), A(y)), (1, 1, 1, 1)), 'side': (lambda x, y: np.where(x > 0, 0, A(x)), (0, 1, 1, 1)), 'middle': (lambda x, y: 0 * A(x) + 0 * y, (1, 1, 1, 1)),     # two or three lines side by side read as one wide ditch
    'side-end': (lambda x, y: hyp(np.maximum(0, -x), np.maximum(0, -y)), (0, 1, 0, 1)), 'side-end-b': (lambda x, y: hyp(np.maximum(0, x), np.maximum(0, -y)), (1, 0, 0, 1)), 'middle-end': (lambda x, y: 0 * x + np.maximum(0, -y), (1, 1, 0, 1)),     # they close a wide ditch
    'end': (lambda x, y: np.where(y > 0, A(x), hyp(x, y)), (0, 0, 0, 1)), 'lone': (lambda x, y: hyp(x, y), (0, 0, 0, 0))}
def section(tab): f = PchipInterpolator(*tab); return lambda d: f(np.minimum(d, tab[0][-1]))
def edge(x, y, op): return np.minimum.reduce([np.full(np.shape(x), 9.0)] + [e for o, e in zip(op, (x + .5, .5 - x, y + .5, .5 - y)) if o])

def tile(piece, tab, bottom, ext, amp=.02, seed=0, shape=None, flat=False):
    """The solid of a tile: the height over the ground plan on top, a flat underside, closed all round."""
    D, op = PIECE[piece]; sec = section(tab); x0, x1, y0, y1 = [s * (.5 if o else ext) for s, o in zip((-1, 1, -1, 1), op)]; sh = .84
    def f(u, v):
        u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float)); top = (u <= sh) | (u > .99999); t = np.where(u <= sh, u / sh, clamp(1 - ((u - sh) / (1 - sh) - .004) / .992)); x = x0 + (x1 - x0) * t; y = y0 + (y1 - y0) * v
        d = D(x, y); h = sec(d); k = smooth(0, .16, edge(x, y, op))
        if shape: h = shape(h, x, y, d, k)
        P = np.stack([x, y, 0 * x], -1); h = h + amp * k * (noise(P, 5.5, seed, 3) - .15) * (1 if flat else 1 - .75 * smooth(.40, .5, h)) * smooth(ext, ext - .06, d) - .012 * k * np.maximum(0, noise(P, 17, seed + 3, 2))
        return np.stack([x, y, np.where(top, h, bottom)], -1)
    f.share = sh; kx = [s * a for a in tab[0][1:-1] for s in (-1, 1)] + [0]; key = [] if piece in ('lone', 'middle', 'middle-end') else [s * a for a in ((.18, .54) if tab is BANK else (.24, .44, .52)) for s in (-1, 1)]
    mu = [(a - x0) / (x1 - x0) for a in key if x0 < a < x1 and not (piece in ('side', 'side-end') and a > 0 or piece == 'side-end-b' and a < 0)]; mv = [(a - y0) / (y1 - y0) for a in key if y0 < a < y1] if piece in ('corner', 'tee', 'cross') else []
    if piece in ('side-end', 'side-end-b', 'middle-end'): mv = [(-a - y0) / (y1 - y0) for a in (.52, .44, .24)]
    f.must = (mu, mv); f.piece = piece; f.rim = True; return f

def soil(ditch=False):
    """Chewed-out earth: dark clods bound with spit, crumbs of shell and bone, old claw rakes, a wet sheen low down."""
    def look(P, c):
        n = noise(P, 3.2, 1, 4); f = noise(P, 34, 2, 3); m = noise(P, 9, 3, 3); d, i = cells(P + .02 * m[..., None], .085, 5); e = d[..., 1] - d[..., 0]; cr = 1 - smooth(.0, .018, e); r = np.random.default_rng(4).random(int(i.max()) + 1)[i[..., 0]]
        col = mix(srgb('#2e1d15'), srgb('#76543a'), clamp(.42 + .4 * n + .28 * m)); col = mix(col, col * (.72 + .6 * r)[..., None], .7); col = mix(col, srgb('#190e0b'), cr * .7)
        d2, j = cells(P, .034, 9); q = np.random.default_rng(6).random(int(j.max()) + 1)[j[..., 0]]; chip = (1 - smooth(.008, .013, d2[..., 0])) * (q > .80); col = mix(col, np.where((q > .92)[..., None], srgb('#c9b184'), srgb('#5e2415')), chip * .9)
        spit = smooth(.30, .75, noise(P, 4.2, 8, 3)); col = mix(col, srgb('#8a5320'), spit * .5); z = P[..., 2]; wet = smooth(-.10, -.34, z) if ditch else 0 * z
        col = mix(col, srgb('#3b1c20'), wet * .6); h = n * .012 + m * .006 + f * .0014 - cr * .007 + chip * .004 + (r - .5) * .006
        if ditch: k = np.maximum(0, np.sin((P[..., 0] * .25 + P[..., 1] + .03 * m) * 62)) ** 3 * smooth(-.46, -.30, z) * smooth(.03, -.08, z); h = h - k * .009; col = mix(col, col * .62, k * .8)
        return h, col, clamp(.86 - .42 * spit - .45 * wet + .08 * f, .16, 1)
    def g(c):
        fn = c.part.fn; P = c.P; op = PIECE[fn.piece][1]; e = edge(P[..., 0], P[..., 1], op); w = (1 - smooth(.0, .15, e))[..., None]; nx = np.minimum(A(P[..., 0] + .5) if op[0] else 9, A(P[..., 0] - .5) if op[1] else 9); ny = np.minimum(A(P[..., 1] + .5) if op[2] else 9, A(P[..., 1] - .5) if op[3] else 9)
        s = np.where(ny <= nx, A(P[..., 0]), A(P[..., 1])); Q = np.stack([s, np.minimum(e, 3) + 7.0, P[..., 2]], -1); a = look(P + fn_seed(fn), c); b = look(Q, c); w0 = w[..., 0]; return out(c, a[0] * (1 - w0) + b[0] * w0, a[1] * (1 - w) + b[1] * w, a[2] * (1 - w0) + b[2] * w0)
    return g
def fn_seed(fn): return V(len(fn.piece) * 1.7, sum(map(ord, fn.piece)) % 7, 0) * np.array([1, 1, 0])
def water():
    def g(c):
        n = noise(c.P * V(1, 1, 0), 4, 1, 4); f = noise(c.P * V(1, 1, 0), 26, 2, 3); sc = smooth(.12, .5, n); d, i = cells(c.P * V(1, 1, 0), .10, 3); r = .02 * (.3 + np.random.default_rng(2).random(int(i.max()) + 1)[i[..., 0]]); b = (1 - smooth(r * .8, r, d[..., 0])) * smooth(-.1, .3, n)
        w = 1 - smooth(0, .15, edge(c.P[..., 0], c.P[..., 1], PIECE[c.part.fn.piece][1])); sc = sc * (1 - w); b = b * (1 - w); col = mix(srgb('#252b17'), srgb('#5a6630'), sc * .6); col = mix(col, srgb('#97a95a'), b * .6); return out(c, f * .0008 * (1 - w) + sc * .0015 + b * .004, col, .1 + .3 * sc, emis=(.012 * sc)[..., None] * srgb(S.LIME))
    return g

def chips(s, name, piece, D, sec, n, seed, looks, mat, size=.13, lo=.20, hi=.52, proud=.012):
    """Flat shards of old shell pressed into the surface, never more than a few centimetres proud."""
    g = np.random.default_rng(seed); F = []; op = PIECE[piece][1]; sgn = 0
    while len(F) < n and sgn < 400:
        sgn += 1; x, y = g.uniform(-.46, .46, 2); d = float(D(np.array(x), np.array(y)))
        if not lo < d < hi or edge(np.array(x), np.array(y), op) < size * .9: continue
        e = .02; H = lambda a, b: float(sec(D(np.array(a), np.array(b)))); nn = unit(V(-(H(x + e, y) - H(x - e, y)) / (2 * e), -(H(x, y + e) - H(x, y - e)) / (2 * e), 1)); a = g.uniform(0, 6.28); t = unit(np.cross(nn, V(np.cos(a), np.sin(a), .1))); b = np.cross(nn, t); k = size * g.uniform(.6, 1.1); c0 = V(x, y, H(x, y)) + nn * (proud - .02)
        B = body(lambda p, q, c0=c0, t=t, b=b, k=k, nn=nn: c0 + (np.asarray(p, float) - .5)[..., None] * k * 1.3 * t + np.asarray(q, float)[..., None] * k * b - nn * (.25 * k * np.asarray(q, float) ** 2)[..., None], c0 - nn); F.append(plate(B, 0, 1, -.5, .5, thick=.03, lift=.0, keel=.0, wide=SHIELD, wave=.03, seed=seed + len(F)))
    if F: s.add(name, F[0], mat, looks, insts=[(x, looks) for x in F[1:]], dens=1.3, split=0, imp=1.2)

def bank():
    s = S.Structure('spoil-bank', 'wall', far=.7); s.names = {'4': '', 'b': '_b', 'c': '_corner', 't': '_tee', 'x': '_cross', 'e': '_end', 'l': '_lone', '1': '_stage1', '2': '_stage2', 'D': '_damaged'}; s.pieces = 4; s.budget = (3000, 1000, 320, 120); M = soil(); SH = S.shell(k=1.1); T = S.shell(k=1.1, team=lambda c: smooth(.3, .34, c.v) * (1 - smooth(.7, .74, c.v)))
    sec = section(BANK)
    def low(q, sd): return lambda h, x, y, d, k: np.where(h > 0, h * (1 - (1 - q) * 1.0) + 0 * k, h) * (1 + .22 * k * noise(np.stack([x, y, 0 * x], -1), 4, sd, 2)) if q < 1 else h
    def washed(h, x, y, d, k): c = np.exp(-((y - .04 + .05 * np.sin(9 * x)) / .17) ** 2) * k; return np.where(h > 0, h * (1 - .72 * c), h) + .05 * c * smooth(.3, .5, d) * smooth(.62, .56, d)
    for i, (l, p, sh, sd) in enumerate((('4', 'straight', None, 1), ('b', 'straight', None, 21), ('c', 'corner', None, 2), ('t', 'tee', None, 3), ('x', 'cross', None, 4), ('e', 'end', None, 5), ('l', 'lone', None, 6), ('1', 'straight', low(.28, 7), 7), ('2', 'straight', low(.64, 8), 8), ('D', 'straight', washed, 9))):
        s.add('heap' + l, tile(p, BANK, -.17, .60, amp=.030, seed=sd, shape=sh), M, l, keep=True, split=4 if l == '4' else 1, imp=1.0, dens=1.0)
        if l in '12D':
            if l == 'D': chips(s, 'chipD', p, PIECE[p][0], sec, 4, 40, l, SH, lo=.3)
            continue
        chips(s, 'chip' + l, p, PIECE[p][0], sec, 6 if l != 'x' else 3, 30 + sd, l, SH); chips(s, 'mark' + l, p, PIECE[p][0], sec, 1, 60 + sd, l, T, size=.19, lo=.28, hi=.42)
    s.add('sticks', tube([(-.47, -.30, .12), (-.36, -.12, .24), (-.42, .12, .17), (-.52, .22, .02)], .026), S.root_mat(), '4', insts=[(tube([(.50, -.26, .05), (.37, -.10, .23), (.34, .10, .27), (.47, .30, .09)], .026), '4bD'), (tube([(-.50, .30, .05), (-.38, .06, .21), (-.47, -.22, .08)], .026), 'b'), (tube([(-.50, .05, .06), (-.30, -.10, .33), (-.33, -.36, .27)], .024), 'e'), (tube([(.48, .12, .06), (.30, .05, .32), (.12, .42, .20), (.1, .52, .04)], .024), 'l'), (tube([(-.52, -.2, .02), (-.34, 0, .27), (-.45, .3, .10)], .024), 't'), (tube([(-.35, .02, .02), (-.16, .13, .22), (.10, .20, .24), (.22, .40, .03)], .024), 'c'), (tube([(-.48, -.30, .08), (-.36, .05, .12), (-.44, .3, .06)], .024), '12')], dens=1.0, split=0, imp=.8)
    return s

def ditch():
    s = S.Structure('gnawed-ditch', 'wall', far=.7); s.ground = -.7; s.pieces = 4
    s.names = {'4': '', 'c': '_corner', 't': '_tee', 'x': '_cross', 'e': '_end', 'l': '_lone', 'F': '_full', 'C': '_corner-full', 'T': '_tee-full', 'X': '_cross-full', 'E': '_end-full', 'L': '_lone-full', 's': '_side', 'm': '_middle', 'S': '_side-full', 'M': '_middle-full', 'a': '_side-end', 'b': '_side-end-b', 'n': '_middle-end', 'A': '_side-end-full', 'B': '_side-end-b-full', 'N': '_middle-end-full', 'W': '_causeway', 'w': '_causeway-side', '1': '_stage1', '2': '_stage2', 'D': '_damaged', 'G': '_damaged-full'}
    s.budget = (3000, 1000, 340, 130); M = soil(True); sec = section(DITCH); SH = S.shell(k=1.1); WL = -.12
    def dug(q, sd): return lambda h, x, y, d, k: np.where(h < 0, np.maximum(h, -.5 * q), h) + .03 * k * noise(np.stack([x, y, 0 * x], -1), 5, sd, 2) * (d < .45)
    def fallen(h, x, y, d, k): c = np.exp(-((y + .02 + .05 * np.sin(8 * x)) / .19) ** 2) * k; return h + np.where(d < .44, (-.06 - h) * c * .9 + .03 * c * noise(np.stack([x, y, 0 * x], -1), 8, 3, 2), 0)
    FULL = dict(zip('4ctxelDsmabn', 'FCTXELGSMABN'))
    for l, p, sh, sd in (('4', 'straight', None, 1), ('c', 'corner', None, 2), ('t', 'tee', None, 3), ('x', 'cross', None, 4), ('e', 'end', None, 5), ('l', 'lone', None, 6), ('s', 'side', None, 11), ('m', 'middle', None, 12), ('a', 'side-end', None, 13), ('b', 'side-end-b', None, 14), ('n', 'middle-end', None, 15), ('1', 'straight', dug(.32, 7), 7), ('2', 'straight', dug(.68, 8), 8), ('D', 'straight', fallen, 9)):
        lk = l + FULL.get(l, ''); s.add('cut' + l, tile(p, DITCH, -.62, .615, amp=.030, seed=sd, shape=sh, flat=True), M, lk, keep=True, split=4 if l == '4' else 1, imp=1.0)
        if l not in '12m': chips(s, 'chip' + l, p, PIECE[p][0], sec, 5 if l != 'x' else 3, 30 + sd, lk, SH, size=.12, lo=.28, hi=.40)
        if l in FULL:      # the sheet runs into the sides; at open ends it stops flush with the tile
            op = PIECE[p][1]; w = beam_sheet([v_ * (.5 if o else .52) for v_, o in zip((-1, 1, -1, 1), op)], WL); w.piece = p; s.add('water' + l, w, water(), FULL[l], keep=True, split=0, dens=.8)
    # torn roots hanging out of the sides, a stitch of gnawed tooth-stumps in the bed
    R = lambda x, y, d: tube([(x * .50, y, -.04), (x * .39, y + d * .3, -.13), (x * .33, y + d, -.27), (x * .31, y + d * 1.3, -.40)], .024)
    s.add('roots', R(-1, -.25, .10), S.root_mat(), '4FDG', insts=[(R(1, .10, .12), '4F'), (R(1, -.30, -.05), '4F'), (R(-1, .26, -.10), '4FDG'), (R(-1, .18, .08), 'tT'), (R(-1, -.2, -.1), 'tTeE'), (R(1, .2, .08), 'eE'), (R(1, .05, .1), 'lL'), (R(-1, -.05, -.1), 'lL'), (R(1, .2, -.1), '2'), (R(-1, -.22, .12), 'sS'), (R(-1, .28, -.06), 'sSaA'), (R(1, .2, .1), 'bB')], dens=1.0, split=0, imp=.8)
    # the causeway: scutes laid level over a gullet that lets the water through
    for l, x1 in (('W', .62), ('w', .50)):
        b = move(beam(.62 + x1, -.62, .022, -.5, .5, sq=14), t=((x1 - .62) / 2, 0, 0)); s.add('span' + l, b, S.meat(k=1.6, tone=('#3f1c26', '#8a4c4a'), fold=36), l, keep=True, umin=6, dens=.7)
        DK = body(lambda p, q, x1=x1: np.stack(np.broadcast_arrays(np.interp(np.asarray(p, float), [-1, 1], [-.622, x1 + .002 * (x1 > .6)]), np.asarray(q, float), .030 + 0 * np.asarray(p, float)), -1), (0, 0, -1)); dp = [plate(DK, 1, -1, a, c, thick=.05, lift=-.03, side=0, keel=0, wave=.005 * (x1 > .6), seed=i, edge=.03) for i, (a, c) in enumerate(((-.5, -.17), (-.165, .165), (.17, .5)))]
        s.add('scute' + l, dp[0], S.shell(k=1.5), l, insts=[(x, l) for x in dp[1:]], dens=1.0)
    mo = lambda y: sweep(Path([(0, y * .44, -.33), (0, y * .528, -.33)], (0, 0, 1), straight=True), [(0, 0), (.02, .30), (.6, .31), (1.0, .285), (1.02, .26), (.85, .235), (.80, 0)], ry=.62); s.add('gullet', mo(1), _dark(S.meat(k=1.6, tone=('#5a2030', '#b86f68'), fold=30)), 'Ww', insts=[(mo(-1), 'Ww')], dens=1.1, imp=1.4)
    return s
def _dark(m):
    def g(c): r = m(c); k = smooth(.255, .22, hyp(c.P[..., 0], (c.P[..., 2] + .33) / .62)); r['col'] = mix(r['col'], srgb('#0c0507'), k); return r
    return g
def beam_sheet(e, z):
    x0, x1, y0, y1 = e; sh = .8
    def f(u, v): u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float)); top = (u <= sh) | (u > .99999); t = np.where(u <= sh, u / sh, clamp(1 - ((u - sh) / (1 - sh) - .004) / .992)); return np.stack([x0 + (x1 - x0) * t, y0 + (y1 - y0) * v, np.where(top, z, z - .03)], -1)
    f.share = sh; f.must = ([], []); f.rim = True; return f

def fits(s, tab, open_of):
    """Every open side, at every level, against the shared section; and the bank's rule that nothing trips a walker."""
    sec = section(tab); r = {}
    for l, p in open_of.items():
        for lod in range(4):
            ms = [m for m in s.mesh(l, lod) if m['name'][:3] in ('hea', 'cut')]; P = np.concatenate([m['P'] for m in ms]); op = PIECE[p][1]
            for o, ax, sg in zip(op, (0, 0, 1, 1), (-1, 1, -1, 1)):
                if o: q = P[np.abs(P[:, ax] - sg * .5) < 1e-6]; q = q[q[:, 2] > (-.16 if tab is BANK else -.55)]; r[lod] = max(r.get(lod, 0), float(np.abs(q[:, 2] - sec(PIECE[p][0](q[:, 0], q[:, 1]))).max()))
    return {k: round(v, 4) for k, v in r.items()}
ALL = {'spoil-bank': bank, 'gnawed-ditch': ditch}
def build(n): return ALL[n]()
if __name__ == '__main__':
    for k in sys.argv[3:] or ALL:
        s = build(k); s.build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 2048); print('open sides off the shared section by', fits(s, BANK if k == 'spoil-bank' else DITCH, {'4': 'straight', 'c': 'corner', 't': 'tee', 'x': 'cross', 'e': 'end', 'D': 'straight', **({'s': 'side', 'm': 'middle', 'a': 'side-end', 'b': 'side-end-b', 'n': 'middle-end'} if k != 'spoil-bank' else {})}))
        if k == 'spoil-bank': print('highest point', max(float(m['P'][:, 2].max()) for l in '4bctxel' for m in s.mesh(l, 0)))
        else: print('causeway top', max(float(m['P'][:, 2].max()) for m in s.mesh('W', 0) + s.mesh('w', 0)))
