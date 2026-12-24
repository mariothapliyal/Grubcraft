"""python3 check_solid.py SET...: finds game parts whose faces point inward (closed parts of negative volume)."""
import sys
import numpy as np
import build


def closed_volume(q):
    V, F = np.round(q['V'], 5), q['F']
    ids = {}
    key = [ids.setdefault(tuple(v), len(ids)) for v in V]
    edges = {}
    vol = 0.0
    c = V.mean(0)
    for f in F:
        k = [key[i] for i in f]
        for a, b in zip(k, k[1:] + k[:1]):
            if a != b:
                edges[(a, b)] = edges.get((a, b), 0) + 1
        for i in range(1, len(f) - 1):
            vol += np.dot(V[f[0]] - c, np.cross(V[f[i]] - c, V[f[i + 1]] - c)) / 6
    open_ = sum(1 for (a, b), n in edges.items() if edges.get((b, a), 0) != n)
    return vol, open_


for name in sys.argv[1:]:
    seen = set()
    for p in build.sets()[name]():
        for q in p.lo:
            v, o = closed_volume(q)
            if v < -1e-6 or (o and len(q['F']) > 40):
                k = (p.name, q['tag'], tuple(q['lods']), len(q['F']))
                if k not in seen:
                    seen.add(k)
                    print(p.name, q['tag'], q['lods'], len(q['F']), 'faces, volume', round(v, 5), 'open edges', o, 'at', np.round(q['c'], 2))
