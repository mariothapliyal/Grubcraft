"""Shared parts for the smaller Brood creatures, on top of creature_kit.py (a copy of the Chitin Guard
thread's kit, kept unedited so newer copies drop in).

Adds: far-only parts (legs and feelers that become simple prisms at levels 2 and 3), overlapping body rings, jointed insect legs, feelers, jaws, eyes, hairs, and the
softer Brood surfaces (glowing sacs, larva skin, fur, moth wings).
"""
import argparse, os, sys, threading
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from creature_kit import *
from scipy.interpolate import PchipInterpolator

SRC = '/mnt/project-files/assets-src/grubcraft/brood'
SIDES = (('L', 1), ('R', -1))
_tl = threading.local()
def rz(deg):
    a = np.radians(deg); return np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1.0]])

class Bug(Creature):
    def __init__(s, name, S):
        super().__init__(name, f'{SRC}/{name}/{name}.glb'); s.S = S; s._baking = False; s.near = None
    def D(s, *a): return V(*a) * s.S
    def mesh_part(s, p, l, fn, w):
        if s._baking and p.lods[l] is None: l = next(i for i in range(4) if p.lods[i] is not None)
        m = super().mesh_part(p, l, fn, w)
        if m is not None and getattr(p.fn, 'sheet', False):      # split the inner face's quads the same way as the outer face's, so a thin sheet's two sides stay apart
            F = m['F']; nu = len(m['us']); k = 0; F = F.copy()
            while k < len(F) - 1:
                x, y = F[k], F[k + 1]; r = x[0] > x[2]; (a, b, c), (a2, c2, d) = (x[::-1], y[::-1]) if r else (x, y)
                if b == a + 1 and c == b + nu and a2 == a and c2 == c and d == a + nu:
                    if m['us'][a % nu] >= p.fn.share - 1e-6:
                        t = np.array([(a, b, d), (b, c, d)]); F[k:k + 2] = t[:, ::-1] if r else t
                    k += 2
                else: k += 1
            m['F'] = F
        return m
    def bake(s, ss=1, rays=48):
        near = s.mesh(0); s.mesh = lambda l: near; s._baking = True
        try: return super().bake(ss, rays)
        finally: del s.mesh; s._baking = False
    def occlusion(s, ray, P, N, n):          # far-only parts sit inside the near ones: give them an even shade
        if getattr(_tl, 'far', False): _tl.far = False; return np.full(P.shape[:2], .8)
        return super().occlusion(ray, P, N, n)
    def main(s):
        a = argparse.ArgumentParser(); a.add_argument('out'); a.add_argument('--size', type=int, default=2048); a.add_argument('--ss', type=int, default=1); a.add_argument('--rays', type=int, default=48); a.add_argument('--no-tex', action='store_true'); a.add_argument('-v', action='store_true')
        a = a.parse_args(); s.build(a.out, a.size, a.ss, a.rays, not a.no_tex)
        for l in range(4):
            print('holes', l, {k: v for k, v in s.back_faces(l).items() if v > 5e-5})
            if a.v:
                d = {}
                for x in s.mesh(l): d[x['name'].rstrip('LR0123456789')] = d.get(x['name'].rstrip('LR0123456789'), 0) + len(x['F'])
                print(l, d)

# ------------------------------------------------------------------------------------------ shapes
def smprof(pts, n=40):
    """A smooth outline through a few (t, r) points."""
    p = np.array(pts, float); q = p * [1, 2.5]; L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]; x = np.linspace(0, L[-1], n); x = np.unique(np.r_[x, L])
    return list(zip(PchipInterpolator(L, p[:, 0])(x), np.maximum(PchipInterpolator(L, p[:, 1])(x), 0)))
def blob(c, r, R=None, bump=None):
    c = np.array(c, float); r = np.array(r, float); R = np.eye(3) if R is None else R
    def fn(u, v):
        a = 2 * np.pi * u; th = np.pi * v; p = np.stack([np.sin(th) * np.cos(a), np.sin(th) * np.sin(a), np.cos(th)], -1)
        return c + (p * r * (1 if bump is None else bump(p)[..., None])) @ R.T
    return fn
def tube(cr, name, pts, prof, mat, w, lods=((22, 14), (14, 9), (8, 5), (5, 3)), feat=None, sm=True, dens=1.0, up=(0, 0, 1), **kw):
    """A closed smooth body along a curve. Level entries: (round, along)."""
    p = Path(pts, up); f = sweep(p, smprof(prof) if sm else prof, **kw); f.path = p
    ks = tuple(None if e is None else (e[0], np.unique(np.r_[0, np.linspace(.35 / e[1], 1 - .35 / e[1], e[1]), 1]) if np.isscalar(e[1]) else e[1]) for e in lods)
    ft = lambda u, v: {**dict(t=f.t_of(v), len=p.length), **(feat(u, f.t_of(v)) if feat else {})}
    cr.add(name, f, ks, mat, w, feat=ft, dens=dens); return f
def rings(cr, name, pts, R, n, mat, w, step=.012, tuck=.012, nu=(22, 14, 9, 6), far=(1, 4), l3=3, feat=None, dens=1.0, sag=0.0, **kw):
    """A body of overlapping plates: each ring swells to its back lip and slips over the next, with soft
    skin in the fold."""
    p = Path(pts); W = 1 / n; r_ = lambda t: max(float(R(min(max(t, 0), 1))), .004); pr = [(0, 0), (0, r_(0) * .6)]
    for k in range(n):
        a, b = k * W, (k + 1) * W
        pr += [(a + .10 * W, r_(a + .1 * W) - tuck), (a + .24 * W, r_(a + .24 * W) - tuck * .1), (a + .5 * W, r_(a + .5 * W) + step * .45), (a + .75 * W, r_(a + .75 * W) + step * .8), (b - .05 * W, r_(b - .05 * W) + step), (b - .005 * W, r_(b) + step * .45)]
        if k < n - 1: pr += [(b - .05 * W, r_(b) - tuck)]
    pr = [(t, max(r, .002)) for t, r in pr[1:]]; pr = [(0, 0)] + pr + [(1, 0)]; f = sweep(p, pr, **kw); kv = f.kv; f.path = p
    ix = lambda loc: kv[np.r_[0, 1, [2 + 7 * k + i for k in range(n) for i in loc], -1]]
    lo3 = kv[np.unique(np.r_[0, np.round(np.linspace(3, 2 + 7 * (n - 1) + 4, l3)).astype(int), len(kv) - 1])]
    def ft(u, v):
        t = f.t_of(v); i = clamp(np.floor(t * n), 0, n - 1); k = t * n - i
        # the doubled-back fold under a lip belongs to the skin
        seg = clamp(np.searchsorted(kv, v, 'right') - 1, 0, len(kv) - 2); fold = ((seg % 7 <= 1) & (seg > 1)) * 1.0
        return {**dict(t=t, i=i, f=k, edge=np.maximum(.975 - k, 0) * W * p.length + .02 * fold, skin=np.maximum(smooth(.26, .12, k), fold), dirt=.35 * smooth(.35, .15, k), len=p.length,
                       growth=.5 * np.sin(k * 7 * np.pi) * smooth(.4, 1, k), belly=smooth(-.35, -.75, np.sin(2 * np.pi * u))), **(feat(u, t) if feat else {})}
    cr.add(name, f, ((nu[0], ix((0, 1, 2, 4, 5, 6)[:6])if n < 7 else ix((0, 1, 3, 5))), (nu[1], ix((0, 1, 4))), (nu[2], ix(far) if n < 6 else ix((3,))), (nu[3], lo3)), mat, w, feat=ft, dens=dens)
    f.r_ = r_; return f

def chain(bones, P, bl):
    P = np.array(P); d = np.diff(P, axis=0); L = np.linalg.norm(d, axis=1); st = np.r_[0, np.cumsum(L)]
    def w(X):
        best = np.full(len(X), 1e9); s = np.zeros(len(X))
        for i in range(len(L)):
            t = clamp(((X - P[i]) @ d[i]) / L[i] ** 2); r = np.linalg.norm(P[i] + t[:, None] * d[i] - X, axis=1); k = r < best; best[k] = r[k]; s[k] = (st[i] + t * L[i])[k]
        o = {}; up = np.ones(len(X))
        for i, b in enumerate(bones):
            nx = smooth(st[i + 1] - bl, st[i + 1] + bl, s) if i < len(bones) - 1 else np.zeros(len(X)); o[b] = o.get(b, 0) + up * (1 - nx); up = up * nx
        return o
    return w
def far_tube(cr, name, pts, rad, bones, mat, l2, l3, bl=.03, dens=.35, amb=None, joint=2):
    """A plain prism along the joints that stands in for a whole limb at levels 2 and 3. rad: radius at each
    joint; it is a little thicker than life so it still shows from far away."""
    p = Path(pts, straight=True); q = p.knots; pr = [(0, 0)] + [(q[i], r) for i, r in enumerate(rad)] + [(1, 0)]; f = sweep(p, pr); kv = f.kv
    def m(c):
        r = mat(c); _tl.far = True
        if amb: b = amb(c); w = smooth(.055, .035, np.abs(c.get('t') - q[joint])); r = {k: mix(r[k], b[k], w) for k in r}
        return r
    a = np.unique(np.r_[kv, (kv[1:-2] + kv[2:-1]) / 2]) if l2[1] else kv
    cr.add(name, f, (None, None, (l2[0], a), (l3, kv if len(kv) < 7 else np.delete(kv, 2))), m, chain(bones, pts, bl), feat=lambda u, v: dict(t=f.t_of(v), len=p.length, edge=.5), dens=dens)

def hairs(cr, name, f, uvs, L, r, bone, mat=None, back=(0, 1, 0), lean=.6, seed=1, l1=False, tip=.0008, n=3):
    """Stiff hairs standing on a surface, all sharing one patch of texture."""
    rng = np.random.default_rng(seed); uvs = np.array(uvs, float); P = f(uvs[:, 0], uvs[:, 1]); N = normals(f, uvs[:, 0], uvs[:, 1])[0]
    q = f(np.mod(uvs[:, 0] + .5, 1), uvs[:, 1]); N = N * np.sign((N * (P - q)).sum(-1, keepdims=True)); it = []
    for p, k in zip(P, N):
        d = unit(k + V(*back) * lean * rng.uniform(.5, 1.3) + rng.normal(size=3) * .18); l = L * rng.uniform(.6, 1.3)
        it.append((spike(p - d * L * .12, p + d * l, r, bend=V(*back) * .12, tip_r=tip, n=n), bone))
    k = skn(it[0][0], [.5]); cr.add(name, it[0][0], ((3, k), (3, [0, .5, 1]) if l1 else None, None, None), mat or horn_mat('#1d0f0a', '#6b3a1c', '#b87a3a', rings=2), bone if isinstance(bone, str) else bone, inst=it, feat=lambda u, v: dict(t=v), dens=1.0)
def scatter(n, u=(0, 1), v=(.1, .9), seed=0):
    r = np.random.default_rng(seed); return np.c_[r.uniform(*u, n), r.uniform(*v, n)]

# --------------------------------------------------------------------------------------- body parts
def _sl(kv): n = len(kv); return kv[np.r_[0, 1, 4, 5:n - 5, n - 5, n - 2, n - 1]]
def ridged(k, amt, ph=0.0): return lambda a, t: 1 + amt * np.abs(np.cos(k * a / 2 + ph)) ** 6
def limb_feat(f, L):
    def g(u, v):
        t = f.t_of(v); ins = np.minimum(v, 1 - v); e = np.maximum(np.minimum(t - f.a, f.b - t), 0) * L
        return dict(edge=e, t=t, len=L, dirt=.4 * (ins < .12), growth=.6 * np.sin(t * L * 420) * smooth(.05, .0, e))
    return g
def leg_mats(shell=BLACKENED, amber=('#6b3310', '#b06c2c'), skin=None):
    return dict(seg=chitin(tone=shell, rim=.014, pit=.011, pit_h=.0007, mud=.3, grain=(1, 1, .4)), amb=chitin(tone=amber, edge=('#4a2210', '#8a5222'), rim=.012, pit=.010, pit_h=.0005, mud=.15),
                skin=skin or flesh(fold=120, amp=.0016), claw=horn_mat('#3b1b10', '#b87530', '#1a0d08', rings=3))
def leg(cr, n, pts, k=1.0, M=None, thorns=4, claws=True, prof=(1, 1, 1), smooth_leg=False, kneecap=1.0, tarsus=True, far=1.12):
    """One six-legged-insect leg on its four bones. pts: hip, coxa end, knee, ankle, foot in metres;
    k: thickness of the thigh in metres; prof: thigh, shin, foot factors."""
    M = M or leg_mats(); sx = 1 if n[0] == 'L' else -1; hip, co, kn, an, ft = pts; bn = [f'{n}.{x}' for x in ('coxa', 'femur', 'tibia', 'tarsus')]; a_, b_, c_ = prof
    # soft inner limb, seen at the joints (for larvae it is the whole leg)
    inner = Path(pts, straight=True); q = inner.knots; g = 1.0 if not smooth_leg else 1.12
    r = [(0, 0), (0, 1.15), (q[1], 1.05), (q[1] + .05, .80 * g), (q[2] - .06, .60 * g), (q[2], .74 * g * b_), (q[2] + .05, .50 * b_ * g), (q[3] - .03, .38 * b_ * g), (q[3], .40 * c_ * g), (q[3] + .05, .27 * c_ * g), (.94, .16 * c_ * g), (.97, 0)]
    ff = sweep(inner, [(t, x * k * .78) for t, x in r]); kv = ff.kv
    lod = ((7, kv), (5, kv[[0, 1, 2, 3, 5, 7, 8, -1]]), None, None) if not smooth_leg else ((9, np.unique(np.r_[kv, (kv[2:-2] + kv[3:-1]) / 2])), (6, kv), None, None)
    cr.add('Flesh' + n, ff, lod, M['skin'], chain(bn, pts, k * .8), feat=lambda u, v, L=inner.length: dict(len=L, t=ff.t_of(v)), dens=.6 if not smooth_leg else 1.0)
    if not smooth_leg:
        hp = Path([hip, co], straight=True); cx = sleeve(hp, [(0, 1.15 * k), (.4, 1.32 * k), (.8, 1.22 * k), (1, 1.08 * k)], -.1, 1.12, lip=.16 * k, depth=.5 * k, xs=ridged(3, .06, sx)); cx.a, cx.b = -.1, 1.12
        cr.add('Coxa' + n, cx, ((9, np.delete(cx.kv, [2, 3, -3, -4])), (6, _sl(cx.kv)[[0, 2, 4, 5, -1]]), None, None), M['seg'], bn[0], feat=limb_feat(cx, hp.length), dens=.7)
        fp = Path([co, co + (kn - co) * .5 + V(0, 0, .35 * k), kn]); fe = sleeve(fp, [(0, .72 * k), (.16, .96 * k * a_), (.42, 1.14 * k * a_), (.70, .98 * k * a_), (.9, .76 * k), (1, .74 * k)], .07, .93, lip=.13 * k, depth=.4 * k, rx=.86, ry=1.10, xs=ridged(3, .09, .5 + sx)); fe.a, fe.b = .07, .93
        cr.add('Femur' + n, fe, ((10, np.delete(fe.kv, [3, -4])), (7, _sl(fe.kv)[[0, 2, 4, 5, 6, -3, -1]]), None, None), M['seg'], bn[1], feat=limb_feat(fe, fp.length), dens=1.0)
        tp = Path([kn, kn + (an - kn) * .5 + V(sx * .25 * k, 0, 0), an]); ti = sleeve(tp, [(0, .56 * k * b_), (.12, .70 * k * b_), (.4, .60 * k * b_), (.75, .56 * k * b_), (.93, .64 * k * b_), (1, .62 * k * b_)], .07, .95, lip=.10 * k, depth=.35 * k, xs=ridged(4, .10, .3 * sx)); ti.a, ti.b = .07, .95
        cr.add('Tibia' + n, ti, ((9, np.delete(ti.kv, [3, -4])), (6, _sl(ti.kv)[[0, 2, 4, 6, -3, -1]]), None, None), M['seg'], bn[2], feat=limb_feat(ti, tp.length), dens=1.0)
        if tarsus:
            tq = Path([an, ft + V(0, 0, .30 * k)], straight=True); nb = 5; pr = [(.0, 0), (.0, .40)]
            for j in range(nb):
                a, b = .95 * j / nb, .95 * (j + 1) / nb; R0 = (.44 - .04 * j) * c_
                pr += [(a + .012, R0 * .62), (a + .05, R0 * .80), (b - .02, R0 * 1.16), (b - .004, R0 * 1.0)] + ([(b - .002, R0 * .5)] if j < nb - 1 else [])
            ta = sweep(tq, [(a, b * k) for a, b in pr] + [(.98, 0)], xs=ridged(4, .10, .3)); kv2 = ta.kv
            cr.add('Tarsus' + n, ta, ((7, np.delete(kv2, [3 + 5 * j for j in range(5)])), (5, kv2[np.r_[0, 1, 4, 14, 24, -1]]), None, None), M['seg'], bn[3], feat=lambda u, v, f=ta: dict(edge=.03 * (1 - np.mod(f.t_of(v) / .95 * nb, 1.0)), t=v, dirt=.3 + .5 * smooth(.55, 1, v)), dens=.9)
    if kneecap:
        kd = unit(unit(kn - co) - unit(an - kn)); out_ = unit(kd + V(sx * .15, 0, .25)); sd = unit(np.cross(out_, unit(an - co))); al = np.cross(sd, out_); R = np.stack([sd, al, out_], 1); kk = k * kneecap
        def cap(u, v):
            a = 2 * np.pi * u; x = [0, .2, .45, .62, .70, .76, .84, .985, 1]; f = np.interp(v, x, [0, .42, .80, 1.0, 1.03, 1.0, .90, .70, 0]); h = np.interp(v, x, [1.0, .93, .66, .22, .02, -.10, -.02, .30, .5])
            m = 1 + .05 * np.sin(3 * a + 1) + .03 * np.sin(7 * a); h = h + .10 * np.exp(-(np.cos(a) * f / .16) ** 2) * (v < .6) * smooth(0, .3, f)
            return kn - out_ * .10 * kk + (np.stack([f * m * np.cos(a) * 1.0, f * m * np.sin(a) * 1.30, h * .95], -1) * kk) @ R.T
        cr.add('Knee' + n, cap, ((11, [0, .2, .33, .45, .58, .70, .77, 1]), (7, [0, .3, .70, 1]), None, None), M['amb'], lambda P, b=bn: {b[1]: np.full(len(P), .5), b[2]: np.full(len(P), .5)}, feat=lambda u, v: dict(edge=np.abs(v - .70) * 2 * kk, growth=np.sin(v * 60) * smooth(.3, .6, v) * (v < .7)), dens=1.0)
    ax = unit(an - kn); outw = unit(V(sx, -.15, .12)); rng = np.random.default_rng(ord(n[0]) * 7 + int(n[1])); th = []
    for j, t in enumerate(np.linspace(.2, .92, thorns) if thorns else []):
        for side in (0, 1):
            d = unit(outw * (.9 if side == 0 else .25) + V(0, (.35 if side == 0 else 1.0) * (1 if j % 2 else -1) * (.6 if side == 0 else 1), 0) + ax * .5); b = kn + (an - kn) * (t + rng.uniform(-.03, .03)); ln = rng.uniform(.9, 1.4) * k * (.7 + .5 * t)
            e0 = b + unit(d - ax * d.dot(ax)) * .42 * k * b_; th.append((spike(e0, e0 + d * ln, .17 * k, bend=ax * .12, sink=.12 * k, tip_r=.012 * k, n=4), bn[2]))
    if th: cr.add('Thorns' + n, th[0][0], ((4, skn(th[0][0], [.45])), (3, [0, .3, 1]), None, None), M['claw'], bn[2], inst=th, feat=lambda u, v: dict(t=v), dens=1.0)
    if claws:
        g = ft + V(0, 0, .32 * k * c_); cl = []
        for ang in (-34, 30):
            d = rz(ang * sx) @ unit(V((ft - an)[0], (ft - an)[1], 0) * 1.0 + V(0, -.02, 0)); cl.append((spike(g, g + d * 1.5 * k * c_ - V(0, 0, .31 * k * c_), .24 * k * c_, bend=(0, 0, .26), sink=.15 * k, tip_r=.02 * k, n=6), bn[3]))
        cr.add('Claws' + n, cl[0][0], ((5, skn(cl[0][0], [.3, .7])), (3, skn(cl[0][0], [.45])), None, None), M['claw'], bn[3], inst=cl, feat=lambda u, v: dict(t=v), dens=1.0)
    far_tube(cr, 'FarLeg' + n, pts, [k * x * far for x in (1.1, 1.15, .95, .56 * b_, .30 * c_)], bn, M.get('far', M['seg']), (5, True), 3, bl=k * .7, amb=M['amb'] if kneecap else None)

def feeler(cr, s, pts1, pts2, r0, r1, mat, beads=9, tip=1.0, far=1.7):
    """An elbowed feeler: a smooth first joint, then a string of beads."""
    p1 = Path(pts1); f1 = sweep(p1, [(0, 0), (0, r0 * .9), (.08, r0 * 1.25), (.16, r0 * .85), (.6, r0 * .95), (.92, r0 * 1.2), (1.0, r0 * .9), (1.02, 0)])
    cr.add('Scape' + s, f1, ((7, f1.kv), (4, f1.kv[[0, 1, 5, -1]]), None, None), mat, f'Ant.{s}1', feat=lambda u, v: dict(t=v, edge=.03), dens=.9)
    p2 = Path(pts2); pr = [(-.02, 0), (-.02, r0 * .7)]
    for j in range(beads):
        a, b = j / beads, (j + 1) / beads; R = r0 * .95 + (r1 - r0 * .95) * (j / (beads - 1)); pr += [(a + .1 / beads, R * .72), (a + .62 / beads, R * 1.08), (b - .06 / beads, R * .95)]
    pr[-1] = (1 - .1 / beads, r1 * .8); f2 = sweep(p2, pr + [(1, 0)]); kv = f2.kv
    cr.add('Beads' + s, f2, ((6, kv), (4, kv[[0, 1, len(kv) // 2, -2, -1]]), None, None), mat, f'Ant.{s}2', feat=lambda u, v: dict(t=v, edge=.02 * (1 - np.mod(f2.t_of(v) * beads, 1.0))), dens=.9)
    far_tube(cr, 'FarAnt' + s, [pts1[0], pts1[-1], pts2[-1]], [r0 * far, r0 * far * 1.05, r1 * far], [f'Ant.{s}1', f'Ant.{s}2'], mat, (3, False), 3, bl=.02, dens=.4)
def jaw(cr, s, sx, base, tip, r, bend, mat, teeth=3.4, flat=.62, bone=None, tooth=.36, l3=False, tip_r=.004, up=(0, 0, 1), dens=1.2):
    # which side of the section faces the middle
    D0 = unit(np.array(tip, float) - base); sd = np.cross(D0, V(*up)); inn = 1 if sd[0] * sx < 0 else -1
    f = spike(base, tip, r, bend=bend, flat=flat, up=up, sink=r * .6, tip_r=tip_r, n=12, xs=lambda a, t: 1 + tooth * np.exp(-((np.cos(a) * inn - 1) / .25) ** 2) * np.maximum(0, np.sin(t * teeth * 2 * np.pi)) * smooth(.15, .3, t) * smooth(.97, .85, t))
    cr.add('Jaw' + s, f, ((9, skn(f, np.linspace(.06, .95, 13))), (6, skn(f, [.2, .4, .6, .8])), (4, skn(f, [.35, .7])), (3, skn(f, [.5])) if l3 else (3, [0, .5, 1])), mat, bone or f'Mand.{s}', feat=lambda u, v: dict(t=v), dens=dens); return f
def eye(cr, s, sx, c, r, turn, mat=None, socket=None, lods=((14, 9), (9, 6), (5, 4), (4, 2)), bone='Head', lid=.2):
    R = rz(turn * sx); r = np.array(r, float); c = np.array(c, float)
    cr.add('Eye' + s, blob(c, r, R), lods, mat or bug_eye(), bone, dens=1.5)
    if socket:
        ep = [c + R @ (V(sx * .15 * r[0], 1.08 * r[1] * np.cos(a), 1.08 * r[2] * np.sin(a))) for a in np.linspace(0, 2 * np.pi, 17)]; h = r[2] * lid
        cr.add('Socket' + s, sweep(Path(ep, up=(sx, 0, 0)), [(0, h), (.25, h * 1.35), (.5, h), (.75, h * 1.1), (1, h)]), ((5, 14), (4, 8), None, None), socket, bone, dens=.9, feat=lambda u, v: dict(edge=.05))

# --------------------------------------------------------------------------------------- surfaces
LIME = '#a8e05a'
MOUTH = ('#2e1218', '#7c4046')
def bug_eye(cell=.0042, glow=LIME):
    """Fine domed facets over a deep lime glow, darkening to the rim, with a dark false pupil."""
    def m(c):
        d, i = cells(c.P, cell, 21); f = 1 - (d[..., 0] / cell) ** 2; ed = smooth(.0, .0007, d[..., 1] - d[..., 0]); n = noise(c.P, 16, 2, 3); r = np.random.default_rng(4).random(i.max() + 1)[i[..., 0]]
        lit = clamp(.42 + .30 * n + .25 * (r - .5) - .35 * np.abs(c.N[..., 1]) ** 3) * (.45 + .55 * ed); g = srgb(glow); return out(c, f * .0008, mix(srgb('#0c1206'), g * .6, lit * .85), .07 + .08 * (1 - ed), emis=(lit ** 1.6 * .6)[..., None] * g)
    return m
def plate_mat(shell, skin=None, glow=0.0, spiracle=0.0, n=5, L=.5, bellyskin=0.0):
    """Shell plates with soft skin in the folds; glow lights the folds, spiracle puts lit breathing holes on the flanks."""
    skin = skin or flesh(fold=60, amp=.0012)
    def m(c):
        a, b = shell(c), skin(c); w = np.maximum(c.get('skin'), bellyskin * c.get('belly')); r = {k: mix(a[k], b[k], w) for k in a}
        if glow:
            g = c.get('skin') * smooth(-.35, .75, noise(c.P, 15, 1, 3)) * (1 - c.get('belly') * .8) * clamp(1.2 - b['h'] / .0012); r['col'] = mix(r['col'], srgb('#6f9a2c'), g * .7); r['emis'] = r['emis'] + (g * glow)[..., None] * srgb(LIME)
        if spiracle:
            x = np.minimum(np.abs(c.u - .03), np.abs(c.u - .47)) * 2 * np.pi * spiracle; y = (c.get('f') - .58) / n * L; d = np.hypot(x, y * .75); w = smooth(.008, .0045, d)
            r['h'] = r['h'] - .002 * w + .0014 * np.exp(-((d - .0105) / .003) ** 2); r['col'] = mix(r['col'], srgb('#6d9a35'), w); r['emis'] = r['emis'] + (w * .6)[..., None] * srgb(LIME); r['team'] = r['team'] * (1 - w)
        return r
    return m
def sac_mat(lo='#26380f', hi='#a3c348', glow=.42, vein='#3a2a14', cell=.045, rough=.08):
    """A stretched, see-through skin full of glowing ooze: thick and bright where it has settled, thinner and darker
    above, with globs hanging in it and dark branching veins on the skin."""
    def m(c):
        P = c.P; n1 = noise(P, 4, 2, 3); n2 = noise(P, 26, 1, 3); d, i = cells(P + .015 * n1[..., None], cell, 9); rv = np.random.default_rng(2).random(i.max() + 1)[i[..., 0]]; q = d[..., 0] / cell / (.35 + .45 * rv); g = 1 - smooth(.15, 1.25, q); rim = np.exp(-((q - 1.0) / .3) ** 2)
        z = P[..., 2]; lv = (z - z.min()) / max(np.ptp(z), 1e-6); full = smooth(.80, .30, lv + .10 * n1); ve = np.maximum(1 - np.abs(noise(P, 6, 3, 4)) / .045, 0) ** .7 * smooth(-.3, .4, noise(P, 4, 5, 2) + .25); fv = np.maximum(1 - np.abs(noise(P, 15, 4, 3)) / .05, 0) * .5; ve = np.maximum(ve, fv * smooth(-.1, .5, noise(P, 5, 1, 2)))
        dp = clamp(.20 + .34 * full + .26 * n1 + .30 * g * rv - .05 * rim + .05 * n2); col = mix(srgb(lo), srgb(hi), dp); col = mix(col, srgb('#dbe89a'), .5 * smooth(.72, 1, dp)); col = mix(col, srgb('#6b5a1c'), .30 * smooth(.45, .1, dp)); col = mix(col, srgb(vein), ve * .75)
        return out(c, ve * .0015 + n2 * .0004 + n1 * .002 + g * .0010, col, rough + .10 * ve + .05 * np.abs(n2), emis=(clamp(dp * 1.2 - .30) * (1 - .85 * ve) * glow)[..., None] * srgb('#9ad24a'))
    return m
CREAM = ('#a9805c', '#efdcb4')
def grubskin(tone=CREAM, amp=.0014, fold=40, veins=.35): 
    """Pale larva skin: waxy, damp, faint veins and pores."""
    def m(c):
        P = c.P; n1 = noise(P, 6, 2, 3); n2 = noise(P, 30, 3, 3); n3 = noise(P, 120, 1, 2); s = c.get('len', 1.0) * c.get('t', 0.0); w = np.abs(np.sin(s * fold * np.pi + n1 * 1.2)) ** .5; d, i = cells(P, .010, 8); por = 1 - smooth(.001, .003, d[..., 0])
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.55 + .25 * n1 + .12 * n2 + .25 * (w - .6))); ve = np.maximum(1 - np.abs(noise(P, 9, 4, 3)) / .05, 0) * smooth(-.1, .5, n1 + .2); col = mix(col, srgb('#7b4f5e'), ve * veins); col = mix(col, srgb('#8f6a48'), por * .4 + .3 * c.get('dirt'))
        col = mix(col, srgb('#c98a72'), .30 * smooth(.2, -.6, c.N[..., 2]))
        return out(c, amp * (w - .6) + n2 * .0007 + n3 * .00015 - por * .0005 + ve * .0006, col, .22 + .14 * np.abs(n2) + .06 * por + .15 * c.get('dirt'))
    return m
def fur_mat(lo='#2a190e', hi='#8a6236', tip='#d8b98a', along=1.0, h=.0030, freq=26, team=None):
    """Thick lying hair: long strands, clumps, paler tips."""
    def m(c):
        t = c.get('t') * c.get('len', .5) * along; a = 2 * np.pi * c.u; n1 = noise(c.P, 7, 1, 3); Q = np.stack([np.cos(a) + .06 * n1, np.sin(a) + .06 * noise(c.P, 9, 2, 2), t * 1.6], -1)
        s1 = noise(Q, freq * .28, 3, 3); s2 = noise(Q * [1, 1, 1.4], freq * .75, 4, 2); clump = noise(Q * [1, 1, 3.0], freq * .12, 5, 2); row = np.mod(t * 15 + clump * 1.6 + s1 * .9, 1.0)
        k = clamp(.38 + .30 * s1 + .22 * s2 + .25 * clump); col = mix(srgb(lo), srgb(hi), k); col = mix(col, srgb(tip), smooth(.4, 1, row) * clamp(.25 + .5 * s2)); col = col * (.72 + .38 * row)[..., None]; tm = 0.0
        if team is not None: tm = clamp(team(c) + .25 * s1 * (team(c) > .02) * (team(c) < .98)); col = mix(col, clamp(.30 + .55 * k + .15 * row)[..., None] * np.ones(3), tm)
        return out(c, h * (.6 * s1 +   .6 * s2 + .30 * row), col, .72 + .12 * s2, team=tm)
    return m
def shiny(tone, edge=AMBER, sheen='#1b7673', amt=.35, **kw):
    """Shell with a cold metallic sheen that turns with the surface."""
    b = chitin(tone=tone, edge=edge, **kw)
    def m(c):
        r = b(c); w = amt * smooth(-.6, .8, noise(c.P, 6, 3, 2) + .6 * c.N[..., 2]) * smooth(.0, .02, c.get('edge', 1.0)); r['col'] = mix(r['col'], srgb(sheen), w * (1 - r['team'])); r['metal'] = r['metal'] + .35 * w; return r
    return m
def bands_of(idx, a=.24, b=.95):
    def t(c):
        i = c.get('i'); f = c.get('f') + noise(c.P, 24, 3, 3) * .05; return np.isin(i, idx) * smooth(a, a + .07, f) * smooth(b + .03, b - .04, f) * (1 - .9 * c.get('belly'))
    return t

def wingcase(cr, name, sx, y0, y1, zc, a, b, shape, ph0, ph1, thick, mat, w, lods=None, feat=None, dens=1.0, furrow=0.0, step=0.0):
    """One hard wing cover: a curved plate over the back from the middle line (angle ph0 from the side, about 90) down
    to the flank (ph1). shape(s) scales the section along the body, s = 0 front to 1 back; zc(s) is its centre height."""
    X = V(sx, 1, 1)
    def P(s, ph): k = shape(s); return np.stack([a * k * np.cos(ph), y0 + (y1 - y0) * s, zc(s) + b * k * np.sin(ph)], -1)
    def Q(v, t):
        ph = np.radians(ph0 + (ph1(v) if callable(ph1) else ph1) * t - ph0 * t); s = clamp(v, .002, .998); p = P(s, ph); n = unit(np.cross(P(s, ph + .01) - P(s, ph - .01), P(s + .002, ph) - P(s - .002, ph))); C = np.stack([0 * s, y0 + (y1 - y0) * s, zc(s)], -1); n = n * np.sign((n * (p - C)).sum(-1, keepdims=True))
        lift = .22 * thick * (np.exp(-(t / .05) ** 2) + 1.2 * np.exp(-((1 - t) / .07) ** 2)); return (p + n * lift[..., None]) * X, n * X
    f = slab(Q, thick, share=.76, edge=.05, edge_s=.05); arc = (a + b) / 2 * np.radians(90); L = abs(y1 - y0)
    def ft(u, v): t = np.where(u <= .76, u / .76, 1 - (u - .76) / .24); return {**dict(t=t, s=v, edge=np.minimum(np.minimum(t, 1 - t) * arc, np.minimum(v, 1 - v) * L), growth=.4 * np.sin(v * 50) * smooth(.7, 1, v), inner=(u > .76) * 1.0, rib=np.sin(t * 8 * 2 * np.pi)), **(feat(t, v) if feat else {})}
    cr.add(name, f, lods or ((slab_us(17, .76, .05, 3), slab_vs(17, .05)), (slab_us(10, .76, .05, 2), slab_vs(10, .05)), ([0, .02, .2, .45, .74, .76, 1], [0, .02, .2, .4, .65, .9, 1]), ([0, .2, .5, .76, 1], [0, .06, .3, .7, 1])), mat, w, feat=ft, dens=dens); return f
def furrows(c): return -.0014 * smooth(.55, 1.0, c.get('rib')) * smooth(.0, .02, c.get('edge')) * (.7 + .5 * noise(c.P, 9, 2, 2)) * (1 - c.get('inner'))
