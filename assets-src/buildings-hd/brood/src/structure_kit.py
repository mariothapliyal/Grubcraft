"""Structure kit: buildings, walls and gates from formula surfaces, on top of the creature kit.

A building is a list of parts, each one closed surface P(u, v) (see creature_kit.py). What this adds:
  * looks: one part list makes every look of a building (building stages 1 to 3, finished, damaged, rubble,
    wall states), all sharing one set of maps;
  * detail levels chosen by error: every part is sampled only as finely as its shape needs to stay within a
    tolerance, and the tolerance is searched until the look meets its triangle budget;
  * breaks: a part can end at a jagged line (cut), closed with a torn face; collapse pieces are cut the same way;
  * plain glb files with no skeleton; collapse files hold one node a piece, its origin at the piece's middle.
Metres (1 tile = 1 m), Z up, front towards -Y while modelling. The glb comes out Y up, facing +Z.
"""
import json, os, struct, sys, time
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from scipy import ndimage
import creature_kit as K
from creature_kit import V, unit, clamp, smooth, mix, srgb, to_srgb, noise, cells, Path, sweep, sleeve, slab, spike, Ctx, out, scan, normals
_normals = normals
def normals(fn, U, W, e=2e-3):
    """As in creature_kit; where a flat-topped tile (fn.rim) breaks to its side wall, the top keeps its own normal, so tiles meet without a line."""
    if getattr(fn, 'rim', False): sh = fn.share; U = np.where(U > .99999, 0, U); U = np.where(U <= sh + 1e-9, np.clip(U, 1.5 * e, sh - 1.5 * e), U)
    return _normals(fn, U, W, e)

LOOKS = {'1': '_stage1', '2': '_stage2', '3': '_stage3', '4': '', 'D': '_damaged', 'R': '_rubble'}
BUDGET = {'building': (25000, 8000, 2000, 500), 'main': (40000, 12000, 3000, 700), 'tower': (20000, 6000, 1500, 400), 'wall': (3000, 1000, 300, 80), 'gate': (15000, 5000, 1500, 400), 'leaf': (3000, 1000, 300, 80)}


# ------------------------------------------------------------------------------------------ shapes
def jag(seed, at, amp=.06, n=9):
    """A jagged line for a break: v as a function of u, about `at`, the same at u = 0 and 1."""
    r = np.random.default_rng(seed); y = r.uniform(-1, 1, n); y[1::2] = np.abs(y[1::2]) ; y[::2] = -np.abs(y[::2]); y = np.r_[y, y[0]]
    f = lambda u: clamp(at + amp * np.interp(np.asarray(u, float), np.linspace(0, 1, n + 1), y), 0, 1)
    f.knots = np.linspace(0, 1, n + 1); return f

def move(fn, R=None, t=(0, 0, 0), pivot=(0, 0, 0), scale=1.0):
    """The same surface turned (R, 3x3 or (axis, degrees)), scaled and moved."""
    if R is None: R = np.eye(3)
    elif isinstance(R, tuple): R = rot(*R)
    t = np.array(t, float); pv = np.array(pivot, float)
    f = lambda u, v: ((fn(u, v) - pv) * scale) @ R.T + pv + t
    for k in ('share', 'kv'):
        if hasattr(fn, k): setattr(f, k, getattr(fn, k))
    return f
def rot(axis, deg):
    a = unit(np.array({'x': (1, 0, 0), 'y': (0, 1, 0), 'z': (0, 0, 1)}[axis] if isinstance(axis, str) else axis, float)); th = np.radians(deg)
    k = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]]); return np.eye(3) + np.sin(th) * k + (1 - np.cos(th)) * k @ k

def plate(B, s0, s1, q0, q1, thick=.05, lift=.03, wide=None, side=0.0, wave=0.0, seed=0, share=.72, edge=.05, curl=0.0, keel=.03):
    """An armour plate grown over a body surface B(p, q) -> points. s runs p from s0 to s1, t runs q across
    q0..q1. wide(s) scales the width (a shield shape); lift raises it off the body; side raises one flank so
    neighbours overlap like roof tiles; curl lifts the far end; keel raises a ridge down the middle; wave makes the outline uneven."""
    qm, dq = (q0 + q1) / 2, (q1 - q0); r = np.random.default_rng(seed); ph = r.uniform(0, 6.28, 6)
    def P(s, t):
        w = (wide(s) if wide else 1.0) * (1 + wave * (np.sin(9 * s + ph[0]) + .6 * np.sin(21 * s + ph[1])))
        q = qm + (t - .5) * w * dq
        p = s0 + (s1 - s0) * (s + wave * .7 * (np.sin(7 * t + ph[2]) + .7 * np.sin(17 * t + ph[3])) * s)
        return B(p, q)
    c = P(np.array(.5), np.array(.5)); e = 1e-3
    N0 = lambda s, t: unit(np.cross(P(s, t + e) - P(s, t - e), P(s + e, t) - P(s - e, t)))
    sg = np.sign(np.dot(N0(np.array(.5), np.array(.5)), c - B.centre)) or 1.0
    def Q(s, t):
        n = N0(clamp(s, 2 * e, 1 - 2 * e), clamp(t, 2 * e, 1 - 2 * e)) * sg
        return P(s, t) + n * (lift + side * (t - .5) * 2 + curl * s ** 3 + keel * np.exp(-((t - .5) / .13) ** 2) * np.sin(np.pi * clamp(s * .96 + .03)) ** .5)[..., None], n
    f = slab(Q, thick, share=share, edge=edge, edge_s=edge); f.Q = Q; return f

def body(fn, centre):
    fn.centre = np.array(centre, float); return fn

def squircle(a, n=3.0):
    """Radius of a rounded square at angle a, 1 on the axes."""
    return (np.abs(np.cos(a)) ** n + np.abs(np.sin(a)) ** n) ** (-1 / n)

def ovoid(c, r, h, axis=(0, 0, 1), fat=.42):
    """An egg: r is its widest radius, h its length, fat where along it that is."""
    ax = unit(np.array(axis, float)); up = (1, 0, 0) if abs(ax[0]) < .8 else (0, 1, 0); c = np.array(c, float)
    p = Path([c - ax * h / 2, c + ax * h / 2], up, straight=True); k = np.log(.5) / np.log(fat)
    t = (1 - np.cos(np.linspace(0, np.pi, 13))) / 2
    return sweep(p, [(x, r * max(0.0, np.sin(np.pi * x ** k)) ** .62) for x in t])

def lumpy(fn, amp, freq, seed=0, oct=2, damp=None):
    """Pushes a surface in and out by smooth noise (it follows the point, so seams stay shut)."""
    def f(u, v):
        P = fn(u, v); e = 2e-3
        W = clamp(v, 2 * e, 1 - 2 * e); du = fn(np.mod(u + e, 1.0), W) - fn(np.mod(u - e, 1.0), W); dv = fn(u, W + e) - fn(u, W - e)
        n = unit(np.cross(du, dv)); a = amp * smooth(0, .04, np.minimum(v, 1 - v))
        return P + n * (a * noise(P, freq, seed, oct))[..., None]
    for k in ('share', 'kv'):
        if hasattr(fn, k): setattr(f, k, getattr(fn, k))
    return f


# ------------------------------------------------------------------------------------------- parts
class Inst:
    def __init__(s, fn, looks, cut=None, group=None): s.fn, s.looks, s.cut, s.group = fn, looks, cut, group

class SPart:
    def __init__(s, name, fn, mat, looks, insts, dens, imp, keep, feat, smallest, split):
        s.name, s.fn, s.mat, s.looks, s.dens, s.imp, s.keep, s.feat, s.split = name, fn, mat, looks, dens, imp, keep, feat, split
        s.insts = insts; s.umin = smallest; s._ord = None; s.weight = None; s.fine = 1.0
    # knots in order of how much shape each adds
    def order(s):
        if s._ord is None:
            sh = getattr(s.fn, 'share', None)
            u = np.linspace(0, 1, 97) if sh is None else np.unique(np.r_[np.linspace(0, sh, 61), sh, np.linspace(sh, 1, 21), sh * np.array([.004, .012, .025, .975, .988, .996])])
            v = np.linspace(0, 1, 129)
            if hasattr(s.fn, 'kv'): v = np.unique(np.r_[v, s.fn.kv])
            if sh is not None: v = np.unique(np.r_[v, [.004, .012, .025, .975, .988, .996]])
            U, W = np.meshgrid(u, v); D = s.fn(U, W)
            su = [0, len(u) - 1] + ([int(np.argmin(np.abs(u - sh)))] if sh is not None else [int(round((len(u) - 1) * k / s.umin)) for k in range(1, s.umin)])
            sv = [0, len(v) - 1]
            if hasattr(s.fn, 'kv') and np.ptp(D[0], axis=0).max() < 1e-6:      # a closed tip needs a ring between the poles
                r = np.ptp(D, axis=1).max(-1); sv.append(int(np.argmax(r)))
            elif not hasattr(s.fn, 'kv') and sh is None and np.ptp(D[0], axis=0).max() < 1e-6:     # a solid closed at both ends keeps both end rings
                r = np.ptp(D, axis=1).max(-1); k = np.flatnonzero(r > .8 * np.median(r)); sv += [int(k[0]), int(k[-1])]
            s._ord = (u, greedy(D.transpose(1, 0, 2), u, su), v, greedy(D, v, sv), np.linalg.norm(np.ptp(D.reshape(-1, 3), axis=0)))
        return s._ord
    def knots(s, eps):
        u, ou, v, ov, _ = s.order(); e = eps / s.imp * s.fine; eps = eps * s.fine
        if hasattr(s.fn, 'must'):                 # a tile that must meet its neighbours exactly: its own knots always, the underside mirrored
            sh = s.fn.share; mu, mv = s.fn.must; a = np.r_[u[[i for i, x in ou if x > e]], np.array(mu) * sh]; o = np.unique(a[a <= sh + 1e-6].round(5)); b = np.unique(np.r_[v[[i for i, x in ov if x > e]], mv, 0, 1].round(5))
            o = o[np.r_[True, np.diff(o) > .004]]; o[-1] = sh; b = b[np.r_[True, np.diff(b) > .004]]; b[-1] = 1; return np.r_[o, sh + (1 - sh) * np.r_[.004 + .992 * (1 - o[::-1] / sh), 1]], b
        a = np.sort(u[[i for i, x in ou if x > e]]); sh = getattr(s.fn, 'share', None)
        if sh is not None and eps > .02:          # coarse plates: the inside repeats the outside's points, so the two never cross
            o = a[a <= sh + 1e-6]; b = np.sort(v[[i for i, x in ov if x > e]]); k = 1 - sh
            if len(o) == 2: a = np.array([.05 * sh, .95 * sh, 1 - .95 * k, 1 - .05 * k, 1 + .05 * sh])
            else: a = np.r_[o, 1 - o[:-1][::-1] / sh * k]
            b = np.r_[.05, b[(b > .06) & (b < .94)], .95]; return a, b            # stop short of the rounded rim, which has no thickness
        return a, np.sort(v[[i for i, x in ov if x > e]])

def greedy(D, x, start):
    """Adds sample rows where straight lines between the chosen ones miss the surface most; [(row, miss)]."""
    D = D[:, ::max(1, D.shape[1] // 24)]; ch = sorted(set(start)); res = [(i, 1e9) for i in ch]; low = 1e8
    E = np.zeros(len(x)); 
    def seg(a, b):
        if b - a < 2: E[a:b + 1] = 0; return
        t = ((x[a:b + 1] - x[a]) / (x[b] - x[a]))[:, None, None]; E[a:b + 1] = np.linalg.norm(D[a:b + 1] - (D[a] * (1 - t) + D[b] * t), axis=-1).max(1)
    for a, b in zip(ch, ch[1:]): seg(a, b)
    while True:
        i = int(np.argmax(E)); low = min(low, E[i])
        if low < 2e-4 or i in ch: break
        res.append((i, low)); k = np.searchsorted(ch, i); a, b = ch[k - 1], ch[k]; ch.insert(k, i); seg(a, i); E[i] = 0; seg(i, b); E[i] = 0
    return res


class Structure:
    def __init__(s, name, kind='building', far=1.2, budget=None):
        s.name, s.kind, s.far, s.parts, s.budget = name, kind, far, [], budget or BUDGET[kind]; s.names = dict(LOOKS); s.pieces = 10; s.extra = {}; s.budgets = {}
        s.torn = s.add('torn', sweep(Path([(0, 0, -50), (0, 0, -49.4)], (1, 0, 0), straight=True), [(0, 0), (.01, .1), (.99, .1), (1, 0)]), torn_mat(), looks='', dens=1.0)
    def add(s, name, fn, mat, looks='4D', insts=None, dens=1.0, imp=None, keep=False, feat=None, cut=None, umin=3, split=1, group=None):
        """looks: the looks this part shows in. insts: more copies [(fn, looks[, cut])] sharing its texture.
        split: into how many pieces it breaks in the collapse."""
        imp = imp or (2.2 if hasattr(fn, 'share') else 1.0); I = [Inst(fn, looks, cut, group)] + [Inst(*(i if len(i) > 2 else (*i, None)), group) for i in insts or []]
        p = SPart(name, fn, mat, looks, I, dens, imp, keep, feat or autofeat(fn), umin, split); s.parts.append(p); return p
    def look_of(s, p):
        """The look a part is shaded in: the finished one if it is there."""
        a = ''.join(i.looks for i in p.insts); return next((l for l in ('4', *s.names, 'D', '3', '2', '1', 'R') if l in a), None)

    # ---- mesh
    def shown(s, look): return [(p, i) for p in s.parts for i in p.insts if look in i.looks]
    def drop(s, p, eps, lod):
        """Too small to show at this level. Parts marked keep go only from the last one, and later."""
        if p is getattr(s, 'big', None): return False           # the main mass stays at any distance
        return lod > 0 and p.order()[4] * p.imp < (s.kf if lod == 3 else 0 if p.keep else 7) * eps
    def count(s, items, eps, lod):
        n = 0
        for p, i in items:
            if s.drop(p, eps, lod): continue
            a, b = p.knots(eps); n += 2 * (len(a) - 1) * (len(b) - 1)
        return n
    def tolerance(s, look, lod):
        k = (look, lod); B = s.budgets.get(look, s.budget)[lod]
        if not hasattr(s, '_eps'): s._eps = {}
        if k not in s._eps:
            it = s.shown(look); best = None
            for p in s.parts: p.fine = 1.0
            s.big = max((p for p, _ in it), key=lambda p: p.order()[4])
            for kf in ((2.5, 4, 6, 9) if lod == 3 else (0,)):      # at the last level: how small a kept part may be before it goes
                s.kf = kf; lo, hi = 3e-4, 2.5
                if s.count(it, lo, lod) <= B: hi = lo
                else:
                    for _ in range(22):
                        m = (lo * hi) ** .5
                        if s.count(it, m, lod) > B: lo = m
                        else: hi = m
                n = s.count(it, hi, lod); r = (n > B, hi * max(1, kf * .25))
                if best is None or r < best[0]: best = (r, hi, kf)
            s.kf = best[2]; f = {}
            for p, _ in it: p.fine = 1.0
            if lod == 3:                                        # what is left of the budget goes to the biggest shapes
                for _ in range(8):
                    for p in sorted({p.name: p for p, _ in it}.values(), key=lambda p: -p.order()[4]):
                        o = p.fine; p.fine = o * .55
                        if s.count(it, best[1], lod) > B: p.fine = o
                f = {id(p): p.fine for p, _ in it}
            s._eps[k] = (*best[1:], f, s.big)
            if any(i.cut for _, i in it):                       # torn edges add faces: count what is really built
                while sum(len(m['F']) for m in s.mesh(look, lod)) > B * 1.04 and s._eps[k][0] < 1: s._eps[k] = (s._eps[k][0] * 1.12, *s._eps[k][1:])
        s.kf, s.big = s._eps[k][1], s._eps[k][3]
        for p in s.parts: p.fine = s._eps[k][2].get(id(p), 1.0)
        return s._eps[k][0]
    def tile(s, p, fn, us, vs, cut=None):
        """One sampled surface with its uv, tangents and torn ends."""
        if cut:
            a, b = cut; ks = [f.knots for f in cut if f is not None and hasattr(f, 'knots')]
            if ks and len(us) > 12: us = np.unique(np.r_[us, *ks])
        U, W = np.meshgrid(us, vs)
        if cut:
            A = a(us) if a else np.zeros(len(us)); B = b(us) if b else np.ones(len(us)); W = A + (B - A) * W
        P = fn(U, W); N, du, dv = normals(fn, U, W); nv, nu = U.shape
        for r in (0, -1):
            if np.ptp(P[r], axis=0).max() < 1e-6:
                n = N[r].mean(0); q = P[r, 0] - P[1 if r == 0 else -2].mean(0); N[r] = unit(n) if np.linalg.norm(n) > .05 else unit(q)
        i = np.arange(nv * nu).reshape(nv, nu); a, b, c, d = i[:-1, :-1], i[:-1, 1:], i[1:, 1:], i[1:, :-1]
        T = np.stack([np.stack([a, b, c], -1), np.stack([a, c, d], -1)], 2).reshape(-1, 3); F = P.reshape(-1, 3)
        sh = getattr(fn, 'share', None); caps = []
        if sh is not None:
            m = int(np.argmin(np.abs(us - sh))); A = np.arange(m + 1); B = np.r_[nu - 1, np.arange(nu - 2, m - 1, -1)]
            xa = us[A] / us[m]; xb = (1 - us[B]) / (1 - us[m])
            for r, rev, on in ((0, True, cut and cut[0]), (nv - 1, False, cut and cut[1])):
                a, b, st = 0, 0, []
                while a < len(A) - 1 or b < len(B) - 1:
                    if b == len(B) - 1 or (a < len(A) - 1 and xa[a + 1] <= xb[b + 1]): st.append((A[a], A[a + 1], B[b])); a += 1
                    else: st.append((A[a], B[b + 1], B[b])); b += 1
                st = np.array([q for q in st if len(set(q)) == 3]) + r * nu; st = st[:, ::-1] if rev else st
                (caps.append(F[st]) if on else None); T = T if on else np.r_[T, st]
        elif cut:
            for r, on, rev in ((0, cut[0], True), (nv - 1, cut[1], False)):
                if on:
                    R = P[r]; C = R[:-1].mean(0) - unit(P[r] - P[1 if r == 0 else -2]).mean(0) * .25 * np.linalg.norm(R - R.mean(0), axis=1).mean()
                    q = np.stack([R[:-1], R[1:], np.broadcast_to(C, R[1:].shape)], 1); caps.append(q[:, ::-1] if rev else q)
        # which way is out: from the whole uncut surface
        if not hasattr(p, '_sg'): p._sg = {}
        k = id(fn)
        if k not in p._sg:
            ug, vg = np.meshgrid(np.linspace(0, 1, 41), np.linspace(0, 1, 41)); q = fn(ug, vg); o = q.reshape(-1, 3).mean(0); q = q - o
            t1 = np.einsum('...i,...i', q[:-1, :-1], np.cross(q[:-1, 1:], q[1:, 1:])).sum() + np.einsum('...i,...i', q[:-1, :-1], np.cross(q[1:, 1:], q[1:, :-1])).sum(); p._sg[k] = 1.0 if t1 >= 0 else -1.0
        sg = p._sg[k]
        if sg < 0: T = T[:, ::-1]
        N = N * sg; ar = np.linalg.norm(np.cross(F[T[:, 1]] - F[T[:, 0]], F[T[:, 2]] - F[T[:, 0]]), axis=1); T = T[ar > 1e-10]
        tu = unit(du - N * (du * N).sum(-1, keepdims=True)); w = np.sign(np.einsum('...i,...i->...', np.cross(N, tu), -dv)); w = np.full(w.shape, np.median(w[w != 0]) if (w != 0).any() else 1.0)
        x0, y0, wd, ht = p.rect if hasattr(p, 'rect') else (0, 0, 1, 1); uv = np.stack([(x0 + clamp(U) * wd) / s.size, (y0 + W * ht) / s.size], -1)
        O = [dict(P=F, N=N.reshape(-1, 3), T=np.c_[tu.reshape(-1, 3), w.reshape(-1)], uv=uv.reshape(-1, 2), F=T, us=us, vs=vs, name=p.name, sg=sg)]
        for q in caps:                                            # torn faces, on the torn patch
            q = q if sg > 0 else q[:, ::-1]; n = unit(np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0])); ok = np.linalg.norm(n, axis=1) > .5; q = q[ok]; n = n[ok]
            if not len(q): continue
            m = unit(n.mean(0)) if np.linalg.norm(n.mean(0)) > .1 else V(0, 0, 1); t = unit(np.cross(m, V(.3, .8, .5))); bt = np.cross(m, t); q3 = q.reshape(-1, 3)
            tx, ty, tw, th = s.torn.rect if hasattr(s.torn, 'rect') else (0, 0, 1, 1); k = getattr(s, 'tpm', 200); o = q3.mean(0)
            a = np.mod(.5 + (q3 - o) @ t * k / tw * .7, 2); b = np.mod(.5 + (q3 - o) @ bt * k / th * .7, 2); a = np.where(a > 1, 2 - a, a); b = np.where(b > 1, 2 - b, b)
            nn = np.repeat(n, 3, 0); tt = unit(t - nn * (nn @ t)[:, None])
            O.append(dict(P=q3, N=nn, T=np.c_[tt, np.ones(len(q3))], uv=np.stack([(tx + a * tw) / s.size, (ty + b * th) / s.size], -1), F=np.arange(len(q3)).reshape(-1, 3), name='torn:' + p.name, sg=1))
        return O
    def mesh(s, look, lod):
        eps = s.tolerance(look, lod); O = []
        for p, i in s.shown(look):
            if s.drop(p, eps, lod): continue
            O += s.tile(p, i.fn, *p.knots(eps), i.cut)
        return O

    # ---- maps
    def layout(s, size, pad=5):
        import rectpack
        s.size = size; dims = []
        for p in s.parts:
            g = np.linspace(0, 1, 65); U, W = np.meshgrid(g, g); P = p.fn(U, W)
            w = np.linalg.norm(np.diff(P, axis=1), axis=2).sum(1); h = np.linalg.norm(np.diff(P, axis=0), axis=2).sum(0); dims.append((np.percentile(w, 80) * p.dens, np.percentile(h, 60) * p.dens))
        lo, hi, best = 5, 4000, None
        for _ in range(17):
            k = (lo * hi) ** .5; r = [(max(12, int(w * k)), max(12, int(h * k))) for w, h in dims]
            if max(max(x) for x in r) + 2 * pad > size: hi = k; continue
            pk = rectpack.newPacker(rotation=False, pack_algo=rectpack.MaxRectsBssf, sort_algo=rectpack.SORT_LSIDE)
            for i, (w, h) in enumerate(r): pk.add_rect(w + 2 * pad, h + 2 * pad, i)
            pk.add_bin(size, size); pk.pack()
            if len(pk) and len(pk[0]) == len(r): lo = k; best = [(x + pad, y + pad, w - 2 * pad, h - 2 * pad, i) for _, x, y, w, h, i in pk.rect_list()]
            else: hi = k
        for x, y, w, h, i in best: s.parts[i].rect = (x, y, w, h)
        s.pad = pad; s.tpm = lo; print('texels per metre', round(lo), 'fill %.2f' % (sum(r[2] * r[3] for r in best) / size ** 2))
    def bake(s, rays=40):
        import trimesh
        from trimesh.ray.ray_pyembree import RayMeshIntersector
        z = s.size; M = dict(albedo=np.full((z, z, 3), .05, np.float32), normal=np.full((z, z, 3), .5, np.float32), orm=np.zeros((z, z, 3), np.float32), team=np.zeros((z, z), np.float32), emissive=np.zeros((z, z, 3), np.float32))
        M['normal'][..., 2] = 1; M['orm'][...] = (1, .6, 0); RY = {}
        for p in s.parts:
            l = s.look_of(p)
            if l and l not in RY:
                ms = s.mesh(l, 1); n = 0; ff = []
                for m in ms: ff.append(m['F'] + n); n += len(m['P'])
                g = np.concatenate([m['P'] for m in ms]); 
                gp = np.array([(-30, -30, 0), (30, -30, 0), (30, 30, 0), (-30, 30, 0)], float) + V(0, 0, getattr(s, 'ground', -.02))     # the ground shades it too
                RY[l] = RayMeshIntersector(trimesh.Trimesh(np.r_[g, gp], np.concatenate(ff + [np.array([(0, 1, 2), (0, 2, 3)]) + n]), process=False))
        def one(p):
            x0, y0, w, h = p.rect; pd = s.pad; X = (np.arange(-pd, w + pd) + .5) / w; Y = (np.arange(-pd, h + pd) + .5) / h
            st = 3; Xc = np.arange(0, len(X) + st, st); Yc = np.arange(0, len(Y) + st, st); ux = (Xc - pd + .5) / w; vy = clamp((Yc - pd + .5) / h, 1e-4, 1 - 1e-4)
            Uc, Wc = np.meshgrid(np.mod(ux, 1.0), vy); Pc = p.fn(Uc, Wc); l = s.look_of(p); eps = s.tolerance(l, 0) if l else .01
            lo = s.tile(p, p.fn, *p.knots(eps))[0]; sg = lo['sg']; Nc, du, dv = normals(p.fn, Uc, Wc); Nc = Nc * sg
            gy, gx = np.meshgrid(np.arange(len(Y)) / st, np.arange(len(X)) / st, indexing='ij')
            up = lambda A: np.stack([ndimage.map_coordinates(A[..., k], [gy, gx], order=1, mode='nearest') for k in range(A.shape[-1])], -1)
            U, W = np.meshgrid(np.mod(X, 1.0), clamp(Y, 1e-4, 1 - 1e-4)); P = up(Pc); N = unit(up(Nc)); dx = up(du) / w; dy = up(dv) / h
            c = Ctx(p, U, W, P, N); r = p.mat(c); H = r['h']; hx = np.gradient(H, axis=1); hy = np.gradient(H, axis=0)
            nh = np.cross(dx + N * hx[..., None], dy + N * hy[..., None]) * sg; ln = np.linalg.norm(nh, axis=-1, keepdims=True); nh = np.where(ln > 1e-14, nh / np.maximum(ln, 1e-20), N)
            ok = (nh * N).sum(-1, keepdims=True); nh = np.where(ok > .2, nh, unit(nh + N * (.5 - np.minimum(ok, .2))))
            tg = np.linalg.norm(dx, axis=-1); k = smooth(.02, .15, tg / max(np.median(tg), 1e-9))[..., None]; nh = unit(nh * k + N * (1 - k))
            LN, LT, LW = K.bary(lo | {'N': lo['N'], 'T': lo['T']}, U, W); LN = unit(LN); LT = unit(LT - LN * (LT * LN).sum(-1, keepdims=True)); LB = np.cross(LN, LT) * LW
            tn = np.stack([(nh * LT).sum(-1), (nh * LB).sum(-1), (nh * LN).sum(-1)], -1); tn[..., 2] = np.maximum(tn[..., 2], .08)
            if l:
                a0 = s.occ(RY[l], Pc, Nc, rays); a0 = ndimage.gaussian_filter(a0, 1.2, mode='nearest'); ao = ndimage.map_coordinates(a0, [gy, gx], order=1, mode='nearest')
            else: ao = np.ones(U.shape)
            cav = H - ndimage.gaussian_filter(H, 5, mode='nearest'); micro = clamp(1 + cav / .008, .45, 1.0); alb = r['col'] * mix(np.array([.55, .46, .45]), np.ones(3), clamp(ao * 1.25))
            sl = (slice(y0 - pd, y0 + h + pd), slice(x0 - pd, x0 + w + pd)); return sl, alb, unit(tn), np.stack([ao * micro, r['rough'], r['metal']], -1), r['team'], r['emis']
        with ThreadPoolExecutor(4) as ex:
            for sl, a, n, o, t, e in ex.map(one, s.parts):
                M['albedo'][sl] = a; M['normal'][sl] = n * .5 + .5; M['orm'][sl] = clamp(o); M['team'][sl] = t; M['emissive'][sl] = e
        return M
    def occ(s, ray, P, N, n):
        sh = P.shape[:2]; P = P.reshape(-1, 3); N = N.reshape(-1, 3); g = np.random.default_rng(3); hit = np.zeros(len(P))
        for _ in range(n):
            d = unit(N + unit(g.normal(size=P.shape)) * .98); f = s.far * g.uniform(.3, 1); hit += np.asarray(ray._scene.run((P + N * .012).astype(np.float32), (d * f).astype(np.float32), query='OCCLUDED')) != -1
        return (1 - hit / n).reshape(sh)

    # ---- collapse: every big part is a piece, long ones snapped in two or three, small ones ride along
    def collapse(s):
        """[piece][lod] -> meshes. Pieces stand where they stood in the finished building; which part goes with which piece is settled once."""
        from scipy.spatial import cKDTree
        units = []
        for n, (p, i) in enumerate(s.shown('4')):
            if p.split > 1:
                e = [None] + [jag(sum(map(ord, p.name)) + k, k / p.split, .3 / p.split) for k in range(1, p.split)] + [None]; units += [(p, i, (a, b), True) for a, b in zip(e, e[1:])]
            else: units.append((p, i, i.cut, p.split == 1))
        cen = np.array([s.tile(p, i.fn, np.linspace(0, 1, 13), np.linspace(0, 1, 9), c)[0]['P'].mean(0) for p, i, c, _ in units]); big = [k for k, u in enumerate(units) if u[3]]
        ch = [max(big, key=lambda k: units[k][0].order()[4])]                       # spread the pieces out, starting from the biggest
        while len(ch) < min(s.pieces, len(big)): d = np.min([np.linalg.norm(cen - cen[k], axis=1) for k in ch], 0); ch.append(max(big, key=lambda k: d[k]))
        own = [int(np.argmin([np.linalg.norm(cen[k] - cen[c]) for c in ch])) for k in range(len(units))]; res = [[] for _ in ch]
        for lod in range(4):
            eps = s.tolerance('4', lod)
            for p in s.parts: p.fine = 1.0
            while True:
                use = [k for k, (p, i, c, _) in enumerate(units) if not s.drop(p, eps, lod) or k in ch]
                if sum(2 * (len(a) - 1) * (len(b) - 1) for k in use for a, b in [units[k][0].knots(eps)]) <= s.budget[lod] * (1.0 if lod < 3 else 1.6) or eps > 2: break
                eps *= 1.12
            for j in range(len(ch)):
                e = eps
                for _ in range(8):          # a piece whose inside shows is drawn finer, until it is closed
                    ms = [m for k in use if own[k] == j for m in s.tile(units[k][0], units[k][1].fn, *units[k][0].knots(e), units[k][2])]
                    if sum(len(m['F']) for m in ms) and sum(s.holes(ms=ms, n=20000).values()) < .02: break
                    e *= .72
                n = lambda q: sum(len(m['F']) for m in q)
                res[j].append(ms if not lod or n(ms) <= n(res[j][-1]) else res[j][-1])
        return res

    # ---- write
    def build(s, root, size=2048, rays=40, textures=True, looks=None):
        from PIL import Image
        d = f'{root}/{s.name}'; os.makedirs(d, exist_ok=True); t0 = time.time(); s.layout(size); facts = {'triangles': {}, 'texture': size, 'texels_per_metre': round(s.tpm)}
        used = ''.join(i.looks for p in s.parts for i in p.insts)
        for l, suf in s.names.items():
            if l not in used: continue
            t = []
            for lod in range(4):
                ms = s.mesh(l, lod); t.append(sum(len(m['F']) for m in ms)); write(f'{d}/{s.name}{suf}_lod{lod}.glb', [(s.name + suf, ms, None)])
            facts['triangles'][suf[1:] or 'finished'] = t
            if suf == '': P = np.concatenate([m['P'] for m in s.mesh(l, 0)]); facts['low'], facts['high'] = P.min(0).round(3).tolist(), P.max(0).round(3).tolist()
        if s.pieces and '4' in used:
            C = s.collapse(); facts['pieces'] = [[sum(len(m['F']) for m in ms) for ms in c] for c in C]
            for k, c in enumerate(C):
                for lod, ms in enumerate(c): write(f'{d}/{s.name}_piece{k + 1}_lod{lod}.glb', [(f'{s.name}_piece{k + 1}', ms, None)])
        facts.update(s.extra)
        if textures and not os.environ.get('GEOMETRY_ONLY'):
            m = s.bake(rays); im = lambda a, n: Image.fromarray((clamp(a) * 255 + .5).astype(np.uint8)).save(f'{d}/{n}.png')
            im(to_srgb(m['albedo']), 'albedo'); im(m['normal'], 'normal'); im(m['orm'], 'orm'); im(m['team'], 'team'); im(to_srgb(m['emissive']), 'emissive')
        json.dump(facts, open(f'{d}/facts.json', 'w'), indent=1); print(json.dumps(facts), 'in %.0f s' % (time.time() - t0))
    def costs(s, look='4', lod=0):
        e = s.tolerance(look, lod); d = {}
        for p, i in s.shown(look): a, b = p.knots(e); d[p.name] = d.get(p.name, 0) + 2 * (len(a) - 1) * (len(b) - 1)
        return round(e, 5), sorted(d.items(), key=lambda x: -x[1])
    def holes(s, look='4', lod=0, n=200000, ms=None):
        """Parts whose inside can be seen from outside: {part: share of rays}."""
        import trimesh
        from trimesh.ray.ray_pyembree import RayMeshIntersector
        ms = ms or s.mesh(look, lod); k = 0; ff = []; own = []
        for m in ms: ff.append(m['F'] + k); k += len(m['P']); own += [m['name']] * len(m['F'])
        vv = np.concatenate([m['P'] for m in ms]); ff = np.concatenate(ff); own = np.array(own); g = np.random.default_rng(0); d = -unit(g.normal(size=(n, 3))); d[:, 2] = -np.abs(d[:, 2])
        c = (vv.max(0) + vv.min(0)) / 2; R = np.linalg.norm(np.ptp(vv, axis=0)) / 2; o = c - d * R * 3 + unit(np.cross(d, g.normal(size=(n, 3)))) * (R * np.sqrt(g.random(n)))[:, None]
        h = RayMeshIntersector(trimesh.Trimesh(vv, ff, process=False)).intersects_first(o, d); q = h >= 0; h = h[q]; d = d[q]
        b = np.einsum('ij,ij->i', np.cross(vv[ff[h, 1]] - vv[ff[h, 0]], vv[ff[h, 2]] - vv[ff[h, 0]]), d) > 0; nm, x = np.unique(own[h[b]], return_counts=True)
        return {a: round(float(y) / q.sum(), 6) for a, y in zip(nm, x)}

def autofeat(fn):
    """edge: metres to a plate's rim; t: along the part; len: its length; growth: ridges across a plate."""
    g = np.linspace(0, 1, 65); U, W = np.meshgrid(g, g); P = fn(U, W); sh = getattr(fn, 'share', None)
    w = np.linalg.norm(np.diff(P, axis=1), axis=2).sum(1); L = float(np.percentile(np.linalg.norm(np.diff(P, axis=0), axis=2).sum(0), 60))
    def f(u, v):
        if sh is None: return dict(t=v, len=L)
        t = np.where(u <= sh, u / sh, 1 - (u - sh) / (1 - sh)); wd = np.interp(v, g, w) * .5
        e = np.minimum(np.minimum(t, 1 - t) * wd, np.minimum(v, 1 - v) * L)
        return dict(edge=e, t=v, across=t, len=L, inside=(u > sh) * 1.0, growth=np.sin(v * L * 26 + 5 * (t - .5) ** 2 * 4) * .5 * smooth(.02, .1, e))
    return f

def write(path, nodes):
    acc, views, blob, ns, me = [], [], bytearray(), [], []
    def add(a, typ, ct, tg, mm=False):
        while len(blob) % 4: blob.append(0)
        views.append({'buffer': 0, 'byteOffset': len(blob), 'byteLength': a.nbytes, 'target': tg}); blob.extend(a.tobytes())
        d = {'bufferView': len(views) - 1, 'componentType': ct, 'count': len(a) if typ != 'SCALAR' else a.size, 'type': typ}
        if mm: d['min'] = a.min(0).tolist(); d['max'] = a.max(0).tolist()
        acc.append(d); return len(acc) - 1
    y = K.yup
    for name, ms, o in nodes:
        n = 0; ff = []
        for m in ms: ff.append(m['F'] + n); n += len(m['P'])
        c = lambda k: np.concatenate([m[k] for m in ms]); P, N, T, uv, F = c('P'), unit(c('N')), c('T'), c('uv'), np.concatenate(ff)
        z = ~(np.linalg.norm(N, axis=1) > .5)       # a point where the formula folds flat has no normal: take it from the faces round it
        if z.any():
            q = np.zeros_like(P); fn_ = np.cross(P[F[:, 1]] - P[F[:, 0]], P[F[:, 2]] - P[F[:, 0]]); [np.add.at(q, F[:, i], fn_) for i in range(3)]; q = unit(q); q[~(np.linalg.norm(q, axis=1) > .5)] = (0, 0, 1); N[z] = q[z]
        t = unit(T[:, :3] - N * (T[:, :3] * N).sum(1, keepdims=True)); t[np.linalg.norm(t, axis=1) < .5] = 0; bad = ~(np.abs(t).sum(1) > .5)      # at a pole the map has no direction: any will do
        t[bad] = unit(np.cross(N[bad], np.where(np.abs(N[bad][:, :1]) < .8, V(1, 0, 0), V(0, 1, 0)))); T = np.c_[t, np.where(np.abs(T[:, 3]) > .5, T[:, 3], 1)]
        us = np.unique(F); rm = np.zeros(n, int); rm[us] = np.arange(len(us)); F = rm[F]; o = np.zeros(3) if o is None else o; big = len(us) >= 65536
        at = {'POSITION': add(y(P[us] - o).astype('<f4'), 'VEC3', 5126, 34962, True), 'NORMAL': add(y(unit(N[us])).astype('<f4'), 'VEC3', 5126, 34962), 'TANGENT': add(np.c_[y(unit(T[us, :3])), T[us, 3]].astype('<f4'), 'VEC4', 5126, 34962), 'TEXCOORD_0': add(uv[us].astype('<f4'), 'VEC2', 5126, 34962)}
        me.append({'name': name, 'primitives': [{'attributes': at, 'indices': add(F.reshape(-1).astype('<u4' if big else '<u2'), 'SCALAR', 5125 if big else 5123, 34963), 'material': 0}]}); ns.append({'name': name, 'mesh': len(me) - 1, 'translation': y(o).tolist()})
    j = {'asset': {'version': '2.0', 'generator': 'grubcraft structure_kit'}, 'scene': 0, 'scenes': [{'nodes': list(range(len(ns)))}], 'nodes': ns, 'meshes': me, 'accessors': acc, 'bufferViews': views,
         'images': [{'uri': t + '.png'} for t in ('albedo', 'normal', 'orm', 'emissive')], 'samplers': [{}], 'textures': [{'source': i, 'sampler': 0} for i in range(4)],
         'materials': [{'name': 'brood', 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}}, 'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}, 'emissiveTexture': {'index': 3}, 'emissiveFactor': [1, 1, 1]}]}
    while len(blob) % 4: blob.append(0)
    j['buffers'] = [{'byteLength': len(blob)}]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f: f.write(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(blob)) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(blob), 0x004E4942) + bytes(blob))


# --------------------------------------------------------------------------- materials for buildings
def sized(mat, k):
    """A creature material grown k times bigger, for shells the size of a house."""
    def m(c):
        d = Ctx.__new__(Ctx); d.part, d.u, d.v, d.P, d.N, d.zero = c.part, c.u, c.v, c.P / k, c.N, c.zero; d.f = dict(c.f)
        for n in ('edge', 'len'):
            if n in d.f: d.f[n] = d.f[n] / k
        r = mat(d); r['h'] = r['h'] * k; return r
    return m
def shell(team=None, k=2.2, **kw):
    kw.setdefault('mud', .5); kw.setdefault('dark', .82); m = sized(K.chitin(team=team, **kw), k)
    def g(c): r = m(c); r['rough'] = clamp(r['rough'] * .75 + .13); return r          # weathered: a little duller than a living beetle
    return g
def band(t0, t1, soft=.03, wob=.02):
    """A painted warning stripe across a plate, its edge a little uneven."""
    return lambda c: smooth(t0 - soft, t0 + soft, c.v + wob * noise(c.P, 2.4, 1, 3)) * (1 - smooth(t1 - soft, t1 + soft, c.v + wob * noise(c.P, 2.4, 3, 3))) * (1 - c.get('inside'))
def meat(k=2.6, **kw): return sized(K.flesh(**kw), k)
def horn(k=2.4, **kw): return sized(K.horn_mat(**kw), k)
def hue(m, f, rough=0.0):
    def g(c): r = m(c); r['col'] = r['col'] * np.array(f); r['rough'] = clamp(r['rough'] + rough, .05, 1); return r
    return g

LIME = '#a8e05a'
def crack(mat, seed=0, size=.55, wide=.012, seep=.5, soot=.5):
    """Damage over any material: a net of cracks open to raw flesh, lime ichor running down from them, scorch."""
    def m(c):
        r = mat(c); P = c.P + .06 * np.stack([noise(c.P, 3.1, k, 3) for k in range(3)], -1); d, i = cells(P, size, seed + 70, 2); e = d[..., 1] - d[..., 0]
        on = smooth(-.35, .25, noise(c.P, 1.3, seed, 2)); w = wide * (.4 + 1.2 * on); g = (1 - smooth(w * .5, w * 1.6, e)) * smooth(.05, .5, on); ch = (1 - smooth(w, w * 5, e + .02 * noise(c.P, 14, 2, 2))) * on
        drip = smooth(.25, .9, noise(c.P * np.array([1, 1, .12]), 9, seed + 1, 3)) * (1 - smooth(.02, .22, e)) * on
        r['h'] = r['h'] - g * .022 - ch * .004 * (1 + noise(c.P, 40, 1, 2)); r['col'] = mix(r['col'], srgb('#c79a63') * .8, ch * .45 * (1 - g)); r['col'] = mix(r['col'], srgb('#2a0d12'), g * .92)
        so = smooth(.0, .9, noise(c.P, 1.7, seed + 2, 4)) * soot; r['col'] = mix(r['col'], srgb('#16110f'), so * .8); r['rough'] = mix(r['rough'], .82, so * .7)
        r['col'] = mix(r['col'], srgb(LIME) * .55, drip * seep); r['rough'] = mix(r['rough'], .12, drip * seep); r['emis'] = r['emis'] + (np.clip(g * .5 + drip * .22, 0, 1) * seep)[..., None] * srgb(LIME); r['team'] = r['team'] * (1 - .8 * so) * (1 - ch) * (1 - g); return r
    return m
def torn_mat():
    """The inside of a broken plate: fibrous, honey layers and wet flesh."""
    def m(c):
        a = c.v * .6; b = np.abs(c.u * 2 - 1) * .3; Q = np.stack([a, b, a * 0], -1); n = noise(Q, 9, 1, 4, stretch=(.5, 3, 1)); f = noise(Q, 30, 2, 3, stretch=(.4, 2.5, 1)); p = noise(Q, 60, 3, 2)
        col = mix(srgb('#4a1d17'), srgb('#c98a44'), clamp(.45 + .5 * n + .3 * f)); col = mix(col, srgb('#7a2f35'), smooth(.1, .8, noise(Q, 12, 4, 2)) * .7)
        return out(c, n * .008 + f * .005 + p * .001, col, .5 - .2 * n)
    return m
def egg_mat(tone=('#b99a6a', '#f0e2b8'), glow=.10, k=1.0):
    """A soft egg: waxy cream skin, a net of fine veins, a curled shadow and a little light inside, slime at its foot."""
    def m(c):
        P = c.P / k; n = noise(P, 7, 1, 3); f = noise(P, 60, 2, 3); ve = np.maximum(1 - np.abs(noise(P, 9, 3, 3)) / .06, 0); ve2 = np.maximum(1 - np.abs(noise(P, 22, 4, 2)) / .07, 0)
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.62 + .3 * n + .1 * f)); col = mix(col, srgb('#8a4636'), ve * .5 + ve2 * .2); sh = smooth(.15, .7, noise(P, 4.5, 5, 2)); col = mix(col, srgb('#7d5a34'), sh * .45)
        foot = 1 - smooth(.05, .4, c.v + .1 * n); col = mix(col, srgb('#6a3b2c'), foot * .6); return out(c, (n * .004 + f * .0008 + ve * .0022 + ve2 * .0008) * k, col, .2 + .14 * n + .08 * f, emis=(glow * (1 - sh) * smooth(.1, .5, c.v))[..., None] * srgb('#d8e87a'))
    return m
def grub_mat():
    """A fat larva: cream rings, pinker in the folds, breathing holes along its side."""
    def m(c):
        n = noise(c.P, 9, 2, 3); f = noise(c.P, 70, 1, 3); fold = np.abs(np.sin(c.v * 9 * np.pi)) ** .5; col = mix(srgb('#a8643f'), srgb('#efdcae'), clamp(fold * .95 + .15 * n)); hd = smooth(.9, .95, c.v); col = mix(col, srgb('#5a260f'), hd)
        wr = np.sin(c.u * 2 * np.pi * 14 + 3 * n) * .5; return out(c, n * .003 + f * .0007 + wr * .0012 * (1 - fold), col, .22 + .1 * f + .1 * n)
    return m
def film_mat(tone=('#4a2338', '#9a5f6e'), light=.16, cell=.5):
    """Stretched living membrane: thin and lit between a net of veins, thick and dark on them."""
    def m(c):
        P = c.P + .07 * np.stack([noise(c.P, 3, k, 3) for k in range(3)], -1); d, i = cells(P, cell, 31, 2); e = d[..., 1] - d[..., 0]; d2, _ = cells(P, cell * .3, 32, 2); e2 = d2[..., 1] - d2[..., 0]
        v1 = 1 - smooth(.012, .05, e); v2 = 1 - smooth(.004, .016, e2); n = noise(c.P, 2.2, 1, 3); f = noise(c.P, 42, 2, 3); wr = noise(c.P, 9, 3, 3, stretch=(1, 1, .35)); thin = clamp(smooth(.02, .3, e) * (.75 + .3 * n))
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.25 + .6 * thin + .2 * n)); col = mix(col, srgb('#2c1220'), clamp(v1 * .8 + v2 * .35)); rim = 1 - smooth(.01, .06, c.get('edge', 1.0)); col = mix(col, srgb('#8a5a26'), rim * .7)
        return out(c, v1 * .016 + v2 * .004 + wr * .006 + f * .001, col, .3 + .14 * n + .08 * np.abs(f), emis=(light * thin * (1 - v1) * (1 - .6 * v2))[..., None] * srgb('#c9d860'))
    return m
def resin_mat(light=.12):
    """Hardened amber resin: runs and drips, bubbles, dark things caught in it."""
    def m(c):
        n = noise(c.P, 3, 1, 4); run = noise(c.P * np.array([1, 1, .3]), 7, 2, 3); f = noise(c.P, 40, 3, 2); d, i = cells(c.P, .06, 8); bub = (1 - smooth(.004, .016, d[..., 0])) * smooth(.0, .6, n); dk = smooth(.35, .9, noise(c.P, 5, 5, 3))
        col = mix(srgb('#5a2407'), srgb('#d98a26'), clamp(.45 + .35 * run + .25 * n)); col = mix(col, srgb('#1f0c06'), dk * .7); col = mix(col, srgb('#f3c765'), bub * .5); low = smooth(.25, .0, c.P[..., 2] + .06 * n); col = mix(col, srgb('#4d3a28'), low * .5)
        return out(c, run * .014 + n * .01 + f * .0006 + bub * .004, col, .1 + .12 * clamp(n) + .5 * low, emis=(light * clamp(.4 + .6 * run) * (1 - dk) * (1 - low))[..., None] * srgb('#e08a20'))
    return m
def root_mat(light=.35):
    """A root-vein: sinew wound along it, wet, with the Grub showing lime through splits."""
    def m(c):
        L = c.get('len', 1.0); a = 2 * np.pi * c.u; q = np.stack([np.cos(a), np.sin(a), c.v * L * 1.1], -1); s = noise(np.stack([np.cos(a + c.v * L * 2.5), np.sin(a + c.v * L * 2.5), c.v * L * .25], -1), 2.6, 2, 4); n = noise(c.P, 6, 1, 3); f = noise(c.P, 60, 3, 2)
        sp = smooth(.5, .8, noise(q, 1.6, 4, 3)) * smooth(-.2, .3, s); col = mix(srgb('#2a1218'), srgb('#7d4450'), clamp(.4 + .55 * s + .2 * n)); col = mix(col, srgb('#7a4a26'), smooth(.2, .9, n) * .35); g = smooth(.16, .02, c.P[..., 2]) * smooth(-.6, .5, n + .2); col = mix(col, srgb('#4d3a28'), g * .7)
        col = mix(col, srgb(LIME) * .5, sp); return out(c, s * .009 + n * .004 + f * .0008 - sp * .006, col, .26 + .12 * n + .45 * g, emis=(light * sp)[..., None] * srgb(LIME))
    return m
def goo_mat(light=.55):
    """The Grub itself: thick lime liquid with bubbles, foam and skins of dead film."""
    def m(c):
        n = noise(c.P, 2.6, 1, 4); d, i = cells(c.P, .11, 3); r = .045 * (.35 + np.random.default_rng(2).random(i.max() + 1)[i[..., 0]]); b = 1 - smooth(r * .85, r, d[..., 0]); dome = np.sqrt(np.maximum(0, 1 - (d[..., 0] / r) ** 2)); ring = np.exp(-((d[..., 0] - r) / .005) ** 2)
        sk = smooth(.25, .6, n + .3 * noise(c.P, 12, 2, 2)); col = mix(srgb('#3f7a14'), srgb('#c8ee6a'), clamp(.45 + .5 * n)); col = mix(col, srgb('#56682a'), sk * .7); col = mix(col, srgb('#e2f7a0'), ring * .5)
        return out(c, dome * b * r * .5 + sk * .004 + n * .004, col, .08 + .3 * sk, emis=(light * clamp(.55 + .5 * n) * (1 - .75 * sk) * (1 - .3 * ring))[..., None] * srgb(LIME))
    return m
def dark_mat():
    def m(c): n = noise(c.P, 4, 1, 3); return out(c, n * .01, mix(srgb('#0c0507'), srgb('#2a1016'), clamp(.4 + .5 * n)), .35)
    return m
