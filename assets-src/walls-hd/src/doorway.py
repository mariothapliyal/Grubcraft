"""python3 doorway.py DIR: the clear way through every gate state and level, as the game's clearance check sees it.
The band a unit's body fills runs from 0.1 to 1.2 above the threshold; the widest unit is 2.7 tiles, a file of
men needs less. Also prints the headroom."""
import glob
import json
import struct
import sys
import numpy as np


def tris(path):
    d = open(path, 'rb').read()
    n = struct.unpack('<I', d[12:16])[0]
    j, b = json.loads(d[20:20 + n]), d[28 + n:]
    out = []
    for m in j['meshes']:
        for q in m['primitives']:
            def acc(i):
                a = j['accessors'][i]
                v = j['bufferViews'][a['bufferView']]
                t = {5126: np.float32, 5123: np.uint16, 5125: np.uint32}[a['componentType']]
                k = {'SCALAR': 1, 'VEC3': 3}[a['type']]
                return np.frombuffer(b, t, a['count'] * k, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, k)
            out.append(acc(q['attributes']['POSITION'])[acc(q['indices'])[:, 0].astype(int)].reshape(-1, 3, 3))
    return np.vstack(out).astype(float)


for f in sorted(glob.glob(sys.argv[1] + '/*gate*_lod?.glb')):
    if 'leaf' in f or 'piece' in f:
        continue
    T = tris(f)
    g = np.array([(a, b) for a in np.linspace(0, 1, 25) for b in np.linspace(0, 1, 25) if a + b <= 1])
    P = (T[:, None, 0] + g[None, :, :1] * (T[:, 1] - T[:, 0])[:, None] + g[None, :, 1:] * (T[:, 2] - T[:, 0])[:, None]).reshape(-1, 3)
    mid = P[(np.abs(P[:, 2]) < 1.0) & (np.abs(P[:, 0]) < 1.1)]
    floor = mid[mid[:, 1] < 0.3][:, 1].max(initial=0)
    band = P[(P[:, 1] > floor + 0.1) & (P[:, 1] < floor + 1.2) & (np.abs(P[:, 0]) < 1.1)]
    l, r = band[band[:, 2] < 0][:, 2].max(initial=-9), band[band[:, 2] >= 0][:, 2].min(initial=9)
    head = mid[mid[:, 1] > floor + 0.5][:, 1].min(initial=9)
    print(f"{f.split('/')[-1]:44s} floor {floor:.2f}  clear width {r - l:.2f}  headroom {head - floor:.2f}  {'ok' if r - l >= 2.8 else 'BLOCKED'}")
