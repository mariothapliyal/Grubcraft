"""Build one or more models: build.py NAME... [--out DIR] [--nopaint]. Writes, in DIR/<model>/:
  <model>_lod0..3.glb (finished), <model>_stage1|stage2|stage3|damaged_lod0..3.glb, <model>_pieces_lod0..3.glb
  (one node a falling chunk, its origin at its own middle) and albedo, team, normal, orm, emissive .png, facts.json."""
import sys, os, json, time, importlib
from cx import *
A = sys.argv[1:]; OUT = A[A.index('--out') + 1] if '--out' in A else '/tmp/out'
names = [a for i, a in enumerate(A) if not a.startswith('--') and (i == 0 or A[i - 1] != '--out')]


def make(B, out, paint=True, states=None):
    d = f'{out}/{B.name}'; os.makedirs(d, exist_ok=True); t0 = time.time(); B.pack(); facts = {'name': B.name, 'density_px_per_tile': round(B.density), 'atlas': B.atlas, 'triangles': {}}
    for st, tag in states or (('4', ''), ('1', '_stage1'), ('2', '_stage2'), ('3', '_stage3'), ('d', '_damaged'), ('p', '_pieces')):
        Convex.far_mode = 'pieces' if st == 'p' else 'struck' if st in 'dD' else 'whole'
        items = B.pieces() if st == 'p' else B.items(st)
        if not items: continue
        for lod in range(4):
            bud = getattr(B, 'budget', LOD_BUDGET[B.kind])[lod] if not (st == 'p' and hasattr(B, 'piece_budget')) else B.piece_budget[lod]; bud = int(bud * 0.9) if st == 'p' else bud
            nodes, n = B.mesh(items, max(lod, 1) if st == 'p' else lod, bud)
            facts['triangles'].setdefault(tag.strip('_') or 'finished', []).append(n)
            write_glb(f'{d}/{B.name}{tag}_lod{lod}.glb', nodes, B.name + tag, pivots=st == 'p')
    P = np.concatenate([i.part.points() for i in B.items(states[0][0] if states else '4')]); facts['min'], facts['max'] = P.min(0).round(3).tolist(), P.max(0).round(3).tolist()
    json.dump(facts, open(f'{d}/facts.json', 'w'), indent=1)
    t1 = time.time()
    if paint:
        import paint as pt; pt.paint(B, d)
    print(json.dumps(facts), 'charts', len(B.charts), 'geo %.0fs paint %.0fs' % (t1 - t0, time.time() - t1), flush=True)


if __name__ == '__main__':
    for n in names:
        m = importlib.import_module('models.' + n.replace('-', '_')); bs = m.build()
        for B in (bs if isinstance(bs, list) else [bs]):
            make(B, OUT, '--nopaint' not in A, getattr(B, 'states', None))
