"""UV- and weight-keeping detail levels, through Blender's collapse decimator. mesh dict: P N T U W F"""
import bpy, numpy as np
from bake import tangents, nz


def _obj(m):
    P, k = np.unique(np.round(m['P'], 6), axis=0, return_inverse=True); F = k.ravel()[m['F']]; ok = (F[:, 0] != F[:, 1]) & (F[:, 1] != F[:, 2]) & (F[:, 0] != F[:, 2]); F, G = F[ok], m['F'][ok]
    me = bpy.data.meshes.new('l'); me.from_pydata(P.tolist(), [], F.tolist()); me.update(); uv = me.uv_layers.new(name='u'); 
    assert len(me.polygons) == len(F); uv.data.foreach_set('uv', (m['U'][G.reshape(-1)] * [1, -1] + [0, 1]).ravel())
    o = bpy.data.objects.new('l', me); bpy.context.scene.collection.objects.link(o); first = np.zeros(len(P), int); first[k.ravel()] = np.arange(len(k.ravel())); W = m['W'][first]
    for j in range(W.shape[1]):
        g = o.vertex_groups.new(name=str(j))
        for i in np.nonzero(W[:, j] > .004)[0]: g.add([int(i)], float(W[i, j]), 'REPLACE')
    return o, W.shape[1]


def decimate(m, target, crease=70):
    if len(m['F']) <= target: return m
    o, nw = _obj(m); d = o.modifiers.new('d', 'DECIMATE'); d.ratio = target / len(o.data.polygons); d.use_collapse_triangulate = True
    ev = o.evaluated_get(bpy.context.evaluated_depsgraph_get()); me = ev.to_mesh(); n = len(me.vertices); P = np.empty(n * 3); me.vertices.foreach_get('co', P); P = P.reshape(-1, 3)
    L = np.empty(len(me.loops), int); me.loops.foreach_get('vertex_index', L); U = np.empty(len(L) * 2); me.uv_layers[0].data.foreach_get('uv', U); U = U.reshape(-1, 2) * [1, -1] + [0, 1]
    W = np.zeros((n, nw))
    for i, v in enumerate(me.vertices):
        for g in v.groups: W[i, g.group] = g.weight
    s = W.sum(1, keepdims=True); W = W / np.maximum(s, 1e-9); F = L.reshape(-1, 3); ev.to_mesh_clear(); bpy.data.objects.remove(o)
    fn = np.cross(P[F[:, 1]] - P[F[:, 0]], P[F[:, 2]] - P[F[:, 0]]); N = corner_normals(P, F, fn, crease)
    return weld(P[L], N, U, W[L])


def corner_normals(P, F, fn, crease):
    """smooth normals that split across edges sharper than crease degrees"""
    u = nz(fn); vf = [[] for _ in range(len(P))]
    for t, f in enumerate(F):
        for v in f: vf[v].append(t)
    c = np.cos(np.radians(crease)); out = np.empty((len(F) * 3, 3))
    for t, f in enumerate(F):
        for k, v in enumerate(f):
            q = np.array(vf[v]); q = q[u[q] @ u[t] > c]; out[t * 3 + k] = fn[q].sum(0) if len(q) else fn[t]
    return nz(out)


def weld(P, N, U, W):
    key = np.round(np.hstack([P * 1e5, N * 200, U * 8192])).astype('i8'); _, i, inv = np.unique(key, axis=0, return_index=True, return_inverse=True); F = inv.reshape(-1, 3); P, N, U, W = P[i], N[i], U[i], W[i]
    return dict(P=P, N=N, T=tangents(P, N, U, F), U=U, W=W, F=F)
