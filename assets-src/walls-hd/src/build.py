"""python3 build.py SET [SIZE] [SAMPLES]: builds and bakes one atlas set into ../ember/SET.
ONLY=name,name builds just those pieces into /tmp/walls-try (quick looks); COUNT=1 only counts triangles."""
import os
import sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True


def sets():
    import ember_walls as W
    d = {'palisade': W.palisade, 'stone_wall': lambda: sum(W.stone_wall(), []), 'castle_wall': lambda: sum(W.castle_wall(), [])} 
    try:
        import ember_gates as G
        import ember_towers as T
        d.update(G.SETS)
        d.update(T.SETS)
    except ImportError as e:
        print('left out:', e)
    return d


NEAR1 = {'gate': 5000, 'yagura_gatehouse': 5000}     # most triangles at level 1; the towers take 6000
if __name__ == '__main__':
    name = sys.argv[1]
    size = int(sys.argv[2]) if len(sys.argv) > 2 else 2048
    spp = int(sys.argv[3]) if len(sys.argv) > 3 else 5
    P = sets()[name]()
    for p in P:         # the plain run carries the folder's name, as the importer wants
        p.name = p.name.replace(' Run A', '')
    only = os.environ.get('ONLY')
    if only:
        P = [p for p in P if p.name in only.split(',')]
    for p in P:
        print(f'{p.name:30s}', [p.tris(l) for l in (0, 2, 3)])
    if not os.environ.get('COUNT'):
        import bake
        near = next((v for k, v in NEAR1.items() if name.startswith(k)), 6000 if name not in ('palisade', 'stone_wall', 'castle_wall') else 1000)
        t = {p.name: max(near if p.tris(0) > near * 1.3 else int(p.tris(0) * 0.45), int(p.tris(0) * 0.36)) for p in P}
        for p in P:
            for nm, (fn, _) in p.derived.items():       # falling pieces are light already: thin them less, or gaps open
                if ' Piece' in nm and 'gate' not in name:
                    t[nm] = int(0.6 * sum(len(f) - 2 for q in p.lo if 0 in q['lods'] and fn(q) for f in q['F']))
        bake.bake_set(P, '/tmp/walls-try/' + name if only else os.path.join(os.environ.get('OUT', '/mnt/project-files/assets-src/revamp/ember'), name), size, spp, t)
