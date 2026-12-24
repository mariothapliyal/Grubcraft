"""python3 fit_gate.py FOLDER: draws the tips of the Climbing Hulk's shin thorns in, so that the walker is 2.64 tiles wide at
game scale (0.606) and fits a gate. Edits the finished glb files' points beyond 2.0 m from the middle; hulk_looks.py runs it."""
import glob, json, re, struct, sys
import numpy as np
SOFT, HARD = 2.0, 2.155
def squeeze(path):
    b = bytearray(open(path, 'rb').read()); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n]); worst = 0; done = set(); views = []
    for m in j['meshes']:
        for p in m['primitives']:
            i = p['attributes']['POSITION']
            if i in done: continue
            done.add(i); a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; st = v.get('byteStride') or 12
            views.append((a, np.ndarray((a['count'], 3), '<f4', b, 28 + n + v.get('byteOffset', 0) + a.get('byteOffset', 0), (st, 4))))
            worst = max(worst, np.abs(views[-1][1][:, 0]).max())
    if worst <= HARD: return worst, worst
    for a, P in views:
        x = np.abs(P[:, 0]); k = x > SOFT; P[k, 0] = np.sign(P[k, 0]) * (SOFT + (x[k] - SOFT) * (HARD - SOFT) / (worst - SOFT)); a['min'], a['max'] = P.min(0).tolist(), P.max(0).tolist()
    t = json.dumps(j, separators=(',', ':')).encode(); t += b' ' * (-len(t) % 4); rest = bytes(b[20 + n:]); open(path, 'wb').write(struct.pack('<III', 0x46546C67, 2, 20 + len(t) + len(rest)) + struct.pack('<II', len(t), 0x4E4F534A) + t + rest)
    return worst, HARD
def main(d):
    for f in sorted(glob.glob(f'{d}/climbing-hulk*_lod?.glb')):
        if re.search(r'climbing-hulk(_whole)?_lod', f): print(f.split('/')[-1], '%.3f -> %.3f' % squeeze(f))
if __name__ == '__main__': main(sys.argv[1])
