"""Horse joint weights, copied from the CC0 Quaternius horse the game's clips were made for."""
import json, base64, os
import numpy as np, trimesh
from scipy.spatial import cKDTree
from body import accessor
SRC = '/mnt/project-files/assets-src/quaternius/ultimate-animated-animals/glTF/Horse.gltf'
FOLD = {**{f'Ear{i}.{s}': f'Ear1.{s}' for s in 'LR' for i in (2, 3, 4)}, 'Tail2': 'Tail1', 'Tail4': 'Tail3', 'Tail6': 'Tail5', 'Body': 'Back'}


def horse_weights(X):
    """names (H_*) and weights for points X in rig space"""
    j = json.load(open(SRC)); u = j['buffers'][0]['uri']; b = base64.b64decode(u.split(',')[1]) if u.startswith('data') else open(os.path.join(os.path.dirname(SRC), u), 'rb').read()
    nm = [j['nodes'][k]['name'] for k in j['skins'][0]['joints']]; P, I, W, o = [], [], [], 0
    for m in j['meshes']:
        for q in m['primitives']:
            a = q['attributes']; v = accessor(j, b, a['POSITION']); J = accessor(j, b, a['JOINTS_0']); w = accessor(j, b, a['WEIGHTS_0']).astype(float); D = np.zeros((len(v), len(nm))); np.add.at(D, (np.arange(len(v))[:, None], J), w)
            P.append(v); W.append(D); I.append(accessor(j, b, q['indices']).reshape(-1, 3).astype(int) + o); o += len(v)
    P = np.vstack(P) * .44 + [0, -.79156, .37561]; I = np.vstack(I); W = np.vstack(W); W /= W.sum(1, keepdims=True)
    m = trimesh.Trimesh(P, I, process=False); s, f = trimesh.sample.sample_surface(m, 400000, seed=1); bc = trimesh.triangles.points_to_barycentric(P[I[f]], s)
    d, i = cKDTree(s).query(X, k=6, workers=4); w = 1 / (d + .01); w /= w.sum(1, keepdims=True); R = ((W[I[f[i]]] * bc[i][..., None]).sum(2) * w[..., None]).sum(1)
    out = {}
    for k, n in enumerate(nm):
        n = FOLD.get(n, n); out['H_' + n] = out.get('H_' + n, 0) + R[:, k]
    # no stray weight across the two sides of the legs
    for n in out:
        if n[-2:] in ('.L', '.R') and 'Ear' not in n: out[n] = out[n] * np.clip(.5 + X[:, 0] * (1 if n[-1] == 'L' else -1) / .06, 0, 1)
    names = [n for n in out if out[n].max() > 0]; R = np.stack([out[n] for n in names], 1); return np.array(names), R / R.sum(1, keepdims=True)
