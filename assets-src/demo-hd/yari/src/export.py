import sys, os, numpy as np, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import yari, assemble as A, tex
from PIL import Image
POSE_NAMES = {'stand': 'stand', 'brace': 'brace', 'march1': 'march1', 'march2': 'march2'}
def export(v, out, poses=None, lods=(0, 1, 2), bake=True):
    cfg = yari.VARIANTS[v]; os.makedirs(out, exist_ok=True)
    parts0, J0 = yari.build(cfg, 'stand'); rects, d = A.pack(parts0)
    if bake:
        maps = tex.bake_atlas(parts0, rects, d, cfg, J0); tex.save_maps(f'{out}/yari_{v}', *maps)
        # albedo as jpeg keeps the repo small
        Image.open(f'{out}/yari_{v}_albedo.png').convert('RGB').save(f'{out}/yari_{v}_albedo.jpg', quality=93, subsampling=0); os.remove(f'{out}/yari_{v}_albedo.png')
    T = dict(albedo=f'yari_{v}_albedo.jpg', normal=f'yari_{v}_normal.png', orm=f'yari_{v}_orm.png')
    rep = []
    for pose in (poses or yari.POSES):
        parts, J = yari.build(cfg, pose)
        for lod in lods:
            meshes, h = A.build_lod(parts, lod)
            bad = A.check_closed(meshes)
            P, N, UV, TAN, TRI = A.merge(meshes, rects)
            name = f'yari_{v}_{pose}_lod{lod}'
            A.write_glb(f'{out}/{name}.glb', P, N, UV, TAN, TRI, T, name)
            rep.append((name, len(TRI), len(P), bad)); print(name, 'tris', len(TRI), 'verts', len(P), 'unclosed parts:', bad, flush=True)
    return rep
if __name__ == '__main__':
    export(sys.argv[1], sys.argv[2], poses=sys.argv[3].split(',') if len(sys.argv) > 3 else None, lods=tuple(int(x) for x in sys.argv[4].split(',')) if len(sys.argv) > 4 else (0, 1, 2), bake=True)
