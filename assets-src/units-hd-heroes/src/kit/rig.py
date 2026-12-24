"""Write a mesh on the game's own rig: every node, rest pose and inverse bind matrix is copied byte for byte from the
reference glb, so clips made for the old models play unchanged. Optional clips are copied from the fight library."""
import json, struct
import numpy as np
from body import SK, load_glb, accessor


class Buf:
    def __init__(self):
        self.b = bytearray(); self.views = []; self.acc = []

    def add(self, arr, typ, target=None, minmax=False):
        arr = np.ascontiguousarray(arr)
        while len(self.b) % 4: self.b.append(0)
        v = dict(buffer=0, byteOffset=len(self.b), byteLength=arr.nbytes)
        if target: v['target'] = target
        self.views.append(v); self.b += arr.tobytes()
        ct = {'f': 5126, 'H': 5123, 'B': 5121, 'I': 5125}[arr.dtype.char if arr.dtype.char != 'L' else 'I']
        a = dict(bufferView=len(self.views) - 1, componentType=ct, count=len(arr), type=typ)
        if minmax:
            m = arr.reshape(len(arr), -1); a['min'] = [float(x) for x in m.min(0)]; a['max'] = [float(x) for x in m.max(0)]
        self.acc.append(a); return len(self.acc) - 1


def quantise(W):
    """62-wide weights -> 4 joints + weights, normalised"""
    J = np.argsort(-W, 1)[:, :4]; w = np.take_along_axis(W, J, 1); w[w < 0.01] = 0
    w /= w.sum(1, keepdims=True); J = np.where(w > 0, J, 0)
    return J.astype(np.uint8), w.astype(np.float32)


def write(path, name, m, clips=(), tex=('albedo.png', 'normal.png', 'orm.png'), emissive=False):
    tex = tuple(tex) + (('emissive.png',) if emissive else ())
    """m: dict P,N,T,U,J,W,I. clips: iterable of (glb path, clip name)"""
    B = Buf(); at = {}
    at['POSITION'] = B.add(m['P'].astype('f4'), 'VEC3', 34962, True)
    at['NORMAL'] = B.add(m['N'].astype('f4'), 'VEC3', 34962)
    at['TANGENT'] = B.add(m['T'].astype('f4'), 'VEC4', 34962)
    at['TEXCOORD_0'] = B.add(m['U'].astype('f4'), 'VEC2', 34962)
    at['JOINTS_0'] = B.add(m['J'].astype('u1'), 'VEC4', 34962)
    at['WEIGHTS_0'] = B.add(m['W'].astype('f4'), 'VEC4', 34962)
    I = m['I'].reshape(-1); ix = B.add(I.astype('u2' if len(m['P']) < 65535 else 'u4'), 'SCALAR', 34963)
    nodes = json.loads(json.dumps(SK.j['nodes']))
    for n in nodes:
        if 'mesh' in n: n['mesh'] = 0; n['name'] = name
    g = dict(asset=dict(version='2.0', generator='grubcraft units-hd'), scene=0, scenes=SK.j['scenes'], nodes=nodes,
             meshes=[dict(name=name, primitives=[dict(attributes=at, indices=ix, material=0)])],
             materials=[dict(name=name, doubleSided=bool(m.get('ds', False)), pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2)),
                             normalTexture=dict(index=1), occlusionTexture=dict(index=2))],
             textures=[dict(source=k, sampler=0) for k in range(len(tex))], images=[dict(uri=t) for t in tex],
             samplers=[dict(magFilter=9729, minFilter=9987)])
    if emissive: g['materials'][0].update(emissiveTexture=dict(index=3), emissiveFactor=[1, 1, 1])
    sk = json.loads(json.dumps(SK.j['skins'][0]))
    sk['inverseBindMatrices'] = B.add(accessor(SK.j, SK.b, sk['inverseBindMatrices']).astype('f4'), 'MAT4')
    g['skins'] = [sk]
    ni = {n.get('name'): k for k, n in enumerate(nodes)}; src = {}; anims = []
    for p, cn in clips:
        if p not in src: src[p] = load_glb(p)
        j, b = src[p]; a = next(x for x in j['animations'] if x['name'] == cn); mp = {}
        def cp(i, mm=False):
            if i not in mp:
                A = j['accessors'][i]; mp[i] = B.add(accessor(j, b, i), A['type'], None, mm)
            return mp[i]
        S = [dict(input=cp(s['input'], True), output=cp(s['output']), interpolation=s.get('interpolation', 'LINEAR')) for s in a['samplers']]
        C = []
        for c in a['channels']:
            nm = j['nodes'][c['target']['node']].get('name')
            if nm in ni: C.append(dict(sampler=c['sampler'], target=dict(node=ni[nm], path=c['target']['path'])))
        anims.append(dict(name=cn, samplers=S, channels=C))
    if anims: g['animations'] = anims
    g['accessors'] = B.acc; g['bufferViews'] = B.views; g['buffers'] = [dict(byteLength=len(B.b) + (-len(B.b)) % 4)]
    js = json.dumps(g, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); bb = bytes(B.b) + b'\0' * (-len(B.b) % 4)
    with open(path, 'wb') as f:
        f.write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(bb)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(bb), b'BIN\0') + bb)


def clip_names(p): return [a['name'] for a in load_glb(p)[0]['animations']]
