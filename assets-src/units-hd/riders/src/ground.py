"""ground.py FOLDER CLIP...: lowers the skeleton's root where a walk or run hops off the ground (uses the shared clip-check tool; run once per build)."""
import sys, os
sys.path.insert(0, '/mnt/project-files/tools/clip-check'); import numpy as np, fix_clips as F
F.WORTH = .03; d = sys.argv[1]
def linear(path, clips):
    # the tool wants LINEAR keys; a stepped root track is resampled as LINEAR with doubled keys
    m = F.Model(path); j = m.j; blob = bytearray(m.b[m.base:]); J = j['skins'][0]['joints']; root = [i for i in J if m.par.get(i) not in J][0]; n = 0
    def add(a, typ):
        while len(blob) % 4: blob.append(0)
        a = np.asarray(a, '<f4'); j['bufferViews'].append(dict(buffer=0, byteOffset=len(blob), byteLength=a.nbytes)); blob.extend(a.tobytes()); e = dict(bufferView=len(j['bufferViews']) - 1, componentType=5126, count=len(a), type=typ)
        if typ == 'SCALAR': e.update(min=[float(a.min())], max=[float(a.max())])
        j['accessors'].append(e); return len(j['accessors']) - 1
    for A in j['animations']:
        for c in A['channels']:
            s = A['samplers'][c['sampler']]
            if A['name'] in clips and c['target'].get('node') == root and c['target']['path'] == 'translation' and s.get('interpolation') == 'STEP':
                t, o = m.arr(s['input']).ravel(), m.arr(s['output']); T = np.concatenate([[a, max(a + 1e-4, b - 1e-3)] for a, b in zip(t[:-1], t[1:])] + [[t[-1]]]); O = np.concatenate([np.repeat(o[:-1], 2, 0), o[-1:]]); A['samplers'].append(dict(input=add(T, 'SCALAR'), output=add(O, 'VEC3'), interpolation='LINEAR')); c['sampler'] = len(A['samplers']) - 1; n += 1
    if not n: return
    while len(blob) % 4: blob.append(0)
    j['buffers'][0]['byteLength'] = len(blob); t = F.json.dumps(j, separators=(',', ':')).encode(); t += b' ' * (-len(t) % 4)
    open(path, 'wb').write(F.struct.pack('<III', 0x46546C67, 2, 28 + len(t) + len(blob)) + F.struct.pack('<II', len(t), 0x4E4F534A) + t + F.struct.pack('<II', len(blob), 0x004E4942) + bytes(blob))
for f in F.find(d):
    linear(f, sys.argv[2:])
    m = F.Model(f); m.floor = m.skin(None, np.zeros(1))[0][:, 1].min(); C = {c: r for c in sys.argv[2:] for r in [F.curve(m, c, True)] if r}; C = {c: (T, np.minimum(w + .03, 0)) for c, (T, w) in C.items()}   # soles on the soil, not in it
    print({c: [round(float(w.min()), 2), round(float(w.max()), 2)] for c, (T, w) in C.items()}); F.apply(f, C)
