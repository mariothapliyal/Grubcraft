"""Shared part system. A part is a surface function f(u,v)->xyz in the rest pose. The same function gives every detail
level (coarser u/v samples, same UVs), the full-resolution surface for the normal map, and metric coordinates for painting,
so nothing is ray-baked and no texture is stamped twice."""
import zlib
import numpy as np
from scipy import ndimage as ndi
from body import SK, nz


def seed(*a):
    return np.random.default_rng(zlib.crc32('|'.join(map(str, a)).encode()))


class Tab:
    """bilinear lookup of a (NU,NV,3) grid; wrap: u is periodic (grid does not repeat the first column)"""
    def __init__(self, G, wrap=False, order=1):
        G = np.asarray(G, float); self.pad = 0; self.order = order
        if wrap: self.pad = 4; G = np.concatenate([G[-4:], G, G[:5]])
        self.G = G; self.C = [ndi.spline_filter(G[..., k], 3, mode='nearest') if order == 3 else G[..., k] for k in range(G.shape[2])]

    def __call__(self, u, v):
        nu, nv = self.G.shape[:2]; p = self.pad; c = [np.clip(u, 0, 1) * (nu - 1 - 2 * p) + p, np.clip(v, 0, 1) * (nv - 1)]
        return np.stack([ndi.map_coordinates(q, c, order=self.order, mode='nearest', prefilter=False) for q in self.C], -1)


class Part:
    """bind: joint name (rigid) or callable(P)->(n,62) weights.
    us, vs: per LOD sample lists (None = part absent at that LOD). back: thickness for a two-sided plate, 0 = one side.
    dens: texel density relative to the unit's average. fat: per LOD multiplier about `axis` so thin things stay visible."""
    def __init__(self, name, f, bind, us, vs, paint, dens=1.0, back=0.0, flip=False, wrap=False, fat=None, axis=None, size=None, backuv=True):
        self.__dict__.update(name=name, f=f, bind=bind, us=us, vs=vs, paint=paint, dens=dens, back=back, flip=flip, wrap=wrap, fat=fat, axis=axis)
        u, v = np.meshgrid(np.linspace(0, 1, 65), np.linspace(0, 1, 65), indexing='ij'); p = f(u.ravel(), v.ravel()).reshape(65, 65, 3); assert np.isfinite(p).all(), name
        self.wm = np.linalg.norm(np.diff(p, axis=0), axis=2).sum(0).max() if size is None else size[0]
        self.hm = np.linalg.norm(np.diff(p, axis=1), axis=2).sum(1).max() if size is None else size[1]

    def grid(self, lod):
        us, vs = self.us[lod], self.vs[lod]
        if us is None or vs is None: return None
        us = np.linspace(0, 1, us) if np.isscalar(us) else np.asarray(us, float)
        vs = np.linspace(0, 1, vs) if np.isscalar(vs) else np.asarray(vs, float)
        if self.wrap and isinstance(self.f, Tab):                       # '.0001' means the ring next to the end cap
            e = 1 / (self.f.G.shape[1] - 1); vs = np.where((vs > 0) & (vs < .002), e, np.where((vs < 1) & (vs > .998), 1 - e, vs))
        if lod >= 2 and self.wrap and isinstance(self.f, Tab):          # low levels: open prisms instead of tubes tapering to their end caps
            e = 1 / (self.f.G.shape[1] - 1); vs = np.unique(np.clip(vs, e, 1 - e))
        u, v = np.meshgrid(us, vs, indexing='ij'); P = self.f(u.ravel(), v.ravel()).reshape(len(us), len(vs), 3)
        if self.fat and self.fat[lod] != 1:
            a = self.axis(u.ravel(), v.ravel()).reshape(P.shape); P = a + (P - a) * self.fat[lod]
        return us, vs, P

    def normals(self, us, vs, P):
        """smooth vertex normals of this grid, pointing outward"""
        nu, nv = len(us), len(vs); N = np.zeros_like(P)
        F = grid_faces(nu, nv); p = P.reshape(-1, 3); fn = np.cross(p[F[:, 1]] - p[F[:, 0]], p[F[:, 2]] - p[F[:, 0]])
        n = np.zeros_like(p)
        for k in range(3): np.add.at(n, F[:, k], fn)
        n = n.reshape(nu, nv, 3)
        if self.wrap: s = n[0] + n[-1]; n[0] = n[-1] = s
        # poles: rows collapsed to a point share one normal
        for e in (0, -1):
            if np.ptp(P[:, e], axis=0).max() < 1e-5: n[:, e] = n[:, e].sum(0)
        L = np.linalg.norm(n, axis=2, keepdims=True); n = np.where(L > 1e-14, n / np.maximum(L, 1e-14), 0)
        return -n if self.flip else n


def grid_faces(nu, nv):
    i, j = np.meshgrid(np.arange(nu - 1), np.arange(nv - 1), indexing='ij'); a = (i * nv + j).ravel()
    b, c, d = a + nv, a + nv + 1, a + 1
    return np.concatenate([np.stack([a, b, c], 1), np.stack([a, c, d], 1)])


class MeshPart:
    """a piece of the body (head, hands, feet, shirt): lods = list of (V, F(tri), UVcorner(nf,3,2) in the source texture 0..1)"""
    def __init__(self, name, lods, bind, paint, dens=1.0, size=None):
        self.name, self.lods, self.bind, self.paint, self.dens = name, lods, bind, paint, dens
        V, F, U = lods[0]
        e3 = np.linalg.norm(V[F[:, 1]] - V[F[:, 0]], axis=1).sum(); e2 = np.linalg.norm(U[:, 1] - U[:, 0], axis=1).sum()
        self.lo, self.hi = U.reshape(-1, 2).min(0), U.reshape(-1, 2).max(0)
        s = e3 / e2; self.wm, self.hm = (self.hi - self.lo) * s


# ------------------------------------------------------------------ noise
def fbm(shape, px, scale, rng, octs=5, gain=0.5, stretch=(1, 1)):
    """value noise, ~N(0,1); scale = largest feature in metres, px = metres per pixel"""
    h, w = shape; out = np.zeros(shape); a = 1.0
    for o in range(octs):
        s = scale / 2 ** o / px
        if s < 1.5: break
        gh, gw = int(h / (s * stretch[1])) + 4, int(w / (s * stretch[0])) + 4
        g = rng.standard_normal((gh, gw)); y = np.arange(h) / (s * stretch[1]) + 1; x = np.arange(w) / (s * stretch[0]) + 1
        gy = ndi.map_coordinates(g, np.meshgrid(y, np.arange(gw), indexing='ij'), order=3, mode='nearest')
        out += a * ndi.map_coordinates(gy, np.meshgrid(np.arange(h), x, indexing='ij'), order=3, mode='nearest'); a *= gain
    return out / max(out.std(), 1e-9)


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
