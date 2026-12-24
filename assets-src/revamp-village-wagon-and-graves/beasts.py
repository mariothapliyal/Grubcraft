"""Ready-made revamp figures set onto another rig: loads their mesh and maps as raw pieces of the war machine kit."""
import numpy as np
from PIL import Image
import export
R = '/mnt/project-files/assets-src/revamp/'; TOK = np.array([[1, 0, 0], [0, 0, -1], [0, 1, 0.]])      # glTF to kit: (x, y, z) -> (x, -z, y)
lin = lambda s: np.where(s <= .04045, s / 12.92, ((s + .055) / 1.055) ** 2.4)
def image(K, key, folder, px, albedo='albedo.png', tint=None):
    o = lambda n, m: np.asarray(Image.open(R + folder + '/' + n).convert(m).resize((px, px), Image.LANCZOS), np.float32) / 255
    a = lin(o(albedo, 'RGB')); a = a if tint is None else a * np.asarray(tint); n = o('normal.png', 'RGB') * 2 - 1; K.images[key] = dict(px=(px, px), albedo=a, normal=n / np.linalg.norm(n, axis=-1, keepdims=True), orm=o('orm.png', 'RGB'), team=o('team.png', 'L'))
def uvf(key, U):
    def f(K):
        im = K.images[key]; x, y, w, h = im['rect']; u, v = np.clip(U[:, 0], 0, 1), np.clip(U[:, 1], 0, 1); a, b = (v, u) if im['rot'] else (u, v); return np.stack([(x + a * w) / K.W, (y + b * h) / K.W], 1)
    return f
def load(folder, slug, l):
    """positions in kit space, faces, uv, dense weights, joint names, joint places"""
    j, b = export.load(f'{R}{folder}/{slug}_lod{l}.glb'); m = j['meshes'][0]['primitives'][0]; a = m['attributes']; g = lambda k: export.acc(j, b, a[k])
    J, W = g('JOINTS_0').astype(int), g('WEIGHTS_0').astype(float); s = j['skins'][0]; names = [j['nodes'][i]['name'] for i in s['joints']]; w = np.zeros((len(J), len(names)))
    for k in range(4): np.add.at(w, (np.arange(len(J)), J[:, k]), W[:, k])
    IB = export.acc(j, b, s['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1); at = {n: TOK @ np.linalg.inv(IB[i])[:3, 3] for i, n in enumerate(names)}
    return g('POSITION').astype(float) @ TOK.T, export.acc(j, b, m['indices']).astype(int).reshape(-1, 3), g('TEXCOORD_0').astype(float), w / w.sum(1, keepdims=True), names, at
def drop(P, F, W, bad):
    """leave out whole loose pieces for which bad(points, weights) holds"""
    import scipy.sparse as sp; _, i = np.unique(np.round(P * 5000), axis=0, return_inverse=True); i = i.ravel(); n = i.max() + 1; e = i[F]; _, c = sp.csgraph.connected_components(sp.coo_matrix((np.ones(len(F) * 2), (np.r_[e[:, 0], e[:, 1]], np.r_[e[:, 1], e[:, 2]])), (n, n)), directed=False); c = c[i]
    k = np.ones(c.max() + 1, bool)
    for q in range(c.max() + 1): k[q] = not bad(P[c == q], W[c == q])
    return F[k[c[F[:, 0]]]]
