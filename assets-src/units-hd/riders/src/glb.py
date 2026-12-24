"""glTF writer on a reference rig: nodes, rest pose, inverse binds and clips are copied from the current game model."""
import sys
sys.path.insert(0, '/tmp/w/assets-src/units-hd/src')
import json, struct
import numpy as np
from body import load_glb, accessor, Skeleton
from rig import Buf, quantise


def write(path, name, sk, m, clips=False, extra=(), tex=('albedo.png', 'normal.png', 'orm.png')):
    """m: P N T U W(full, by sk.names) F; clips: copy the reference model's own clips; extra: other glbs whose clips to add"""
    B = Buf(); J, w = quantise(m['W'].copy()); at = {}
    at['POSITION'] = B.add(m['P'].astype('f4'), 'VEC3', 34962, True); at['NORMAL'] = B.add(m['N'].astype('f4'), 'VEC3', 34962); at['TANGENT'] = B.add(m['T'].astype('f4'), 'VEC4', 34962)
    at['TEXCOORD_0'] = B.add(m['U'].astype('f4'), 'VEC2', 34962); at['JOINTS_0'] = B.add(J, 'VEC4', 34962); at['WEIGHTS_0'] = B.add(w, 'VEC4', 34962)
    ix = B.add(m['F'].reshape(-1).astype('u2' if len(m['P']) < 65535 else 'u4'), 'SCALAR', 34963)
    nodes = json.loads(json.dumps(sk.j['nodes']))
    for n in nodes:
        if 'mesh' in n: n['mesh'] = 0; n['name'] = name
    g = dict(asset=dict(version='2.0', generator='grubcraft units-hd riders'), scene=0, scenes=sk.j['scenes'], nodes=nodes, meshes=[dict(name=name, primitives=[dict(attributes=at, indices=ix, material=0)])],
             materials=[dict(name=name, pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2)), normalTexture=dict(index=1), occlusionTexture=dict(index=2))],
             textures=[dict(source=k, sampler=0) for k in range(3)], images=[dict(uri=t) for t in tex], samplers=[dict(magFilter=9729, minFilter=9987)])
    if len(tex) > 3: g['textures'].append(dict(source=3, sampler=0)); g['materials'][0].update(emissiveTexture=dict(index=3), emissiveFactor=[1, 1, 1])
    s = json.loads(json.dumps(sk.j['skins'][0])); s['inverseBindMatrices'] = B.add(accessor(sk.j, sk.b, s['inverseBindMatrices']).astype('f4'), 'MAT4'); g['skins'] = [s]
    an = []
    for j, b in ([(sk.j, sk.b)] if clips else []) + [load_glb(p) for p in extra]:
        mp = {}; ni = {n.get('name'): k for k, n in enumerate(nodes)}
        def cp(i, mm=False):
            if i not in mp: mp[i] = B.add(accessor(j, b, i), j['accessors'][i]['type'], None, mm)
            return mp[i]
        for a in j['animations']:
            S = [dict(input=cp(q['input'], True), output=cp(q['output']), interpolation=q.get('interpolation', 'LINEAR')) for q in a['samplers']]
            an.append(dict(name=a['name'], samplers=S, channels=[dict(sampler=c['sampler'], target=dict(node=ni[j['nodes'][c['target']['node']]['name']], path=c['target']['path'])) for c in a['channels'] if j['nodes'][c['target']['node']].get('name') in ni]))
    if an: g['animations'] = an
    g['accessors'] = B.acc; g['bufferViews'] = B.views; g['buffers'] = [dict(byteLength=len(B.b) + (-len(B.b)) % 4)]
    js = json.dumps(g, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); bb = bytes(B.b) + b'\0' * (-len(B.b) % 4)
    open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(bb)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(bb), b'BIN\0') + bb)


def full(sk, names, W):
    o = np.zeros((len(W), len(sk.names)))
    for k, n in enumerate(names): o[:, sk.i[str(n)]] += W[:, k]
    return o
