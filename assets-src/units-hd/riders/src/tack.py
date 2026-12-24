"""Japanese horse tack fitted to the sculpted horse: war saddle, leather flaps, slipper stirrups, tasselled harness, bridle."""
import sys
sys.path.insert(0, '/tmp/w/assets-src/units-hd/src')
import numpy as np, trimesh
from scipy import ndimage as ndi
from scipy.spatial import cKDTree
from trimesh.ray.ray_pyembree import RayMeshIntersector
import mats as M
from mats import L, over, tint, N
from core import Part, Tab, smooth
from body import nz
from human import tube, axisfn, spline, lodgrid, p_plain
from armour import p_lac, BLK
G = '/mnt/project-files/assets-src/grubcraft/ember/'


class Horse:
    def __init__(self, sk, npz, hi='/tmp/w/horse_hi.npz'):
        self.sk = sk; h = np.load(npz); self.h = {k: h[k] for k in h.files}; z = np.load(hi); V, F = z['V'], z['F']; tl = (V[:, 2] < -.385) & (np.abs(V[:, 0]) < .105) & (V[:, 1] < .66); F = F[~tl[F].any(1)]
        self.ray = RayMeshIntersector(trimesh.Trimesh(V, F, process=False)); self.m = self.ray.mesh; self.tree = cKDTree(self.h['P'])
        self.W = np.zeros((len(self.h['P']), len(sk.names)))
        for k, n in enumerate(self.h['names']): self.W[:, sk.i[str(n)]] += self.h['W'][:, k]

    def hit(self, o, d, lift=0.):
        o, d = np.broadcast_arrays(np.asarray(o, float), np.asarray(d, float)); o, d = o.reshape(-1, 3).copy(), nz(d.reshape(-1, 3)); loc, ri, ti = self.ray.intersects_location(o, d, multiple_hits=False); out = np.full(o.shape, np.nan); out[ri] = loc + lift * self.m.face_normals[ti]
        b = np.isnan(out[:, 0]); i = np.arange(len(o))
        if b.any():
            for k in range(3): out[b, k] = np.interp(i[b], i[~b], out[~b, k])
        return out

    def skin(self, p):
        d, i = self.tree.query(p, k=5); w = 1 / (d + .02); w /= w.sum(1, keepdims=True); return (self.W[i] * w[..., None]).sum(1)

    def rigid(self, j):
        def w(p): q = np.zeros((len(p), len(self.sk.names))); q[:, self.sk.i[j]] = 1; return q
        return w


def gilt(c, l, d, w=.006): g = M.gold(c); g['h'] += .0012; return over(l, g, smooth(w, w - .0012, d))


def rope(a=(.84, .82, .78), team=1., pitch=.010):
    def f(c):
        p = np.abs(((c.Y / pitch + c.U) % 1) - .5) * 2; return M.grime(c, tint(L(c, h=.0016 * np.sqrt(np.clip(p, 0, 1)), a=a, r=.85, t=team), .5 + .5 * smooth(.02, .5, p)), dust=.2)
    return f


def cord(name, C, r, bind, paint, lods=((7, 40), (5, 22), (4, 10), (3, 5)), flat=1., hint=(0, 1, 0), dens=.7, fat=(1, 1, 1.3, 1.8), n=70):
    C = spline(C, n); us, vs = lodgrid(lods); return Part(name, Tab(tube(C, r, r * flat, hint=hint, nu=24, power=2 if flat == 1 else 3.5), True), bind, us, vs, paint, wrap=True, dens=dens, fat=list(fat), axis=axisfn(C))


def fusa(name, top, bind, length=.15, r=.026, lods=((9, 7), (6, 5), (4, 3), None), col=(.84, .82, .78)):
    """a hanging silk tassel with a bound head"""
    t = np.array([0, .04, .12, .20, .26, .5, .85, 1.]); C = np.asarray(top) + np.outer(t * length, [0, -1, 0]); rr = np.array([.3, .62, .70, .55, .72, .90, 1.0, .93]) * r
    def paint(c):
        s = np.abs((c.U * 26 + .25 * N(c, .02, 3)) % 1 - .5) * 2; l = tint(L(c, h=.0014 * s, a=col, r=.8, t=1.), .50 + .55 * s); b = smooth(.012, .010, np.abs(c.Y - .20 * c.hm)); return M.grime(c, over(l, M.gold(c), b), dust=.3, mud=0)
    us, vs = lodgrid(lods); vs = [None if v is None else ([0, .01, .2, .3, .5, .8, .99, 1] if v == 7 else [0, .01, .3, .99, 1] if v == 5 else [0, .4, 1]) for v in vs]
    return Part(name, Tab(tube(C, rr, nu=24), True), bind, us, vs, paint, wrap=True, dens=.8, fat=[1, 1, 1.2, 1.4], axis=axisfn(C))


def tack(H, lac=(.050, .042, .040), flap=(.115, .070, .045), deer=False, leather=(.10, .055, .035)):
    T = H.rigid('H_Torso'); out = []; z0, z1 = .325, -.205           # front and back arch
    top = lambda x, z, lift: H.hit(np.stack([x, 0 * x + 1.4, z], 1), [0, -1, 0], lift)
    # seat, dished and rising to the arches
    nu, nv = 41, 41; X, Z = np.meshgrid(np.linspace(-.215, .215, nu), np.linspace(z0, z1, nv), indexing='ij'); S = top(X.ravel(), Z.ravel(), .030).reshape(nu, nv, 3); e = np.abs(np.linspace(-1, 1, nv))[None]; S[..., 1] += .020 * e ** 3 * np.exp(-(X / .12) ** 2); S = ndi.gaussian_filter(S, (1.5, 1.5, 0), mode='nearest')
    def pseat(c): l = p_lac(lac, .5, ('u0', 'u1'), tw=.005)(c); k = smooth(.115, .108, np.abs(c.U - .5) * c.wm) * smooth(.05, .058, np.minimum(c.Y, c.hm - c.Y)); return over(l, M.leather(c, a=(.23, .075, .045)), k)
    p = Part('seat', Tab(S), T, [13, 9, 5, 3], [9, 6, 3, 2], pseat, back=.022, dens=.9); p.core = (0, .3, .05); out.append(p)
    for nm, z, h, lean in (('maewa', z0, .150, .10), ('shizuwa', z1, .115, -.28)):
        x = np.linspace(-.225, .225, 61); B = top(x, 0 * x + z, .018); s = np.abs(x) / .225; rise = h * (np.cos(np.pi * s / 2) ** .55) * (1 - .10 * np.exp(-(x / .05) ** 2)) + .022; C = B + np.stack([0 * x, rise / 2, rise / 2 * lean], 1)
        def parch(c, rise=rise):
            a = np.abs(((c.U * 2) % 1) - .5) * 2           # faces at 0, rims at 1 (u=0 is the top)
            l = p_lac(lac, .55)(c); q = type('C', (), {})(); y = np.abs((c.U % .5) - .25) ; q.X, q.Y, q.px = (c.Y - c.hm / 2), (y - .0) * .20 * np.where(c.U > .5, 1, 1), c.px
            k = M.mon(q, 0, 0, .030); l = over(l, M.gold(c), k * .9); rim = np.minimum(np.minimum(c.U, 1 - c.U), 9); return gilt(c, l, rim * .30, .012)
        th = nz(np.array([0, 1, lean])); out.append(Part(nm, Tab(tube(C, rise / 2, .015, hint=th, nu=48, power=4), True), T, [13, 9, 5, 4], [21, 13, 7, 4], parch, wrap=True, dens=1.0, fat=[1, 1, 1.1, 1.2], axis=axisfn(C)))
    # cloth under the flaps, then the stiff leather flaps themselves
    for nm, zf, zb, yb, lift, lod in (('shita', .400, -.300, .250, .016, ([15, 9, 5, None], [11, 7, 4, None])), ('aori', .355, -.255, .305, .030, ([15, 9, 4, 3], [9, 6, 3, 2]))):
        for s, sx in (('L', 1), ('R', -1)):
            nu, nv = 41, 41; uu, vv = np.meshgrid(np.linspace(0, 1, nu), np.linspace(0, 1, nv), indexing='ij'); zz = zf + (zb - zf) * uu; cor = np.maximum(np.abs(uu - .5) * 2 - .62, 0) / .38; a = np.radians(28 + 0 * vv); yt = .73 - .13 * smooth(-.14, -.30, zz) - .06 * smooth(.30, .40, zz); yy = yt + (yb + .10 * cor ** 2.2 - yt) * vv
            # rays fan from above the shoulder of the barrel to its side
            yc = .47; q = H.hit(np.stack([0 * zz + sx * .9, yy + .35 * (1 - vv) ** 2, zz], 2).reshape(-1, 3), np.stack([0 * zz - sx * .9, -.35 * (1 - vv) ** 2 * 1.2, 0 * zz], 2).reshape(-1, 3), lift).reshape(nu, nv, 3); q = ndi.gaussian_filter(q, (1.5, 1.5, 0), mode='nearest')
            q[..., 0] = sx * np.maximum(q[..., 0] * sx, ndi.maximum_filter1d(q[..., 0] * sx, 9, axis=1) - .012); q[..., 0] += sx * .012 * vv ** 3
            def pa(c, nm=nm):
                d = np.minimum(np.minimum(c.X, c.wm - c.X), c.hm - c.Y)
                if nm == 'shita': l = M.cloth(c, (.84, .82, .78), weave='Fabric045', size=.10, team=1.); l = M.stitched(c, l, ('u0', 'u1', 'v1'), .010); return M.grime(c, l, dust=.45, mud=.5, y0=.2, y1=.5)
                l = M.leather(c, a=flap); 
                if deer: n1 = N(c, .022, 2); l = over(l, tint(L(c, h=.0006 * N(c, .003, 3), a=(.74, .60, .42), r=.9), 1 + .08 * N(c, .01)), smooth(1.35, 1.55, n1) * 1.)
                l = over(l, p_lac(lac, .5)(c), smooth(.034, .032, d)); l = gilt(c, l, np.abs(d - .034), .003); l = gilt(c, l, d, .005)
                k = M.mon(c, c.wm * .24, c.hm * .60, .055) + M.mon(c, c.wm * .78, c.hm * .60, .055); return M.grime(c, over(l, M.gold(c), np.clip(k, 0, 1) * .85), dust=.45, mud=.6, y0=.2, y1=.5)
            p = Part(nm + s, Tab(q), (lambda p_: .5 * T(p_) + .5 * H.skin(p_)) if nm == 'aori' else H.skin, *lod, pa, back=.006, dens=.8 if nm == 'aori' else .55); p.core = (0, .45, .05); out.append(p)
    # slipper stirrups: one broad iron ribbon under the foot, turning up and back over the toes
    for s, sx in (('L', 1), ('R', -1)):
        x = sx * .345; y = .232; C = spline([(x, y + .004, .195), (x, y - .004, .28), (x, y - .004, .40), (x, y + .012, .478), (x, y + .062, .515), (x, y + .118, .498), (x, y + .150, .452), (x, y + .165, .420)], 60); t = np.linspace(0, 1, 60); w = np.interp(t, [0, .06, .3, .55, .72, .9, 1], [.040, .050, .054, .056, .050, .030, .018])
        def pab(c): l = M.iron(c, a=(.105, .098, .095), rust=.45); sw = np.abs(np.sin(c.Y * 34 + 2.5 * np.sin(c.U * 2 * np.pi * 2))); l = over(l, M.gold(c, a=(.62, .60, .55)), smooth(.12, .06, sw) * .7); return M.grime(c, l, mud=.6, dust=.3, y0=.2, y1=.42)
        out.append(Part('abumi' + s, Tab(tube(C, w, .0065, hint=(1, 0, 0), nu=40, power=4), True), T, [9, 7, 5, 4], [[0, .001, .12, .3, .45, .55, .65, .75, .86, .999, 1], [0, .001, .3, .5, .65, .8, .999, 1], [0, .45, .7, 1], [0, .5, 1]], pab, wrap=True, dens=.9, fat=[1, 1, 1.1, 1.3], axis=axisfn(C)))
        a = H.hit([[sx * .9, .66, .20]], [[-sx, 0, 0]], .035)[0]; out.append(cord('gaku' + s, [C[-1] + [0, -.004, 0], C[-1] * .6 + a * .4 + [sx * .02, 0, 0], a * .7 + C[-1] * .3 + [sx * .02, 0, 0], a + [0, .06, 0]], .016, T, lambda c: M.grime(c, M.leather(c, a=leather), dust=.3), ((7, 8), (5, 5), (4, 3), (3, 2)), flat=.28, hint=(0, 0, 1)))
    # breast and rump cords with tassels
    def path(front):
        if front:
            zs = np.linspace(z0 - .02, .74, 14); ys = np.interp(zs, [z0, .74], [.69, .56]); a = np.linspace(8, 90, 22)[:, None]; o1 = np.stack([0 * zs + .9, ys, zs], 1); d1 = np.tile([-1., 0, 0], (14, 1)); r = np.radians(a[:, 0]); ya = np.interp(a[:, 0], [8, 90], [.55, .47]); d2 = np.stack([-np.cos(r), 0 * r, -np.sin(r)], 1); o2 = np.stack([0 * r, ya, 0 * r + .80], 1) - d2 * 1.0
        else:
            zs = np.linspace(z1 + .02, -.21, 3); ys = 0 * zs + .72; o1 = np.stack([0 * zs + .9, ys, zs], 1); d1 = np.tile([-1., 0, 0], (3, 1)); a = np.linspace(4, 90, 26); r = np.radians(a); ya = np.interp(a, [4, 50, 90], [.70, .61, .53]); d2 = np.stack([-np.cos(r), 0 * r, np.sin(r)], 1); o2 = np.stack([0 * r, ya, 0 * r - .14], 1) - d2 * 1.0
        Q = H.hit(np.concatenate([o1, o2]), np.concatenate([d1, d2]), .024); Q = ndi.gaussian_filter1d(Q, 1.0, axis=0, mode='nearest'); Q[-1, 0] = 0; return np.concatenate([Q[:-1], (Q * [-1, 1, 1])[::-1]])
    for nm, f in (('munagai', True), ('shirigai', False)):
        Q = path(f); c_ = cord(nm, Q[::2], .0135, H.skin, rope(), ((7, 45), (5, 25), (4, 13), (3, 7)), n=140); out.append(c_); S_ = np.r_[0, np.cumsum(np.linalg.norm(np.diff(Q, axis=0), axis=1))]; L_ = S_[-1]; n = 11 if f else 10
        for k in range(n):
            s = L_ * (k + .5) / n
            if not f and abs(s - L_ / 2) < .05: continue
            q = np.array([np.interp(s, S_, Q[:, i]) for i in range(3)]); n_ = nz(q * [1, 0, 1] - ([0, 0, .8] if f else [0, 0, -.1])); ln = .165 if f else .145; low = H.hit((q - [0, ln * .8, 0] + n_ * .4)[None], -n_[None], .030)[0]; q2 = q + n_ * max(.012, min((low - q) @ n_, .06)); w0 = H.skin(q[None])[0]
            out.append(fusa(f'{nm}f{k}', q2, (lambda p_, w0=w0: np.tile(w0, (len(p_), 1))), length=.165 if f else .145, lods=((9, 7), (6, 5), (4, 3), (3, 3) if k % 2 == 0 else None)))
    # bridle
    poll, muz = np.array([0, 1.055, 1.470]), np.array([0, .800, 1.880]); ax = nz(muz - poll); up = np.cross(ax, [1., 0, 0]); up = up * np.sign(up[1])
    def loop(t, tilt=0., n=40, lift=.006):
        c = poll + (muz - poll) * t; a = np.linspace(0, 2 * np.pi, n, endpoint=False); d = np.cos(a)[:, None] * np.array([1., 0, 0]) + np.sin(a)[:, None] * nz(up + tilt * ax); Q = H.hit(c + d * .6, -d, lift); r = np.linalg.norm(Q - c, axis=1); r = ndi.gaussian_filter1d(np.minimum(r, ndi.median_filter(r, 7, mode='wrap') * 1.1), 1.2, mode='wrap'); Q = c + d * r[:, None]; return np.concatenate([Q, Q[:1]]), c
    lea = lambda c: M.grime(c, M.stitched(c, M.leather(c, a=(.30, .055, .04)), ('u0',), .003), dust=.2)
    def strap(nm, Q, c, w=.011, lods=((7, 25), (5, 13), (4, 7), None), hint=ax): return Part(nm, Tab(tube(Q, w, .0032, hint=hint, nu=24, cap=False, power=4), True), H.skin, *lodgrid(lods), lea, wrap=True, dens=.9, fat=[1, 1, 1.2, 1.5], axis=axisfn(Q, cap=False))
    Qn, cn = loop(.64); Qb, cb = loop(.13, .10); out += [strap('hana', Qn, cn), strap('omogai', Qb, cb)]
    for s, sx in (('L', 1), ('R', -1)):
        t = np.linspace(.13, .80, 14); c = poll + (muz - poll) * t[:, None] - up * np.interp(t, [.13, .80], [.005, .030])[:, None]; Q = H.hit(c + [sx * .5, 0, 0], [-sx, 0, 0], .007); Q = ndi.gaussian_filter1d(Q, 1.2, axis=0, mode='nearest'); out.append(strap('cheek' + s, Q, None, .010, ((7, 10), (5, 6), (4, 4), None), hint=nz(np.cross(ax, [1, 0, 0]))))
        b = Q[-1] + [sx * .010, 0, 0]; a = np.linspace(0, 2 * np.pi, 25); R_ = b + .027 * (np.cos(a)[:, None] * [0, 1, 0] + np.sin(a)[:, None] * [0, 0, 1]); out.append(Part('bit' + s, Tab(tube(R_, .005, hint=(1, 0, 0), nu=16, cap=False), True), H.rigid('H_Head'), [6, 5, None, None], [15, 9, None, None], lambda c: M.iron(c, a=(.42, .40, .37)), wrap=True, dens=.9)); out[-1].core = None
        e = np.array([sx * .050, top(np.array([0.]), np.array([.335]), .0)[0, 1] + .155, .335]); u = np.linspace(0, 1, 16)[:, None]; R_ = b * (1 - u) + e * u; R_[:, 1] -= .10 * np.sin(np.pi * u[:, 0]); R_[:, 0] = sx * np.maximum(R_[:, 0] * sx, np.interp(u[:, 0], [0, .15, .35, .75, 1], [abs(b[0]), .125, .165, .150, .045]))
        h = H.hit(R_ * [0, 1, 1] + [sx * .6, 0, 0], [-sx, 0, 0], .012); near = (np.abs(h[:, 0]) > np.abs(R_[:, 0])) & (R_[:, 2] > .60); R_[near] = h[near]; R_ = ndi.gaussian_filter1d(R_, 1, axis=0, mode='nearest')
        js = ['H_Head', 'H_Neck3', 'H_Neck2', 'H_Neck1', 'H_Torso3', 'H_Torso2', 'H_Torso']; kn = [0, .10, .25, .42, .55, .75, 1.]
        def wb(p_, C=R_):
            t = np.argmin(np.linalg.norm(p_[:, None] - spline(C, 200)[None], axis=2), 1) / 199.; q = np.zeros((len(p_), len(H.sk.names)))
            for i, j in enumerate(js): q[:, H.sk.i[j]] = np.interp(t, kn, np.eye(7)[i])
            return q
        out.append(cord('tazuna' + s, R_, .0105, wb, rope((.30, .055, .04), 0., .014), ((6, 18), (5, 11), (4, 7), (3, 4)), fat=(1, 1, 1.4, 2.0)))
    return [p for p in out if not (hasattr(p, 'core') and p.core is None and delattr(p, 'core'))]
