"""Shared dress of the Concord's living men (Crossbow Auditors, Debt Collectors): black coat, ruff, hats, sash. On the soldiers' kit
(assets-src/units-hd/concord/folk.py, FOLK_KIT overrides its folder) and the Concord materials (CONCORD_KIT)."""
import os, sys
H = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.environ.get('FOLK_KIT', os.path.join(H, '../units-hd/concord')))
os.environ.setdefault('CONCORD_KIT', os.path.join(H, '../units-concord/src'))
from folk import *
import inspect, textwrap


class U3(U2):
    """U2 whose shadow map is made in the held pose, not with the arms out and a rider standing in his horse"""
    clip = None
    def aov(self, p):
        if not self.clip: return p['v']
        if not hasattr(self, '_M'): self._M = self.rig.pose(self.clip, 0) @ self.rig.ibm
        W = self.weights(p['bone'], p['v']); return np.einsum('nj,jab,nb->na', W, self._M, np.c_[p['v'], np.ones(len(p['v']))])[:, :3]


_s = textwrap.dedent(inspect.getsource(Unit.bake)); assert _s.count("allv.append(p['v'])") == 1
_g = dict(vars(build)); exec(_s.replace("allv.append(p['v'])", "allv.append(self.aov(p))"), _g)
def _level(self, L):
    """the kit's levels, asked again for less until the count is really met"""
    b = list(self.budget); goal = b[L]; tally = {}
    def sided(v, f, u, p, L): r = Unit.sided(self, v, f, u, p, L); tally[p['name']] = sum(len(x[1]) for x in r); return r
    def proxy(ps, kind, n): r = Unit.proxy(self, ps, kind, n); tally[ps[0]['name']] = sum(len(x[1]) for x in r); return r
    self.sided, self.proxy = sided, proxy
    for _ in range(6):
        out = Unit.level(self, L); n = sum(len(x[1]) for x in out)
        if L == 0 or n <= goal * 1.12: break
        self.budget = [x if i != L else max(int(x * .72), 80) for i, x in enumerate(self.budget)]
    print('level', L, n, sorted(tally.items(), key=lambda x: -x[1])[:16] if L == 2 else '', flush=True); self.budget = tuple(b); return out


U3.level = _level
U3.bake = lambda self, *a: (_g.update(link=build.link), _g['bake'](self, *a))[1]


def up(F, V, d, k=None):
    """turn a sheet so that face k (the middle one) looks along d"""
    f = F[len(F) // 2 if k is None else k]; return F if np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) @ np.asarray(d, float) > 0 else [q[::-1] for q in F]


def on_trunk(M, a, y, off):
    """points off the dressed trunk at compass angle a (0 = front) and height y"""
    if not hasattr(M.m, 'trunkR'): M.m.shell('x', (1.4, 1.0), (-3, 3), lambda u, v: 0 * u, None, None, 3, 3)
    a, y = np.asarray(a, float), np.asarray(y, float); r = M.m.trunkR(a, np.clip(y, .90, 1.44)) + off; return np.stack([np.sin(a) * r, y, .035 + np.cos(a) * r], 1)


def skirts(U, M, y0, y1, flare, mat='wool', legs=.85, slit=(.10, .12), tri=700, hem=.012, wf=None, amp=.014, fold=4, wave=.012, **k):
    """two coat skirts, open in front and behind, with a turned hem"""
    wf = wf or (lambda X: (lambda k, l: U.w(Hips=1 - k, **{'UpperLeg.L': k * l, 'UpperLeg.R': k * (1 - l)}))(smooth(-X[:, 1], -(y0 - .08), -(y0 - .30)) * legs, smooth(X[:, 0], -.06, .06)))
    for s, t in (('L', (slit[0], np.pi - slit[1])), ('R', (-np.pi + slit[1], -slit[0]))):
        M.ring('Skirt' + s, (y0, y1, 26), lambda a, t: .024 + flare * t ** .85 + wave * t * np.sin(8 * a + 2 * np.sin(2 * a)) + .008 * (t > .97), mat, wf, tri, thr=t, sheet=True, amp=amp, fold=fold, n=80, imp=1.4, th=.010, **k)


def ruff(U, y=1.500, r0=.074, r1=.168, n=20, amp=.019, bone='Neck', mat='lace', tilt=-8, zc=.040, tri=1900):
    a = np.linspace(0, 2 * np.pi, n * 10, endpoint=False); R = []
    for t in np.linspace(0, 1, 7): r = r0 + (r1 - r0) * t; w = np.sin(a * n); R.append(np.stack([np.sin(a + .25 * np.cos(a * n) / n * t) * r, y + .012 * np.sin(np.pi * t) + amp * (.55 + .45 * t) * w, zc + np.cos(a + .25 * np.cos(a * n) / n * t) * r * .98], 1))
    V, F = grid(np.array(R), True); T = rx(tilt); c = np.array([0, y, zc]); V = (V - c) @ T.T + c
    lo = []; b = np.linspace(0, 2 * np.pi, 28, endpoint=False)
    for r, h in ((r0, amp), (r1 * .97, amp * .9), (r1, 0), (r1 * .97, -amp * .9), (r0, -amp)): lo.append(np.stack([np.sin(b) * r, np.full(28, y + h), zc + np.cos(b) * r * .98], 1))
    lv, lf = fix(*grid(np.array(lo), True)); lv = (lv - c) @ T.T + c
    U.add('Ruff', (V, F), mat, bone, tri, sheet=True, th=.006, dens=1.2, imp=2.2, g2=('ruff', 'hull', 40), g3=('ruff', 'hull', 18))


def felt_hat(U, prof, c, tilt, mat='felt', sx=.93, sz=1.06, brim=.11, wob=(.010, .006), name='Hat', tri=1200, l3=30):
    """hat from a (radius, height) profile, crown top to brim edge, closed underneath"""
    c = np.asarray(c, float); n = 72; a = np.linspace(0, 2 * np.pi, n, endpoint=False); P = bez([(r, y, 0) for r, y in prof], 70); rows = []
    for r, y, _ in P: w = smooth(r, brim, prof[-1][0]); rows.append(np.stack([np.sin(a) * r * sx, y + w * (wob[0] * np.sin(2 * a + .6) + wob[1] * np.sin(3 * a + 1)) + .0015 * np.sin(5 * a + y * 40), np.cos(a) * r * sz], 1))
    V, F = grid(np.array(rows), True); V = V + nz(V + 1e-6) * (.0022 * fbm(V, 14, 3, 2))[:, None]; F = up(F, V, (0, 1, 0), 40); V = V @ np.asarray(tilt).T + c
    rows_ = 72; k = int(np.argmax(P[:, 0] > brim)); cut = [f for f in F if min(f) < k * rows_]; rim = [f for f in F if min(f) >= k * rows_]
    for nm, G, nt, h2, h3 in ((name, cut, int(tri * .55), 44, 14), (name + 'Brim', rim, int(tri * .45), 40, 14)): u = np.unique(np.array(G)); m = np.zeros(len(V), int); m[u] = np.arange(len(u)); U.add(nm, (V[u], [tuple(m[list(f)]) for f in G]), mat, 'Head', nt, sheet=True, th=.008, dens=1.15, imp=2.2, g2=(nm, 'hull', h2), g3=(nm, 'hull', h3))
    return lambda q: np.asarray(q, float) @ np.asarray(tilt).T + c


def hat_band(U, at, pr, mat, sx=.93, sz=1.06, name='HatBand', tri=170):
    a = np.linspace(0, 2 * np.pi, 48, endpoint=False); V, F = grid(np.array([np.stack([np.sin(a) * r * sx, np.full(48, y), np.cos(a) * r * sz], 1) for r, y in pr]), True); V, F = axial(V, F); U.add(name, (at(V), F), mat, 'Head', tri, g3=('drop',))


def trunk_w(U, y=(1.02, 1.12, 1.24, 1.36)):
    """weights by height alone, so that lifted arms do not drag what lies on the shoulder"""
    def wf(X):
        h = X[:, 1]; a, b, c = smooth(h, y[0], y[1]), smooth(h, y[1], y[2]), smooth(h, y[2], y[3]); return U.w(Hips=1 - a, Abdomen=a * (1 - b), Torso=b * (1 - c), Chest=c)
    return wf


def sash(U, M, pts, w, over, mat='team', off=.030, tri=460, name='Sash', puff=.004):
    """band lying on the coat along (angle, height) points, closed over the shoulder through the 3D points `over`"""
    q = np.array(pts, float); p = on_trunk(M, q[:, 0], q[:, 1], off); c = bez(list(p) + [np.array(o, float) for o in over] + [p[0]], 90)
    q = bez([(a, y, 0) for a, y in pts], 60); d = nz((c - [0, 1.2, .035]) * [1, 0, 1]) * (1 - .95 * smooth(c[:, 1], 1.40, 1.49))[:, None] + np.array([0, 1, 0]) * smooth(c[:, 1], 1.40, 1.49)[:, None]
    return band(U, name, c, w, mat, trunk_w(U), tri, up=lambda i, _: d[i], puff=puff, imp=1.8, dens=1.1, th=.007)


def held(path, idle, clips, hands={'L': 'Weapon', 'R': 'Weapon'}):
    """crossbow or lance follows the right hand in clips where the current game leaves it in the air"""
    sys.path.insert(0, os.path.join(os.environ.get('FOLK_KIT', os.path.join(H, '../units-hd/concord')), '../tools')); import fix_held; fix_held.main(path, idle, clips, hands=hands)


def rekey(path, want):
    """rewrite some joints of the clips in place, clip lengths kept. want(rig, clip, u, M) -> {joint: world matrix}, parents first; {} = leave"""
    import json, struct; sys.path.insert(0, os.path.join(os.environ.get('FOLK_KIT', os.path.join(H, '../units-hd/concord')), '../tools')); from fix_held import quat; from rig import Rig, accessor
    r = Rig(path); j, i = r.j, r.i; node = {n: r.joints[k] for n, k in i.items()}; B = bytearray(r.b[:j['buffers'][0]['byteLength']])
    def add(x, typ):
        x = np.ascontiguousarray(x, 'f4'); B.extend(b'\0' * (-len(B) % 4)); j['bufferViews'].append(dict(buffer=0, byteOffset=len(B), byteLength=x.nbytes)); B.extend(x.tobytes()); q = dict(bufferView=len(j['bufferViews']) - 1, componentType=5126, count=len(x), type=typ)
        if typ == 'SCALAR': q['min'], q['max'] = [float(x.min())], [float(x.max())]
        j['accessors'].append(q); return len(j['accessors']) - 1
    todo = []
    for c, A in list(r.clips.items()):
        T = max(accessor(j, r.b, s['input'])[-1, 0] for s in A['samplers']); ts = np.linspace(0, T, max(2, int(round(T * 30)) + 1)); out = {}; gap = 0
        for t in ts:
            M = r.pose(c, t / T); N = M.copy(); W = want(r, c, t / T, M)
            for n, X in W.items(): gap = max(gap, np.linalg.norm(X[:3, 3] - M[i[n]][:3, 3]), np.abs(X[:3, :3] - M[i[n]][:3, :3]).max()); N[i[n]] = X
            for n, X in W.items():
                p = r.par.get(node[n]); L = np.linalg.inv(N[r.joints.index(p)] if p in r.joints else np.eye(4)) @ X; q = quat(L[:3, :3] / np.linalg.norm(L[:3, :3], axis=0)); o = out.setdefault(n, ([], [])); o[1].append(-q if o[1] and q @ o[1][-1] < 0 else q); o[0].append(L[:3, 3])
        if gap > .012: todo.append((A, ts, out)); print('rekeyed', c, 'length', round(float(T), 3), 'largest change', round(float(gap), 3))
    for A, ts, out in todo:
        ti = add(ts, 'SCALAR')
        for n, (tr, q) in out.items():
            A['channels'] = [x for x in A['channels'] if not (x['target'].get('node') == node[n] and x['target']['path'] in ('translation', 'rotation'))]
            for k, v, ty in (('translation', tr, 'VEC3'), ('rotation', q, 'VEC4')): A['samplers'].append(dict(input=ti, output=add(np.array(v), ty), interpolation='LINEAR')); A['channels'].append(dict(sampler=len(A['samplers']) - 1, target=dict(node=node[n], path=k)))
        used = sorted({x['sampler'] for x in A['channels']}); mp = {u: k for k, u in enumerate(used)}; A['samplers'] = [A['samplers'][u] for u in used]
        for x in A['channels']: x['sampler'] = mp[x['sampler']]
    B.extend(b'\0' * (-len(B) % 4)); j['buffers'] = [dict(byteLength=len(B))]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(B)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(B), b'BIN\0') + bytes(B))


def rider(path, idle, rears):
    """three faults of today's horseman, put right: in the rearing clips the horse tips the wrong way (nose and front hooves in the soil), so its
    tilt is turned over while the rider's chest and lance keep today's angle; the rider's legs stay in the saddle in every clip; and the
    fallen or rearing horse is set down on the ground"""
    from rig import Rig; r0 = Rig(path); i = r0.i; I0 = r0.pose(idle, 0)
    def tip(r, c, u, M):
        if c not in rears: return {}
        k = i['H_Pelvis']; D = M[k][:3, :3] @ I0[k][:3, :3].T; X = M[k].copy(); X[:3, :3] = D.T @ I0[k][:3, :3]; return {'H_Pelvis': X}
    rekey(path, tip)
    def lean(r, c, u, M):
        if c not in rears: return {}
        O = r0.pose(c, u); a, t = i['Abdomen'], i['Torso']; from scipy.spatial.transform import Rotation as Ro, Slerp; A = M[a].copy(); A[:3, :3] = Slerp([0, 1], Ro.from_matrix([M[i['Hips']][:3, :3] @ I0[i['Hips']][:3, :3].T @ I0[a][:3, :3], O[a][:3, :3]]))(.5).as_matrix(); T = M[t].copy(); T[:3, 3] = (A @ np.linalg.inv(M[a]) @ M[t])[:3, 3]; T[:3, :3] = O[t][:3, :3]; out = {'Abdomen': A, 'Torso': T}
        for q in 'LR':                                                          # it stands on straight hind legs
            P, P0 = M[i['H_Pelvis']], I0[i['H_Pelvis']]
            for n in ('HUpper', 'HLower', 'HCannon', 'HHoof'): X = I0[i[f'H_{n}.{q}']].copy(); X[:3, 3] = (P @ np.linalg.inv(P0) @ I0[i[f'H_{n}.{q}']])[:3, 3]; out[f'H_{n}.{q}'] = X; P, P0 = X, I0[i[f'H_{n}.{q}']]
        return out
    rekey(path, lean)
    def legs(r, c, u, M): D = M[i['H_Spine1']] @ np.linalg.inv(I0[i['H_Spine1']]); return {n: D @ I0[i[n]] for n in ('UpperLeg.L', 'UpperLeg.R')}
    rekey(path, legs)
    from rig import accessor; r = Rig(path); a = r.j['meshes'][0]['primitives'][0]['attributes']; g = lambda n: accessor(r.j, r.b, a[n]); V, J, W = g('POSITION').astype(float), g('JOINTS_0').astype(int), g('WEIGHTS_0'); hoof = np.isin(J[:, 0], [k for n, k in i.items() if n.startswith('H_') and 'Tail' not in n]); y0 = r.skin(V, J, W, idle, 0)[hoof][:, 1].min()
    drop = {c: [r.skin(V[hoof], J[hoof], W[hoof], c, u)[:, 1].min() - y0 for u in np.linspace(0, 1, 16)] for c in r.clips if c in rears or 'Die' in c}
    def down(r, c, u, M):
        if c not in drop: return {}
        S = np.eye(4); S[1, 3] = -np.interp(u, np.linspace(0, 1, 16), drop[c]); return {n: S @ M[i[n]] for n in ('H_Pelvis', 'Body')} | {n: S @ M[i[n]] for n in ('UpperLeg.L', 'UpperLeg.R')}
    rekey(path, down)
