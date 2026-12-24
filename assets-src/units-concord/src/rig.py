"""The game's own rigs: read a current model's glb (joint names, parents, rest pose, clips), pose it with a clip,
and write new meshes on exactly that rig."""
import json, struct, os
import numpy as np
GAME = os.environ.get('GAME_SRC', '/mnt/project-files/assets-src/grubcraft')
_CT = {5126: 'f4', 5123: 'u2', 5121: 'u1', 5125: 'u4'}
_NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}


def load_glb(p):
    d = open(p, 'rb').read(); n = struct.unpack('<I', d[12:16])[0]
    return json.loads(d[20:20 + n]), d[28 + n:]


def accessor(j, b, i):
    a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; c = _NC[a['type']]; t = _CT[a['componentType']]
    st = v.get('byteStride'); o = v.get('byteOffset', 0) + a.get('byteOffset', 0); sz = c * np.dtype(t).itemsize
    if st and st != sz: return np.stack([np.frombuffer(b, t, c, o + k * st) for k in range(a['count'])])
    return np.frombuffer(b, t, a['count'] * c, o).reshape(-1, c)


def trs(t, q, s):
    x, y, z, w = q
    R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                  [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
    M = np.eye(4); M[:3, :3] = R * np.asarray(s); M[:3, 3] = t; return M


class Rig:
    def __init__(self, path):
        self.path = path; self.j, self.b = load_glb(path); j = self.j; sk = j['skins'][0]
        self.joints = sk['joints']; self.names = [j['nodes'][k]['name'] for k in self.joints]
        self.i = {n: k for k, n in enumerate(self.names)}
        self.ibm = accessor(j, self.b, sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float)
        self.bind = np.linalg.inv(self.ibm); self.P = {n: self.bind[k][:3, 3] for n, k in self.i.items()}
        self.par = {c: i for i, n in enumerate(j['nodes']) for c in n.get('children', [])}
        self.patch = {}; self.clips = {a['name']: a for a in j.get('animations', [])}

    def pose(self, clip=None, u=0.0):
        """joint world matrices at time u (0..1) of a clip; None = the file's rest pose"""
        nd = [dict(t=n.get('translation', [0, 0, 0]), r=n.get('rotation', [0, 0, 0, 1]), s=n.get('scale', [1, 1, 1])) for n in self.j['nodes']]
        if clip:
            a = self.clips[clip]; T = max(accessor(self.j, self.b, s['input'])[-1, 0] for s in a['samplers']) * u
            for c in a['channels']:
                s = a['samplers'][c['sampler']]; t = accessor(self.j, self.b, s['input'])[:, 0]; v = accessor(self.j, self.b, s['output'])
                if s.get('interpolation') == 'CUBICSPLINE': v = v[1::3]
                k = int(np.clip(np.searchsorted(t, T) - 1, 0, max(0, len(t) - 2))); k2 = min(k + 1, len(t) - 1)
                f = 0 if k2 == k or s.get('interpolation') == 'STEP' else float(np.clip((T - t[k]) / (t[k2] - t[k]), 0, 1))
                p = {'translation': 't', 'rotation': 'r', 'scale': 's'}.get(c['target']['path'])
                if not p: continue
                x, y = v[k].astype(float), v[k2].astype(float)
                if p == 'r':
                    if np.dot(x, y) < 0: y = -y
                    q = x * (1 - f) + y * f; nd[c['target']['node']][p] = q / np.linalg.norm(q)
                else: nd[c['target']['node']][p] = x * (1 - f) + y * f
        for node, (us, t, q) in self.patch.get(clip, {}).items():
            k = min(int(np.searchsorted(us, u, 'right')) - 1, len(us) - 2); f = (u - us[k]) / (us[k + 1] - us[k]); y = q[k + 1]; y = y if y @ q[k] > 0 else -y; r = q[k] * (1 - f) + y * f; nd[node].update(t=t[k] * (1 - f) + t[k + 1] * f, r=r / np.linalg.norm(r))
        W = {}
        def w(i):
            if i not in W:
                M = trs(nd[i]['t'], nd[i]['r'], nd[i]['s']); W[i] = w(self.par[i]) @ M if i in self.par else M
            return W[i]
        return np.array([w(k) for k in self.joints])

    def mend(self, n=31):
        """The clips leave the weapon in the air when its owner is hit, dies or cheers. Keep the weapon in the hand there, and at the
        end of a death lay it flat beside the body. In the other clips the arms are
        too short for the weapon's path by up to 25 cm: slide it into the hand, at the same angle."""
        H = {s: h for s, h in getattr(self, 'holds', {}).items() if h['bone'] in self.i and not h['bone'].startswith('Wrist')}
        if not H: return
        nd = {k: v for v, k in enumerate(x.get('name') for x in self.j['nodes'])}; us = np.linspace(0, 1, n); two = len({h['bone'] for h in H.values()}) < len(H)
        def put(clip, name, G, par): L = [np.linalg.inv(a) @ g for a, g in zip(par, G)]; self.patch.setdefault(clip, {})[nd[name]] = (us, np.array([m[:3, 3] for m in L]), np.array([quat(m[:3, :3]) for m in L]))
        up = lambda name: self.i[self.j['nodes'][self.par[nd[name]]]['name']]; sm = lambda x: x * x * (3 - 2 * x)
        for clip in self.clips:
            kind = clip.split('_')[-1]; loose = kind in ('Hit', 'Die', 'Cheer')
            if clip == next(iter(H.values()))['clip']: continue
            P0 = [self.pose(clip, u) for u in us]
            for s, h in H.items():
                w, l, b = self.i['Wrist.' + s], self.i['LowerArm.' + s], self.i[h['bone']]; I = self.pose(h['clip'], h['u'])
                if not loose:       # only slide the weapon into the hand; its angle and the arms stay as they are
                    if two and s != 'R': continue
                    q = np.linalg.inv(I[w]) @ I[b] @ self.ibm[b] @ [*h['p'], 1]; Gb = []
                    for A in P0: T = np.eye(4); T[:3, 3] = (A[w] @ q - A[b] @ self.ibm[b] @ [*h['p'], 1])[:3]; Gb.append(T @ A[b])
                    put(clip, h['bone'], Gb, [A[up(h['bone'])] for A in P0]); continue
                Gw = [A[l] @ np.linalg.inv(I[l]) @ I[w] for A in P0]; Gb = [g @ np.linalg.inv(I[w]) @ I[b] for g in Gw]
                put(clip, 'Wrist.' + s, Gw, [A[up('Wrist.' + s)] for A in P0])
                if two and s != 'R': continue
                if kind == 'Die':
                    A = P0[-1]; body = A[self.i['Head']][:3, 3] - A[self.i['Hips']][:3, 3]; body[1] = 0; body /= np.linalg.norm(body) + 1e-9; E = Gb[-1] @ self.ibm[b]; d = E[:3, :3] @ h['d']; d /= np.linalg.norm(d); body = body if body @ d > 0 else -body
                    x = np.cross(d, body); c = d @ body; K = np.array([[0, -x[2], x[1]], [x[2], 0, -x[0]], [-x[1], x[0], 0]]); R = np.eye(3) + K + K @ K / (1 + c); p = (E @ [*h['p'], 1])[:3]; hip = A[self.i['Hips']][:3, 3]; side = p - hip; side[1] = 0; side -= body * (side @ body); m = np.linalg.norm(side); p1 = np.array([p[0], .045, p[2]]) + side / max(m, 1e-6) * max(.42 - m, 0)
                    q0 = quat(Gb[-1][:3, :3]); G1 = np.eye(4); G1[:3, :3] = R @ E[:3, :3]; G1[:3, 3] = p1 - G1[:3, :3] @ h['p']; G1 = G1 @ self.bind[b]; q1 = quat(G1[:3, :3])
                    for k, u in enumerate(us):
                        f = sm(np.clip((u - .35) / .40, 0, 1)); a, c_ = quat(Gb[k][:3, :3]), q1; c_ = c_ if a @ c_ > 0 else -c_; q = a * (1 - f) + c_ * f; q /= np.linalg.norm(q); pa = (Gb[k] @ self.ibm[b] @ [*h['p'], 1])[:3]; N = trs([0, 0, 0], q, [1, 1, 1]); pt = pa * (1 - f) + p1 * f; loc = (self.ibm[b] @ [*h['p'], 1])[:3]; N[:3, 3] = pt - N[:3, :3] @ loc; Gb[k] = N
                put(clip, h['bone'], Gb, [A[up(h['bone'])] for A in P0])

    def skin(self, V, J, W, clip=None, u=0.0):
        M = self.pose(clip, u) @ self.ibm; H = np.c_[V, np.ones(len(V))]; out = np.zeros((len(V), 3))
        for c in range(4): out += W[:, c, None] * np.einsum('nij,nj->ni', M[J[:, c]], H)[:, :3]
        return out


def quat(R):
    R = R / np.linalg.norm(R, axis=0); K = np.array([[R[0, 0] - R[1, 1] - R[2, 2], 0, 0, 0], [R[0, 1] + R[1, 0], R[1, 1] - R[0, 0] - R[2, 2], 0, 0], [R[0, 2] + R[2, 0], R[1, 2] + R[2, 1], R[2, 2] - R[0, 0] - R[1, 1], 0], [R[2, 1] - R[1, 2], R[0, 2] - R[2, 0], R[1, 0] - R[0, 1], R[0, 0] + R[1, 1] + R[2, 2]]]); return np.linalg.eigh(K, UPLO='L')[1][:, -1]


class Buf:
    def __init__(self): self.b = bytearray(); self.views = []; self.acc = []

    def add(self, arr, typ, target=None, minmax=False):
        arr = np.ascontiguousarray(arr)
        while len(self.b) % 4: self.b.append(0)
        v = dict(buffer=0, byteOffset=len(self.b), byteLength=arr.nbytes)
        if target: v['target'] = target
        self.views.append(v); self.b += arr.tobytes()
        ct = {'f4': 5126, 'u2': 5123, 'u1': 5121, 'u4': 5125}[arr.dtype.str[1:]]
        a = dict(bufferView=len(self.views) - 1, componentType=ct, count=len(arr), type=typ)
        if minmax: m = arr.reshape(len(arr), -1); a['min'] = [float(x) for x in m.min(0)]; a['max'] = [float(x) for x in m.max(0)]
        self.acc.append(a); return len(self.acc) - 1


def write(path, rig, name, m, clips=True, emissive=False):
    """m: P,N,T,U,J,W,I. Every node, rest pose and inverse bind matrix is copied from the rig's file."""
    B = Buf(); S = rig.j; at = {}
    for k, key, t, d in (('POSITION', 'P', 'VEC3', 'f4'), ('NORMAL', 'N', 'VEC3', 'f4'), ('TANGENT', 'T', 'VEC4', 'f4'), ('TEXCOORD_0', 'U', 'VEC2', 'f4'), ('JOINTS_0', 'J', 'VEC4', 'u1'), ('WEIGHTS_0', 'W', 'VEC4', 'f4')):
        at[k] = B.add(m[key].astype(d), t, 34962, k == 'POSITION')
    ix = B.add(m['I'].reshape(-1).astype('u2' if len(m['P']) < 65535 else 'u4'), 'SCALAR', 34963)
    nodes = json.loads(json.dumps(S['nodes']))
    for n in nodes:
        if 'mesh' in n: n['mesh'] = 0
    tex = ['albedo.png', 'normal.png', 'orm.png'] + (['emissive.png'] if emissive else [])
    mat = dict(name=name, pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2)), normalTexture=dict(index=1), occlusionTexture=dict(index=2))
    if emissive: mat['emissiveTexture'] = dict(index=3); mat['emissiveFactor'] = [1, 1, 1]
    sk = json.loads(json.dumps(S['skins'][0])); sk['inverseBindMatrices'] = B.add(accessor(S, rig.b, sk['inverseBindMatrices']).astype('f4'), 'MAT4')
    g = dict(asset=dict(version='2.0', generator='grubcraft units-concord'), scene=0, scenes=S['scenes'], nodes=nodes, skins=[sk], materials=[mat],
             meshes=[dict(name=name, primitives=[dict(attributes=at, indices=ix, material=0)])],
             textures=[dict(source=k, sampler=0) for k in range(len(tex))], images=[dict(uri=t) for t in tex], samplers=[dict(magFilter=9729, minFilter=9987)])
    if clips and S.get('animations'):
        mp = {}; anims = []
        def cp(i, mm=False):
            if i not in mp: mp[i] = B.add(accessor(S, rig.b, i), S['accessors'][i]['type'], None, mm)
            return mp[i]
        for a in S['animations']:
            pt = rig.patch.get(a['name'], {}); ch = [c for c in a['channels'] if not (c['target']['node'] in pt and c['target']['path'] != 'scale')]; used = sorted({c['sampler'] for c in ch}); a = dict(a, samplers=[a['samplers'][k] for k in used], channels=[dict(c, sampler=used.index(c['sampler'])) for c in ch]); T = max(accessor(S, rig.b, s['input'])[-1, 0] for s in rig.clips[a['name']]['samplers'])
            anims.append(dict(name=a['name'], channels=a['channels'], samplers=[dict(input=cp(s['input'], True), output=cp(s['output']), interpolation=s.get('interpolation', 'LINEAR')) for s in a['samplers']]))
            for node, (us, t, q) in pt.items():
                q = q.copy()
                for k in range(1, len(q)):
                    if q[k] @ q[k - 1] < 0: q[k] = -q[k]
                ti = B.add((us * T).astype('f4').reshape(-1, 1), 'SCALAR', None, True)
                for pth, v, ty in (('translation', t, 'VEC3'), ('rotation', q, 'VEC4')): anims[-1]['samplers'].append(dict(input=ti, output=B.add(v.astype('f4'), ty), interpolation='LINEAR')); anims[-1]['channels'].append(dict(sampler=len(anims[-1]['samplers']) - 1, target=dict(node=node, path=pth)))
        g['animations'] = anims
    g['accessors'] = B.acc; g['bufferViews'] = B.views; bb = bytes(B.b) + b'\0' * (-len(B.b) % 4); g['buffers'] = [dict(byteLength=len(bb))]
    js = json.dumps(g, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f:
        f.write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(bb)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(bb), b'BIN\0') + bb)


def quantise(W):
    J = np.argsort(-W, 1)[:, :4]; w = np.take_along_axis(W, J, 1); w[w < 0.01] = 0; w /= w.sum(1, keepdims=True)
    return np.where(w > 0, J, 0).astype(np.uint8), w.astype(np.float32)
