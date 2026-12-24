"""Pieces shared by the big Brood creatures (siege beasts): whole jointed legs, ringed larval bodies, roof
plates, sacs, eyes, feelers, and their surfaces. Built on creature_kit.py; sizes in metres."""
from creature_kit import *

SIDES = (('L', 1), ('R', -1))
def scaled(mat, k):
    """The same surface with all its relief and spots k times as large, for creatures of a bigger build."""
    def m(c):
        d = object.__new__(Ctx); d.__dict__.update(c.__dict__); d.P = c.P / k
        d.f = {a: (np.asarray(b) / k if a in ('edge', 'len', 'side', 'back') else b) for a, b in c.f.items()}
        r = mat(d); r['h'] = r['h'] * k; return r
    return m
def blend_mat(a, b, key):
    def m(c):
        x, y = a(c), b(c); w = c.get(key) if isinstance(key, str) else key(c); return {k: mix(x[k], y[k], w) for k in x}
    return m
def rx(deg): a = np.radians(deg); return np.array([[1, 0, 0], [0, np.cos(a), -np.sin(a)], [0, np.sin(a), np.cos(a)]])
def rz(deg): a = np.radians(deg); return np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1.0]])
def blob(c, r, R=None, xs=None):
    c = np.array(c, float); r = np.array(r, float) * np.ones(3); R = np.eye(3) if R is None else R
    def fn(u, v):
        a = 2 * np.pi * u; th = np.pi * v; p = np.stack([np.sin(th) * np.cos(a), np.sin(th) * np.sin(a), np.cos(th)], -1)
        if xs: p = p * np.asarray(xs(p))[..., None]
        return c + (p * r) @ R.T
    return fn
def chain(bones, P, bl):
    """Weights of soft skin along a jointed limb, blending over +-bl metres at each joint."""
    P = np.array(P); d = np.diff(P, axis=0); L = np.linalg.norm(d, axis=1); st = np.r_[0, np.cumsum(L)]
    def w(X):
        best = np.full(len(X), 1e9); s = np.zeros(len(X))
        for i in range(len(L)):
            t = clamp(((X - P[i]) @ d[i]) / L[i] ** 2); r = np.linalg.norm(P[i] + t[:, None] * d[i] - X, axis=1); k = r < best; best[k] = r[k]; s[k] = (st[i] + t * L[i])[k]
        o = {}; up = np.ones(len(X))
        for i, b in enumerate(bones):
            nx = smooth(st[i + 1] - bl, st[i + 1] + bl, s) if i < len(bones) - 1 else np.zeros(len(X)); o[b] = up * (1 - nx); up = up * nx
        return o
    return w
def axis_w(bones, cuts, bl, axis=1):
    """Weights along one axis: bone i holds up to cuts[i]."""
    def w(X):
        s = X[:, axis]; o = {}; up = np.ones(len(X))
        for i, b in enumerate(bones):
            nx = smooth(cuts[i] - bl, cuts[i] + bl, s) if i < len(bones) - 1 else np.zeros(len(X)); o[b] = up * (1 - nx); up = up * nx
        return o
    return w
def ridged(k, amt, ph=0.0): return lambda a, t: 1 + amt * np.abs(np.cos(k * a / 2 + ph)) ** 6
def pick(kv, i): return np.unique(np.asarray(kv)[np.asarray(i)])
def at_t(f, ts):          # knots of a sweep by place along its path (only where the outline does not double back)
    v = np.linspace(0, 1, 4001); t = f.t_of(v); return np.unique([v[np.argmin(np.abs(t - x))] for x in ts])

# ------------------------------------------------------------------------------------------ surfaces
CREAM = ('#54303a', '#bd9276')
def larva(tone=CREAM, team=None, glow=True, wet=1.0):
    """Fat larval skin: wrinkled between the rings, stretched and shining on them, veins under it, breathing
    holes with the lime light in them. Features: k (0..1 along a ring), u, w (ring length, m), r (radius)."""
    def m(c):
        P, N = c.P, c.N; k = c.get('k', .5); n1 = noise(P, 3, 1, 4); n2 = noise(P, 14, 2, 3); n3 = noise(P, 70, 3, 2); fold = np.maximum(smooth(.24, .02, k), smooth(.80, .98, k))
        wr = np.sin(k * 2 * np.pi * 9 + 2.2 * n1 + n2); ln = np.sin(k * 2 * np.pi * 3 + 3 * n1 + 1.2 * n2)
        d, i = cells(P, .035, 5); gr = 1 - smooth(.0, .02, d[..., 0]); sc = scan(P, N, 'Leather030', .45)
        h = .010 * n1 + .0035 * n2 + .0008 * n3 + fold * .007 * wr + (1 - fold) * (.0035 * ln + gr * .0022) + sc * .0012
        col = mix(srgb(tone[1]), srgb(tone[0]), clamp(.18 + .75 * fold + .28 * n1 + .12 * n2 - .1 * wr * fold))
        ve = np.maximum(1 - np.abs(noise(P, 4.2, 4, 3)) / .055, 0) * (1 - .7 * fold); ve2 = np.maximum(1 - np.abs(noise(P, 11, 0, 2)) / .07, 0) * smooth(-.1, .5, n1)
        col = mix(col, srgb('#4b2a45'), clamp(ve * .5 + ve2 * .28)); h = h + ve * .004 + ve2 * .0015
        col = mix(col, srgb('#e8cfa6'), gr * .25 * (1 - fold)); col = mix(col, srgb('#a4584e'), smooth(.1, .9, noise(P, 2.2, 5, 3)) * .28)
        rough = mix(.44, .17, clamp(wet * smooth(-.4, .5, noise(P, 6, 5, 3)))) + .08 * np.abs(n3) + .1 * fold; t = 0.0
        if team is not None:
            t = smooth(.4, .6, clamp(team(c)) * (1 - .8 * smooth(.35, .8, noise(P, 13, 2, 3))) * 1.05); col = mix(col, (clamp(.72 + .12 * n1 + .06 * n2 - .2 * ve2))[..., None] * np.ones(3) * .85, t)
        dt = clamp(smooth(.55, .1, P[..., 2]) * .7 + c.get('dirt') + .25 * fold * smooth(-.2, .6, n2)); col = mix(col, srgb('#4d3a28') * (1 + .3 * n3)[..., None], dt * .55); rough = mix(rough, .75, dt * .6)
        e = np.zeros(c.u.shape + (3,))
        if glow:
            a = c.get('flank', 9.0); q = np.hypot(a, (k - .52) * c.get('w', .3)); w = smooth(.052, .030, q); rim = np.exp(-((q - .062) / .014) ** 2)
            h = h + .014 * rim - .012 * w; col = mix(mix(col, srgb('#5b2f22'), rim * .7), srgb('#7fae3a'), w); e = (w * .5)[..., None] * srgb('#a8e05a'); t = t * (1 - w)
        return out(c, h, col, rough, 0.0, t, e)
    return m
def sac_skin(lit=.5, tone=('#33501a', '#9cc23f'), vein='#2a3312', glow='#a8e05a'):
    """A stretched, wet acid bag, lit from inside: bright where thin, dark along the veins and seams."""
    def m(c):
        P = c.P; n1 = noise(P, 2.4, 1, 3); n2 = noise(P, 9, 2, 3); n3 = noise(P, 60, 3, 2); w1 = noise(P, 2.6, 4, 3); w2 = noise(P, 6.5, 0, 3)
        v1 = np.maximum(1 - np.abs(w1) / .07, 0); v2 = np.maximum(1 - np.abs(w2) / .06, 0) * .7; ve = np.maximum(v1, v2); d, i = cells(P, .11, 9); bub = 1 - smooth(.0, .035, d[..., 0])
        s = c.get('seam'); thin = clamp(.55 + .4 * n1 + .15 * n2 - .75 * ve - .8 * s + .35 * bub * smooth(-.2, .5, n1))
        col = mix(srgb(tone[0]), srgb(tone[1]), thin); col = mix(col, srgb(vein), ve * .6); col = mix(col, srgb('#5a3a1c'), s * .8)
        h = .010 * n1 + .003 * n2 + .0006 * n3 + ve * .009 + bub * .004 - s * .010 + scan(P, c.N, 'Leather030', .5) * .0008
        rough = .10 + .10 * clamp(n2) + .12 * s + .06 * np.abs(n3); return out(c, h, col, rough, emis=((thin ** 1.7) * lit)[..., None] * srgb(glow))
    return m
def slime(lit=.55): return lambda c: out(c, noise(c.P, 12, 1, 3) * .005, mix(srgb('#4d7020'), srgb('#c3e36a'), clamp(.5 + .5 * noise(c.P, 7, 2, 2))), .07, emis=(lit * clamp(.6 + .4 * noise(c.P, 9, 3, 2)))[..., None] * srgb('#a8e05a'))
def gum(c):             # wet dark mouth lining
    r = flesh(tone=('#31142a', '#94495c'), fold=26, amp=.010)(c); g = c.get('glow'); r['col'] = mix(r['col'], srgb('#6f9a34'), g * .7); r['emis'] = r['emis'] + (g * .5)[..., None] * srgb('#a8e05a'); return r

# ---------------------------------------------------------------------------------------------- legs
def limb_feat(f, L):
    def g(u, v):
        t = f.t_of(v); return dict(edge=np.maximum(np.minimum(t - f.a, f.b - t), 0) * L, t=t, dirt=.5 * (np.minimum(v, 1 - v) < .12), growth=.6 * np.sin(t * L * 220) * smooth(.12, .0, np.minimum(t - f.a, f.b - t) * L))
    return g
def _sl(kv): n = len(kv); return kv[np.r_[0, 1, 4, 5:n - 5, n - 5, n - 2, n - 1]]
def _s2(kv): return kv[[0, 4, len(kv) // 2, -5, -1]]
def _pole(path, r0, r1): f = sweep(path, [(-.04, 0), (-.04, r0), (1.04, r1), (1.04, 0)]); return f.kv, f
def leg(cr, n, pts, q, ks=1.0, hip=1.0, fem=1.0, tib=1.0, foot=1.0, thorns=4, claw=1.0, grab=False, dens=1.0, seg=None, cap=None, claws=(-38, 0, 38), claw_len=1.0):
    """One whole insect leg on bones n.coxa/femur/tibia/tarsus. pts: hip, coxa end, knee, ankle, foot.
    q: build (1 = a Chitin Guard leg, about 10 cm thick at the thigh). ks: how large the surface detail is.
    grab: a raised foreleg with long hooks instead of a walking foot."""
    hp, co, kn, an, ft = [np.array(p, float) for p in pts]; sx = 1 if n[0] == 'L' else -1; bn = [f'{n}.{x}' for x in ('coxa', 'femur', 'tibia', 'tarsus')]
    SEG = scaled(seg or chitin(tone=BLACKENED, rim=.022, pit=.015, mud=.5, grain=(1, 1, .4)), ks); AMB = scaled(cap or chitin(tone=('#6b3310', '#a8662a'), edge=('#4a2210', '#8a5222'), rim=.016, pit=.012, pit_h=.0008, mud=.25), ks)
    inner = Path([hp, co, kn, an, ft], straight=True); k = inner.knots; L = inner.length; g = lambda m: m * q / L
    r = [(0, 0), (0, .085 * hip), (k[1] * .6, .085 * hip), (k[1], .078 * fem), ((k[1] * .6 + k[2] * .4), .062 * fem), (k[2], .066 * tib), (k[2] * .8 + k[3] * .2, .046 * tib), (k[3] - .02, .040 * tib), (k[3], .040 * foot), (k[3] * .8 + .2, .028 * foot), (.95, .014 * foot), (.96, 0)]
    ff = sweep(inner, [(a, b * q) for a, b in r]); fk = np.unique(ff.kv); w = chain(bn, [hp, co, kn, an, ft], .05 * q)
    far = sweep(inner, [(-.02, 0), (-.02, .11 * q * hip), (k[2], .10 * q * tib), (k[3], .075 * q * tib), (1.0, .055 * q * foot), (1.0, 0)])
    cr.add('Flesh' + n, ff, [(7, fk), (5, pick(fk, [0, 1, 3, 5, 6, 7, 9, -1])), None, None], scaled(flesh(fold=85, amp=.0028), ks), w, feat=lambda u, v: dict(len=L), dens=.55 * dens)
    cr.add('Ball' + n, blob(kn, .078 * q * max(fem, tib)), [(7, 5), (5, 4), None, None], scaled(flesh(fold=60, amp=.002), ks), bn[2], feat=lambda u, v: dict(len=.17 * q), dens=.4 * dens)
    lh = np.linalg.norm(co - hp); hpth = Path([hp, co], straight=True) if lh > .05 * q else Path([hp, hp + unit(co - hp) * .1 * q], straight=True)
    lip, dep = .013 * q, lambda ln: min(.045 * q, ln * .2)
    cx = sleeve(hpth, [(0, .105 * hip * q), (.4, .118 * hip * q), (.8, .108 * hip * q), (1, .098 * hip * q)], -.15, 1.2, lip=lip, depth=dep(lh), xs=ridged(3, .06, sx)); cx.a, cx.b = -.15, 1.2
    cr.add('Coxa' + n, cx, [(9, np.delete(cx.kv, [2, 3, -3, -4])), (7, pick(cx.kv, [0, 2, 4, 6, 8, -5, -3, -1])), (5, _s2(cx.kv)), None], SEG, bn[0], feat=limb_feat(cx, hpth.length), dens=.6 * dens)
    lf = np.linalg.norm(kn - co); fp = Path([co, co + (kn - co) * .5 + V(0, 0, .03 * q), kn])
    fe = sleeve(fp, [(0, .078 * fem * q), (.18, .094 * fem * q), (.45, .106 * fem * q), (.72, .096 * fem * q), (.9, .084 * fem * q), (1, .082 * fem * q)], .10, .90, lip=lip, depth=dep(lf), rx=.88, ry=1.08, xs=ridged(3, .09, .5 + sx)); fe.a, fe.b = .10, .90
    short = lf < .30 * q
    if short:       # too short for hollow ends: a plain stout joint
        ax = unit(kn - co); s0 = unit(np.cross(ax, V(0, 0, 1))); R0 = np.stack([s0, np.cross(s0, ax), ax], 1); rr = .108 * fem * q
        cr.add('Femur' + n, blob((co + kn) / 2, (rr, rr, max(rr, lf * .5 + .5 * rr)), R0, xs=lambda p: 1 + .05 * np.cos(3 * np.arctan2(p[..., 1], p[..., 0]))), [(9, 6), (6, 4), (5, 3), None], SEG, bn[1], feat=lambda u, v: dict(edge=.06 * q), dens=.8 * dens)
    else: cr.add('Femur' + n, fe, [(11, np.delete(fe.kv, [3, -4])), (7, _sl(fe.kv)), (5, *_pole(fp, .095 * fem * q, .088 * fem * q)), None], SEG, bn[1], feat=limb_feat(fe, fp.length), dens=.9 * dens)
    kd = unit(unit(kn - co) - unit(an - kn)); o_ = unit(kd + V(sx * .15, 0, .25)); sd = unit(np.cross(o_, unit(an - co))); R = np.stack([sd, np.cross(sd, o_), o_], 1); m_ = max(fem, tib)
    def kc(u, v):
        a = 2 * np.pi * u; x = [0, .2, .45, .62, .70, .76, .84, .985, 1]; f = np.interp(v, x, [0, .42, .80, 1.0, 1.03, 1.0, .90, .70, 0]); h = np.interp(v, x, [1.0, .93, .66, .22, .02, -.10, -.02, .30, .5])
        b = 1 + .05 * np.sin(3 * a + 1) + .03 * np.sin(7 * a); h = h + .10 * np.exp(-(np.cos(a) * f / .16) ** 2) * (v < .6) * smooth(0, .3, f)
        return kn + o_ * .006 * q + (np.stack([f * b * np.cos(a) * .092, f * b * np.sin(a) * .108, h * .078], -1) * q * m_) @ R.T
    cr.add('Knee' + n, kc, [(12, [0, .2, .33, .45, .58, .70, .77, 1]), (8, [0, .25, .5, .70, 1]), (5, [0, .35, .70, 1]), None], AMB, bn[1], feat=lambda u, v: dict(edge=np.abs(v - .70) * .17 * q, growth=np.sin(v * 60) * smooth(.3, .6, v) * (v < .7)), dens=dens)
    lt = np.linalg.norm(an - kn); tp = Path([kn, kn + (an - kn) * .5 + V(sx * .012, 0, 0) * q, an])
    ti = sleeve(tp, [(0, .058 * tib * q), (.12, .070 * tib * q), (.4, .062 * tib * q), (.75, .066 * tib * q), (.93, .076 * tib * q), (1, .078 * tib * q)], .09, .93, lip=.8 * lip, depth=dep(lt), xs=ridged(4, .10, .3 * sx)); ti.a, ti.b = .09, .93
    cr.add('Tibia' + n, ti, [(10, np.delete(ti.kv, [3, -4])), (7, _sl(ti.kv)), (4, *_pole(tp, .074 * tib * q, .074 * tib * q)), (3, far.kv, far, w)], SEG, bn[2], feat=limb_feat(ti, tp.length), dens=.95 * dens)
    al = unit(an - kn); outw = unit(V(sx, -.15, .12)); rng = np.random.default_rng(ord(n[0]) * 7 + int(n[1])); th = []
    for j, t in enumerate(np.linspace(.22, .84, thorns)):
        for side in (0, 1):
            d = unit(outw * (.9 if side == 0 else .25) + V(0, (.35 if side == 0 else 1.0) * (1 if j % 2 else -1) * (.6 if side == 0 else 1), 0) + al * .45)
            b = kn + (an - kn) * (t + rng.uniform(-.03, .03)); ln = rng.uniform(.075, .12) * q * (.8 + .4 * t); e0 = b + unit(d - al * d.dot(al)) * .046 * q * tib
            th.append((spike(e0, e0 + d * ln, .0185 * q, bend=al * .12, sink=.012 * q, tip_r=.0014 * q, n=4), bn[2]))
    if th: cr.add('Thorns' + n, th[0][0], [(4, skn(th[0][0], [.45])), (3, skn(th[0][0], [])), None, None], scaled(horn_mat('#3b1b10', '#b87530', '#1a0d08', rings=3), ks), bn[2], inst=th, feat=lambda u, v: dict(t=v), dens=dens)
    fd = unit(ft - an); fe_ = ft if grab else ft + V(0, 0, .035 * q); tq = Path([an, fe_], straight=True); nb = 4 if grab else 5; pr = [(.02, 0), (.02, .036)]
    for j in range(nb):
        a, b = .02 + .93 * j / nb, .02 + .93 * (j + 1) / nb; R0 = (.050 - .0040 * j); pr += [(a + .012, R0 * .68), (a + .05, R0 * .80), (b - .02, R0 * 1.16), (b - .004, R0 * 1.06)] + ([(b - .002, R0 * .55)] if j < nb - 1 else [])
    ta = sweep(tq, [(a, b * foot * q) for a, b in pr] + [(.985, 0)], xs=ridged(4, .10, .3)); m1 = np.r_[0, [i for j in range(nb) for i in (2 + 5 * j, 4 + 5 * j)], -2, -1]
    cr.add('Tarsus' + n, ta, [(8, np.delete(ta.kv, [3 + 5 * j for j in range(nb)] + [2 + 5 * j for j in range(nb)])), (5, ta.kv[m1]), (4, *_pole(tq, .054 * foot * q, .040 * foot * q)), None], SEG, bn[3], feat=lambda u, v: dict(edge=.05 * q * (1 - np.mod((ta.t_of(v) - .02) / .93 * nb, 1.0)), dirt=(.1 if grab else .35 + .5 * smooth(.55, 1, v))), dens=.9 * dens)
    cl = []
    if grab:                # three long hooks curling down over the wall
        for a in (-1, 0, 1):
            tip = ft + V(a * .06 * q, -.20 * q * claw_len, -.10 * q * claw_len); cl.append((spike(ft + V(a * .035 * q, .02 * q, 0), tip, .030 * q * claw, bend=(0, -.10, .34), sink=.02 * q, tip_r=.002 * q, n=7), bn[3]))
    else:
        g0 = ft + V(0, 0, .036 * q)
        for ang in tuple(claws) + (170,):
            d = rz(ang) @ V(0, -1, 0); ln = (.135 if ang != 170 else .085) * q * claw_len; b = g0 + d * .012 * q
            cl.append((spike(b, b + d * ln - V(0, 0, .036 * q), .024 * q * claw, bend=(0, 0, .24), sink=.02 * q, tip_r=.002 * q, n=6), bn[3]))
    cr.add('Claws' + n, cl[0][0], [(6, skn(cl[0][0], [.3, .65])), (4, skn(cl[0][0], [.45])), (3, skn(cl[0][0], [])), None], scaled(horn_mat('#3b1b10', '#a86a2a', '#120a07', rings=5), ks), bn[3], inst=cl, feat=lambda u, v: dict(t=v), dens=1.1 * dens)

# ------------------------------------------------------------------------------------ bodies, plates
def ringed(path, R, n, groove=.10, ry=1.0, xs=None):
    """A larval tube of n fat rings along path. R(t): radius."""
    pr = [(0, 0)]
    for i in range(n):
        a, b = i / n, (i + 1) / n; w = b - a
        for x, g in ((.03, groove), (.14, groove * .30), (.34, .0), (.62, .0), (.86, groove * .30)): pr.append((a + w * x, R(a + w * x) * (1 - g)))
        if i < n - 1: pr.append((b - w * .01, R(b) * (1 - groove * 1.5)))
    f = sweep(path, pr + [(1, 0)], ry=ry, xs=xs); f.n = n
    f.k0 = np.unique(np.r_[0, [f.kv[1 + 6 * i + j] for i in range(n) for j in (0, 1, 3, 4)], 1]); f.k1 = np.unique(np.r_[0, [f.kv[1 + 6 * i + j] for i in range(n) for j in (0, 2)], 1]); f.k2 = np.unique(np.r_[0, [f.kv[1 + 6 * i + j] for i in range(n) for j in (2,)], f.kv[-2], 1])
    return f
def ring_feat(f, L, flank=(.0, .5), r=.8):
    """u positions of the breathing holes; f from ringed()."""
    def g(u, v):
        t = f.t_of(v); a = np.minimum(*[np.abs(np.mod(u - x + .5, 1) - .5) for x in flank]) * 2 * np.pi * r; return dict(k=np.mod(t * f.n, 1.0), i=np.floor(t * f.n), flank=a, w=L / f.n)
    return g
def lame(y0, y1, rx_, hz, zc, A=100, lift=.05, tuck=.03, back=.12, points=.8, thick=.05, keel=.02, bow=0.0, flare=.05, front=None):
    """One roof plate over the back, from side to side: s runs from its front (y0) to its back edge (y1), which
    lifts over the next plate (front: (width, height) of the plate before, to tuck snugly under it); its two ends run out into points that sweep back."""
    def P(s, t):
        x = 2 * t - 1; e = smooth(.76, 1.0, np.abs(x)); s_ = .55 + (s - .55) * (1 - points * e); a = np.radians(A) * x
        l = -tuck * (1 - s_) ** 2 + lift * s_ ** 1.8 + keel * np.exp(-(x / .05) ** 2) + .007 * np.sin(9 * x + y0 * 7) + flare * smooth(.78, 1, np.abs(x))
        y = y0 + (y1 - y0) * s_ + back * np.abs(x) ** 3 + bow * (1 - x * x) + .012 * np.sin(15 * x + y0 * 11) * s_ ** 4
        g = smooth(.0, .75, s_); f0, f1 = front or (rx_, hz)
        return np.stack([(mix(f0, rx_, g) + l) * np.sin(a), y, zc + (mix(f1, hz, g) + l) * np.cos(a)], -1)
    def Q(s, t):
        n = plate_normal(P, s, t); p = P(s, t); o = p - V(0, (y0 + y1) / 2, zc); return p, n * np.sign((n * o).sum(-1, keepdims=True))
    f = slab(Q, thick, share=.72, edge=.02, edge_s=.07); W = 2 * np.radians(A) * (rx_ + hz) / 2; D_ = abs(y1 - y0)
    def feat(u, v):
        t = np.where(u <= .72, u / .72, 1 - (u - .72) / .28); return dict(edge=np.maximum(np.minimum((1 - v) * D_, np.minimum(t, 1 - t) * W), 0), s=v, x=2 * t - 1, inner=(u > .72) * 1.0, growth=np.sin(v * 34 + 2 * np.sin(6 * t)) * smooth(.45, .95, v) * .8, dirt=.6 * smooth(.45, .22, v))
    return f, feat
def lame_lods(n0=20, n1=13, n2=7, n3=4, s0=(0, .10, .35, .65, .90, .975, 1)):
    ed = lambda n: np.r_[0, .008, np.linspace(.02, .98, n - 3), .992, 1]
    m = lambda o: np.r_[np.asarray(o) * .72, (1 - .28 * np.asarray(o))[::-1][1:]]         # the lining cut at the same places, so it never pokes through
    u = lambda o, i: np.r_[np.asarray(o) * .72, .72 + .28 * np.linspace(0, 1, i + 1)[1:]]
    return [(u(ed(n0), 7), s0), (m(np.r_[0, np.linspace(.03, .97, n1 - 3), 1]), [0, .30, .7, .95, 1]), (m(np.linspace(0, 1, n2 + 1)), [.05, .5, .96]), (m(np.linspace(0, 1, n3 + 1)), [.10, .93])]
def eye(cr, name, c, r, R, bone, q, sx, ks=1.0):
    cr.add('Eye' + name, blob(c, r, R), [(18, 11), (11, 7), (6, 4), None], scaled(eye_mat(cell=.0075), ks), bone, dens=1.4)
    ep = [np.array(c) + R @ (V(sx * .10 * r[0] / .6, r[1] * 1.16 * np.cos(a), r[2] * 1.16 * np.sin(a))) for a in np.linspace(0, 2 * np.pi, 17)]
    cr.add('Socket' + name, sweep(Path(ep, up=(sx, 0, 0)), [(0, .30 * r[2]), (.25, .42 * r[2]), (.5, .28 * r[2]), (.75, .32 * r[2]), (1, .30 * r[2])]), [(7, 16), (4, 9), None, None], scaled(chitin(tone=BLACKENED, rim=.0, pit=.009, pit_h=.0007), ks), bone)
def feeler(cr, s, sx, p0, p1, p2, q, ks=1.0):
    """A jointed feeler: a thick stalk on Ant.s1 and a beaded whip ending in a club on Ant.s2."""
    p0, p1, p2 = map(lambda p: np.array(p, float), (p0, p1, p2)); D1 = chitin(tone=BLACKENED, rim=0, pit=.008, pit_h=.0004)
    a = sweep(Path([p0, p0 * .5 + p1 * .5 + V(0, 0, .03 * q), p1]), [(0, 0), (0, .022 * q), (.10, .027 * q), (.45, .019 * q), (.50, .014 * q), (.55, .020 * q), (.9, .022 * q), (.98, .015 * q), (1, 0)])
    cr.add('Scape' + s, a, [(8, a.kv), (5, 5), (3, 2), None], scaled(D1, ks), f'Ant.{s}1', dens=.9)
    nb = 7; pr = [(0, 0)]
    for j in range(nb): R0 = .016 * (1 - .5 * j / nb); pr += [(j / nb * .8 + .004, R0 * .6), ((j + .7) / nb * .8, R0), ((j + .95) / nb * .8, R0 * .7)]
    b = sweep(Path([p1, p1 * .5 + p2 * .5 + V(0, 0, .04 * q), p2]), [(x, y * q) for x, y in pr] + [(.84, .022 * q), (.93, .026 * q), (.985, .014 * q), (1, 0)])
    cr.add('Whip' + s, b, [(6, b.kv), (4, b.kv[::3]), (3, [0, .05, .9, 1]), None], scaled(D1, ks), f'Ant.{s}2', dens=.9)
def jaw(cr, name, a, b, r, bone, sx, bend=.26, teeth=1.0, ks=1.0, flat=.62):
    f = spike(a, b, r, bend=(sx * bend, 0, -.02), flat=flat, sink=r * .7, tip_r=r * .08, xs=lambda x, t: 1 + .34 * teeth * np.exp(-((np.cos(x) * sx * -1 - 1) / .25) ** 2) * np.maximum(0, np.sin(t * 3.4 * 2 * np.pi)) * smooth(.15, .3, t) * smooth(.95, .8, t))
    cr.add(name, f, [(11, skn(f, np.linspace(.05, .96, 14))), (7, skn(f, [.15, .3, .45, .62, .8])), (4, skn(f, [.5])), None], scaled(horn_mat('#3c1a0d', '#8f5220', '#140a07', rings=8, tip_at=.6), ks), bone, feat=lambda u, v: dict(t=v), dens=1.1)
def horns(cr, name, L, bone, r=9, ks=1.0, lods=(8, 4), far=((4, (.4,)), None), dens=1.0, mat=None):
    """Separate horns that share a patch of texture. L: [spike(...), ...] or [(spike, bone), ...]."""
    L = [x if isinstance(x, tuple) else (x, bone) for x in L]; f = L[0][0]; k = lambda n: skn(f, np.linspace(.04, .97, n))
    cr.add(name, f, [(r, k(lods[0])), (max(4, r - 3), k(lods[1]))] + [None if e is None else (e[0], skn(f, e[1])) for e in far], mat or scaled(horn_mat(rings=12, base_at=.40), ks), bone, inst=L, feat=lambda u, v: dict(t=v), dens=dens)
def main(cr, die=None):
    import argparse
    a = argparse.ArgumentParser(); a.add_argument('out'); a.add_argument('--size', type=int, default=2048); a.add_argument('--ss', type=int, default=1); a.add_argument('--rays', type=int, default=48); a.add_argument('--no-tex', action='store_true'); a.add_argument('-v', action='store_true'); a.add_argument('--holes', action='store_true')
    a = a.parse_args()
    if die: lie_down(cr, **die)
    cr.build(a.out, a.size, a.ss, a.rays, not a.no_tex)
    if a.v:
        for l in range(4):
            o = {}
            for x in cr.mesh(l): o[x['name']] = o.get(x['name'], 0) + len(x['F'])
            print(l, dict(sorted(o.items(), key=lambda t: -t[1])[:24]))
    if a.holes:
        for l in range(4): print('inside showing', l, cr.back_faces(l))
