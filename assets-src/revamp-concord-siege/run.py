"""python run.py MODEL [out root]: build, pack, bake and write the four detail levels"""
import sys, os, time, json, importlib, shutil
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), '/tmp/w/src_wm']
import numpy as np, wm, bake, export
REF = os.environ.get('REF_DIR', '/tmp/w/src'); name = sys.argv[1]; root = sys.argv[2] if len(sys.argv) > 2 else '/tmp/w/out'
def emit(K, slug, title, out, ref=None, clips=None, size=2048, patch=None, painters=None, mud=.55, single=None):
    t = time.time(); ppm = K.pack(size); print(f'{slug}: {len(K.charts)} charts, {ppm:.0f} px/m, pack {time.time() - t:.0f}s', flush=True); t = time.time(); em = bake.bake(K, out, mud=mud, painters=painters); print(f'bake {time.time() - t:.0f}s', flush=True)
    names = export.joints(ref) if ref else sorted({b for f in K.faces[0] for b in ([f[5]] if isinstance(f[5], str) else [])}); tr = {}; bb = None
    for l in range(4):
        m = K.mesh(l, names); p = f'{out}/{slug}_lod{l}.glb'; tr[f'lod{l}'] = export.write(p, title, m, ref, clips if l == 0 else None, em); bad = [k for k in 'PNTUW' if not np.isfinite(m[k]).all()]; assert not bad, bad
        if l == 0: bb = [m['P'].min(0).round(3).tolist(), m['P'].max(0).round(3).tolist()]
    if patch: patch(f'{out}/{slug}_lod0.glb')
    f = dict(name=title, slug=slug, triangles=tr, bbox_m=dict(min=bb[0], max=bb[1]), texture=size, px_per_m=round(ppm), clips=clips); json.dump(f, open(out + '/facts.json', 'w'), indent=1); print(tr, bb)
if __name__ == '__main__': importlib.import_module(name).main(emit, REF, root)
