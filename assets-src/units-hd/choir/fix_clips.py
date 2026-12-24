"""Keep long weapons out of the ground and lay dead legs flat: python fix_clips.py model_lod0.glb Wrist.R [ground height]
In every clip, at every frame, a weapon that would dip under the ground is tilted at the wrist just enough to clear it.
At the end of Death the knees sink until the legs rest on the ground. Nothing else moves, so the clip lengths and the moment of each strike stay the same."""
import sys, os, json, struct, numpy as np
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'clipcheck.py')).read().rsplit('\nmain()', 1)[0]; exec(src)
p, bone = sys.argv[1:3]; gy = float(sys.argv[3]) if len(sys.argv) > 3 else 0.
b = open(p, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n]); bb = bytearray(b[28 + n:]); _, acc = load(p); _, an, nm, Jt = model(p)
sk = j['skins'][0]; wi = sk['joints'][nm.index(bone)]; par = {c: i for i, q in enumerate(j['nodes']) for c in q.get('children', [])}; ib = acc(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1)[nm.index(bone)]
X = np.concatenate([acc(q['attributes']['POSITION']) for m in j['meshes'] for q in m['primitives']])[Jt == nm.index(bone)]; X = (np.c_[X, np.ones(len(X))] @ ib.T)[:, :3]      # weapon in the wrist's own space
d0 = np.linalg.svd(X - X.mean(0), full_matrices=False)[2][0]; d0 = d0 if (X @ d0).max() > -(X @ d0).min() else -d0
unit = lambda v: v / max(1e-9, np.linalg.norm(v))
def slerp(k, v, t, rot):
    i = int(np.clip(np.searchsorted(k, t, 'right') - 1, 0, len(k) - 1)); e = min(i + 1, len(k) - 1); f = 0 if e == i else (t - k[i]) / (k[e] - k[i]); a, c = v[i], v[e]
    if rot and a @ c < 0: c = -c
    r = a + (c - a) * np.clip(f, 0, 1); return unit(r) if rot else r
def world(chs, t):
    T = {}
    for (nd, w), k, v in chs: T[(nd, w)] = slerp(k, v, t, w == 1)
    def g(i): q = j['nodes'][i]; M = mat(T.get((i, 0), q.get('translation', [0, 0, 0])), T.get((i, 1), q.get('rotation', [0, 0, 0, 1])), T.get((i, 2), q.get('scale', [1, 1, 1]))); return g(par[i]) @ M if i in par else M
    P = g(par[wi]); q = j['nodes'][wi]; return P, P @ mat(T.get((wi, 0), q.get('translation', [0, 0, 0])), T.get((wi, 1), q.get('rotation', [0, 0, 0, 1])), T.get((wi, 2), q.get('scale', [1, 1, 1])))
R3 = lambda M: M[:3, :3] / np.linalg.norm(M[:3, :3], axis=0)
def rod(ax, a): K = np.array([[0, -ax[2], ax[1]], [ax[2], 0, -ax[0]], [-ax[1], ax[0], 0]]); return np.eye(3) + math.sin(a) * K + (1 - math.cos(a)) * K @ K
def quat(R):
    K = np.array([[R[0, 0] - R[1, 1] - R[2, 2], 0, 0, 0], [R[0, 1] + R[1, 0], R[1, 1] - R[0, 0] - R[2, 2], 0, 0], [R[0, 2] + R[2, 0], R[1, 2] + R[2, 1], R[2, 2] - R[0, 0] - R[1, 1], 0], [R[2, 1] - R[1, 2], R[0, 2] - R[2, 0], R[1, 0] - R[0, 1], R.trace()]]) / 3; w, v = np.linalg.eigh(K); return v[:, 3]
import math
from scipy.ndimage import maximum_filter1d, gaussian_filter1d
def add(arr, typ, mm=False):
    while len(bb) % 4: bb.append(0)
    arr = np.ascontiguousarray(arr, np.float32); j['bufferViews'].append({'buffer': 0, 'byteOffset': len(bb), 'byteLength': arr.nbytes}); bb.extend(arr.tobytes()); a = {'bufferView': len(j['bufferViews']) - 1, 'componentType': 5126, 'count': len(arr), 'type': typ}
    if mm: a['min'], a['max'] = [float(arr.min())], [float(arr.max())]
    j['accessors'].append(a); return len(j['accessors']) - 1
for A in j['animations']:
    chs = an[A['name']]; end = max(k[-1] for _, k, _ in chs); ts = np.linspace(0, end, max(2, int(round(end * 30)) + 1)); up = np.zeros(len(ts)); st = []
    for i, t in enumerate(ts):
        P, M = world(chs, t); Y = X @ M[:3, :3].T + M[:3, 3]; low = Y[:, 1].min() - gy; d = unit(M[:3, :3] @ d0); ax = np.cross(d, [0, 1, 0]); st.append((P, M, d, ax)); 
        if low >= -.015: continue
        ax = unit(ax); s = 1 if d[1] < 0 else -1; O = M[:3, 3]; lo_, hi_ = 0., math.pi / 2 - .02 if abs(d[1]) > .99 else math.acos(np.clip(math.sqrt(max(0, 1 - d[1] ** 2)), 0, 1)) + .25       # raise the low end, at most just past level
        f = lambda a: (O[1] + ((Y - O) @ rod(ax, s * a).T)[:, 1]).min() - gy
        c = np.linspace(0, hi_, 60); v = np.array([f(a) for a in c]); ok = np.where(v >= -.005)[0]; a = c[ok[0]] if len(ok) else c[v.argmax()]; up[i] = s * a
    if not up.any(): continue
    loop = np.allclose(st[0][1], st[-1][1], atol=2e-2); md = 'wrap' if loop else 'nearest'; sm = lambda u: gaussian_filter1d(maximum_filter1d(u, 5, mode=md), 1.2, mode=md); a = sm(np.maximum(up, 0)) - sm(np.maximum(-up, 0))
    if loop: a[-1] = a[0]
    Q = []; w = []
    for (P, M, d, ax), x in zip(st, a):
        R = rod(unit(ax), x) @ R3(M); q = quat(R3(P).T @ R); q = -q if Q and q @ Q[-1] < 0 else q; Q.append(q); w.append((( X @ M[:3, :3].T) @ rod(unit(ax), x).T)[:, 1].min() + M[1, 3] - gy)
    si = len(A['samplers']); A['samplers'].append({'input': add(ts, 'SCALAR', True), 'output': add(np.array(Q), 'VEC4'), 'interpolation': 'LINEAR'}); hit = [c for c in A['channels'] if c['target'].get('node') == wi and c['target']['path'] == 'rotation']
    if hit: hit[0]['sampler'] = si
    else: A['channels'].append({'sampler': si, 'target': {'node': wi, 'path': 'rotation'}})
    print(f"{A['name']:12s} tilt up to {math.degrees(np.abs(a).max()):4.0f} deg, lowest weapon point now {min(w):5.2f}")
def legs(A):
    node = lambda n: sk['joints'][nm.index(n)]; chs = an[A['name']]; end = max(k[-1] for _, k, _ in chs); ts = np.linspace(0, end, int(round(end * 30)) + 1); IB = acc(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1); V = np.concatenate([acc(q['attributes']['POSITION']) for m in j['meshes'] for q in m['primitives']])
    loc = lambda n: (lambda x: (np.c_[x, np.ones(len(x))] @ IB[nm.index(n)].T)[:, :3])(V[Jt == nm.index(n)]); rest = lambda n: np.linalg.inv(IB[nm.index(n)])[:3, 3]
    def G(T, i): q = j['nodes'][i]; M = mat(T.get((i, 0), q.get('translation', [0, 0, 0])), T.get((i, 1), q.get('rotation', [0, 0, 0, 1])), T.get((i, 2), q.get('scale', [1, 1, 1]))); return G(T, par[i]) @ M if i in par else M
    def turn(a, b): a, b = unit(a), unit(b); c = np.cross(a, b); s = np.linalg.norm(c); return rod(c / s, math.atan2(s, a @ b)) if s > 1e-7 else np.eye(3)
    def bend(v, dy): y = np.clip(v[1] + dy, -.98 * np.linalg.norm(v), .98 * np.linalg.norm(v)); h = unit(np.array([v[0], 0, v[2]])); return h * math.sqrt(v @ v - y * y) + np.array([0, y, 0])
    for s in 'LR':
        U, L, F = (node(f'{b}.{s}') for b in ('UpperLeg', 'LowerLeg', 'Foot')); XU, XL = loc(f'UpperLeg.{s}'), loc(f'LowerLeg.{s}'); al = (IB[nm.index(f'LowerLeg.{s}')] @ np.r_[rest(f'Foot.{s}'), 1])[:3]; out = [[], [], []]
        def solve(t, d):
            T = {c: slerp(k, v, t, c[1] == 1) for c, k, v in chs}; MU, ML, MF = G(T, U), G(T, L), G(T, F); H, K = MU[:3, 3], ML[:3, 3]; E = ML[:3, :3] @ al + K; K2 = H + bend(K - H, -d); E2 = K2 + bend(E - K, d); RU, RL = turn(K - H, K2 - H), turn(E - K, E2 - K2)
            low = min((XU @ (RU @ MU[:3, :3]).T)[:, 1].min() + H[1], (XL @ (RL @ ML[:3, :3]).T)[:, 1].min() + K2[1]) - gy; NU, NL = RU @ R3(MU), RL @ R3(ML); PF = G(T, par[F]) if F in par else np.eye(4)
            return low, quat(R3(G(T, par[U])).T @ NU), quat(NU.T @ NL), np.linalg.solve(PF[:3, :3], MF[:3, 3] + E2 - E - PF[:3, 3]), K[1]
        z = np.linspace(0, .2, 41); ok = [d for d in z if solve(end, d)[0] >= -.03]; D = max(ok) if ok else 0; D = min(D, max(0, solve(end, 0)[4] - gy - .06))
        for t in ts:
            x = np.clip((t / end - .55) / .3, 0, 1); r = solve(t, D * x * x * (3 - 2 * x))
            for o, q in zip(out, r[1:4]): o.append(-q if len(q) == 4 and o and q @ o[-1] < 0 else q)
        for i, path, o in ((U, 'rotation', out[0]), (L, 'rotation', out[1]), (F, 'translation', out[2])):
            si = len(A['samplers']); A['samplers'].append({'input': add(ts, 'SCALAR', True), 'output': add(np.array(o), f'VEC{len(o[0])}'), 'interpolation': 'LINEAR'}); hit = [c for c in A['channels'] if c['target'].get('node') == i and c['target']['path'] == path]
            if hit: hit[0]['sampler'] = si
            else: A['channels'].append({'sampler': si, 'target': {'node': i, 'path': path}})
        print(f"Death        knee {s} lowered {D:.2f} m, leg's lowest point {solve(end, 0)[0]:.2f} -> {solve(end, D)[0]:.2f}")
for A in j['animations']:
    if A['name'] == 'Death' and {'UpperLeg.L', 'LowerLeg.L', 'Foot.L'} <= set(nm) and (Jt == nm.index('LowerLeg.L')).any() and gy == 0: legs(A)
j['buffers'][0]['byteLength'] = len(bb); t = json.dumps(j, separators=(',', ':')).encode(); t += b' ' * (-len(t) % 4); bb += b'\0' * (-len(bb) % 4)
open(p, 'wb').write(struct.pack('<III', 0x46546C67, 2, 28 + len(t) + len(bb)) + struct.pack('<II', len(t), 0x4E4F534A) + t + struct.pack('<II', len(bb), 0x4E4942) + bb)
