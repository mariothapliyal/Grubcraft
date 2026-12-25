"""Clothes, hair and skin for the hamlet people: everything is made in pose F on a Person and handed over in pose B."""
import numpy as np
from scipy.spatial import cKDTree
from kit import *
from mats import *
import kit
from body import *

V3 = lambda *a: np.array(a, float); LIME = '#8fae38'


def curvature(X, F):
    A = adjacency(len(X), F); d = np.maximum(np.asarray(A.sum(1)), 1); N = vnormals(X, F); L = A @ X / d - X; e = np.sqrt((L ** 2).sum(1)).mean() + 1e-9
    c = -(L * N).sum(1); c = smooth(c[:, None], A, 3)[:, 0]; big = smooth(X, A, 40) - X; h = -(big * N).sum(1); return c / (np.abs(c).mean() * 3 + 1e-9), h, N, A


def edge_dist(X, F):
    b = np.unique(border(F)); return cKDTree(X[b]).query(X)[0] if len(b) else np.full(len(X), .5)


def garment(p, X, Q, W, mat, thick=.005, band=.03, lining=True, name='', flow=None, share=1., dens=1., keep=3, crease=180, seed=0, smoothing=1, lowsides=True):
    """a closed Part from an open cloth surface in F: outside, a rolled edge and an inside reaching `band` in"""
    A = adjacency(len(X), Q); X = smooth(X, A, smoothing, .4); B = p.bind(X, W); real = hasattr(p, 'Vall'); T_ = np.concatenate([Q[:, :3], Q[:, [0, 2, 3]]]) if Q.shape[1] == 4 else Q
    c, h, N, _ = curvature(B, Q); d = edge_dist(X, Q); at = np.stack([d, c, h], 1); fl = nz(np.tile([0, -1., 0], (len(B), 1)) - N * (-N[:, 1:2])) if flow is None else flow
    q = (d < band) if not lining else np.ones(len(B), bool); inn = B - N * thick; t2 = T_[q[T_].all(1)][:, ::-1]; n = len(B); e = border(Q)
    F = np.concatenate([T_, t2 + n, np.stack([e[:, 1], e[:, 0], e[:, 0] + n], 1), np.stack([e[:, 1], e[:, 0] + n, e[:, 1] + n], 1)]); V = np.concatenate([B, inn]); W2 = np.concatenate([W, W]); fl2 = np.concatenate([fl, fl]); at2 = np.concatenate([at, at * [1, 0, 0] + [0, 0, -.02]])
    u, i = np.unique(F, return_inverse=True); F = i.reshape(-1, 3); hv = np.concatenate([B, inn]); hn = np.concatenate([N, -N])
    r = Part(V[u], F, mat, W=W2[u], flow=fl2[u], attr=at2[u], hi=(hv, hn, at2), name=name, share=share, dens=dens, keep=keep, crease=crease, seed=seed)
    if real: r.U = np.concatenate([X, X - vnormals(X, Q) * thick])[u]; r.put = p.bind
    return r


def weights_fn(rig, p=None):
    """glTF joints and weights: a part's own, or rigid to its bone"""
    ix = np.array([rig.i[b] for b in BONES])
    def fn(P, PI, parts, N):
        w = np.zeros((len(P), 12))
        for k in np.unique(PI):
            q = PI == k; a = parts[k]
            if a.W is None: w[q, BI[a.bone]] = 1; continue
            if hasattr(a, 'seen'):
                if not hasattr(a, 'st'): a.st = cKDTree(np.concatenate([v for v, _ in a.seen])); a.sw = np.concatenate([x for _, x in a.seen])
                w[q] = a.sw[a.st.query(P[q])[1]]; continue
            if not hasattr(a, 'wt'): a.wt = cKDTree(np.concatenate([a.V, .04 * vnormals(a.V, a.F)], 1))      # with the way a face looks: a sleeve hangs against the ribs in this pose
            d, i = a.wt.query(np.concatenate([P[q], .04 * N[q]], 1), k=min(4, len(a.V))); z = 1 / (d + 1e-4); z /= z.sum(1, keepdims=True); w[q] = (a.W[i] * z[..., None]).sum(1)
        J = np.argsort(-w, 1)[:, :4]; ww = np.take_along_axis(w, J, 1); ww[ww < .02] = 0; ww /= ww.sum(1, keepdims=True); return np.where(ww > 0, ix[J], 0).astype(np.uint8), ww.astype(np.float32)
    if p is None: return fn
    back = {v: i for i, v in enumerate(ix)}
    def unfold(P, N, PI, parts):
        J, ww = fn(P, PI, parts, N); M = np.zeros((len(P), 3, 3)); T_ = np.zeros((len(P), 3))
        for c in range(4):
            b = np.array([back.get(int(j), 0) for j in J[:, c]]); R = np.stack([p.R[n] for n in BONES])[b]; o = np.stack([p.o[n] for n in BONES])[b]; h = np.stack([p.H[n] for n in BONES])[b]; k = ww[:, c]; M += k[:, None, None] * R; T_ += k[:, None] * (h - np.einsum('nij,nj->ni', R, o))
        I = np.linalg.inv(M); return np.einsum('nij,nj->ni', I, P - T_), nz(np.einsum('nji,nj->ni', M, N))
    fn.open = unfold; return fn


def rigid(b): w = np.zeros(12); w[BI[b]] = 1; return w


# ------------------------------------------------------------------ materials
def fab(base, trim=None, dirt=.35, thread=1500, wear=.5, hem=.012, patch=(), stripe=None, rough=.92, fuzz=0., check=None, two=None):
    """homespun: attr = (metres from the edge, sharp curvature, height above the smoothed form)"""
    def f(c):
        P = c.P.astype(float); a = c.attr; n = noise(P, 9, 5, 3); n2 = noise(P, 2.6, 4, 21); fi = noise(P, 90, 3, 8); ang = np.arctan2(P[:, 0], P[:, 2] + 1e-6)
        s = strands(P, c.flow.astype(float), 520, .012, 6, 5); s2 = strands(P, nz(np.cross(c.flow, c.N) + 1e-9), 520, .012, 6, 15); w = np.maximum(s, s2); b = hx(base)[None]
        if two is not None: b = mix(np.tile(b, (len(P), 1)), hx(two[0]), two[1](P))
        if stripe: b = mix(np.tile(b, (len(P), 1)), hx(stripe[0]), ss(.55, .8, np.sin(ang * stripe[1] + n * .8)) * stripe[2])
        col = b * (.70 + .26 * w + .24 * (n - .5) + .22 * (n2 - .5) + .12 * fi)[:, None]
        cav = np.clip(-a[:, 2] / .006, 0, 1); rid = np.clip(a[:, 2] / .006, 0, 1); col = col * (1 - .20 * cav)[:, None]; col = mix(col, col * 1.12 + .03, rid * wear * (.5 + n))
        h = w * .00025 + fi * .0003; e = a[:, 0]
        if hem: st = ss(.0016, .0008, np.abs(e - hem)); col = col * (1 - .4 * st)[:, None]; h = h - st * .0006; col = mix(col, col * 1.15 + .03, ss(.003, .0, e) * .6)
        if trim:
            k = np.minimum(1, ss(.0040, .0032, np.abs(e - hem * 1.6))); z = (np.sin((ang * .16 + P[:, 1] * .3) * 620) > -.25) * k; col = mix(col, hx(trim) * (.75 + .5 * w[:, None]), z); h = h + z * .0011
        for (x, y, z, r, cl) in patch:
            q = np.maximum(np.abs(P[:, 0] - x), np.abs(P[:, 1] - y) * .9) + (n - .5) * .006; on = (np.sign(P[:, 2]) == np.sign(z)) * 1.; pt = ss(r, r * .95, q) * on; col = mix(col, hx(cl) * (.62 + .3 * w + .3 * (n - .4))[:, None], pt); st = ss(.0032, .0018, np.abs(q - r)) * on * (np.sin((P[:, 0] + P[:, 1]) * 620) > -.1); col = mix(col, hx(LIME), st); h = h + pt * .0012 + st * .001
        mud = ss(.17, .0, P[:, 1] + (n - .5) * .14); col = mix(col, hx('#4a3a28') * (.8 + .4 * fi[:, None]), mud * dirt * 1.6)
        return dict(c=col * (.62 + .38 * ss(.08, .7, c.ao))[:, None], h=h, r=rough + 0 * n)
    return f


def hide(base='#6a4a30', wear=.7, shine=.62, hem=.007, burn=0.):
    """leather that has been worked in"""
    def f(c):
        col, d, r = boxmap(c, 'Leather030', .16); P = c.P.astype(float); a = c.attr; n = noise(P, 8, 5, 3); fi = noise(P, 60, 3, 9); col = tint(col, 'Leather030', hx(base), 1.2) * (.72 + .5 * n)[:, None]
        rid = np.clip(a[:, 2] / .004, 0, 1) + ss(.004, 0, a[:, 0]); cav = np.clip(-a[:, 2] / .004, 0, 1); col = mix(col, col * 1.5 + .05, np.clip(rid, 0, 1) * wear * (.4 + fi)); col = col * (1 - .4 * cav)[:, None]; sc = ss(.72, .8, noise(P * [1, 3, 1], 34, 3, 60)); col = mix(col, col * 1.45 + .04, sc * .6)
        if burn: q = ss(.62, .75, noise(P, 26, 4, 77)); col = mix(col, hx('#1d1510'), q * burn)
        st = ss(.0014, .0006, np.abs(a[:, 0] - hem)) * (np.sin((P[:, 0] + P[:, 1] + P[:, 2]) * 900) > 0) if hem else 0 * n; col = mix(col, hx('#c9b07a') * .8, st)
        return dict(c=grime(c, col, .1, .3) * (.6 + .4 * ss(.1, .7, c.ao))[:, None], h=(d - .5) * .0009 + st * .0005 - sc * .0003, r=shine + .2 * (1 - np.clip(rid, 0, 1)) + 0 * n)
    return f


def strap(base='#5a3d27'):
    def f(c):
        col, d, r = boxmap(c, 'Leather030', .12); P = c.P.astype(float); n = noise(P, 14, 4, 3); return dict(c=tint(col, 'Leather030', hx(base), 1.) * (.72 + .5 * n)[:, None] * (.6 + .4 * ss(.1, .7, c.ao))[:, None], h=(d - .5) * .0008, r=.6 + .2 * n)
    return f


def brass(c): P = c.P.astype(float); n = noise(P, 60, 4, 4); return dict(c=mix(hx('#b98a3a'), hx('#5b4420'), ss(.45, .75, n) * .7 + (1 - ss(.2, .7, c.ao)) * .6) * (.85 + .3 * n)[:, None], h=n * .0004, r=.34 + .3 * n, m=.9 + 0 * n)
def steel(c): P = c.P.astype(float); n = noise(P, 40, 5, 4); return dict(c=mix(hx('#6e6c69'), hx('#33302e'), ss(.4, .7, n) * .8) * (.8 + .4 * n)[:, None], h=n * .0008, r=.42 + .3 * n, m=.9 + 0 * n)


def staffwood(base='#6d4a2c', dark='#2e1c10'):
    def f(c):
        P = c.P.astype(float); s = strands(P, c.flow.astype(float), 300, .06, 12, 3); n = noise(P, 12, 4, 5); return dict(c=mix(hx(dark), hx(base), .35 + .6 * s + .5 * (n - .5)) * (.7 + .3 * ss(.1, .7, c.ao))[:, None], h=s * .0008 + n * .001, r=.55 + .2 * n)
    return f


def wicker(c):
    u, v = c.attr[:, 1] * 2 * np.pi, c.attr[:, 0]; P = c.P.astype(float); n = noise(P, 30, 4, 3); row = v * 26; a = np.sin(u * 15 + np.pi * np.floor(row)); b = np.abs(np.sin(row * np.pi)); hgt = b * (.55 + .45 * a); col = mix(hx('#4a3018'), hx('#b98d52'), hgt * .9 + .25 * (n - .5)); return dict(c=col * (.55 + .45 * ss(.1, .7, c.ao))[:, None], h=hgt * .0022, r=.8 + 0 * n)


def meridians(o, ax, k=.06):
    """hair combed away from (or to) a point: lines run along the great circles through the axis ax at o"""
    O = ortho(nz(V3(*ax)))
    def f(P): d = P - V3(*o); y = d @ O[0]; a = np.stack([d @ O[1], d @ O[2]], 1); r = np.hypot(*a.T)[:, None] + 1e-6; t = np.arctan2(r[:, 0], y); wob = (noise(P, 22, 2, 5) - .5) * .10; a = a / r; a = np.stack([a[:, 0] * np.cos(wob) - a[:, 1] * np.sin(wob), a[:, 1] * np.cos(wob) + a[:, 0] * np.sin(wob)], 1); return np.concatenate([a * .075, (t * .075 * k)[:, None]], 1)
    return f
def falls(P): return np.stack([P[:, 0] * (1 + 2.2 * np.clip(.9 - P[:, 1], 0, .2)) + .004 * np.sin(P[:, 1] * 70 + P[:, 0] * 40), P[:, 1] * .05, P[:, 2]], 1)


def hairm(col, light=None, fine=900, co=None, dark=.42):
    def f(c):
        P = c.P.astype(float); D = c.flow.astype(float)
        if co is None: s = strands(P, D, fine, .03, 14, 3); s2 = strands(P, D, fine * .28, .06, 12, 5); s3 = strands(P, D, fine * .09, .1, 10, 7)
        else: q = co(P); s, s2, s3 = (np.clip((noise(q, fine * a, 2, k) - .5) * 1.9 + .5, 0, 1) for a, k in ((1, 3), (.35, 5), (.12, 7)))
        b = mix(hx(col) * dark, hx(light or col) * 1.12, .5 * s + .45 * s2 + .25 * (s3 - .3)); return dict(c=b * (.55 + .45 * ss(.1, .7, c.ao))[:, None], h=s * .0005 + s2 * .0016 + s3 * .003, r=.55 + .2 * (1 - s))
    return f


# ------------------------------------------------------------------ the person's own skin
def skin_parts(p, collar=.835, sleeve={'L': .5, 'R': .5}, tone='#f0d2ae', keepneck=True, blush=.0, lips=None, low=.075, wide=.085):
    """head and neck, forearms and hands; sleeve = how far down the forearm (0 elbow, 1 wrist) skin starts, or None for bare from the shoulder"""
    Q = np.array([f for f, g in zip(p.F, p.grp) if g == 'body' and len(f) == 4]); FT = np.array([t for t, g in zip(p.FT, p.grp) if g == 'body' and len(t) == 4]); V, W = p.Vall, p.W; B = p.bind(V, W); img = p.skin_img; h, w = img.shape[:2]; out = []
    g = np.linspace(.04, .96, 6); PP, CC = [], []; a, t = B[Q], p.VT[FT]
    for u in g:
        for v in g: q = np.array([(1 - u) * (1 - v), u * (1 - v), u * v, (1 - u) * v]); PP.append(np.einsum('i,nij->nj', q, a)); uv = np.einsum('i,nij->nj', q, t); CC.append(img[np.clip(((1 - uv[:, 1]) * h).astype(int), 0, h - 1), np.clip((uv[:, 0] * w).astype(int), 0, w - 1)])
    PP, CC = np.concatenate(PP), np.concatenate(CC); eyes = [p.bind(p.eye[s][0][None], p.nearW(p.eye[s][0][None]))[0] for s in 'LR']; er = p.eye['L'][1]
    ck = C_ = CC[(PP[:, 1] > eyes[0][1] - .035) & (PP[:, 1] < eyes[0][1] - .02) & (PP[:, 2] > .05)].mean(0); plain = (ck / ck.mean())[None]
    def brow(X, col):
        cb, th, lift = p.sp['brow']; hf = p.sp.get('hf', 1.)
        for e, x in zip(eyes, (1, -1)):
            u = (X[:, 0] * x / hf - .0065) / .030; yc = e[1] + er * (lift + .25 * np.sin(np.clip(u, 0, 1) * 2.4) - .35 * np.clip(u, 0, 1) ** 2); w_ = .0030 * th * ss(-.05, .15, u) * (1 - .75 * ss(.45, 1.05, u)); h_ = noise(np.stack([X[:, 0] * x * .8 - X[:, 1] * .9, X[:, 1] * .15 + X[:, 0] * x * .1, 0 * u], 1), 1500, 3, 9); a_ = ss(1.25, .55, np.abs(X[:, 1] - yc) / np.maximum(w_, 1e-5) + (h_ - .5) * .9) * (X[:, 2] > .03) * (u > -.1) * ss(1.06, .92, u); col = mix(col, hx(cb) * (.7 + .6 * h_)[:, None], a_ * .85)
        return col
    def mat(head):
        q = PP[:, 1] > .78 if head else PP[:, 1] < .80; T_ = cKDTree(PP[q]); C = CC[q]
        def f(c):
            d, i = T_.query(c.P, k=4, workers=-1); z = 1 / (d + 3e-4); col = (C[i] * z[..., None]).sum(1) / z.sum(1)[:, None]; X = c.P.astype(float); n = noise(X, 45, 4, 3); po = cells(X, 1500, 5)[:, 0]; col = mix(col, col * hx(tone) * 1.12, .5); cv = np.clip(-c.attr[:, 2] / .0015, 0, 1)
            if head:
                for e in eyes: r = np.linalg.norm((X - e) * [1, 1.25, .6], axis=1); z_ = ss(er * 2.6, er * 1.5, r); g_ = .55 * col.mean(1, keepdims=True) + .45 * ck.mean(); col = mix(col, (.30 * col + .70 * g_ * plain) , z_ * .85); col = mix(col, hx('#3a261c'), ss(er * 1.10, er * 1.02, np.linalg.norm(X - e, axis=1)) * .45)
                col = brow(X, col)
            else: col = mix(col, hx('#7a5638'), ss(.5, .75, n) * .18)
            return dict(c=col * (.90 + .16 * (n - .5) + .06 * po)[:, None] * (1 - .30 * cv)[:, None] * (.62 + .38 * ss(.05, .6, c.ao))[:, None], h=po * .00012 + n * .0002, r=.50 + .14 * n)
        return f
    def cut(m, name, share, dens, keep, collar_cut=None):
        q = Q[m[Q].all(1)]; v, q, wt = compact(V, q, W); v2, q2, w2 = subdivide(v, q, wt, 1); b = p.bind(v2, w2); c, hh, N, _ = curvature(b, q2); hi = (b, N, np.stack([edge_dist(v2, q2), c, hh], 1)); b1 = p.bind(v, wt); fl = np.tile([0, -1., 0], (len(b1), 1)); return Part(b1, tris(q), mat(name == 'head'), W=wt, flow=fl, attr=np.zeros((len(b1), 3)), hi=hi, name=name, share=share, dens=dens, keep=keep)
    hd = W[:, BI['Head']] + W[:, BI['Neck']]; out.append(cut((V[:, 1] > collar - low) & (np.abs(V[:, 0]) < wide) & (hd + W[:, BI['Spine']] > (.85 if wide < .09 else .5)), 'head', 2.6, 1.9, 3))
    for s, x in (('L', 1), ('R', -1)):
        S2, E2, W2, du, dl = p.M[s]
        if sleeve[s] is None: m = (W[:, BI[f'Arm.{s}.U']] + W[:, BI[f'Arm.{s}.L']] > .5) & ((V - S2) @ du > .02)
        else: m = (W[:, BI[f'Arm.{s}.L']] > .2) & ((V - E2) @ dl > (sleeve[s] * p.J['fore'] - .012))
        out.append(cut(m, 'hand', 1.25, 1.25, 3))
    for s in 'LR':
        e, r = p.eye[s]; e = p.bind(e[None], p.nearW(e[None]))[0]
        def em(c, e=e, r=r):
            d = nz(c.P - e); a = np.degrees(np.arccos(np.clip(d @ nz(V3(0, -.03, 1)), -1, 1))); n = noise(c.P.astype(float), 900, 2, 3); ir = hx(p.sp.get('iris', '#6b5233')); col = mix(hx('#e9e2d6'), ir * (.65 + .8 * n[:, None]) * (1.2 - .5 * ss(5, 24, a))[:, None], ss(26, 24, a)); col = mix(col, hx('#050404'), ss(10.5, 9, a)); col = mix(col, ir * .25, ss(21, 24, a) * ss(28, 25, a) * .8); up = ss(.35, .75, d[:, 1]); return dict(c=col * (1.15 - .30 * up)[:, None], h=0, r=.08, ao=1.)
        out.append(ball(e, r * .985, em, res=3, bone='Head', keep=1, dens=3., share=.5))
    p.eyes = eyes; return out


def front(p, x, y, group='body'):
    """depth of the face at x, y in B"""
    if not hasattr(p, 'fb'): p.fb = p.bind(p.Vall, p.W)[p.sel('body')]; p.fb = p.fb[p.fb[:, 1] > .8]
    q = p.fb[np.hypot(p.fb[:, 0] - x, p.fb[:, 1] - y) < .006]; q = q[q[:, 2] > 0] if len(q) else q; return float(np.max(q[:, 2])) if len(q) else front_near(p, x, y)
def front_near(p, x, y): q = p.fb[p.fb[:, 2] > .03]; return float(q[np.argmin(np.hypot(q[:, 0] - x, q[:, 1] - y))][2])


def brows(p, col, thick=1., lift=1.55, light=None):
    out = []
    for e, x in zip(p.eyes, (1, -1)):
        r = p.eye['L'][1]; hf = p.sp.get('hf', 1.); q = [(.0075, e[1] + r * (lift - .1)), (.0145, e[1] + r * (lift + .15)), (.023, e[1] + r * (lift + .25)), (.0325, e[1] + r * (lift - .25))]
        out.append(tube([V3(x * a * hf, b, front(p, x * a * hf, b) + .0002) for a, b in q], np.array([.0026, .0034, .0030, .001]) * thick, hairm(col, light, 1400), sides=6, n=9, squash=.55, side=(0, 1, 0), bone='Head', keep=1, dens=1.6, share=.4, prism=False))
        out[-1].flow[:] = nz(V3(x, .35, 0))
    return out


def shell(p, th, ph, off, c=None, smoothk=2, wide=14):
    """a skin over the head in directions (azimuth from the front, angle from the crown): grid of points in B"""
    if not hasattr(p, 'fb'): front(p, 0, .9)
    c = V3(0, np.mean([e[1] for e in p.eyes]) + .018, .012 + .0) if c is None else c; v = p.fb - c; v = v[(p.fb[:, 1] > .868) & (np.hypot(p.fb[:, 0], p.fb[:, 2]) < .098 * p.sp.get('hf', 1.)) & ((p.fb[:, 1] > .895) | (np.hypot(p.fb[:, 0], p.fb[:, 2] + .01) < .056))]; r = np.linalg.norm(v, axis=1); d = v / r[:, None]; t = cKDTree(d); D = np.stack([np.sin(ph) * np.sin(th), np.cos(ph), np.sin(ph) * np.cos(th)], -1); sh = D.shape[:2]; q = t.query_ball_point(D.reshape(-1, 3), 2 * np.sin(np.radians(wide / 2))); nr = t.query(D.reshape(-1, 3))[1]
    R = np.array([np.percentile(r[i], 88) if len(i) else r[n] for i, n in zip(q, nr)]).reshape(sh)
    for _ in range(smoothk):
        R = (np.roll(R, 1, 1) + np.roll(R, -1, 1) + 2 * R) / 4; R[1:-1] = (R[:-2] + R[2:] + 2 * R[1:-1]) / 4
    return c + D * (R + off)[..., None]


def cap(p, edge, off, mat, n=16, m=48, thick=.006, swell=None, flow=None, bump=None, tuck=False, **kw):
    """cloth or hair over the head down to edge(azimuth) degrees from the crown"""
    th = np.linspace(-np.pi, np.pi, m + 1)[:-1]; e = np.radians(np.array([edge(np.degrees(t)) for t in th])); u = np.linspace(.02, 1, n)[:, None]; ph = u * e[None]; T2 = np.tile(th, (n, 1)); o = np.full((n, m), off) if swell is None else off + swell(np.degrees(T2), np.degrees(ph), u)
    G = shell(p, T2, ph, o)
    if bump is not None: G += bump(G)
    if tuck: k = (ss(.70, 1, u) * ss(140, 105, np.abs(np.degrees(T2))))[..., None]; G = G * (1 - k) + shell(p, T2, ph, 0 * o + .0012, smoothk=1, wide=5) * k      # hair grows out of the brow and temples
    i, j = np.meshgrid(np.arange(n - 1), np.arange(m), indexing='ij'); j2 = (j + 1) % m; Q = np.stack([i * m + j, (i + 1) * m + j, (i + 1) * m + j2, i * m + j2], -1).reshape(-1, 4); V = G.reshape(-1, 3); t = len(V); V = np.concatenate([V, G[0].mean(0)[None]]); V, Q2 = V, Q
    F = np.concatenate([tris(Q), np.array([[t, k, (k + 1) % m] for k in range(m)])]); W = np.tile(rigid('Head'), (len(V), 1)); W[:, BI['Neck']] = .5 * ss(.89, .85, V[:, 1]); W[:, BI['Head']] = 1 - W[:, BI['Neck']]
    if vnormals(V, F)[:t].reshape(-1, 3)[len(V) // 2] @ (V[len(V) // 2] - V3(0, .95, .01)) < 0: F = F[:, ::-1]
    fl = nz(np.gradient(G, axis=0).reshape(-1, 3)); fl = np.concatenate([fl, fl[:1]]) if flow is None else flow(V); return hard(p, V, F, W, mat, thick, flow=fl, **kw)


def hard(p, V, F, W, mat, thick, band=.02, flow=None, **kw):
    """garment() for a surface already in B"""
    class I: bind = staticmethod(lambda X, W: X)
    return garment(I, V, F, W, mat, thick, band=band, lining=False, flow=flow, smoothing=0, **kw)


def sculpt(B_, h, mat, tris_=60000, low=None, amp=0., nf=30, flow=None, W=None, bone=None, **kw):
    """a smooth solid with its fine shape kept for the normal map"""
    v, f = B_.mesh(h, tris_, amp, nf); c, hh, N, _ = curvature(v, f); at = np.stack([np.full(len(v), .5), c, hh], 1); fl = np.tile([0, -1., 0], (len(v), 1)) if flow is None else flow(v); return Part(v, f, mat, bone=bone, W=None if W is None else W(v), flow=fl, attr=at, hi=(v, N, at), **kw)


def ringpts(X, y, m=48, off=0.004, tilt=None, bw=.014):
    """points round a garment (F, near the axis) at height y (may be a function of azimuth); sleeves held out to the side are not the body"""
    X = X[np.hypot(X[:, 0], X[:, 2]) < .205]
    th = np.linspace(-np.pi, np.pi, m + 1)[:-1]; out = []
    for t in th:
        yy = y(t) if callable(y) else y; q = X[np.abs(X[:, 1] - yy) < bw]; a = np.arctan2(q[:, 0], q[:, 2]); d = np.abs(np.angle(np.exp(1j * (a - t)))); z = q[d < .14]; r = np.percentile(np.hypot(z[:, 0], z[:, 2]), 85) if len(z) else np.hypot(*q[np.argmin(d)][[0, 2]]); out.append(r)
    r = np.minimum(np.array(out), .195); r = (np.roll(r, 1) + np.roll(r, -1) + 2 * r) / 4 + off; return np.stack([r * np.sin(th), [y(t) if callable(y) else y for t in th], r * np.cos(th)], 1)


def band(p, pts, w, thick, mat, W=None, bone=None, name='', keep=3, share=1., sag=0., dens=1., lump=0.):
    """a flat strap closed round the body through pts (F), w tall"""
    m = len(pts); c = pts.mean(0); o = nz((pts - c) * [1, 0, 1]); prof = [(-.5, 0), (-.42, 1), (0, 1.18), (.42, 1), (.5, 0), (.4, -.5), (-.4, -.5)]; R = np.array([pts + V3(0, a * w, 0) + o * b * thick for a, b in prof]); R = np.transpose(R, (1, 0, 2)); rg = np.random.default_rng(3)
    if lump: R += o[:, None] * (np.convolve(rg.normal(size=m + 8), np.ones(5) / 5, 'same')[4:-4, None, None] * lump)
    q = loft(R, mat, closed=True, name=name, keep=keep, share=share, dens=dens); w_ = p.nearW(q.V) if W is None else W(q.V); q.V = p.bind(q.V, w_); q.W = w_; q.attr = np.tile([.5, 0, 0], (len(q.V), 1)); q.crease = 60; q.prism = None; return q


def ribbon(P, N, w, th, mat, **kw):
    """a strap that lies flat: P its middle line, N the way its face looks"""
    T_ = nz(np.gradient(P, axis=0)); S_ = nz(np.cross(T_, N)); N = nz(np.cross(S_, T_)); R = np.stack([P + S_ * (a * w) + N * (b * th) for a, b in ((-.5, -.4), (-.5, .4), (-.38, .8), (.38, .8), (.5, .4), (.5, -.4))], 1); q = loft(R, mat, crease=50, **kw); q.prism = None; q.floor = 6 * len(P) if len(P) < 30 else 200; return q


def skirtW(top=.56, full=.36, slack=.88, knee=.30, low=.45):
    """a skirt follows both thighs, more towards the hem, and the shins a little"""
    def f(X):
        W = np.zeros((len(X), 12)); t = ss(top, full, X[:, 1]) * slack; s = ss(-.055, .055, X[:, 0]); k = ss(knee, .08, X[:, 1]) * low; W[:, BI['Root']] = 1 - t
        for a, n in ((s, 'L'), (1 - s, 'R')): W[:, BI[f'Leg.{n}.U']] = t * a * (1 - k); W[:, BI[f'Leg.{n}.L']] = t * a * k
        return W
    return f


def radial(v, c, th, pc=90, wd=.25, off=0.):
    """outline of points v about c, level, by azimuth"""
    a = np.arctan2(v[:, 0] - c[0], v[:, 2] - c[2]); h = np.hypot(v[:, 0] - c[0], v[:, 2] - c[2]); R = np.array([np.percentile(h[q], pc) if (q := np.abs(np.angle(np.exp(1j * (a - t)))) < wd).any() else np.nan for t in th]); R = np.where(np.isnan(R), np.nanmedian(R), R); R = (np.roll(R, 1) + np.roll(R, -1) + 2 * R) / 4 + off; return np.stack([c[0] + R * np.sin(th), np.full(len(th), c[1]), c[2] + R * np.cos(th)], 1)


def boots(p, mat, sole='darkwood', top=.17, puff=.006, cuff=True, laces=True):
    """turned shoes and boots over the real foot"""
    out = []
    for s, x in (('L', 1), ('R', -1)):
        V, Q, W = p.region('helper-tights', lambda V, W: (W[:, BI[f'Leg.{s}.L']] > .5) & (V[:, 1] < top + .02) & (V[:, 0] * x > 0), 1); A = adjacency(len(V), Q); toe = ss(.055, .02, V[:, 1]); V = smooth(V, A, 6, .5); N = vnormals(V, Q); V = V + N * (puff + .004 * toe[:, None]); V[:, 1] = np.maximum(V[:, 1], .010 + .0 * V[:, 1]); V = V + N * (.0022 * np.sin(V[:, 1] * 260 + noise(V, 20, 2, 3) * 6) * ss(.04, .09, V[:, 1]))[:, None]; W = np.tile(rigid(f'Leg.{s}.L'), (len(V), 1))
        out.append(garment(p, V, Q, W, mat, .004, lining=False, smoothing=1, name='boot', keep=3, share=.8))
        f = V[V[:, 1] < .03]; c = f.mean(0); th = np.linspace(0, 2 * np.pi, 23)[:-1]; o = []
        c = (f.min(0) + f.max(0)) / 2; o = radial(f, c, th, 96, .22); k = .5 * o + .25 * (np.roll(o, 1, 0) + np.roll(o, -1, 0)); cc = k.mean(0); z = cc + (k - cc) * .99; out.append(loft(np.array([z * [1, 0, 1], z * [1, 0, 1] + V3(0, .011, 0)]), sole, crease=40, bone=f'Leg.{s}.L', keep=1, share=.6))
        if cuff: q = V[np.abs(V[:, 1] - top) < .012]; cx = q.mean(0); cx = (q.min(0) + q.max(0)) / 2; out.append(tube(radial(q, cx, th, 90, .3, .002) + np.stack([0 * th, .004 * np.sin(3 * th), 0 * th], 1), .0065, mat, sides=7, closed=True, lump=.15, seed=2, bone=f'Leg.{s}.L', keep=2, share=.6))
        if laces:
            for y in (.075, .10, .125): q = V[np.abs(V[:, 1] - y) < .012]; cx = q.mean(0); cx = (q.min(0) + q.max(0)) / 2; out.append(tube(radial(q, cx, th, 88, .3, .0012) + np.stack([0 * th, .003 * np.sin(th * 2 + y * 90), 0 * th], 1), .0028, strap('#3a281a'), sides=5, closed=True, bone=f'Leg.{s}.L', keep=0, share=.4))
    return out


def nape(p, edge, off):
    """where a scarf's lower edge crosses the back of the head, in B"""
    return shell(p, np.array([[np.pi]]), np.radians([[edge]]), np.array([[off]]), smoothk=0)[0, 0]
