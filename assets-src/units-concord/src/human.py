"""People on the Concord rig: a MakeHuman (CC0) body fitted to the game's joints, hands closed round what they hold,
and clothes made from the body itself (pushed out and smoothed) or hung on it with the cloth solver.
mh/body.py and mh/mhbody.py are copies of the shared fit in assets-src/units-hd."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'mh'))
import numpy as np, scipy.sparse as sp
from scipy.spatial import cKDTree
import body as MB
from mhbody import Rest, MH
from geo import *
import cloth, skeleton as S
from build import modded, decimate, solid
MHP = os.environ.get('MH_PACK', '/tmp/mhp')
FING = ('Thumb', 'Index', 'Middle', 'Ring', 'Pinky')


class Man:
    def __init__(self, U, skin, age=.6, muscle=.55, weight=.5, mods=None, asian=0.0, gender=1.0):
        self.U, r = U, U.rig; U.skin = f'{MHP}/skins/{skin}'
        ok = {k: v for k, v in (mods or {}).items() if os.path.exists(f'{MH}/targets/{k}.target')}; [print('no target', k) for k in (mods or {}) if k not in ok]
        self.rest = Rest(gender=gender, age=age, muscle=muscle, weight=weight, asian=asian, mods=ok); self.V, self.W62, self.info = MB.fit(self.rest); SK = MB.SK
        self.W = np.zeros((len(self.V), len(r.names)))
        for n, k in SK.i.items():
            m = n if n in r.i else ('Wrist.' + n[-1] if n.startswith(FING) else None)
            if m: self.W[:, r.i[m]] += self.W62[:, k]
        self.W /= np.maximum(self.W.sum(1, keepdims=True), 1e-9)
        self.F = [tuple(f) for f in self.rest.F]; self.FT = self.rest.FT; self.uv = self.rest.VT
        g = lambda *k: self.W[:, [r.i[x] for x in r.names if x.startswith(k)]].sum(1)
        self.arm, self.leg, self.headw = g('UpperArm', 'LowerArm', 'Wrist'), g('UpperLeg', 'LowerLeg', 'Foot'), g('Head', 'Neck')
        Ft = np.array([(f[0], f[i], f[i + 1]) for f in self.F for i in range(1, len(f) - 1)]); fn = np.cross(self.V[Ft[:, 1]] - self.V[Ft[:, 0]], self.V[Ft[:, 2]] - self.V[Ft[:, 0]]); N = np.zeros_like(self.V); [np.add.at(N, Ft[:, k], fn) for k in range(3)]; self.N = nz(N); self.tri = Ft
        e = np.concatenate([Ft[:, [0, 1]], Ft[:, [1, 2]], Ft[:, [2, 0]]]); e = np.concatenate([e, e[:, ::-1]]); A = sp.coo_matrix((np.ones(len(e)), (e[:, 0], e[:, 1])), shape=(len(self.V),) * 2).tocsr(); A.data[:] = 1; self.A = sp.diags(1 / np.maximum(np.asarray(A.sum(1)).ravel(), 1)) @ A
        self.eye = [self.info['torso'](self.rest.J('eye.' + s)[None])[0] for s in 'LR']; self.kd = {}

    def w(self, region=None, k=6):
        """weights from the nearest body skin"""
        ids = np.arange(len(self.V)) if region is None else np.flatnonzero(region); t = cKDTree(self.V[ids])
        def f(p): d, i = t.query(p, k=k); q = 1 / np.maximum(d, .004) ** 2; q /= q.sum(1, keepdims=True); return np.einsum('nk,nkj->nj', q, self.W[ids][i])
        return f

    def push(self, off, its=0):
        """whole body pushed out by off (number or per vertex) and smoothed its times without shrinking"""
        V = self.V.copy()
        for _ in range(its): V += .55 * (self.A @ V - V); V -= .56 * (self.A @ V - V)
        d = ((V - self.V) * self.N).sum(1); V = V + self.N * np.maximum(-d, 0)[:, None]      # never sink into the body
        return V + self.N * np.broadcast_to(off, len(V))[:, None]

    def cut(self, V, mask):
        F = [f for f in self.F if mask[list(f)].all()]; u, i = np.unique(np.concatenate([np.array(f) for f in F]), return_inverse=True); o, k = [], 0
        for f in F: o.append(tuple(int(q) for q in i[k:k + len(f)])); k += len(f)
        return V[u], o, u

    def garment(self, name, mask, mat, off=.012, its=20, fold=.0, tri=1500, seed=0, lin=True, **kw):
        V = self.push(off, its); V, F, u = self.cut(V, mask)
        for _ in range(1): V, F = cloth.fine(V, F, 1)
        if fold: V = V + nz(V - [0, 0, 0] - np.array([0, 1, 0]) * V[:, 1:2]) * (fold * fbm(V * [1.0, .45, 1.0], 26, 3, seed))[:, None]
        reg = mask | (self.A @ mask.astype(float) > .2); self.U.add(name, (V, F), mat, kw.pop('bone', None) or self.w(reg), tri, mods=kw.pop('mods', [('SOLIDIFY', dict(thickness=.007, offset=0))]), **kw); return V, F

    def skin_piece(self, name, mask, tri, bone, mat='face', V=None, **kw):
        """body skin with its own painted texture: vertices are split along the texture's seams"""
        V = self.V if V is None else V; mp = {}; P, Q, F = [], [], []
        for f, t in zip(self.F, self.FT):
            if not mask[list(f)].all(): continue
            q = []
            for a, b in zip(f, t):
                if (a, b) not in mp: mp[(a, b)] = len(P); P.append(V[a]); Q.append(self.uv[b])
                q.append(mp[(a, b)])
            F.append(tuple(q))
        # weld for the low mesh, split only in the skin coordinates
        self.U.add(name, (np.array(P), F), mat, bone, tri, **kw); self.U.parts[-1]['skuv'] = np.array(Q); v, f, _ = self.cut(V, mask); from build import modded; self.U.parts[-1]['low'] = modded(v, f, [])[:2]

    def head(self, tri=2600, eye='iris', ymin=1.50, dens=1.7, glow=None):
        m = (self.headw > .5) & (self.V[:, 1] > ymin); self.skin_piece('Face', m, tri, self.w(self.headw > .3), dens=dens, imp=2.6, g3=('head', 'hull', 40))
        for s, e in zip('LR', self.eye):
            self.U.add('Eye' + s, ball(e, .0122, 14, 10), glow or 'eye', 'Head', 40, dens=1.2, g2=('drop',), g3=('drop',))
            if not glow: self.U.add('Iris' + s, ball(e + [0, 0, .0072], .0056, 10, 8), eye, 'Head', 24, dens=1.0, g2=('drop',), g3=('drop',))

    def hair(self, name, fn, mat, amp=.008, off=.004, tri=500, seed=1, n=2, freq=55, flow=(1, .18, 1), **kw):
        """hair or beard: skin where fn(V) > 0, raised by noise combed downwards; fn also scales the length"""
        t = np.clip(fn(self.V), 0, None) * (self.headw > .4); m = t > .02; V, F, u = self.cut(self.V, m); N = self.N[u]; T = t[u]
        from build import modded
        for _ in range(n): V0 = V; V, F2 = cloth.fine(V, F, 1); q = cKDTree(V0).query(V, k=3); ww = 1 / np.maximum(q[0], 1e-4); ww /= ww.sum(1, keepdims=True); N = nz(np.einsum('nk,nkj->nj', ww, N[q[1]])); T = (ww * T[q[1]]).sum(1); F = F2
        h = np.clip(T, 0, 1) * (off + amp * (.6 + .9 * fbm(V * np.asarray(flow), freq, 3, seed))); drop = np.clip(T - 1, 0, None); V = V + N * (h - .002)[:, None] + np.array([0, -1, .15]) * (drop * .03 * (1 + .6 * fbm(V * [1, .1, 1], 60, 2, seed + 4)))[:, None]
        self.U.add(name, (V, F), mat, self.w(self.headw > .3), tri, dens=kw.pop('dens', 1.2), g3=kw.pop('g3', ('head', 'hull', 40)), **kw); return V, F

    def hand(self, s, grip=None, mat=None, curl=(52, 70, 45), thumb=(30, 22, 25), tri=1000, off=0.0, cuff=.045):
        """a hand (skin, or a glove when mat is given) with the fingers curled, set where the clips hold the weapon"""
        i62 = MB.SK.i; P = MB.P; sx = 1 if s == 'L' else -1; hw = np.array([sx * .618, 1.436, .084]); F1 = nz(P['Middle2.' + s] - hw); L1 = np.array([0, 0, 1.]); L1 = nz(L1 - F1 * np.dot(L1, F1)); U1 = np.cross(F1, L1) * 1.0; U1 = U1 if U1[1] > 0 else -U1
        V = self.V + self.N * off; out = V.copy() * 0; tot = np.zeros(len(V)); M4 = {}
        def rot(a, d, p): R = aa(a, d); return R, p - R @ p
        for n in FING:
            R, t = np.eye(3), np.zeros(3)
            if n == 'Thumb': js = [P[f'Thumb{k}.{s}'] for k in (1, 2, 3)]; ax = [F1 * sx * -1, nz(U1 * -sx + F1 * 0), nz(U1 * -sx)]; an = thumb; ids = [i62[f'Thumb{k}.{s}'] for k in (1, 2, 3)]; ax = [nz(F1), U1, U1]; sg = [-sx, sx, sx]
            else: js = [P[f'{n}{k}.{s}'] for k in (2, 3, 4)]; ax = [L1] * 3; an = np.array(curl) + (0, 0, 0); ids = [i62[f'{n}{k}.{s}'] for k in (2, 3, 4)]; sg = [-sx] * 3
            for k in range(3): Rk, tk = rot(ax[k], an[k] * sg[k], js[k]); R, t = R @ Rk, R @ tk + t; M4[ids[k]] = (R, t)
        hw_ = self.W62[:, [i62[x] for x in MB.SK.names if x.endswith('.' + s) and x.startswith(FING + ('Wrist', 'LowerArm'))]]; names = [i62[x] for x in MB.SK.names if x.endswith('.' + s) and x.startswith(FING + ('Wrist', 'LowerArm'))]
        for c, k in enumerate(names):
            R, t = M4.get(k, (np.eye(3), np.zeros(3))); w = hw_[:, c]; out += w[:, None] * (V @ R.T + t); tot += w
        ok = tot > .5; out[ok] /= tot[ok][:, None]; m = ok & (self.V[:, 0] * sx > .618 - cuff); F0 = np.stack([F1, L1, U1], 1)
        if grip is None: Wr, Fh, Fa = hw, F0, hw
        else: Wr, Fh, Fa = grip; Fh = Fh.copy(); Fh[:, 2] *= np.sign(np.linalg.det(Fh)) * np.sign(np.linalg.det(F0))
        out = (out - hw) @ F0 @ Fh.T + Wr; self.wr = getattr(self, 'wr', {}); self.wr[s] = Fa
        kw = dict(dens=1.0, g3=('hand' + s, 'hull', 12), imp=1.0)
        if mat: v, f, _ = self.cut(out, m); v, f = cloth.fine(v, f, 1); self.U.add('Hand' + s, (v, f), mat, 'Wrist.' + s, tri, **kw)
        else: self.skin_piece('Hand' + s, m, tri, 'Wrist.' + s, V=out, **kw)
        return out

    def bend(self, V, s):
        """move forearm clothes so that they end at the hand"""
        if s not in getattr(self, 'wr', {}): return V
        sx = 1 if s == 'L' else -1; El = self.U.rig.P['LowerArm.' + s]; f = S.seg(El, [sx * .618, 1.436, .084], El, self.wr[s]); t = smooth(V[:, 0] * sx, .30, .39)[:, None]; return V * (1 - t) + f(V) * t

    def sleeve(self, name, s, mat, x0=.095, x1=.60, r=((0, .098), (.4, .082), (.8, .062), (1, .058)), grow=.05, tri=1200, nu=40, nv=60, seed=0, frames=26, sim=True, k=2, **kw):
        sx = 1 if s == 'L' else -1; x = np.linspace(x0, x1, nv); y = np.interp(x, [.15, .334, .618], [1.428, 1.430, 1.436]); z = np.interp(x, [.15, .334, .618], [.050, .054, .084]); u = np.linspace(0, 1, nv); rr = np.interp(u, *zip(*r)); th = np.linspace(0, 2 * np.pi, nu, endpoint=False)
        P = np.stack([np.repeat(sx * x[:, None], nu, 1), y[:, None] + np.cos(th) * rr[:, None], z[:, None] + np.sin(th) * rr[:, None]], 2); V, F = grid(P, True)
        if sim:
            m = self.arm > .4; v, f, _ = self.cut(self.V, m); pin = ((np.repeat(np.arange(nv), nu) < 2) | (np.repeat(np.arange(nv), nu) > nv - 3)).astype(float); V = cloth.drape(V, F, pin, [(v, f)], frames, shrink=-grow, gap=.004)
        V, F, tv, u_ = cloth.refine(V, nv, nu, k, True); f0 = F[len(F) // 2]; c = np.array([V[f0[0]][0], 1.43, .06]); n = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if n @ (V[f0[0]] - c) > 0 else [q[::-1] for q in F]
        wf = self.w(self.arm > .25); W0 = V.copy(); V = self.bend(V, s); tr = cKDTree(V)
        iw, il = self.U.rig.i['Wrist.' + s], self.U.rig.i['LowerArm.' + s]
        def wt(p): w = wf(W0[tr.query(p)[1]]); w[:, il] += w[:, iw]; w[:, iw] = 0; return w      # the hand sits elsewhere: cloth ends with the forearm
        self.U.add(name + s, (V, F), mat, wt, tri, mods=[('SOLIDIFY', dict(thickness=.006, offset=0))], **kw); return V

    def cuff(self, name, s, mat, x0=.55, x1=.625, r0=.062, r1=.075, tri=200, th=.006, puff=0.0, n=28, frill=0, **kw):
        sx = 1 if s == 'L' else -1; u = np.linspace(0, 1, 9); a = np.linspace(0, 2 * np.pi, n, endpoint=False); c = np.stack([sx * (x0 + (x1 - x0) * u), np.full(9, 1.434), np.interp(x0 + (x1 - x0) * u, [.334, .618], [.054, .084])], 1)
        P = np.array([[c[i] + [sx * frill * .5 * np.sin(q * 9) * u[i], np.cos(q) * R, np.sin(q) * R] for q in a for R in [r0 + (r1 - r0) * u[i] + puff * np.sin(np.pi * u[i]) + frill * np.cos(q * 9) * u[i]]] for i in range(9)]); V, F = grid(P, True); f0 = F[30]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn @ (V[f0[0]] - c[1]) > 0 else [q[::-1] for q in F]
        self.U.add(name + s, (self.bend(V, s), F), mat, 'LowerArm.' + s, tri, mods=[('SOLIDIFY', dict(thickness=th, offset=0)), ('SUBSURF', dict(levels=1))], **kw)

    def skirt(self, name, mat, y0, y1, r0=(.17, .13), flare=.12, pleat=.012, np_=17, gap=0.0, frames=40, nx=96, ny=50, th=.007, tri=1600, wt=None, hem=0.0, seed=0, zc=.035, front=0.0, colliders=(), sheet=True, k=2, back=False, clear=.030, **kw):
        """cloth hung from the waist; gap = half angle of the opening in front (radians)"""
        close = gap == 0; a = np.linspace(0, 2 * np.pi, nx, endpoint=False) if close else np.linspace(gap, 2 * np.pi - gap, nx) + np.pi * back; P = np.array([[(np.sin(t) * (r0[0] + flare * v + pleat * np.sin(t * np_ + seed) * v ** .5), y0 + (y1 - y0) * v, zc + np.cos(t) * (r0[1] + flare * v + pleat * np.sin(t * np_ + 1 + seed) * v ** .5 + front * max(np.cos(t), 0) * (1 - v))) for t in a] for v in np.linspace(0, 1, ny)]); V, F = grid(P, close)
        m = (self.arm < .3) & (self.V[:, 1] < 1.2); v_, f_, _ = self.cut(self.push(np.where(self.V[:, 1] > y0 - .06, .008, clear), 12), m); pin = np.where(np.repeat(np.arange(ny), nx) == 0, 1., 0.); V = cloth.drape(V, F, pin, [(v_, f_), *colliders], frames, gap=.006); V, F, tv, u_ = cloth.refine(V, ny, nx, k, close)
        if hem: V, F, _ = cloth.tear(V, F, tv, seed + 3, hem, 11, .0, u_)
        C = np.array([V[list(f)].mean(0) - [0, 0, zc] for f in F]); N = np.array([np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) for f in F]); C[:, 1] = 0; F = F if (C * N).sum() > 0 else [f[::-1] for f in F]
        self.U.add(name, (V, F), mat, wt or self.legs_w(y0, y1), tri, sheet=sheet, th=th, **kw); return V, F

    def legs_w(self, y0, y1, lo=.85):
        U = self.U
        def f(V): dn = smooth(-V[:, 1], -(y0 - .06), -.62) * lo; sh = smooth(-V[:, 1], -.58, -.38) * .55 * dn; l = smooth(V[:, 0], -.09, .09); return U.w(Hips=1 - dn, **{'UpperLeg.L': (dn - sh) * l, 'UpperLeg.R': (dn - sh) * (1 - l), 'LowerLeg.L': sh * l, 'LowerLeg.R': sh * (1 - l)})
        return f

    def spine_w(self, V):
        t, h, ch = smooth(V[:, 1], 1.30, 1.42), smooth(-V[:, 1], -1.12, -.98), 0; return self.U.w(Chest=t, Torso=(1 - t) * (1 - h), Hips=h)

    def shoe(self, s, mat='leather_dark', heel=.022, buckle=True, w=1.0, L=1.0, tri=420, point=0.0, sole='leather'):
        sx = 1 if s == 'L' else -1; ax = sx * .121; R = []; z = np.linspace(-.055, .235 * L, 15)
        for i, q in enumerate(z):
            u = i / 14; half = np.interp(u, [0, .06, .2, .45, .72, .9, 1], [.012, .030, .036, .036, .047, .036, .010 - .006 * point]) * w; top = np.interp(u, [0, .08, .25, .42, .6, .8, .95, 1], [.075, .100, .112, .100, .070, .050, .036, .028]); bot = np.interp(u, [0, .3, .5, .75, 1], [heel, heel, .010, .004, .010]) ; cx = ax + sx * (.010 * np.sin(np.pi * u) + .012 * u * u); a = np.linspace(0, 2 * np.pi, 20, endpoint=False); c, d = np.cos(a), np.sin(a)
            R.append(np.stack([cx + np.sign(d) * np.abs(d) ** .75 * half, (top + bot) / 2 + np.sign(c) * np.abs(c) ** .7 * (top - bot) / 2, np.full(20, q)], 1))
        self.U.add('Shoe' + s, loft(R), mat, 'Foot.' + s, tri, mods=[('SUBSURF', dict(levels=1))], dens=.9, g3=('foot' + s, 'hull', 14)); so = []
        for i, q in enumerate(z): u = i / 14; half = np.interp(u, [0, .06, .2, .45, .72, .9, 1], [.012, .031, .038, .037, .050, .039, .012]) * w; cx = ax + sx * (.010 * np.sin(np.pi * u) + .012 * u * u); b = np.interp(u, [0, .3, .5, .75, 1], [heel, heel, .010, .004, .010]); so.append([(cx - half, b - .003, q), (cx + half, b - .003, q), (cx + half, b + .006, q), (cx - half, b + .006, q)])
        self.U.add('Sole' + s, join(loft(so), box((ax, heel / 2, -.020), (.058, heel, .062))), sole, 'Foot.' + s, 90, mods=[('BEVEL', dict(width=.002, segments=1, limit_method='ANGLE'))], dens=.6, g2=('drop',), g3=('drop',))
        if buckle: Rm = rx(-28); m = join(*[box(c, d) for c, d in (((0, .016, 0), (.044, .006, .006)), ((0, -.016, 0), (.044, .006, .006)), ((.020, 0, 0), (.006, .036, .006)), ((-.020, 0, 0), (.006, .036, .006)), ((0, 0, 0), (.004, .032, .004)))]); self.U.add('ShoeBuckle' + s, tf(m, Rm @ rx(-28), (ax + sx * .012, .098, .092)), 'brass', 'Foot.' + s, 60, dens=1.0, g2=('drop',), g3=('drop',), mods=[('BEVEL', dict(width=.001, segments=1))])

    def stocking(self, mat, y1=.62, y0=.06, off=.005, fold=.003, tri=900, **kw):
        self.garment('Legs', (self.leg > .5) & (self.V[:, 1] < y1) & (self.V[:, 1] > y0), mat, off, 6, fold, tri, bone=None, **kw)

    def ruff(self, y=1.52, r0=.070, r1=.17, n=22, amp=.018, c=(0, .045), mat='linen', layers=2, tri=900, tilt=.0):
        for q in range(layers):
            m = 11 * n; a = np.linspace(0, 2 * np.pi, m, endpoint=False); R = []
            for u in np.linspace(0, 1, 7): rr = r0 + (r1 - r0) * u + .004 * np.cos(2 * n * a) * u; w = amp * (.35 + .65 * u); R.append(np.stack([np.sin(a) * rr, y + q * .020 + w * np.sin(n * a + q * np.pi * .9 + .5 * np.sin(n * a)) + .030 * u - .040 * u * u - tilt * np.cos(a) * u, c[1] + np.cos(a) * rr * .96], 1))
            V, F = grid(np.array(R), True); f0 = F[0]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn[1] > 0 else [f[::-1] for f in F]; self.U.add(f'Ruff{q}', (V, F), mat, 'Neck', tri, sheet=True, th=.004, dens=.8, g2=('ruff', 'hull', 60), g3=('ruff', 'hull', 16))

    def band(self, name, y0, y1, off, mat, bone=None, tri=300, mask=None, th=.006, n=72, zc=.035, **kw):
        """belt round the trunk, measured on the pushed-out body"""
        V = self.V[(self.arm < .2) & (self.V[:, 1] > min(y0, y1) - .03) & (self.V[:, 1] < max(y0, y1) + .03)]; a = np.arctan2(V[:, 0], V[:, 2] - zc); r = np.hypot(V[:, 0], V[:, 2] - zc); t = np.linspace(-np.pi, np.pi, n, endpoint=False); d = np.abs((a[None] - t[:, None] + np.pi) % (2 * np.pi) - np.pi); R = np.array([np.max(r[d_ < .16]) for d_ in d]); R = (R + np.roll(R, 1) + np.roll(R, -1)) / 3 + off
        P = np.array([[(np.sin(q) * w, y, zc + np.cos(q) * w) for q, w in zip(t, R)] for y in np.linspace(y0, y1, 4)]); V, F = grid(P, True); f0 = F[0]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn @ (V[f0[0]] - [0, V[f0[0]][1], zc]) > 0 else [f[::-1] for f in F]
        self.U.add(name, (V, F), mat, bone or self.spine_w, tri, mods=[('SOLIDIFY', dict(thickness=th, offset=1)), ('BEVEL', dict(width=.0015, segments=1, limit_method='ANGLE'))], **kw); self.R = lambda q: np.interp((q + np.pi) % (2 * np.pi) - np.pi, np.r_[t, np.pi], np.r_[R, R[0]]); return self.R

    def front(self, x, y, off=.03, its=25):
        """z of the clothed chest and belly at x, y"""
        if not hasattr(self, 'fr_'):
            from scipy.interpolate import LinearNDInterpolator, NearestNDInterpolator; V = self.push(0, its); q = V[(self.arm < .4) & (V[:, 2] > .05) & (self.N[:, 2] > .15) & (V[:, 1] > .7) & (V[:, 1] < 1.52)]; self.fr_ = LinearNDInterpolator(q[:, :2], q[:, 2]), NearestNDInterpolator(q[:, :2], q[:, 2])
        a, b = np.broadcast_arrays(x, y); z = self.fr_[0](a, b); return np.where(np.isnan(z), self.fr_[1](a, b), z) + off

    def sash(self, name, pts, mat='team', w=.052, off=.006, tri=400, bone=None, imp=1.6, **kw):
        """a folded band of cloth along a curve on the trunk"""
        t = np.linspace(0, 1, 44); mid = bez(pts, 44); T = np.gradient(mid, axis=0); ou = nz(np.stack([mid[:, 0], np.maximum(mid[:, 1] - 1.42, 0) * 1.6, mid[:, 2] - .035], 1)); X = nz(np.cross(T, ou)); V, F = grid(np.array([[q + x * e * w + o * (.007 * np.sin(e * 6 + i * .22) + off - .012 * e * e) for e in np.linspace(-1, 1, 11)] for i, (q, x, o) in enumerate(zip(mid, X, ou))])); C = np.array([np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) @ np.repeat(ou, 11, 0)[f[0]] for f in F]); F = F if C.sum() > 0 else [f[::-1] for f in F]
        self.U.add(name, (V, F), mat, bone or self.spine_w, tri, mods=[('SUBSURF', dict(levels=1))], sheet=True, th=.007, dens=1.1, imp=imp, **kw)


def flat(P, side):
    """sheet from a grid of points, facing the given direction"""
    V, F = grid(np.asarray(P)); C = sum(np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) @ np.asarray(side, float) for f in F); return V, (F if C > 0 else [f[::-1] for f in F])


def head_ring(m):
    """half width, depth factor and centre of the head at hat height"""
    hd = m.V[(m.headw > .8) & (m.V[:, 1] > 1.69) & (m.V[:, 1] < 1.735)]; hx, z0, z1 = np.abs(hd[:, 0]).max(), hd[:, 2].min(), hd[:, 2].max(); return hx + .008, (z1 - z0) / 2 / hx, (z0 + z1) / 2
