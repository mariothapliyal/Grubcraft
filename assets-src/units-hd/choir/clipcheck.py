"""Play every clip of a new model beside the old one: python clipcheck.py old.glb new_lod0.glb [new_lod3.glb]
Prints, per clip, the lowest point and the size reached by old and new, and where each weapon-hand piece reaches at rest."""
import sys, numpy as np, json, struct
def load(p):
    b = open(p, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n]); bb = b[28 + n:]
    def acc(i):
        a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; o = v.get('byteOffset', 0) + a.get('byteOffset', 0); t = {5126: '<f4', 5123: '<u2', 5121: 'u1', 5125: '<u4'}[a['componentType']]; c = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4, MAT4=16)[a['type']]; s = np.dtype(t).itemsize * c; st = v.get('byteStride', s) or s
        return np.lib.stride_tricks.as_strided(np.frombuffer(bb, 'u1', offset=o, count=st * (a['count'] - 1) + s), (a['count'], s), (st, 1)).copy().view(t).astype(float) if st != s else np.frombuffer(bb, t, a['count'] * c, o).reshape(a['count'], c).astype(float)
    return j, acc
def mat(t, r, s):
    x, y, z, w = r; R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]); M = np.eye(4); M[:3, :3] = R * np.array(s); M[:3, 3] = t; return M
def model(p):
    j, acc = load(p); sk = j['skins'][0]; ib = acc(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1); P, J, W = [], [], []
    for n in j['nodes']:
        if 'mesh' in n and 'skin' in n:
            for q in j['meshes'][n['mesh']]['primitives']:
                a = q['attributes']; w = acc(a['WEIGHTS_0']); P.append(acc(a['POSITION'])); J.append(acc(a['JOINTS_0']).astype(int)); W.append(w / w.sum(1, keepdims=True))
    par = {c: i for i, n in enumerate(j['nodes']) for c in n.get('children', [])}
    def pose(anim, f):
        T = [[n.get('translation', [0, 0, 0]), n.get('rotation', [0, 0, 0, 1]), n.get('scale', [1, 1, 1])] for n in j['nodes']]
        for c, k, v in anim or []:
            i = np.clip(np.searchsorted(k, f * k[-1]) - 0, 0, len(k) - 1); T[c[0]][c[1]] = v[i]
        G = {}
        def g(i):
            if i not in G: M = mat(*T[i]); G[i] = g(par[i]) @ M if i in par else M
            return G[i]
        B = np.stack([g(i) for i in sk['joints']]) @ ib; X = np.concatenate([np.c_[a, np.ones(len(a))] for a in P]); return np.einsum('nk,nkab,nb->na', np.concatenate(W), B[np.concatenate(J)], X)[:, :3]
    an = {}
    for a in j['animations'] if 'animations' in j else []:
        an[a['name']] = [((c['target']['node'], ['translation', 'rotation', 'scale'].index(c['target']['path'])), acc(a['samplers'][c['sampler']]['input'])[:, 0], acc(a['samplers'][c['sampler']]['output'])) for c in a['channels'] if c['target']['path'] != 'weights']
    nm = [j['nodes'][i]['name'] for i in sk['joints']]; Ja = np.concatenate(J); Wa = np.concatenate(W); return pose, an, nm, Ja[np.arange(len(Ja)), Wa.argmax(1)]
def main():
    ms = [model(p) for p in sys.argv[1:3]]; r = lambda a: ' '.join(f'{x:6.2f}' for x in a)
    for b in ('Wrist.R', 'Wrist.L'):
        for t, (pose, an, nm, J) in zip(('old', 'new'), ms):
            if b in nm: X = pose(None, 0)[J == nm.index(b)]; print(b, t, 'rest', r(X.min(0)) if len(X) else '-', '|', r(X.max(0)) if len(X) else '')
    for c in ms[0][1]:
        o = []
        for pose, an, _, _ in ms: X = [pose(an[c], f) for f in np.linspace(0, 1, 9)]; o.append((min(x[:, 1].min() for x in X), max(x[:, 1].max() for x in X), max(np.ptp(x[:, [0, 2]], axis=0).max() for x in X)))
        print(f'{c:14s} lowest {o[0][0]:6.2f} -> {o[1][0]:6.2f}   highest {o[0][1]:5.2f} -> {o[1][1]:5.2f}   widest {o[0][2]:5.2f} -> {o[1][2]:5.2f}', '  <<' if o[1][0] < o[0][0] - .06 and o[1][0] < -.06 else '')
main()
