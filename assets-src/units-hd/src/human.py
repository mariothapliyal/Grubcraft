"""Reusable pieces for a foot soldier on the game rig: body cuts, cloth, torso and limb plates, weapons, banner."""
import os, pickle, hashlib
import bpy
from mathutils.bvhtree import BVHTree
from mathutils import Vector
import numpy as np
from scipy.spatial import cKDTree
from scipy import ndimage as ndi
from PIL import Image
from body import SK, P, nz, body, spine_weights
from core import Part, MeshPart, Tab, smooth, fbm
import mats as M
from mats import L, over, tint, N

CACHE = os.environ.get('UNIT_CACHE', '/tmp/unitcache'); os.makedirs(CACHE, exist_ok=True)
MHP = os.environ.get('MH_PACK', '/tmp/mhp')


def cached(key, fn):
    p = f'{CACHE}/{hashlib.md5(repr(key).encode()).hexdigest()}.pkl'
    if not os.path.exists(p): pickle.dump(fn(), open(p, 'wb'))
    return pickle.load(open(p, 'rb'))


def tube(curve, rx, ry=None, hint=(0, 1, 0), nu=48, cap=True, power=2.0, twist=0.0):
    """closed tube grid (nu, nv(+2 poles), 3) round a polyline; rx along hint, ry across. v runs along the curve."""
    C = np.asarray(curve, float); n = len(C); rx = np.broadcast_to(np.asarray(rx, float), n); ry = rx if ry is None else np.broadcast_to(np.asarray(ry, float), n)
    T = np.gradient(C, axis=0); T = T / np.maximum(np.linalg.norm(T, axis=1, keepdims=True), 1e-12); h = np.broadcast_to(np.asarray(hint, float), C.shape).copy(); bad = np.abs((nz(h) * T).sum(1)) > .985; h[bad] = np.roll(h[bad], 1, 1); A = nz(h - T * (h * T).sum(1, keepdims=True)); B = np.cross(T, A)
    th = np.linspace(0, 2 * np.pi, nu, endpoint=False)[:, None] + np.linspace(0, twist, n)[None]; c, s = np.cos(th), np.sin(th)
    if power != 2: c, s = np.sign(c) * abs(c) ** (2 / power), np.sign(s) * abs(s) ** (2 / power)
    G = C[None] + (c * rx)[..., None] * A[None] + (s * ry)[..., None] * B[None]
    if cap: G = np.concatenate([np.repeat(C[None, :1], nu, 0), G, np.repeat(C[None, -1:], nu, 0)], 1)
    return G


def axisfn(curve, cap=True, along='v'):
    C = np.asarray(curve, float); C = np.concatenate([C[:1], C, C[-1:]]) if cap else C
    return lambda u, v: np.stack([np.interp(v if along == 'v' else u, np.linspace(0, 1, len(C)), C[:, k]) for k in range(3)], 1)


def rigid(j):
    def w(p):
        W = np.zeros((len(p), 62)); W[:, SK.i[j]] = 1; return W
    return w


def spline(pts, n):
    from scipy.interpolate import CubicSpline
    p = np.asarray(pts, float); d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]
    return CubicSpline(d, p)(np.linspace(0, d[-1], n))


class Man:
    def __init__(self, vid, skin_img, seedn=0):
        self.vid = vid; self.r, self.V, self.W, self.info = body(vid); r = self.r
        self.F = np.array([t for f in r.F for t in ([[f[0], f[1], f[2]], [f[0], f[2], f[3]]] if len(f) == 4 else [f])])
        self.FT = np.array([t for f in r.FT for t in ([[f[0], f[1], f[2]], [f[0], f[2], f[3]]] if len(f) == 4 else [f])])
        v = self.V[self.F]; fn = np.cross(v[:, 1] - v[:, 0], v[:, 2] - v[:, 0]); n = np.zeros_like(self.V)
        for k in range(3): np.add.at(n, self.F[:, k], fn)
        self.Nv = n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
        self.skin_img = skin_img
        g = lambda *k: self.W[:, [SK.i[x] for x in SK.names if x.startswith(k)]].sum(1)
        self.arm = g('UpperArm', 'LowerArm', 'Wrist', 'Index', 'Middle', 'Ring', 'Pinky', 'Thumb'); self.leg = g('UpperLeg', 'LowerLeg', 'Foot'); self.headw = g('Head', 'Neck')
        self.trees = {}
        self.eye = [self.info['torso'](r.J('eye.' + s)[None])[0] for s in 'LR']

    # ---- weights from the nearest body skin
    def skinw(self, region=None, spread=1.0, k=6):
        m = np.ones(len(self.V), bool) if region is None else region
        ids = np.flatnonzero(m); tr = cKDTree(self.V[ids])
        def w(p):
            d, i = tr.query(p, k=k); q = 1 / np.maximum(d, .004) ** 2; q /= q.sum(1, keepdims=True)
            return np.einsum('nk,nkj->nj', q, self.W[ids][i])
        return w

    def tree(self, key, mask):
        if key not in self.trees:
            f = self.F[mask[self.F].all(1)]; self.trees[key] = BVHTree.FromPolygons([Vector(x) for x in self.V], f.tolist())
        return self.trees[key]

    def torso_r(self, ys, th, zc=.035, blur=(1.5, 2.0)):
        """radius of the trunk at height y, compass angle th (0 = front, + = his left)"""
        t = self.tree('trunk', (self.arm < .35) & (self.headw < .5)); R = np.zeros((len(th), len(ys)))
        for i, a in enumerate(th):
            d = Vector((np.sin(a), 0, np.cos(a)))
            for j, y in enumerate(ys):
                h = t.ray_cast(Vector((0, y, zc)) + d * .5, -d, .5); R[i, j] = .5 - h[3] if h[3] else np.nan
        for j in range(R.shape[1]):
            b = np.isnan(R[:, j]); 
            if b.all(): R[:, j] = R[:, j - 1]
            elif b.any(): R[b, j] = np.interp(th[b], th[~b], R[~b, j], period=2 * np.pi)
        return ndi.gaussian_filter(R, blur, mode=('wrap', 'nearest'))

    def submesh(self, mask, off=0.0, tris=(4000, 1500, 500, 60), extra=None):
        """body faces inside mask, pushed out by off, decimated per LOD with their UVs"""
        offs = off if isinstance(off, tuple) else (off,) * 4          # per level: sink hidden cloth deeper when it gets coarse
        keep = mask[self.F].all(1); F = self.F[keep]; UV = self.r.VT[self.FT[keep]]; us = np.unique(F); re = np.full(len(self.V), -1); re[us] = np.arange(len(us)); F0 = re[F]
        out = []
        for t, of in zip(tris, offs):
            if t is None or t == 0: out.append(None); continue
            V = self.V + self.Nv * of; V = V if extra is None else extra(V); V0 = V[us]
            me = bpy.data.meshes.new('d'); me.from_pydata(V0.tolist(), [], F0.tolist()); ul = me.uv_layers.new(name='u'); ul.data.foreach_set('uv', UV.reshape(-1)); ob = bpy.data.objects.new('d', me); bpy.context.scene.collection.objects.link(ob)
            if t < len(F0): d = ob.modifiers.new('d', 'DECIMATE'); d.ratio = t / len(F0); d.use_collapse_triangulate = True
            e = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); e.calc_loop_triangles()
            v = np.empty(len(e.vertices) * 3); e.vertices.foreach_get('co', v); lt = np.empty(len(e.loop_triangles) * 3, int); e.loop_triangles.foreach_get('loops', lt); lv = np.empty(len(e.loops), int); e.loops.foreach_get('vertex_index', lv)
            u = np.empty(len(e.loops) * 2); e.uv_layers[0].data.foreach_get('uv', u); u = u.reshape(-1, 2)[lt].reshape(-1, 3, 2); u[..., 1] = 1 - u[..., 1]
            out.append((v.reshape(-1, 3), lv[lt].reshape(-1, 3), u)); bpy.data.objects.remove(ob)
        return out

    # ---- garments
    def arm_grid(self, side, x0, x1, r0, r1, nu=80, nv=80, bulge=0., drop=0.):
        sx = 1 if side == 'L' else -1; x = np.linspace(x0, x1, nv); y = np.interp(x, [.15, .334, .618], [1.428, 1.430, 1.436]); z = np.interp(x, [.15, .334, .618], [.050, .054, .084])
        t = (x - x0) / (x1 - x0); r = r0 + (r1 - r0) * t + bulge * np.sin(np.pi * t); th = np.linspace(0, 2 * np.pi, nu, endpoint=False) + np.pi
        return np.stack([np.broadcast_to(sx * x, (nu, nv)), y - drop * np.sin(np.pi * t) + np.cos(th)[:, None] * r, z + np.sin(th)[:, None] * r], 2)

    def collider(self, mask, off=0.0):
        f = self.F[mask[self.F].all(1)]; return self.V + self.Nv * off, f

    def sleeve(self, side, paint, x0=.150, x1=.545, r0=.088, r1=.050, grow=.10, dens=1., lods=((21, 24), (13, 11), (7, 5), (4, 3)), cuff=True):
        import sim
        def run():
            G = self.arm_grid(side, x0, x1, r0, r1, nu=72, nv=80, bulge=.006); pin = np.zeros(G.shape[:2]); pin[:, :3] = 1; pin[:, -4:] = 1
            return sim.cloth(G, self.collider(self.arm > .5), pin, grow=grow, gravity=.55, frames=32, bend=.35)
        G = cached(('sleeve3', self.vid, side, x0, x1, r0, r1, grow), run); G = ndi.gaussian_filter(G, (.7, .7, 0), mode=('wrap', 'nearest', 'nearest'))
        ax = G.mean(0, keepdims=True); G = ax + (G - ax) * (.66 + .34 * smooth(0, .16, np.linspace(0, 1, G.shape[1])))[None, :, None]          # shoulder end tucks into the shirt
        if cuff: G = cuffed(G)
        return Part('sleeve' + side, Tab(G, True, 3), self.skinw(self.arm > .3), *lodgrid(lods), paint, wrap=True, dens=dens)

    def trousers(self, side, paint, y1=.44, r0=.115, rk=.098, r1=.066, grow=.13, dens=1., lods=((23, 24), (13, 11), (8, 5), (4, 3)), legc=None):
        """wide trousers gathered under the knee"""
        import sim; sx = 1 if side == 'L' else -1; y0 = .935
        def run():
            nu, nv = 84, 90; t = np.linspace(0, 1, nv); y = y0 + (y1 - y0) * t; th = np.linspace(0, 2 * np.pi, nu, endpoint=False) + np.pi
            cx = np.interp(y, [.08, .53, .95], [.121, .123, .098]) * sx; cz = np.interp(y, [.08, .53, .95], [.030, .052, .035])
            r = np.interp(t, [0, .3, .82, .94, 1], [r0, .108, rk, r1 + .012, r1]); rx = np.minimum(r, np.abs(cx) - .003 + .35 * (r - .09).clip(0)); 
            G = np.stack([cx + np.sin(th)[:, None] * r, np.broadcast_to(y, (nu, nv)), cz + np.cos(th)[:, None] * r], 2)
            inn = G[..., 0] * sx < .004; G[..., 0] = np.where(inn, sx * .004, G[..., 0])
            pin = np.zeros((nu, nv)); pin[:, :2] = 1; pin[:, -3:] = 1
            return sim.cloth(G, self.collider(self.leg > .4), pin, grow=grow, gravity=1., frames=36, bend=.4)
        G = cached(('trou3', self.vid, side, y1, r0, rk, r1, grow), run); G = ndi.gaussian_filter(G, (.7, .7, 0), mode=('wrap', 'nearest', 'nearest'))
        g = np.random.default_rng(7 + sx + 10 * ord(self.vid)); nn = lambda a, b: (lambda q: q / q.std())(ndi.gaussian_filter(g.normal(size=G.shape[:2]), (a, b), mode=('wrap', 'nearest')))
        tt = np.linspace(0, 1, G.shape[1])[None]; ax = G.mean(0, keepdims=True); rr = nz((G - ax) * [1, 0, 1]); fold = .0042 * np.abs(nn(2.0, 11)) + .0030 * nn(3, 5) * smooth(.4, .9, tt); fold = np.tanh(fold / .008) * .008 * smooth(1, .93, tt); G = G + rr * fold[..., None]
        G[..., 0] = np.where(G[..., 0] * sx < .002, sx * .002, G[..., 0])
        return Part('trousers' + side, Tab(cuffed(G, start=False), True, 3), self.legw(sx), *lodgrid(lods), paint, wrap=True, dens=dens)

    def legw(self, sx):
        w0 = self.skinw((self.leg > .3) & (self.V[:, 0] * sx > .0))
        return w0

    def shin(self, side, paint, y0=.475, y1=.075, off=.010, lods=((15, 9), (10, 5), (6, 3), None), dens=1., name='wrap', roll=0.):
        sx = 1 if side == 'L' else -1; t = self.tree('leg' + side, (self.leg > .5) & (self.V[:, 0] * sx > 0) & (self.V[:, 1] < .7)); nu, nv = 64, 60; R = np.zeros((nu, nv)); y = np.linspace(y0, y1, nv); th = np.linspace(0, 2 * np.pi, nu, endpoint=False) + np.pi
        cx = np.interp(y, [.08, .53], [.121, .123]) * sx; cz = np.interp(y, [.08, .53], [.026, .045])
        for i, a in enumerate(th):
            d = Vector((np.sin(a), 0, np.cos(a)))
            for j in range(nv): h = t.ray_cast(Vector((cx[j], max(y[j], .10), cz[j])) + d * .14, -d, .14); R[i, j] = .14 - h[3] if h[3] else .04
        R = ndi.gaussian_filter(R, (2, 2), mode=('wrap', 'nearest')) + off
        if roll: R = R + roll * np.abs(np.sin(np.pi * (np.linspace(0, 9, nv)[None] + np.linspace(0, 1, nu)[:, None]))) ** .6
        self.shinR = getattr(self, 'shinR', {}); self.shinR[side] = (th, y, R, cx, cz)
        G = np.stack([cx + np.sin(th)[:, None] * R, np.broadcast_to(y, (nu, nv)), cz + np.cos(th)[:, None] * R], 2)
        return Part(name + side, Tab(cuffed(G, start=False), True, 3), self.legw(sx), *lodgrid(lods), paint, wrap=True, dens=dens)

    def shell(self, name, ys, thr, prof, bind, paint, us, vs, back=.004, dens=1., wrap=False, top=None, zc=.035, blur=(4, 3), clampx=None):
        """plate following the trunk: ys = (top, bottom), thr = compass range, prof(th01, v01)-> extra radius; top(th) lowers the top edge"""
        nu, nv = 121, 81; th = np.linspace(-np.pi, np.pi, 97)[:-1]; yy = np.linspace(.85, 1.46, 60); R = cached(('tr', self.vid, blur), lambda: self.torso_r(yy, th, zc, blur)); R = np.concatenate([R, R[:1]]); th = np.linspace(-np.pi, np.pi, 97)
        self.trunkR = lambda a, y: ndi.map_coordinates(R, [np.interp((a + np.pi) % (2 * np.pi) - np.pi, th, np.arange(97)), np.interp(y, yy, np.arange(60))], order=1)
        def f(u, v):
            a = thr[0] + (thr[1] - thr[0]) * u; yt = ys[0] if top is None else top(a); y = yt + (ys[1] - yt) * v
            r = self.trunkR(a, y) + prof(u, v); return np.stack([np.sin(a) * r, y, zc + np.cos(a) * r], 1)
        return Part(name, f, bind, us, vs, paint, back=back, dens=dens, wrap=wrap)


def cuffed(G, start=True, end=True, depth=.03, shrink=.72):
    """fold open tube ends inward so no gap shows at a cuff"""
    def ring(a, b): c = a.mean(0); d = nz(c - b.mean(0)); return c + (a - c) * shrink - d * depth
    A = [ring(G[:, 0], G[:, 3])[:, None]] if start else []; B = [ring(G[:, -1], G[:, -4])[:, None]] if end else []
    return np.concatenate(A + [G] + B, 1)


def lodgrid(l): return [None if x is None else x[0] for x in l], [None if x is None else x[1] for x in l]


def lame_vs(n, lip=.94, extra=()):
    v = []
    for k in range(n): v += [k / n + (.0 if k == 0 else .004), (k + lip) / n]
    return sorted(v + [1.0] + list(extra))


def lame_prof(v, n, step, lip=.94):
    """shingle profile: every row leans out to its lower edge, then steps back to the next row"""
    f = np.clip(v, 0, 1 - 1e-9) * n % 1; return step * np.where(f < lip, f / lip, 1 - (f - lip) / (1 - lip))


# ------------------------------------------------------------------ painters
def p_skin(man, eye=None, brow=0., beard=0., stubble=.5, tan=(.93, .88, .82), hairtop=False, scar=False):
    img = man.skin_img
    def paint(c):
        h, w = img.shape[:2]; x, y = c.src[..., 0] * w - .5, c.src[..., 1] * h - .5
        a = np.stack([ndi.map_coordinates(img[..., k], [y, x], order=1, mode='nearest') for k in range(3)], 2) * np.asarray(tan)
        l = M.skin(c, a); n = N(c, .03); tint(l, 1 + .05 * n); p = c.pos; f = p[..., 2] > .07
        if eye is not None:
            e = man.eye[0]; X, Y = np.abs(p[..., 0]), p[..., 1]; hr = np.clip(.5 + .5 * N(c, .004, 3, stretch=(1, 1)), 0, 1)
            if brow:
                t = (X - .014) / .040; yb = e[1] + .0195 + .007 * np.sin(np.pi * np.clip(t * 1.05, 0, 1)) - .007 * t; k = smooth(.0058, .001, np.abs(Y - yb)) * smooth(-.05, .1, t) * smooth(1.08, .75, t) * f
                l = over(l, L(c, h=.0006 * hr, a=(.06, .045, .04), r=.8), np.clip(k * (.55 + .7 * hr), 0, 1) * brow)
            jaw = smooth(e[1] - .058, e[1] - .075, Y + .010 * smooth(.02, .05, X)) + smooth(.022, .014, X) * smooth(.008, .003, np.abs(Y - (e[1] - .066))) ; jaw = np.clip(jaw, 0, 1) * smooth(e[1] - .14, e[1] - .115, Y) * (p[..., 2] > .03)
            lip = smooth(.024, .020, X) * smooth(.0085, .006, np.abs(Y - (e[1] - .0745)))
            l['a'] *= (1 - np.clip(jaw * (1 - lip) * stubble * (.35 + .35 * hr), 0, .8))[..., None]
            if beard:
                k = jaw * (1 - lip) * smooth(.045, .030, X) ; l = over(l, L(c, h=.0012 * hr, a=np.array([.07, .055, .05]) * (1 + .5 * hr)[..., None], r=.85), np.clip(k * (.5 + .9 * hr), 0, 1) * beard)
            rim = np.min([np.linalg.norm(p - q, axis=2) for q in man.eye], axis=0); l['a'] *= (1 - .45 * smooth(.020, .0125, rim))[..., None]
        l['a'] *= (1 - .22 * smooth(.2, 1.8, N(c, .05)))[..., None]; return l
    return paint


def p_plain(fn, **g):
    def paint(c):
        l = fn(c); return M.grime(c, l, **g) if g else l
    return paint


def eyes(man):
    im = np.asarray(Image.open(f'{MHP}/eyes/materials/brown_eye.png').convert('RGB'), float) / 255; out = []
    for s, e in zip('LR', man.eye):
        R = .0122
        def f(u, v, e=e): a, b = (u - .5) * np.pi * 1.1, (v - .5) * np.pi * .9; return e + R * np.stack([np.sin(a) * np.cos(b), -np.sin(b), np.cos(a) * np.cos(b)], 1)
        def paint(c):
            x, y = (c.U - .5) * np.pi * 1.1 * R, (c.V - .5) * np.pi * .9 * R; r = np.hypot(x + (.0004 if s == 'L' else -.0004), y); a = np.where((r < .0056)[..., None], np.array([.13, .075, .04]) * (1.5 - .9 * smooth(.003, .0056, r))[..., None], np.array([.72, .68, .63]) * (1 - .35 * smooth(.006, .012, r))[..., None])
            a = np.where((r < .0023)[..., None], .015, a); return L(c, a=a, r=.12)
        out.append(Part('eye' + s, f, rigid('Head'), [7, 5, None, None], [6, 4, None, None], paint, dens=1.6))
    return out


# ------------------------------------------------------------------ banner
def banner(paint, x0=0.0, x1=.30, y0=2.60, y1=2.05, z=-.178, nob=False, lods=((10, 13), (6, 8), (4, 4), (2, 3)), key=0, polew=.011, top=2.64, bar=.32, woodp=None):
    import sim
    def run():
        nu, nv = 44, 80; x = np.linspace(x0 + .012, x1, nu); y = np.linspace(y0, y1, nv); G = np.stack(np.broadcast_arrays(x[:, None], y[None], z), 2).astype(float); G = np.array(G); pin = np.zeros((nu, nv)); pin[:, 0] = 1; pin[0, :] = 1 if nob else 0; pin[0, ::9] = 1
        return sim.cloth(G, None, pin, wrap=False, grow=.05, gravity=1., frames=40 + 6 * key, bend=.6, wind=(420. + 80 * key, (.15, 0., .5), 1.5), mass=.25)
    G = cached(('banner5', x0, x1, y0, y1, nob, key), run); G = ndi.gaussian_filter(G, (.8, .8, 0), mode='nearest')
    C = np.stack([np.zeros(12), np.linspace(1.235, top, 12), np.full(12, -.075 if x0 >= 0 else -.075)], 1); C[:, 2] = -.178
    bw = np.stack([np.linspace(-.02, bar, 6), np.full(6, y0 + .012), np.full(6, z)], 1)
    W = rigid('Chest'); wp = woodp or p_plain(lambda c: M.lacquer(c, a=(.055, .045, .042), wear=.25))
    P_ = [Part('flag', Tab(G, order=3), W, *lodgrid(lods), paint, back=.0025, dens=1.05),
          Part('pole', Tab(tube(C, polew, nu=32), True), W, [9, 6, 4, 4], [[0, .0001, .3, .45, .6, .9999, 1], [0, .0001, .35, .5, .9999, 1], [0, .4, 1], [0, 1]], wp, wrap=True, dens=.55, fat=[1, 1, 1.35, 1.9], axis=axisfn(C)),
          Part('bar', Tab(tube(bw, polew * .62, nu=32), True), W, [7, 5, 4, None], [[0, .0001, .9999, 1], [0, .0001, .9999, 1], [0, 1], None], wp, wrap=True, dens=.5, fat=[1, 1, 1.5, 2], axis=axisfn(bw))]
    st = spline([(0, 1.345, -.075), (0, 1.345, -.13), (0, 1.345, -.200)], 8); cup = np.stack([0 * np.arange(6.), np.linspace(1.222, 1.292, 6), np.full(6, z)], 1); ir = lambda c: M.iron(c, a=(.13, .12, .115), rust=.5)
    P_ += [Part('gattari', Tab(tube(st, .010, .022, hint=(0, 1, 0), nu=32, power=5), True), W, [9, 5, None, None], [[0, .0001, .9999, 1], [0, .0001, .9999, 1], None, None], ir, wrap=True, dens=.6),
           Part('uketsubo', Tab(tube(cup, polew * 1.6, nu=32), True), W, [9, 6, None, None], [[0, .0001, .9999, 1], [0, .0001, .9999, 1], None, None], ir, wrap=True, dens=.6),
           Part('uketsuboarm', Tab(tube(st - [0, .088, 0], .008, .016, hint=(0, 1, 0), nu=32, power=5), True), W, [7, 5, None, None], [[0, .0001, .9999, 1], [0, .0001, .9999, 1], None, None], ir, wrap=True, dens=.5)]
    return P_


# ------------------------------------------------------------------ swords
def frame(o, a, up):
    a = nz(np.asarray(a, float)); u = np.asarray(up, float); u = nz(u - a * u.dot(a)); s = np.cross(u, a); o = np.asarray(o, float)
    return lambda q: o + q[..., :1] * a + q[..., 1:2] * u + q[..., 2:3] * s


def p_tsuka(c):
    """ray skin under crossed cord wrap with diamond windows"""
    x, y = c.X / c.wm * 4, c.Y / .016; d1 = np.abs(((x + y) % 2) - 1); d2 = np.abs(((x - y) % 2) - 1); k = smooth(.42, .34, np.minimum(d1, d2)); wv = N(c, .003, 3)
    base = L(c, h=.0003 * np.clip(N(c, .003, 2), 0, 2), a=(.72, .68, .58), r=.6); cd = tint(L(c, h=.0016 + .0002 * wv - .0010 * np.minimum(d1, d2), a=(.055, .05, .05), r=.85), 1 + .2 * wv)
    return over(base, cd, k)


def p_blade(c):
    """V round the section: 0 spine .. 0.5 edge .. 1 spine; U along"""
    e = 1 - np.abs(c.V - .5) * 2; ham = .60 + .05 * np.sin(c.X * 210 + 2 * np.sin(c.X * 57)) + .03 * N(c, .01, 3); s = scan(c)
    k = smooth(ham - .05, ham + .05, e); a = np.array([.42, .44, .47])[None, None] * (1 - k[..., None]) + np.array([.70, .72, .74]) * k[..., None]
    l = L(c, h=.00004 * s, a=a, r=.20 + .14 * k + .03 * s, m=1.); l = over(l, L(c, a=(.23, .20, .19), r=.6, m=.6), .55 * smooth(1.2, 2.4, N(c, .03) + N(c, .2)))
    return over(l, L(c, a=(.30, .32, .34), r=.25, m=1.), smooth(.02, .0, np.abs(e - .33)) * .7)


def scan(c): return M.scan(c, 'Metal032', .2, 'Roughness', rot=True)


def katana(o, a, up, bind, blade=True, scab=False, grip=(-.115, .150), length=.71, wid=.034, sori=.020, lac=(.05, .035, .035), pre='k', guard=.037, dens=1.):
    """sword in the frame o + s*a; +up is the spine side. Returns parts: grip, guard, blade and/or scabbard"""
    F = frame(o, a, up); W = rigid(bind); g0, g1 = grip; out = []; q = lambda s, h=0: np.stack([s, np.broadcast_to(h, s.shape), 0 * s], 1)
    s = np.linspace(g0, g1, 16); C = F(q(s, .003 * np.cos((s - g0) / (g1 - g0) * 2 * np.pi))); upv = F(np.array([[0, 1., 0]])) - F(np.zeros((1, 3)))
    pr = 1 - .10 * np.sin(np.pi * (s - g0) / (g1 - g0))
    out.append(Part(pre + 'grip', Tab(tube(C, .0185 * pr, .0135 * pr, hint=upv[0], nu=48, power=2.6), True), W, [11, 7, 4, None], [[0, .02, .5, .98, 1], [0, .02, .98, 1], [0, .02, .98, 1], None], p_tsuka, wrap=True, dens=dens * 1.3))
    sg = np.array([g1 - .001, g1, g1 + .0025, g1 + .005, g1 + .006]); C = F(q(sg)); rr = np.array([.6, .97, 1, .97, .6]) * guard
    def tsuba(c):
        ed = np.abs(c.V - .5); l = M.iron(c, a=(.13, .12, .115), rust=.35); return over(l, M.gold(c), smooth(.10, .07, ed))
    out.append(Part(pre + 'guard', Tab(tube(C, rr, rr * .94, hint=upv[0], nu=64, power=2.5), True), W, [15, 9, 5, None], [[0, .33, .67, 1], [0, .33, .67, 1], [0, .5, 1], None], tsuba, wrap=True, dens=dens))
    t = np.linspace(0, 1, 60); s0 = g1 + .008
    if blade:
        sec = np.array([[1, 0], [.72, .0036], [-.05, .0034], [-1, 0], [-.05, -.0034], [.72, -.0036]])
        s = s0 + length * t; c0 = 4 * sori * (t ** 2 * .55 + .0 * t); w = wid / 2 * (1 - .24 * t); kis = np.clip((t - .945) / .055, 0, 1)
        G = np.zeros((60, 7, 3))
        for k in range(7):
            hh, th_ = sec[k % 6]; h = c0 + w * hh; h = np.where(hh < .9, h + (c0 + w - h) * kis ** 1.5, h); G[:, k] = F(np.stack([s, h, th_ * (1 - .25 * t) * (1 - kis)], 1))
        ex = [0, .3, .55, .78, .945, .965, .985, 1]
        out.append(Part(pre + 'blade', Tab(G), W, [ex, [0, .4, .75, .95, .98, 1], [0, .5, .94, 1], [0, .94, 1]], [7, 7, [0, 1 / 6 * 2, .5, 1 / 6 * 4, 1], [0, .5, 1]], p_blade, dens=dens * .9, fat=[1, 1, 1.4, 1.9], axis=axisfn(F(np.stack([s, c0, 0 * s], 1)), False, 'u'))); out[-1].core = 'v'

        hb = np.linspace(g1 + .004, g1 + .03, 4); out.append(Part(pre + 'habaki', Tab(tube(F(q(hb)), wid * .54, .0052, hint=upv[0], nu=48, power=4), True), W, [7, 5, None, None], [[0, .1, .9, 1], [0, .1, .9, 1], None, None], M.gold, wrap=True, dens=.6))
    if scab:
        s = np.linspace(g1 + .006, g1 + .01 + length + .025, 40); t = np.linspace(0, 1, 40); r = np.interp(t, [0, .96, 1], [1, .84, .55]); C = F(q(s, 4 * sori * t ** 2 * .55))
        def saya(c):
            l = M.lacquer(c, a=lac, wear=.35, edge=.4 * smooth(.02, 0, c.hm - c.Y), r=.22); y = c.Y; b = (np.abs(y - .012) < .012) | (y > c.hm - .045); l = over(l, M.gold(c, a=(.55, .43, .24)), b * 1.)
            for y0 in (.10, .17): 
                z = np.abs(y - y0); k = smooth(.011, .010, z); pp = np.abs((c.Y + c.X * .25) / .0055 % 1 - .5) * 2; l = over(l, tint(L(c, h=.0015 * np.sqrt(np.clip(pp, 0, 1)), a=(.80, .78, .74), r=.85, t=1.), .6 + .4 * pp), k)
            return l
        out.append(Part(pre + 'saya', Tab(tube(C, .0205 * r, .0135 * r, hint=upv[0], nu=48, power=2.8), True), W, [11, 7, 4, 4], [[0, .001, .3, .6, .95, .999, 1], [0, .001, .5, .95, 1], [0, .5, 1], [0, 1]], saya, wrap=True, dens=dens * .8, fat=[1, 1, 1.2, 1.6], axis=axisfn(C)))
    return out
