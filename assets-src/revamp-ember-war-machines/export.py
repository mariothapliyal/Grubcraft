"""glTF writer: copies nodes, joints, rest pose and the wanted clips byte for byte from today's game model."""
import json, struct, sys, os
import numpy as np
CT = {5126: 'f4', 5123: 'u2', 5121: 'u1', 5125: 'u4'}; NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}
def load(p):
    d = open(p, 'rb').read(); n = struct.unpack('<I', d[12:16])[0]; return json.loads(d[20:20 + n]), d[28 + n:]
def acc(j, b, i):
    a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; c = NC[a['type']]
    return np.frombuffer(b, CT[a['componentType']], a['count'] * c, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, c)

class Buf:
    def __init__(self): self.b = bytearray(); self.views = []; self.acc = []
    def add(self, arr, typ, target=None, mm=False):
        arr = np.ascontiguousarray(arr)
        while len(self.b) % 4: self.b.append(0)
        v = dict(buffer=0, byteOffset=len(self.b), byteLength=arr.nbytes)
        if target: v['target'] = target
        self.views.append(v); self.b += arr.tobytes()
        ct = {'f4': 5126, 'u2': 5123, 'u1': 5121, 'u4': 5125}[arr.dtype.str[1:]]
        a = dict(bufferView=len(self.views) - 1, componentType=ct, count=arr.size // NC[typ], type=typ)
        if mm: m = arr.reshape(-1, NC[typ]); a['min'] = [float(x) for x in m.min(0)]; a['max'] = [float(x) for x in m.max(0)]
        self.acc.append(a); return len(self.acc) - 1

def joints(ref):
    j, b = load(ref); return [j['nodes'][k]['name'] for k in j['skins'][0]['joints']]

def write(path, name, m, ref=None, clips=None, emissive=False):
    B = Buf(); at = {}
    at['POSITION'] = B.add(m['P'].astype('<f4'), 'VEC3', 34962, True); at['NORMAL'] = B.add(m['N'].astype('<f4'), 'VEC3', 34962)
    at['TANGENT'] = B.add(m['T'].astype('<f4'), 'VEC4', 34962); at['TEXCOORD_0'] = B.add(np.clip(m['U'], 0, 1).astype('<f4'), 'VEC2', 34962)
    if ref:
        at['JOINTS_0'] = B.add(m['J'].astype('u1'), 'VEC4', 34962); at['WEIGHTS_0'] = B.add(m['W'].astype('<f4'), 'VEC4', 34962)
    I = m['I'].reshape(-1); ix = B.add(I.astype('<u2' if len(m['P']) < 65535 else '<u4'), 'SCALAR', 34963)
    tex = ['albedo.png', 'normal.png', 'orm.png'] + (['emissive.png'] if emissive else [])
    mat = dict(name=name, pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2)), normalTexture=dict(index=1), occlusionTexture=dict(index=2))
    if emissive: mat['emissiveTexture'] = dict(index=3); mat['emissiveFactor'] = [1, 1, 1]
    g = dict(asset=dict(version='2.0', generator='grubcraft war machines'), scene=0, meshes=[dict(name=name, primitives=[dict(attributes=at, indices=ix, material=0)])], materials=[mat],
             textures=[dict(source=k, sampler=0) for k in range(len(tex))], images=[dict(uri=t) for t in tex], samplers=[dict(magFilter=9729, minFilter=9987)])
    if ref:
        j, b = load(ref); nodes = json.loads(json.dumps(j['nodes'])); g['scenes'] = j['scenes']; sk = json.loads(json.dumps(j['skins'][0]))
        for n in nodes:
            if 'mesh' in n:
                if 'skin' in n: n['mesh'] = 0; n['name'] = name
                else: del n['mesh']
        sk['inverseBindMatrices'] = B.add(acc(j, b, sk['inverseBindMatrices']).astype('<f4'), 'MAT4'); g['skins'] = [sk]; g['nodes'] = nodes
        an = []
        for a in j.get('animations', []) if clips else []:
            if clips != 'all' and a['name'] not in clips: continue
            mp = {}
            def cp(i, mm=False):
                if i not in mp: A = j['accessors'][i]; mp[i] = B.add(acc(j, b, i), A['type'], None, mm)
                return mp[i]
            S = [dict(input=cp(s['input'], True), output=cp(s['output']), interpolation=s.get('interpolation', 'LINEAR')) for s in a['samplers']]
            an.append(dict(name=a['name'], samplers=S, channels=[dict(sampler=c['sampler'], target=c['target']) for c in a['channels']]))
        if an: g['animations'] = an
    else: g['nodes'] = [dict(name=name, mesh=0)]; g['scenes'] = [dict(nodes=[0])]
    g['accessors'] = B.acc; g['bufferViews'] = B.views
    while len(B.b) % 4: B.b.append(0)
    g['buffers'] = [dict(byteLength=len(B.b))]
    js = json.dumps(g, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f: f.write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(B.b)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(B.b), b'BIN\0') + bytes(B.b))
    return len(I) // 3
