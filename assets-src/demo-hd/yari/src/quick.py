import sys, numpy as np, time
sys.path.insert(0, '.')
import yari, assemble as A
v = sys.argv[1]; pose = sys.argv[2]; lod = int(sys.argv[3])
parts, J = yari.build(yari.VARIANTS[v], pose)
rects, d = A.pack(parts); print('density px/m', round(d), 'parts', len(parts))
t = time.time(); meshes, h = A.build_lod(parts, lod); print('lod', lod, 'h', round(h, 4), 'tris', A.count(meshes), round(time.time() - t, 1), 's')
bad = A.check_closed(meshes); print('NOT closed:', bad)
