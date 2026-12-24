"""ground_fall.py GLB: Caravan_Die in the old clip lifts the horse as it rolls over. Set the pelvis height at every key so the
horse's lowest point rests on the ground, and lift the tipping cart's lowest wheel out of it. Clip names, keys and lengths stay.
After fall.py on claude/project-thread-vlridh, but measured on the skinned mesh instead of a set end height."""
import sys, struct, json, numpy as np
from rig import Rig, accessor
def rot(q):
    x, y, z, w = q; return np.array([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])
def lows(path, times=None, clip='Caravan_Die'):
    r = Rig(path); j, b = r.j, r.b; an = next(a for a in j['animations'] if a['name'] == clip); sk = j['skins'][0]; ib = accessor(j, b, sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1); par = {c: i for i, n in enumerate(j['nodes']) for c in n.get('children', [])}; P = j['meshes'][0]['primitives'][0]['attributes']
    V, J, W = accessor(j, b, P['POSITION']), accessor(j, b, P['JOINTS_0']).astype(int), accessor(j, b, P['WEIGHTS_0']).astype(float); W /= W.sum(1, keepdims=1); h = np.array([j['nodes'][i]['name'].startswith('H_') for i in sk['joints']])[J[np.arange(len(J)), W.argmax(1)]]; H = np.c_[V, np.ones(len(V))]; out = []
    ch = [(c['target']['node'], c['target']['path'], accessor(j, b, an['samplers'][c['sampler']]['input']).ravel(), accessor(j, b, an['samplers'][c['sampler']]['output']).astype(float)) for c in an['channels']]
    for t in times:
        L = []
        for i, n in enumerate(j['nodes']):
            v = dict(translation=np.array(n.get('translation', [0, 0, 0]), float), rotation=np.array(n.get('rotation', [0, 0, 0, 1]), float), scale=np.array(n.get('scale', [1, 1, 1]), float))
            for node, path_, x, y in ch:
                if node != i: continue
                if len(x) < 2: v[path_] = y[0]; continue
                k = min(max(np.searchsorted(x, t) - 1, 0), len(x) - 2); f = np.clip((t - x[k]) / (x[k+1] - x[k]), 0, 1); B = y[k+1] * (-1 if path_ == 'rotation' and y[k] @ y[k+1] < 0 else 1); v[path_] = y[k] * (1 - f) + B * f
            M = np.eye(4); q = v['rotation']; M[:3, :3] = rot(q / np.linalg.norm(q)) * v['scale']; M[:3, 3] = v['translation']; L.append(M)
        g = lambda i: g(par[i]) @ L[i] if i in par else L[i]
        X = np.einsum('nk,nkb,nb->n', W, (np.array([g(i) for i in sk['joints']]) @ ib)[J][:, :, 1], H); out.append((X[h].min(), X[~h].min()))
    return np.array(out)
def patch(path, clip='Caravan_Die', keys=26):
    for col, node in ((1, 'Cart'), (0, 'H_Pelvis')):
        r = Rig(path); d = open(path, 'rb').read(); n = struct.unpack_from('<I', d, 12)[0]; j = json.loads(d[20:20+n]); m = struct.unpack_from('<I', d, 20 + n)[0]; bin_ = bytearray(d[28+n:28+n+m]); a = next(a for a in j['animations'] if a['name'] == clip)
        ni = next(i for i, q in enumerate(j['nodes']) if q.get('name') == node); c = next(c for c in a['channels'] if c['target'] == {'node': ni, 'path': 'translation'}); s = a['samplers'][c['sampler']]; end = max(j['accessors'][q['input']]['max'][0] for q in a['samplers'])
        x, y = accessor(r.j, r.b, s['input']).ravel(), accessor(r.j, r.b, s['output']).astype(float); t = np.linspace(0, end, keys).astype('<f4'); t[-1] = end; p = np.stack([np.interp(t, x, y[:, i]) for i in range(3)], 1); p[:, 1] -= lows(path, t)[:, col]; p = p.astype('<f4'); ids = []
        for v, ty in ((t, 'SCALAR'), (p, 'VEC3')):  # its own keys: the old ones are shared with other clips
            bin_ += b'\0' * (-len(bin_) % 4); j['bufferViews'].append(dict(buffer=0, byteOffset=len(bin_), byteLength=v.nbytes)); bin_ += v.tobytes(); w = v.reshape(keys, -1); j['accessors'].append(dict(bufferView=len(j['bufferViews']) - 1, componentType=5126, count=keys, type=ty, min=w.min(0).tolist(), max=w.max(0).tolist())); ids.append(len(j['accessors']) - 1)
        a['samplers'].append(dict(input=ids[0], output=ids[1], interpolation='LINEAR')); c['sampler'] = len(a['samplers']) - 1; j['buffers'][0]['byteLength'] = len(bin_)
        js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(bin_)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(bin_), b'BIN\0') + bin_)
if __name__ == '__main__': patch(sys.argv[1]); print(lows(sys.argv[1], np.linspace(0, 1.25, 11)).round(3))
