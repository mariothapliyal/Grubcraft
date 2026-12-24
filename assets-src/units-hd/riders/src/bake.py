"""Texture baking in numpy: rasterise a low mesh's UVs, look up the dense sculpt, make tangent-space normals and occlusion."""
import numpy as np, trimesh, xatlas, fast_simplification
from scipy.spatial import cKDTree
from scipy.ndimage import distance_transform_edt, gaussian_filter
from trimesh.ray.ray_pyembree import RayMeshIntersector


def nz(v): return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


def vnormals(V, F):
    n = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]); N = np.zeros_like(V)
    for k in range(3): np.add.at(N, F[:, k], n)
    return nz(N)


def simplify(V, F, n):
    v, f = fast_simplification.simplify(V.astype('f4'), F.astype('i4'), target_count=int(n), agg=4)
    m = trimesh.Trimesh(v, f, process=True); m.update_faces(m.nondegenerate_faces()); m.remove_unreferenced_vertices()
    return np.array(m.vertices), np.array(m.faces)


def unwrap(V, F, pad=4, res=1024, maxcost=4.0, N=None):
    a = xatlas.Atlas(); a.add_mesh(V.astype('f4'), F.astype('u4'), (vnormals(V, F) if N is None else N).astype('f4')); c = xatlas.ChartOptions(); c.max_cost = maxcost; c.normal_deviation_weight = 1.0; p = xatlas.PackOptions(); p.padding = pad; p.resolution = res; p.bilinear = True
    a.generate(c, p); vm, f, uv = a[0]
    uv = uv * (np.array([a.width, a.height]) / max(a.width, a.height)); uv = uv / max(1.0, uv.max()); return vm.astype(int), f.astype(int), uv


def tangents(V, N, U, F):
    """glTF tangents: +U direction, w so that cross(N,T)*w points up in V (V up = decreasing v)"""
    e1, e2 = V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]; d1, d2 = U[F[:, 1]] - U[F[:, 0]], U[F[:, 2]] - U[F[:, 0]]
    r = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]; s = np.sign(r)[:, None]
    t = nz((e1 * d2[:, 1:2] - e2 * d1[:, 1:2]) * s); b = nz((e2 * d1[:, :1] - e1 * d2[:, :1]) * s); w = np.abs(np.linalg.norm(np.cross(e1, e2), axis=1))[:, None]
    T, B = np.zeros_like(V), np.zeros_like(V)
    for k in range(3): np.add.at(T, F[:, k], t * w); np.add.at(B, F[:, k], b * w)
    T = nz(T - N * (T * N).sum(1, keepdims=True)); bad = ~np.isfinite(T).all(1) | (np.linalg.norm(T, axis=1) < .5)
    T[bad] = nz(np.cross(N[bad], [.3, .5, .8]))
    h = np.where((np.cross(N, T) * -B).sum(1) < 0, -1.0, 1.0)      # image v runs down, so 'up' is -B
    return np.concatenate([T, h[:, None]], 1)


def raster(U, F, size):
    """per texel: face index (-1 none) and barycentrics"""
    fi = np.full((size, size), -1, 'i4'); bc = np.zeros((size, size, 3), 'f4'); P = U * size - .5
    for t, (a, b, c) in enumerate(P[F]):
        lo = np.maximum(np.floor(np.minimum(np.minimum(a, b), c)).astype(int), 0); hi = np.minimum(np.ceil(np.maximum(np.maximum(a, b), c)).astype(int), size - 1)
        if (hi < lo).any(): continue
        x, y = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1)); D = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
        if abs(D) < 1e-9: continue
        u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / D; v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / D; w = 1 - u - v
        m = (u >= -1e-4) & (v >= -1e-4) & (w >= -1e-4); fi[y[m], x[m]] = t; bc[y[m], x[m]] = np.stack([u, v, w], -1)[m]
    return fi, bc


def lerp(A, F, fi, bc): return (A[F[fi]] * bc[..., None]).sum(-2)


def occlusion(P, N, m, rays=40, dist=.35, seed=0):
    rng = np.random.default_rng(seed); R = RayMeshIntersector(m); hit = np.zeros(len(P)); t = nz(np.cross(N, np.where(np.abs(N[:, :1]) < .8, [[1., 0, 0]], [[0, 1., 0]]))); b = np.cross(N, t)
    for k in range(rays):
        u, a = rng.uniform(0, 1, len(P)), 2 * np.pi * (rng.uniform(0, 1, len(P)) + k / rays); r = np.sqrt(u); d = t * (r * np.cos(a))[:, None] + b * (r * np.sin(a))[:, None] + N * np.sqrt(1 - u)[:, None]
        o = P + N * .003; i = R.intersects_first(o, d); h = i >= 0
        if dist < 9: q = np.zeros(len(P)); c = m.triangles_center[i[h]]; q[h] = np.linalg.norm(c - o[h], axis=1) < dist; h = q > 0
        hit += h
    return 1 - hit / rays


def fill(img, mask):
    """grow painted texels into the gaps so mip levels do not bleed"""
    i = distance_transform_edt(~mask, return_distances=False, return_indices=True); return img[i[0], i[1]]


def encode(nw, N, T):
    """world normals -> tangent space rgb 0..1"""
    n = nz(N); t = nz(T[..., :3] - n * (T[..., :3] * n).sum(-1, keepdims=True)); b = np.cross(n, t) * np.sign(T[..., 3:]); return np.stack([(nw * t).sum(-1), (nw * b).sum(-1), np.maximum((nw * n).sum(-1), .05)], -1)


_T = np.random.default_rng(11).uniform(0, 1, (64, 64, 64)).astype('f4')


def noise(p):
    """smooth value noise on points (n,3), one unit per lattice cell"""
    i = np.floor(p).astype(int); f = p - i; f = f * f * (3 - 2 * f); out = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1): out = out + _T[(i[:, 0] + a) & 63, (i[:, 1] + b) & 63, (i[:, 2] + c) & 63] * np.abs(1 - a - f[:, 0]) * np.abs(1 - b - f[:, 1]) * np.abs(1 - c - f[:, 2])
    return out


def fbm(p, o=4):
    s, a, t = 0, 1, 0
    for k in range(o): s = s + a * noise(p * 2 ** k + 17.3 * k); t += a; a *= .5
    return s / t
