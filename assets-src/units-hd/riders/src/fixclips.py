"""Corrects two old clip faults in a finished lod0 file, in place (the old models' own files are never touched):
  fixclips.py FILE.glb cheer:CLIP:IDLE   the raised left arm (which holds the bow) goes back to its idle hold and the right arm cheers instead
  fixclips.py FILE.glb rear:CLIP:IDLE    the horse really rears: up on planted hind feet, forelegs pawing, rider leaning in
Each clip keeps its name and length."""
import sys, json, struct
sys.path.insert(0, '/tmp/w/assets-src/units-hd/src')
import numpy as np
from scipy.spatial.transform import Rotation as Rn
from scipy.optimize import least_squares
from body import load_glb, accessor
from rig import Buf

S = np.diag([-1., 1, 1])


class File:
    def __init__(self, path):
        self.path = path; self.j, self.b = load_glb(path); self.N = self.j['nodes']; self.par = {c: i for i, n in enumerate(self.N) for c in n.get('children', [])}; self.id = {n.get('name'): i for i, n in enumerate(self.N)}
        s = self.j['skins'][0]; ib = accessor(self.j, self.b, s['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); self.bind = {n: np.linalg.inv(ib[k]) for k, n in enumerate(s['joints'])}
        self.order = []; f = lambda n: (self.order.append(n), [f(c) for c in self.N[n].get('children', [])]); [f(r) for r in self.j['scenes'][0]['nodes']]

    def anim(self, name): return next(a for a in self.j['animations'] if a['name'] == name)

    def times(self, a): return max((accessor(self.j, self.b, s['input']).ravel() for s in a['samplers']), key=len).astype(float)

    def tracks(self, a, T):
        """per node (translation, quaternion, scale) at times T"""
        o = {}
        for i, n in enumerate(self.N): o[i] = [np.tile(np.array(n.get(k, d), float), (len(T), 1)) for k, d in (('translation', [0, 0, 0]), ('rotation', [0, 0, 0, 1]), ('scale', [1, 1, 1]))]
        for c in a['channels']:
            s = a['samplers'][c['sampler']]; t = accessor(self.j, self.b, s['input']).ravel().astype(float); v = accessor(self.j, self.b, s['output']).astype(float); k = ('translation', 'rotation', 'scale').index(c['target']['path'])
            if k == 1:
                for q in range(1, len(v)): v[q] *= np.sign(v[q] @ v[q - 1]) or 1
            v = np.stack([np.interp(T, t, v[:, q]) for q in range(v.shape[1])], 1); o[c['target']['node']][k] = v / np.linalg.norm(v, axis=1, keepdims=True) if k == 1 else v
        return o

    def world(self, tr, f):
        G = {}
        for n in self.order:
            m = np.eye(4); m[:3, :3] = Rn.from_quat(tr[n][1][f]).as_matrix() * tr[n][2][f]; m[:3, 3] = tr[n][0][f]; G[n] = G[self.par[n]] @ m if n in self.par else m
        return G

    def save(self, new):
        """new: {clip: (times, {node: (t, q, s)})}; those clips are rewritten, the rest copied"""
        j, b = self.j, self.b; B = Buf(); acc = {}
        def cp(i, target=None):
            if i not in acc:
                A = j['accessors'][i]; acc[i] = B.add(accessor(j, b, i), A['type'], target, 'min' in A)
            return acc[i]
        for m in j['meshes']:
            for p in m['primitives']: p['attributes'] = {k: cp(v, 34962) for k, v in p['attributes'].items()}; p['indices'] = cp(p['indices'], 34963)
        s = j['skins'][0]; s['inverseBindMatrices'] = cp(s['inverseBindMatrices'])
        for a in j['animations']:
            if a['name'] in new:
                T, tr = new[a['name']]; ti = B.add(T.astype('f4')[:, None], 'SCALAR', None, True); a['samplers'] = []; ch = []
                for c in a['channels']:
                    k = ('translation', 'rotation', 'scale').index(c['target']['path']); v = tr[c['target']['node']][k]; const = np.ptp(v, axis=0).max() < 1e-7
                    if const: t2 = B.add(T[[0, -1]].astype('f4')[:, None], 'SCALAR', None, True); a['samplers'].append(dict(input=t2, output=B.add(v[[0, -1]].astype('f4'), 'VEC4' if k == 1 else 'VEC3'), interpolation='LINEAR'))
                    else: a['samplers'].append(dict(input=ti, output=B.add(v.astype('f4'), 'VEC4' if k == 1 else 'VEC3'), interpolation='LINEAR'))
                    ch.append(dict(sampler=len(a['samplers']) - 1, target=c['target']))
                a['channels'] = ch
            else:
                for q in a['samplers']: q['input'] = cp(q['input']); q['output'] = cp(q['output'])
        j['accessors'] = B.acc; j['bufferViews'] = B.views; j['buffers'] = [dict(byteLength=len(B.b) + (-len(B.b)) % 4)]
        js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); bb = bytes(B.b) + b'\0' * (-len(B.b) % 4)
        open(self.path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(bb)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(bb), b'BIN\0') + bb)


rot = lambda m: m[:3, :3] / np.linalg.norm(m[:3, :3], axis=0)
eul = lambda ax, deg: Rn.from_rotvec(np.radians(deg) * np.asarray(ax, float)).as_matrix()


def cheer(F, clip, idle, out=42):      # out: degrees the raised arm leans clear of the hat
    a = F.anim(clip); T = F.times(a); tr = F.tracks(a, T); ti = F.tracks(F.anim(idle), T % F.times(F.anim(idle))[-1]); ch = F.id['Chest']
    arm = [n for n in F.order if (F.N[n].get('name') or '').endswith('.L') and n in F.bind and _under(F, n, ch)]
    G0 = [F.world(tr, f) for f in range(len(T))]
    for f in range(len(T)):
        done = {}
        for n in arm:                                      # mirror the left arm's swing, seen from the chest, onto the right arm
            r = F.id[F.N[n]['name'][:-1] + 'R']; c = rot(G0[f][ch]) @ rot(F.bind[ch]).T; d = c.T @ rot(G0[f][n]) @ rot(F.bind[n]).T; g = c @ eul([0, 0, 1], out) @ S @ d @ S @ rot(F.bind[r]); done[r] = g
            p = F.par[r]; pg = done.get(p, rot(G0[f][p])); tr[r][1][f] = Rn.from_matrix(pg.T @ g).as_quat()
    for n in arm:                                          # the bow hand holds as it does at idle
        for k in range(3): tr[n][k] = ti[n][k]
    if 'BowString' in F.id: tr[F.id['BowString']] = ti[F.id['BowString']]
    for n in F.order: _cont(tr[n][1])
    return T, tr


def _under(F, n, top):
    while n in F.par:
        n = F.par[n]
        if n == top: return True
    return False


def _cont(q):
    for k in range(1, len(q)):
        if q[k] @ q[k - 1] < 0: q[k] *= -1


def rear(F, clip, idle):
    a = F.anim(clip); T = F.times(a); ti = F.tracks(F.anim(idle), T * 0); I = F.id; u = T / T[-1]; tr = {n: [v.copy() for v in t] for n, t in ti.items()}; G0 = F.world(ti, 0)
    ease = lambda x: x * x * (3 - 2 * x); up = np.interp(u, [0, .10, .42, .66, 1], [0, 0, 1, 1, 0]); up = ease(up); dip = np.exp(-((u - .10) / .07) ** 2) - np.exp(-(.10 / .07) ** 2) * (1 - u); X = [1., 0, 0]
    hind = ['H_BackLeg', 'H_BackUpperLeg', 'H_BackLowerLeg']; x0 = np.zeros(4); bend = lambda n, f, R: tr[n][1].__setitem__(f, Rn.from_matrix(R).as_quat())
    def local(n, f, W, G):      # give joint n the world rotation W
        bend(n, f, rot(G[F.par[n]]).T @ W)
    base = {n: rot(G0[n]) for n in G0}
    for f in range(len(T)):
        p = 46 * up[f] - 4 * dip[f]; R = eul(X, -p); k = up[f]                      # nose up
        W = {'H_Back': R, 'H_Torso': R @ eul(X, -5 * k), 'H_Torso2': R @ eul(X, -9 * k), 'H_Torso3': R @ eul(X, -10 * k), 'H_Neck1': R @ eul(X, 6 * k), 'H_Neck2': R @ eul(X, 16 * k), 'H_Neck3': R @ eul(X, 26 * k), 'H_Head': R @ eul(X, 44 * k),
             'Root': R @ eul(X, 0), 'Body': R @ eul(X, 6 * k), 'Hips': R @ eul(X, 8 * k), 'Abdomen': R @ eul(X, 18 * k), 'Torso': R @ eul(X, 28 * k), 'Chest': R @ eul(X, 32 * k), 'Neck': R @ eul(X, 34 * k), 'Head': R @ eul(X, 38 * k), 'H_Tail1': eul(X, -p * .45), 'H_Tail3': eul(X, 10 * k), 'H_Tail5': eul(X, 6 * k), 'H_Tail7': eul(X, 3 * k)}
        for s, ph in (('L', 0.), ('R', 1.9)):                                       # forelegs fold and paw, one after the other
            w = np.sin(u[f] * 4 * np.pi + ph); W['H_FrontUpperLeg.' + s] = R @ eul(X, -k * (28 + 20 * w)); W['H_FrontLowerLeg.' + s] = R @ eul(X, k * (62 - 22 * w))
        G = F.world(tr, f)
        for n in F.order:
            nm = F.N[n].get('name')
            if nm in W: local(n, f, W[nm] @ base[n], F.world(tr, f))
        foot = {s: (G0[I['H_IKBackLeg.' + s]] @ np.linalg.inv(F.bind[I['H_IKBackLeg.' + s]])) for s in 'LR'}; B = I['H_Back']; b0 = ti[B][0][0]
        tgt = {s: (np.linalg.inv(G0[I['H_BackLowerLeg.' + s]]) @ G0[I['H_IKBackLeg.' + s]])[:3, 3] for s in 'LR'}   # fetlock in cannon space
        pB = rot(G0[F.par[B]]) if B in F.par else np.eye(3); sc = np.linalg.norm(G0[F.par[B]][:3, 0]) if B in F.par else 1.
        def put(x):
            tr[B][0][f] = b0 + pB.T @ np.array([0, x[0], x[1]]) / sc
            for s in 'LR':
                for q, nm in enumerate(hind): n = I[f'{nm}.{s}']; local(n, f, eul(X, x[2 + q]) @ base[n], F.world(tr, f))
        def err(x):
            put(x); G = F.world(tr, f); e = []
            for s in 'L': e += list((G[I['H_BackLowerLeg.' + s]] @ np.r_[tgt[s], 1])[:3][1:] * 100 - G0[I['H_IKBackLeg.' + s]][:3, 3][1:] * 100)
            want = np.array([-.13 * k - .05 * dip[f], -.02 * k, -22 * k, 26 * k, -8 * k]); return np.r_[np.array(e) * 5, (x - want) * [60, 60, .5, .5, .5]]
        x = least_squares(err, np.zeros(5) if f == 0 else x, method='lm', max_nfev=400).x; put(x); G = F.world(tr, f)
        for s in 'LR':                                                              # hooves: hind ones stay planted, front ones follow the cannon bone
            ik, lo = I['H_IKFrontLeg.' + s], I['H_FrontLowerLeg.' + s]; M = G[lo] @ np.linalg.inv(G0[lo]) @ G0[ik]; curl = eul(X, 38 * k); piv = M[:3, 3].copy(); loc = np.linalg.inv(G[F.par[ik]]) @ M; loc[:3, 3] = (np.linalg.inv(G[F.par[ik]]) @ np.r_[piv, 1])[:3]
            tr[ik][0][f] = loc[:3, 3]; tr[ik][1][f] = Rn.from_matrix(rot(G[F.par[ik]]).T @ curl @ rot(M)).as_quat()
    for n in F.order: _cont(tr[n][1])
    return T, tr


if __name__ == '__main__':
    F = File(sys.argv[1]); new = {}
    for q in sys.argv[2:]: k, c, i = q.split(':'); new[c] = dict(cheer=cheer, rear=rear)[k](F, c, i)
    F.save(new); print('fixed', list(new))
