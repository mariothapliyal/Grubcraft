"""Living people for the Carrion Concord: the MakeHuman (CC0) body of ../src laid on a Concord rig, dressed with ../src's draped
cloth, and handed to the Concord kit (assets-src/units-concord/src: materials, baking, detail levels, files).
CONCORD_KIT points at that kit. Every piece is (V, F) in the game's rest pose with weights on the unit's own joints."""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); KIT = os.environ.get('CONCORD_KIT', os.path.join(HERE, '../../units-concord/src'))
import bpy                                                              # before mathutils
import numpy as np
sys.path[:0] = [os.path.join(HERE, '../src')]
import body as Bd, human as Hm                                          # ../src: 62-joint soldier rig, same rest positions
_own = {n: sys.modules.pop(n) for n in ('mats', 'rig') if n in sys.modules}      # both kits have a mats.py: keep them apart
sys.path.insert(0, KIT)
import mats, build, geo
from build import Unit, modded, decimate, log
from geo import *
import props, cloth
from PIL import Image
from scipy import ndimage as ndi
from scipy.spatial import cKDTree
P62, S62 = Bd.P, Bd.SK
FING = ('Index', 'Middle', 'Ring', 'Pinky', 'Thumb')

# ---- extra materials, and a per-point tint ('col') that multiplies any material whose name ends in '+'
mats.SPEC.update(
    face=dict(base='#ffffff', dark=None, crev='#3a1a10', crevd=.55, cdist=.008, scan=None, rough=.50, rvar=.10, bump=.2, fine=.35, finesc=420, grime=('#7a6450', .10)),
    straw=dict(base='#b79a5a', dark='#80622f', var=26, vmix=.7, crev='#2a1b0a', crevd=.95, cdist=.006, edge='#dcc58a', edged=.5, scan='Fabric045', sc=4, slum=.7, bump=.4, rough=.85, grime=('#4e3a1c', .45), fine=.7, finesc=140),
    canvas=dict(base='#94805a', dark='#645337', var=6, vmix=.8, crev='#20170c', crevd=.8, cdist=.03, edge='#bda884', edged=.45, scan='Fabric045', sc=5, slum=1.2, bump=.8, rough=.92, grime=('#3b2d1b', .6), streak=.5),
    hide=dict(base='#54402a', dark='#33251a', var=8, vmix=.8, crev='#0e0906', crevd=.85, cdist=.02, edge='#8d7452', edged=.6, scan='Leather030', sc=4, slum=1.2, bump=.6, rough=.72, grime=('#2a2014', .5), streak=.4),
    felt=dict(base='#1d1b1e', dark='#0f0e10', var=6, vmix=.8, crev='#040404', crevd=.8, cdist=.02, edge='#4d4744', edged=.6, scan='Fabric030', sc=8, slum=.8, bump=.35, rough=.9, grime=('#4a4031', .4)),
    feather=dict(base='#566b38', dark='#2c3d1e', var=40, vmix=.7, crev='#0b1407', crevd=.9, cdist=.01, edge='#8d9a63', edged=.5, scan=None, rough=.7, bump=.6, fine=.8, finesc=200),
    lace=dict(base='#d9d3c2', dark='#b0a688', var=14, vmix=.6, crev='#4a3f2c', crevd=.85, cdist=.014, edge='#f0ebdd', edged=.4, scan='Fabric045', sc=9, slum=.8, bump=.5, rough=.85, grime=('#857452', .35)))
mats.SPEC['hair']['bump'] = .5
_make, _link, _cur = mats.make, build.link, [None]


def make(name, use_rco=True, **over):
    if not name.endswith('+'): return _make(name, use_rco, **over)
    key = 'CC_' + name + '_r'
    if key in bpy.data.materials and key in mats.SOCK: return bpy.data.materials[key]
    mats.SPEC[name] = mats.SPEC[name[:-1]]; m = _make(name, use_rco, **over); s = mats.SOCK[key]; nt = s['nt']; N, L = nt.nodes, nt.links
    x = N.new('ShaderNodeMix'); x.data_type = 'RGBA'; x.blend_type = 'MULTIPLY'; x.inputs[0].default_value = 1; a = N.new('ShaderNodeAttribute'); a.attribute_name = 'col'; L.new(a.outputs['Color'], x.inputs[7])
    if hasattr(s['color'], 'links'): L.new(s['color'], x.inputs[6])
    else: x.inputs[6].default_value = (*s['color'][:3], 1)
    s['color'] = x.outputs[2]; b = s['bsdf'].node; L.new(x.outputs[2], b.inputs['Base Color']); return m


def link(m, name='o'):
    if name == 'hi':
        c = np.concatenate([p.get('col') if p.get('col') is not None else np.ones((len(p['V']), 3)) for p in _cur[0].parts]); a = m.attributes.new('col', 'FLOAT_VECTOR', 'POINT'); a.data.foreach_set('vector', c.astype('f4').ravel())
    return _link(m, name)


mats.make = make; build.link = link
lin = lambda c: np.where(np.asarray(c) <= .04045, np.asarray(c) / 12.92, ((np.asarray(c) + .055) / 1.055) ** 2.4)


class U2(Unit):
    def __init__(self, *a, **k): super().__init__(*a, **{'res': int(os.environ.get('RES', 2048)), 'budget': (22500, 8300, 2100, 420), **k}); _cur[0] = self

    def add(self, name, m, mat, bone, tri=None, col=None, single=False, **k):
        super().add(name, m, mat, bone, tri, **k); p = self.parts[-1]; p['single'] = single
        if col is not None:
            if len(p['V']) != len(col): i = cKDTree(m[0]).query(p['V'])[1]; col = col[i]
            p['col'] = np.asarray(col, float)

    def sided(self, v, f, u, p, L):
        return [(v, f, u, p['bone'])] if p.get('single') else super().sided(v, f, u, p, L)      # cloth whose inside is never seen: no back, nothing to poke through in a bend


def outward(V, F, c=None):
    """turn an open sheet so that most of it faces away from its middle"""
    V = np.asarray(V, float); f = np.array([q[:3] for q in F]); c = V.mean(0) if c is None else np.asarray(c); n = np.cross(V[f[:, 1]] - V[f[:, 0]], V[f[:, 2]] - V[f[:, 0]]); return (V, F) if (n * (V[f].mean(1) - c)).sum() > 0 else (V, [tuple(q)[::-1] for q in F])


def axial(V, F):
    """the same for a tube-like sheet: away from the middle of each slice"""
    V = np.asarray(V, float); f = np.array([q[:3] for q in F]); d = np.linalg.svd(V - V.mean(0), full_matrices=False)[2][0]; C = V[f].mean(1) - V.mean(0); C -= (C @ d)[:, None] * d; n = np.cross(V[f[:, 1]] - V[f[:, 0]], V[f[:, 2]] - V[f[:, 0]]); return (V, F) if (n * C).sum() > 0 else (V, [tuple(q)[::-1] for q in F])


def along(d):
    """rotation that turns a weapon modelled up the y axis to lie along d, its flat side as rx(90) would leave it"""
    y = nz(np.asarray(d, float)); x = nz(np.array([1., 0, 0]) - y * y[0]); return np.stack([x, y, np.cross(x, y)], 1)


class Folk:
    def __init__(self, U, vid, shape, skin, tan=(1, 1, 1)):
        Bd.BODY[vid] = shape; self.U = U; self.rig = U.rig; self.img = lin(np.asarray(Image.open(f'{Hm.MHP}/skins/{skin}').convert('RGB'), float) / 255) * np.asarray(tan); self.m = Hm.Man(vid, None); self.hold = {}
        n = len(self.rig.names); T = np.zeros((62, n))
        for a, i in S62.i.items():
            t = a if a in self.rig.i else ('Wrist.' + a[-1] if a.startswith(FING) else None)
            if t is None: raise SystemExit('no joint for ' + a)
            T[i, self.rig.i[t]] = 1
        self.T = T; self.eye = np.array(self.m.eye)

    def wt(self, region=None, k=6): f = self.m.skinw(region, k=k); return lambda V: f(np.asarray(V)) @ self.T

    # ---- how the clips hold things
    def grip(self, s, bone, p, d, clip, u=0.0, a=.088, b=.030, thumb=1):
        """close hand s round the line (p, d) fixed to `bone` (rest space) as `clip` holds it"""
        r = self.rig; M = r.pose(clip, u) @ r.ibm; iw = np.linalg.inv(M[r.i['Wrist.' + s]]); la = M[r.i['LowerArm.' + s]]; mul = lambda A, q: (A @ [*q, 1])[:3]; T = iw @ M[r.i[bone]]
        Q = mul(T, p); l = nz(T[:3, :3] @ np.asarray(d, float)) * thumb; E = mul(iw @ la, r.P['LowerArm.' + s]); f = nz(Q - E); f = nz(f - l * np.dot(f, l)); u_ = np.cross(f, l) if s == 'L' else np.cross(l, f); t = np.arctan2(b, a); f, u_ = f * np.cos(t) + u_ * np.sin(t), u_ * np.cos(t) - f * np.sin(t)
        W = Q - f * a + u_ * b; back = np.linalg.inv(la) @ np.linalg.inv(iw); self.hold[s] = dict(W=W, F=np.stack([f, l, u_], 1), Fa=mul(back, W), l=back[:3, :3] @ l); log('grip', s, 'elbow to wrist', round(float(np.linalg.norm(self.hold[s]['Fa'] - r.P['LowerArm.' + s])), 3))

    def armfix(self, V, s):
        """bend a rest-pose forearm (or sleeve) so that it ends at the gripping hand"""
        if s not in self.hold: return V
        V = np.asarray(V, float).copy(); sx = 1 if s == 'L' else -1; E = P62['LowerArm.' + s]; hw = np.array([sx * .618, 1.436, .084]); Fa = self.hold[s]['Fa']; on = V[:, 0] * sx > abs(E[0]); D, G = hw - E, Fa - E; L = np.linalg.norm(D); D, G_ = D / L, nz(G)
        v = np.cross(D, G_); c = D @ G_; K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); R = np.eye(3) + K + K @ K / (1 + c); z = R @ [0, 0, 1.]; z = nz(z - G_ * (z @ G_)); l = self.hold[s]['l']; l = nz(l - G_ * (l @ G_)); an = np.degrees(np.arctan2(np.cross(z, l) @ G_, z @ l))
        X = V[on] - E; t = (X @ D) / L; k = np.clip(t / .25, 0, 1)[:, None]; k = k * k * (3 - 2 * k); side = X - np.outer(t * L, D); tw = np.radians(an) * np.clip(t, 0, 1.2)
        q = side @ R.T; q = q * np.cos(tw)[:, None] + np.cross(G_, q) * np.sin(tw)[:, None]; V[on] = V[on] * (1 - k) + (E + np.outer(t, G) + q) * k; return V

    # ---- skin
    def sub(self, mask, n=1, off=0.0, fn=None):
        """body faces inside mask, subdivided n times; returns V, F, colour from the skin photo"""
        m = self.m; keep = mask[m.F].all(1); us = np.unique(m.F[keep]); re = np.full(len(m.V), -1); re[us] = np.arange(len(us)); V = (m.V + m.Nv * off)[us]
        if fn: V = fn(V, us)
        v, f, uv = modded(V, re[m.F[keep]], [('SUBSURF', dict(levels=n))] if n else [], uv=m.r.VT[m.FT[keep]].reshape(-1, 2)); vu = np.zeros((len(v), 2)); vu[f.ravel()] = uv.reshape(-1, 2)
        h, w = self.img.shape[:2]; c = np.stack([ndi.map_coordinates(self.img[..., k], [(1 - vu[:, 1]) * h - .5, vu[:, 0] * w - .5], order=1, mode='nearest') for k in range(3)], 1); return v, f, c

    def head(self, tri=2300, beard=0, stubble=.4, brow=1, low=1.455, age=0, hairc=(.05, .035, .028)):
        """head and neck; stubble, brows and a tanned grime painted on"""
        m = self.m; V, F, C = self.sub((m.headw > .5) & (m.V[:, 1] > low), 2); V, F = soften(V, F, 25); e = self.eye[0]; X, Y = np.abs(V[:, 0]), V[:, 1]; front = V[:, 2] > .07; st = lambda a, b, x: smooth(x, a, b); n = fbm(V, 260, 2, 4) * .5 + .5
        jaw = np.clip(st(-(e[1] - .060), -(e[1] - .075), -Y - .010 * st(.02, .05, X)) + st(-.022, -.014, -X) * st(-.008, -.003, -np.abs(Y - (e[1] - .066))), 0, 1) * st(e[1] - .15, e[1] - .12, Y) * (V[:, 2] > .035); lip = st(-.025, -.020, -X) * st(-.0085, -.006, -np.abs(Y - (e[1] - .0745))); self.jaw = lambda V: 0
        C = C * (1 - np.clip(jaw * (1 - lip) * stubble * (.6 + .5 * n), 0, .85))[:, None]
        t = (X - .012) / .042; yb = e[1] + .0195 + .007 * np.sin(np.pi * np.clip(t * 1.05, 0, 1)) - .008 * t; k = st(-.0068, -.0015, -np.abs(Y - yb)) * st(-.05, .1, t) * st(-1.08, -.75, -t) * front * brow; C = C * (1 - np.clip(k * (.45 + .8 * n), 0, .93))[:, None] + np.array(hairc)[None] * np.clip(k * (.45 + .8 * n), 0, .93)[:, None] * .6
        rim = np.min([np.linalg.norm(V - q, axis=1) for q in self.eye], 0); C = C * (1 - .5 * st(-.020, -.0125, -rim))[:, None]
        self.U.add('Head', (V, F), 'face+', self.wt(m.headw > .3), tri, col=C, dens=1.7, imp=1.8, g2=('head', 'hull', 90), g3=('head', 'hull', 26))
        for s, q in zip('LR', self.eye):
            b = ball((0, 0, 0), .0122, 20, 14); a = nz(b[0]); r = np.hypot(a[:, 0], a[:, 1]) * .0122; r = np.where(a[:, 2] > 0, r, 1); c = np.where((r < .0056)[:, None], [.16, .085, .04], [.80, .76, .70]); c = np.where((r < .0026)[:, None], .01, c); self.U.add('Eye' + s, (b[0] + q, b[1]), 'eye+', 'Head', 46, col=c, dens=1.3, g2=('drop',), g3=('drop',))

    def hair(self, tri=700, off=.010, top=None, fringe=.052, back=.075, mat='hair', side=True):
        """a cap of hair over the scalp, thick and stranded; top: cut away above that height (under a hat)"""
        m = self.m; e = self.eye[0]; V = m.V; hl = np.where(V[:, 2] > .085, e[1] + fringe, np.where(V[:, 2] > .035, e[1] + .008 if side else e[1] + fringe, e[1] - back)); ear = (np.abs(V[:, 0]) > .073) & (V[:, 2] > .02) & (V[:, 2] < .075) & (V[:, 1] < e[1] + .022); mask = (m.headw > .5) & (V[:, 1] > hl) & ~ear
        if top: mask &= V[:, 1] < top
        v, f, _ = self.sub(mask, 2, off); s = np.arctan2(v[:, 0], v[:, 2] - .04); q = np.stack([s * 26, v[:, 1] * 9, v[:, 2] * 4], 1); d = nz(v - [0, e[1], .045]); v = v + d * (.0065 * fbm(q, 1, 3, 3))[:, None]; self.U.add('Hair', (v, f), mat, 'Head', tri, sheet=True, th=.006, dens=1.1, g2=('head', 'hull', 90), g3=('head', 'hull', 26))

    def beard(self, tri=300, off=.007, low=.150, up=.066, wide=.062, mat='hair', tache=True):
        m = self.m; e = self.eye[0]; V = m.V; X = np.abs(V[:, 0]); y = V[:, 1]; lip = (X < .026) & (np.abs(y - (e[1] - .0755)) < .010); mk = (m.headw > .4) & (X < wide) & (V[:, 2] > .075) & (y < e[1] - up) & (y > e[1] - low) & ~lip
        v, f, _ = self.sub(mk, 2, 0); X, y = np.abs(v[:, 0]), v[:, 1]; k = smooth(wide - .004 - X, 0, .020) * smooth(e[1] - up - .002 - y, 0, .016 if up > .06 else .008) * smooth(y - (e[1] - low + .004), 0, .03) * smooth(np.hypot(X / 2.6, y - (e[1] - .0755)) - .0095, 0, .006)
        q = np.stack([v[:, 0] * 260, v[:, 1] * 40, v[:, 2] * 90], 1); v = v + nz(v - [0, e[1] - .05, .06]) * (-.003 + k * (off + .004) + k * .0055 * fbm(q, 1, 3, 5))[:, None]; self.U.add('Beard', (v, f), mat, 'Head', tri, sheet=True, th=.005, dens=1.1, g2=('head', 'hull', 90), g3=('head', 'hull', 26))

    def tache(self, w=.040, r=.0055, curl=.010, mat='hair'):
        e = self.eye[0]; z = float(self.m.V[(np.abs(self.m.V[:, 0]) < .006) & (np.abs(self.m.V[:, 1] - (e[1] - .060)) < .005)][:, 2].max()); ms = []
        for s in (-1, 1): ms.append(tube(bez([(s * .002, e[1] - .0605, z + .001), (s * w * .4, e[1] - .063, z - .001), (s * w * .8, e[1] - .073, z - .012), (s * w * 1.12, e[1] - .073 + curl, z - .020)], 12), np.interp(np.linspace(0, 1, 12), [0, .35, 1], [r * .9, r, .001]), 8, flat=.8))
        V, F = join(*ms); V = V + nz(V - V.mean(0)) * (.0012 * fbm(V * [1, 4, 1], 300, 2, 2))[:, None]; self.U.add('Tache', (V, F), mat, 'Head', 110, dens=1.1, g3=('drop',))

    def hand(self, s, tri=620, mat='face+', curl=(52, 86, 48), thumb=(38, 30, 34), off=0.0, scale=1.0, cut=.590, name='Hand'):
        """the hand, closed into a fist and moved to where the clips hold it"""
        m = self.m; sx = 1 if s == 'L' else -1; hw = np.array([sx * .618, 1.436, .084]); f1 = nz(P62['Middle2.' + s] - hw); l1 = nz(np.array([0, 0, 1.]) - f1 * f1[2]); u1 = np.cross(f1, l1) if s == 'L' else np.cross(l1, f1); F1 = np.stack([f1, l1, u1], 1); G = {}
        for k, fi in enumerate(FING[:4]):
            M = np.eye(4)
            for q, j in enumerate('234'):
                a = curl[q] * (1 + .05 * k * (q == 0)); p = (M @ [*P62[f'{fi}{j}.{s}'], 1])[:3]; R = np.eye(4); R[:3, :3] = aa(np.cross(f1, -u1), a); T = np.eye(4); T[:3, 3] = p; T2 = np.eye(4); T2[:3, 3] = -p; M = T @ R @ T2 @ M; G[fi + j] = M
        p1 = P62['Thumb2.' + s] * .45 + hw * .55 + [0, 0, .01]; M = np.eye(4); ax = nz(np.cross(f1, -u1))
        for q, (j, p) in enumerate((('1', p1), ('2', P62['Thumb2.' + s]), ('3', P62['Thumb3.' + s]))):
            p = (M @ [*p, 1])[:3]; R = np.eye(4); R[:3, :3] = aa(f1 * (1 if s == 'L' else -1) * -1, thumb[0]) @ aa(ax, 12) if q == 0 else aa(nz(ax * .75 - l1 * 0 + u1 * (-.65 if s == 'L' else .65)), thumb[q]); T = np.eye(4); T[:3, 3] = p; T2 = np.eye(4); T2[:3, 3] = -p; M = T @ R @ T2 @ M; G['Thumb' + j] = M
        W = m.W; V = m.V + m.Nv * off; H = np.c_[V, np.ones(len(V))]; out = np.zeros_like(V); tot = np.zeros(len(V))
        for n, i in S62.i.items():
            if n[-2:] != '.' + s: continue
            b = n[:-2]
            if b.startswith(FING) or b in ('Wrist', 'LowerArm'): M = G.get(b, np.eye(4)); w = W[:, i]; out += w[:, None] * (H @ M.T)[:, :3]; tot += w
        ok = (tot > .95) & (V[:, 0] * sx > cut); V2 = out / np.maximum(tot, 1e-6)[:, None]; h = self.hold[s]; loc = (V2 - hw) @ F1 * scale; pos = loc @ h['F'].T + h['W']
        self.placed = pos; keep = ok
        v, f, c = self.sub(keep, 1, 0, lambda _, us: pos[us]); self.U.add(name + s, (v, f), mat, 'Wrist.' + s, tri, col=c if mat == 'face+' else None, dens=1.2, g2=('hand' + s, 'hull', 34), g3=('hand' + s, 'hull', 12))

    def forearm(self, s, tri=300, x0=.36, x1=.628, mat='face+', off=0.0, name='Arm'):
        m = self.m; sx = 1 if s == 'L' else -1; mk = (m.arm > .5) & (m.V[:, 0] * sx > x0) & (m.V[:, 0] * sx < x1); v, f, c = self.sub(mk, 1, off); w = self.wt(m.arm > .5); v2 = self.armfix(v, s); tr = cKDTree(v2)
        def wf(X):
            i = tr.query(X)[1]; W = np.zeros((len(X), len(self.rig.names))); t = smooth(v[i, 0] * sx, .30, .37); W[:, self.rig.i['LowerArm.' + s]] = t; W[:, self.rig.i['UpperArm.' + s]] = 1 - t; return W
        self.armw = getattr(self, 'armw', {}); self.U.add(name + s, (v2, f), mat, wf, tri, col=c if mat == 'face+' else None, dens=1.0, g2=(name + s, 'prism', 6), g3=(name + s, 'prism', 3))

    # ---- clothes
    def sleeve(self, s, mat, x1=.41, x0=.150, r0=.090, r1=.060, grow=.12, tri=760, cuffmat=None, name='Sleeve', imp=1.2, cuffw=.045):
        """draped sleeve to x1 along the arm, with a turned-back cuff"""
        p = self.m.sleeve(s, None, x0=x0, x1=x1, r0=r0, r1=r1, grow=grow, cuff=False); G = p.f.G[4:-5]; sx = 1 if s == 'L' else -1; V, F = grid(G.transpose(1, 0, 2), True); V, F = axial(V, F); raw = V.copy(); V = self.armfix(V, s); tr = cKDTree(V); m = self.m; base = m.skinw(m.arm > .3)
        i = self.rig.i
        def wf(X):
            q = raw[tr.query(X)[1]]; W = base(q) @ self.T; x = q[:, 0] * sx; w = W[:, i['Wrist.' + s]].copy(); W[:, i['Wrist.' + s]] = 0; W[:, i['LowerArm.' + s]] += w; return W
        self.sw = getattr(self, 'sw', {}); self.sw[s] = wf; self.U.add(name + s, (V, F), mat, wf, int(tri * 1.5), sheet=True, imp=imp * 1.4, single=bool(cuffmat))
        if cuffmat:
            t = np.linspace(0, 2 * np.pi, 40, endpoint=False); c = G[:, -1].mean(0); R0 = np.linalg.norm(G[:, -1] - c, axis=1).mean() + .004; pr = [(-.036, -.022), (-.018, -.020), (-.006, -.014), (-.002, -.002), (.003, .004), (.007, .002), (.010, -cuffw * .35), (.011, -cuffw * .7), (.007, -cuffw), (-.004, -cuffw + .002)]
            C = np.array([[(c[0] + sx * dx, c[1] + np.cos(a) * (R0 + dr), c[2] + np.sin(a) * (R0 + dr)) for a in t] for dr, dx in pr]); V, F = grid(C, True); V = V + nz((V - c) * [0, 1, 1]) * (.004 * fbm(V, 28, 3, 7))[:, None]; V, F = axial(V, F); rawc = V.copy(); V = self.armfix(V, s); tc = cKDTree(V)
            def wc(X): W = np.zeros((len(X), len(self.rig.names))); W[:, i['LowerArm.' + s]] = 1; return W
            self.U.add('Cuff' + s, (V, F), cuffmat, wc if x1 > .36 else wf, 260, mods=[('SUBSURF', dict(levels=1))], dens=1.0, g3=('drop',))
        return wf

    def shirt(self, mat, off=.012, low=.93, tri=2200, arm=.200, fold=.007, name='Shirt', neck=1.462, imp=1.3, seed=1, relax=14):
        """cloth over the trunk and shoulder ends: the body pushed out, relaxed, with hanging folds"""
        m = self.m; mk = (m.V[:, 1] > low - .02) & (m.V[:, 1] < neck) & (np.abs(m.V[:, 0]) < arm) & (m.headw < .75) & ((m.arm < .5) | (m.V[:, 1] > 1.2)); v, f, _ = self.sub(mk, 1, off); v, f, _ = modded(v, f, [('SMOOTH', dict(factor=.5, iterations=relax)), ('SUBSURF', dict(levels=1))]); v, f = soften(v, f)
        d = nz((v - [0, 0, .035]) * [1, .15, 1]); a = np.arctan2(v[:, 0], v[:, 2] - .035); h = 1.0 - smooth(v[:, 1], 1.18, 1.44) * .55; n = fbm(np.stack([a * 2.6 + v[:, 1] * 1.2, v[:, 1] * 2.2, 0 * a], 1), 1, 4, seed); v = v + d * ((off * .35 + fold * n * h * 2.0))[:, None]; v = v - m_near(m, v) * (.012 * smooth(np.abs(v[:, 0]), arm - .035, arm - .008) * smooth(v[:, 1], 1.22, 1.30))[:, None]; self.trunk = (v, f); self.U.add(name, (v, f), mat, self.wt(m.arm < .8), int(tri * 1.4), sheet=True, imp=imp * 1.4, single=True); return v, f

    def ring(self, name, ys, prof, mat, bone, tri=300, thr=None, n=96, zc=.035, th=None, sheet=False, mods=(), fold=0, amp=0, dens=1.0, top=None, **k):
        """a band or panel that follows the trunk: ys (n rows, top to bottom), prof(a, t) = distance off the skin, thr = compass range"""
        m = self.m
        if not hasattr(m, 'trunkR'): m.shell('x', (1.4, 1.0), (-3, 3), lambda u, v: 0 * u, None, None, 3, 3)
        full = thr is None; a = np.linspace(-np.pi, np.pi, n, endpoint=False) if full else np.linspace(thr[0], thr[1], n); rows = []
        for t in np.linspace(0, 1, ys[2]):
            y = ys[0] + (ys[1] - ys[0]) * t + (top(a) * (1 - t) if top else 0); r = m.trunkR(a, np.broadcast_to(np.maximum(y, .90), a.shape)) + prof(a, t); r = r + amp * fold_noise(a, t, fold) if amp else r; rows.append(np.stack([np.sin(a) * r, np.broadcast_to(y, a.shape), zc + np.cos(a) * r], 1))
        V, F = grid(np.array(rows), full); V, F = outward(V, F, (0, V[:, 1].mean(), zc)); self.U.add(name, (V, F), mat, bone, tri, mods=list(mods), sheet=sheet, dens=dens, **({'th': th} if th else {}), **k); return V, F

    def trousers(self, mat, y1=.36, r0=.118, rk=.100, r1=.075, grow=.12, tri=900, waist=.28):
        for s in 'LR':
            p = self.m.trousers(s, None, y1=y1, r0=r0, rk=rk, r1=r1, grow=grow); G = p.f.G[4:-5][:, :-1].copy(); k_ = smooth(G[..., 1], .74, .92)[..., None]; c_ = np.array([.082 * (1 if s == 'L' else -1), 0, .035]); G = np.where(True, G - (G - c_) * [1, 0, 1] * k_ * waist, G); V, F = grid(G.transpose(1, 0, 2), True); V, F = axial(V, F); sx = 1 if s == 'L' else -1; w = self.m.legw(sx)
            def wf(X, w=w, s=s): W = w(X) @ self.T; k = self.rig.i['Foot.' + s]; W[:, self.rig.i['LowerLeg.' + s]] += W[:, k]; W[:, k] = 0; return W
            self.U.add('Trouser' + s, (V, F), mat, wf, int(tri * 1.5), sheet=True, imp=1.6, single=True)

    def boots(self, mat='leather', top=.40, r=.068, cuff=True, sole='leather_dark', tri=700, heel=.022, toe=1.0, shaft=True, name='Boot', lames=False):
        for s in 'LR':
            sx = 1 if s == 'L' else -1; x = .1215 * sx; zs = np.array([-.052, -.046, -.030, 0, .03, .07, .11, .15, .19, .222, .240, .246]); w = np.array([.012, .024, .033, .036, .036, .040, .047, .050, .047, .036, .020, .006]); h = np.array([.055, .085, .105, .118, .118, .098, .080, .070, .062, .054, .044, .034]); h[-4:] *= toe; b0 = heel * smooth(-zs, -.10, -.02) + .010; t = np.linspace(0, 2 * np.pi, 28, endpoint=False); out = x + sx * .010 * np.sin(np.clip((zs + .05) / .29, 0, 1) * np.pi)
            R = [np.stack([o + np.sign(np.sin(t)) * np.abs(np.sin(t)) ** .8 * ww, b + (hh - b) * (.5 + .5 * np.sign(np.cos(t)) * np.abs(np.cos(t)) ** .7), np.full(28, z)], 1) for z, ww, hh, b, o in zip(zs, w, h, b0, out)]; ms = [loft(R)]
            if shaft:
                y = np.linspace(.055, top, 16); rr = np.interp(y, [.05, .12, .2, .3, .4], [.046, .044, .052, .064, .068]) * r / .068; cz = np.interp(y, [.05, .12, .3, .4], [.004, .012, .022, .030]); rr = rr + .0035 * np.sin(y * 95) * smooth(-y, -.24, -.10); ms.append(loft([np.stack([x + np.sin(t) * q, np.full(28, yy) + (.012 * np.cos(t) if yy == top else 0), c + np.cos(t) * q * 1.08], 1) for yy, q, c in zip(y, rr, cz)]))
            V, F = join(*ms); wf = lambda X, s=s: (lambda k: self.U.w(**{'Foot.' + s: k, 'LowerLeg.' + s: 1 - k}))(smooth(-X[:, 1], -.155, -.085))
            V, F, _ = modded(V, F, [('REMESH', dict(mode='VOXEL', voxel_size=.0045)), ('SMOOTH', dict(factor=.5, iterations=7))]); V = V + (nz(V - [x, .02, V[:, 2].mean()]) * [1, 1, 0] * (.0055 * ((V[:, 2] / .030) % 1))[:, None] if lames else 0) + nz(V - [x, .1, .05]) * ((.0022 if not lames else 0) * fbm(V, 26, 3, 3))[:, None] * smooth(V[:, 1], .02, .06)[:, None]; self.U.add(name + s, (V, F), mat, wf, tri, imp=1.1, g3=(name + s, 'hull', 16))
            o = [np.stack([oo + np.array([-1, 1]) * (ww + .004), [yy, yy], [z, z]], 1) for z, ww, oo, yy in zip(zs, w, out, 0 * zs)]; L = [q[0] for q in o] + [q[1] for q in o[::-1]]; L = np.array(L); up = L.copy(); up[:, 1] = np.interp(L[:, 2], zs, b0) + .006; lo = L.copy(); lo[:, 1] = np.where(L[:, 2] > .035, 0.0, 0) + np.where((L[:, 2] > .02) & (L[:, 2] < .075), .010, 0); lo[:, 1] += .010 * smooth(L[:, 2], .19, .25)
            self.U.add('Sole' + s, loft([lo, up]), sole, 'Foot.' + s, 150, mods=[('BEVEL', dict(width=.002, segments=1, limit_method='ANGLE'))], g2=('Sole' + s, 'hull', 14), g3=('drop',))
            if cuff and shaft:
                pr = [(.002, .012), (.008, .014), (.014, .008), (.017, -.018), (.018, -.048), (.012, -.052), (.004, -.046)]; C = np.array([[(x + np.sin(a) * (rr[-1] + dr), top + dy - .010 * np.cos(a), cz[-1] + np.cos(a) * (rr[-1] + dr) * 1.08) for a in t] for dr, dy in pr]); V, F = grid(C, True); V = V + nz((V - [x, 0, cz[-1]]) * [1, 0, 1]) * (.004 * fbm(V, 22, 2, 4 + sx))[:, None]; V, F = axial(V, F); self.U.add('BootCuff' + s, (V, F), mat, 'LowerLeg.' + s, 200, mods=[('SUBSURF', dict(levels=1))], g3=('drop',))


def mend(U, *names):
    """turn closed bits that were built inside out (the kit's lantern)"""
    from scipy.sparse import coo_matrix; from scipy.sparse.csgraph import connected_components
    for p in U.parts:
        if not p['name'].startswith(names): continue
        V, F = p['V'], np.asarray(p['F']).copy(); q = np.unique(np.round(V, 6), axis=0, return_inverse=True)[1].ravel(); G = q[F]; lab = connected_components(coo_matrix((np.ones(len(F) * 2), (np.r_[G[:, 0], G[:, 1]], np.r_[G[:, 1], G[:, 2]])), (q.max() + 1,) * 2), False)[1][G[:, 0]]
        for k in np.unique(lab):
            i = lab == k; c = V[F[i]].mean((0, 1))
            if np.einsum('ij,ij->i', V[F[i, 0]] - c, np.cross(V[F[i, 1]] - c, V[F[i, 2]] - c)).sum() < 0: F[i] = F[i][:, ::-1]
        p['F'] = F


def m_near(m, V): return m.Nv[cKDTree(m.V).query(V)[1]]      # skin direction under each point


def fold_noise(a, t, freq, seed=2): return fbm(np.stack([np.sin(a) * freq, np.full(len(a), t * .6), np.cos(a) * freq], 1), 1, 3, seed)


def soften(V, F, it=12, amt=.5):
    """relax only the open edges of a cut sheet, so that a cut across triangles reads as a sewn edge"""
    V = np.asarray(V, float).copy(); F = np.asarray(F); e = np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]]); s = {tuple(q) for q in e}; b = np.array([q for q in s if q[::-1] not in s]); n = np.zeros(len(V)); np.add.at(n, b[:, 0], 1); np.add.at(n, b[:, 1], 1); on = n > 0
    for _ in range(it):
        A = np.zeros_like(V); np.add.at(A, b[:, 0], V[b[:, 1]]); np.add.at(A, b[:, 1], V[b[:, 0]]); V[on] = V[on] * (1 - amt) + A[on] / n[on, None] * amt
    return V, F


def band(U, name, pts, w, mat, bone, tri=200, up=None, puff=0.0, seed=0, sheet=True, th=.004, n=9, **k):
    """a flat strap or ribbon along a path; up(i, p) = the direction its face looks"""
    P = np.asarray(pts, float); T = np.gradient(P, axis=0); w = np.broadcast_to(w, len(P)); rows = []
    for i, (p, t) in enumerate(zip(P, T)): o = nz(up(i, p)); x = nz(np.cross(t, o)); o = np.cross(x, nz(t)); e = np.linspace(-1, 1, n); rows.append(p + x * (e * w[i])[:, None] - o * (.12 * w[i] * e ** 2)[:, None])
    V, F = grid(np.array(rows)); f = F[len(F) // 2]; o = nz(up(len(P) // 2, P[len(P) // 2])); F = F if np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) @ o > 0 else [q[::-1] for q in F]
    if puff: V = V + np.stack([fbm(V, 24, 2, seed + q) for q in range(3)], 1) * puff
    U.add(name, (V, F), mat, bone, tri, sheet=sheet, th=th, **k); return V, F


def buckle(U, name, c, R, bone, s=(.05, .044), mat='brass'):
    w, h = s; m = join(box((0, h / 2, 0), (w, .008, .007)), box((0, -h / 2, 0), (w, .008, .007)), box((w / 2, 0, 0), (.008, h, .007)), box((-w / 2, 0, 0), (.008, h, .007)), box((.004, 0, .004), (w * .9, .005, .005))); U.add(name, tf(m, R, c), mat, bone, 110, mods=[('BEVEL', dict(width=.0015, segments=1, limit_method='ANGLE'))], g2=('drop',), g3=('drop',))
