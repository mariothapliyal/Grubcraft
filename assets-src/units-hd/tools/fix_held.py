"""python fix_held.py model_lod0.glb IDLE CLIP [CLIP ...] : in the named clips, keep hand, weapon and shield together as IDLE holds them.
The current game's Cheer, Hit and Die leave Weapon and Shield behind while the hands move. Each hand takes IDLE's angle to its forearm and
each held bone IDLE's place in the hand; anything that would go through the ground is turned up to lie on it. Clip length and every other
track stay as they were. lay:CLIP also lets the far end of the weapon drop to the ground by the end. Works on a delivered lod0 in place (never on the current game's files)."""
import sys, os, json, struct
import numpy as np
sys.path.insert(0, os.environ.get('CONCORD_KIT', os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../units-concord/src')))
from rig import Rig, accessor


def quat(R):
    w = np.array([R[0, 0] - R[1, 1] - R[2, 2], R[1, 1] - R[0, 0] - R[2, 2], R[2, 2] - R[0, 0] - R[1, 1], R[0, 0] + R[1, 1] + R[2, 2]]); K = np.array([[w[0], R[0, 1] + R[1, 0], R[0, 2] + R[2, 0], R[2, 1] - R[1, 2]], [0, w[1], R[1, 2] + R[2, 1], R[0, 2] - R[2, 0]], [0, 0, w[2], R[1, 0] - R[0, 1]], [0, 0, 0, w[3]]]); return np.linalg.eigh(K, 'U')[1][:, -1]


def turn(a, b):
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b); v = np.cross(a, b); K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3) + K + K @ K / max(1 + a @ b, 1e-6)


def main(path, idle, clips, hands={'L': 'Shield', 'R': 'Weapon'}, ground=.012, lay=()):
    r = Rig(path); j, i = r.j, r.i; node = {n: r.joints[k] for n, k in i.items()}; ibm = r.ibm; a = j['meshes'][0]['primitives'][0]['attributes']; V = accessor(j, r.b, a['POSITION']).astype(float); J = accessor(j, r.b, a['JOINTS_0']); W = accessor(j, r.b, a['WEIGHTS_0'])
    hands = {s: b for s, b in hands.items() if b in i}                     # a hand without its own item (no Shield joint) is left alone
    solid = {b: np.c_[V[(J[:, 0] == i[b]) & (W[:, 0] > .9)], np.ones(((J[:, 0] == i[b]) & (W[:, 0] > .9)).sum())] for b in set(hands.values()) if b in i}
    M0 = r.pose(idle, 0); hold = {}; hand = {}
    for s, b in hands.items(): hand[s] = np.linalg.inv(M0[i['LowerArm.' + s]]) @ M0[i['Wrist.' + s]]
    first = {}
    for s, b in hands.items(): first.setdefault(b, 'R' if b == 'Weapon' else s)
    for b, s in first.items(): hold[b] = np.linalg.inv(M0[i['Wrist.' + s]]) @ M0[i[b]]
    B = bytearray(r.b[:j['buffers'][0]['byteLength']])
    def add(x, typ):
        x = np.ascontiguousarray(x, 'f4'); B.extend(b'\0' * (-len(B) % 4)); j['bufferViews'].append(dict(buffer=0, byteOffset=len(B), byteLength=x.nbytes)); B.extend(x.tobytes()); m = x.reshape(len(x), -1); q = dict(bufferView=len(j['bufferViews']) - 1, componentType=5126, count=len(x), type=typ)
        if typ == 'SCALAR': q['min'], q['max'] = [float(m.min())], [float(m.max())]
        j['accessors'].append(q); return len(j['accessors']) - 1
    byname = {n: k for k, n in enumerate(r.names)}; pw = {}
    for c in clips:
        A = r.clips[c]; T = max(accessor(j, r.b, s['input'])[-1, 0] for s in A['samplers']); n = max(2, int(round(T * 30)) + 1); ts = np.linspace(0, T, n); out = {}; hold_down = {}
        def parent(k):                                                  # world matrix of a joint's parent
            p = r.par.get(node[r.names[k]]); return (lambda M: np.eye(4) if p is None else (M[r.joints.index(p)] if p in r.joints else np.eye(4)))
        for t in ts:
            M = r.pose(c, t / T); N = M.copy()
            for s in hands: k = i['Wrist.' + s]; N[k] = M[i['LowerArm.' + s]] @ hand[s]
            for b, s in first.items():
                k = i[b]; N[k] = N[i['Wrist.' + s]] @ hold[b]; piv = N[i['Wrist.' + s]][:3, 3]
                w = np.clip((t / T - .35) / .5, 0, 1); w = w * w * (3 - 2 * w)
                if c in lay and w > 0:                                   # let the far end drop to the ground
                    X = (solid[b] @ (N[k] @ ibm[k]).T)[:, :3]; d = X[np.linalg.norm(X - piv, axis=1).argmax()] - piv; L = np.linalg.norm(d); y = d[1] + (np.clip(ground + .03 - piv[1], -L, L) - d[1]) * w; hz = d * [1, 0, 1]; e = hz / max(np.linalg.norm(hz), 1e-4) * np.sqrt(max(L * L - y * y, 0)); e[1] = y; R = np.eye(4); R[:3, :3] = turn(d, e); S = np.eye(4); S[:3, 3] = piv; S2 = np.eye(4); S2[:3, 3] = -piv; N[k] = S @ R @ S2 @ N[k]
                for _ in range(4):                                       # lift what is under the ground, turning about the hand
                    X = (solid[b] @ (N[k] @ ibm[k]).T)[:, :3]; m = X[:, 1].argmin()
                    if X[m, 1] >= ground: break
                    d = X[m] - piv; L = np.linalg.norm(d); y = np.clip(ground - piv[1], -L, L); hz = d * [1, 0, 1]; h = np.linalg.norm(hz)
                    if h < 1e-4 or L < .05: N[k][1, 3] += ground - X[m, 1]; continue
                    e = hz / h * np.sqrt(max(L * L - y * y, 0)); e[1] = y; R = np.eye(4); R[:3, :3] = turn(d, e); S = np.eye(4); S[:3, 3] = piv; S2 = np.eye(4); S2[:3, 3] = -piv; N[k] = S @ R @ S2 @ N[k]
                X = (solid[b] @ (N[k] @ ibm[k]).T)[:, 1].min(); N[k][1, 3] += max(0, ground - X)
            for name in ['Wrist.' + s for s in hands] + list(first):
                k = i[name]; p = r.par.get(node[name]); Pm = N[r.joints.index(p)] if p in r.joints else np.eye(4); Lm = np.linalg.inv(Pm) @ N[k]; sc = np.linalg.norm(Lm[:3, :3], axis=0); q = quat(Lm[:3, :3] / sc); o = out.setdefault(name, ([], [])); q = -q if o[1] and q @ o[1][-1] < 0 else q; o[0].append(Lm[:3, 3]); o[1].append(q)
        ti = add(ts, 'SCALAR')
        for name, (tr, q) in out.items():
            A['channels'] = [x for x in A['channels'] if not (x['target'].get('node') == node[name] and x['target']['path'] in ('translation', 'rotation'))]
            for path_, v, ty in (('translation', tr, 'VEC3'), ('rotation', q, 'VEC4')): A['samplers'].append(dict(input=ti, output=add(np.array(v), ty), interpolation='LINEAR')); A['channels'].append(dict(sampler=len(A['samplers']) - 1, target=dict(node=node[name], path=path_)))
        used = sorted({x['sampler'] for x in A['channels']}); mp = {u: k for k, u in enumerate(used)}; A['samplers'] = [A['samplers'][u] for u in used]
        for x in A['channels']: x['sampler'] = mp[x['sampler']]
        print(c, 'length', round(float(T), 3), 'keys', n)
    B.extend(b'\0' * (-len(B) % 4)); j['buffers'] = [dict(byteLength=len(B))]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(B)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(B), b'BIN\0') + bytes(B))


if __name__ == '__main__': main(sys.argv[1], sys.argv[2], [c.removeprefix('lay:') for c in sys.argv[3:]], lay=[c[4:] for c in sys.argv[3:] if c.startswith('lay:')])
