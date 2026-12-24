"""faces whose map area is (almost) nil: they show one texel's colour. python3 uvcheck.py file.glb ..."""
import sys, trimesh, numpy as np
for f in sys.argv[1:]:
    m = trimesh.load(f, force='mesh', process=False); u = m.visual.uv; t = u[m.faces]; a = m.area_faces; e1, e2 = t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]; b = np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0]) / 2; k = np.median(b / np.maximum(a, 1e-12)); bad = (b < k * a * .01) & (a > 2e-5); print(f.split('/')[-1], len(m.faces), 'bad', bad.sum(), 'area %.4f' % a[bad].sum(), np.round(m.triangles_center[bad][np.argsort(-a[bad])][:4], 2).tolist())
