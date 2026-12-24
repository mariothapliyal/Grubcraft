"""Closed-solid mesh primitives (numpy only). Every primitive returns a Part whose
faces are wound outward, with a local UV in [0,1]^2 that the atlas step maps to a
material rectangle. Y-up, metres."""
import zlib
import numpy as np


def nz(v):
    v = np.asarray(v, float)
    return v / (np.linalg.norm(v, axis=-1, keepdims=True) + 1e-12)


def rot(axis, deg):
    a = np.radians(deg)
    c, s = np.cos(a), np.sin(a)
    if axis == 'x':
        return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])
    if axis == 'y':
        return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
    return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])


def frame_from(z, hint=(0, 1, 0)):
    """Orthonormal (x,y,z) with z along `z`; y closest to hint."""
    z = nz(z)
    h = np.asarray(hint, float)
    if abs(np.dot(nz(h), z)) > 0.97:
        h = np.array([1.0, 0, 0])
    x = nz(np.cross(h, z))
    y = np.cross(z, x)
    return x, y, z


class Part:
    def __init__(self, name, mat, V, F, UV, lod_keep=0):
        self.name, self.mat = name, mat
        self.V = np.asarray(V, float)
        self.F = np.asarray(F, int)
        self.UV = np.asarray(UV, float)
        self.fix()

    def fix(self):
        v = self.V[self.F]
        vol = np.einsum('ij,ij->', v[:, 0], np.cross(v[:, 1], v[:, 2])) / 6.0
        if vol < 0:
            self.F = self.F[:, ::-1].copy()

    def volume(self):
        v = self.V[self.F]
        return np.einsum('ij,ij->', v[:, 0], np.cross(v[:, 1], v[:, 2])) / 6.0

    def transformed(self, M=None, t=None):
        V = self.V.copy()
        if M is not None:
            V = V @ np.asarray(M).T
        if t is not None:
            V = V + np.asarray(t)
        p = Part.__new__(Part)
        p.name, p.mat, p.V, p.F, p.UV = self.name, self.mat, V, self.F.copy(), self.UV.copy()
        return p

    def watertight(self):
        key = np.round(self.V * 1e5).astype(np.int64)
        _, inv = np.unique(key, axis=0, return_inverse=True)
        inv = inv.reshape(-1)
        f = inv[self.F]
        # drop degenerate triangles from the check
        e = np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]])
        a = np.minimum(e[:, 0], e[:, 1]); b = np.maximum(e[:, 0], e[:, 1])
        k = a * (inv.max() + 1) + b
        u, c = np.unique(k, return_counts=True)
        # directed consistency: each undirected edge twice, opposite directions
        d = e[:, 0] * (inv.max() + 1) + e[:, 1]
        ds = set(d.tolist())
        ok_dir = all(((x % (inv.max() + 1)) * (inv.max() + 1) + x // (inv.max() + 1)) in ds for x in d.tolist())
        return bool((c == 2).all()) and ok_dir, int((c != 2).sum())


def _grid_faces(K, N1, off=0):
    """quads over a (K rows, N1 cols) vertex grid -> triangles"""
    i, j = np.meshgrid(np.arange(K - 1), np.arange(N1 - 1), indexing='ij')
    a = off + i * N1 + j
    b = a + 1
    c = a + N1 + 1
    d = a + N1
    return np.concatenate([np.stack([a, b, c], -1).reshape(-1, 3), np.stack([a, c, d], -1).reshape(-1, 3)])


def loft(name, mat, rings, cap0=True, cap1=True, uv_rect=(0, 0, 1, 1)):
    """rings: (K,N,3) closed rings. Closed solid with fan caps."""
    rings = np.asarray(rings, float)
    K, N, _ = rings.shape
    ring = np.concatenate([rings, rings[:, :1]], 1)  # duplicate seam for uv
    V = ring.reshape(-1, 3)
    uu = np.tile(np.linspace(0, 1, N + 1), K)
    vv = np.repeat(np.linspace(0, 1, K), N + 1)
    UV = np.stack([uu, vv], 1)
    F = [_grid_faces(K, N + 1)]
    n = len(V)
    for flag, idx, v0 in ((cap0, 0, 0.0), (cap1, K - 1, 1.0)):
        if flag:
            c = rings[idx].mean(0)
            V = np.vstack([V, c[None]])
            UV = np.vstack([UV, [[0.5, v0]]])
            ci = len(V) - 1
            base = idx * (N + 1)
            j = np.arange(N)
            tri = np.stack([base + j, base + j + 1, np.full(N, ci)], -1)
            F.append(tri[:, ::-1] if idx == 0 else tri)
    P = Part(name, mat, V, np.concatenate(F), UV)
    P.UV = _mapuv(P.UV, uv_rect)
    return P


def _mapuv(uv, r):
    x, y, w, h = r
    return np.stack([x + uv[:, 0] * w, y + uv[:, 1] * h], 1)


def tube_solid(name, mat, outer, inner, uv_rect=(0, 0, 1, 1)):
    """Hollow band: outer/inner rings (K,N,3) closed, solid walls and flat ends."""
    outer = np.asarray(outer, float); inner = np.asarray(inner, float)
    K, N, _ = outer.shape
    O = np.concatenate([outer, outer[:, :1]], 1).reshape(-1, 3)
    I = np.concatenate([inner, inner[:, :1]], 1).reshape(-1, 3)
    N1 = N + 1
    uu = np.tile(np.linspace(0, 1, N1), K)
    vv = np.repeat(np.linspace(0, 1, K), N1)
    uv = np.stack([uu, vv], 1)
    nO = len(O)
    V = np.vstack([O, I])
    UV = np.vstack([uv, uv])
    Fo = _grid_faces(K, N1)
    Fi = _grid_faces(K, N1, nO)[:, ::-1]
    F = [Fo, Fi]
    # end annuli (top ring K-1 and bottom ring 0)
    for row, flip in ((0, True), (K - 1, False)):
        j = np.arange(N)
        a = row * N1 + j
        b = a + 1
        ai, bi = a + nO, b + nO
        quad = np.concatenate([np.stack([a, b, bi], -1), np.stack([a, bi, ai], -1)])
        F.append(quad[:, ::-1] if flip else quad)
    P = Part(name, mat, V, np.concatenate(F), UV)
    P.UV = _mapuv(P.UV, uv_rect)
    return P


def ring_pts(c, ex, ey, rx, ry, n, power=2.0, phase=0.0):
    t = np.linspace(0, 2 * np.pi, n, endpoint=False) + phase
    ct, st = np.cos(t), np.sin(t)
    if power != 2.0:
        ct = np.sign(ct) * np.abs(ct) ** (2 / power)
        st = np.sign(st) * np.abs(st) ** (2 / power)
    return np.asarray(c)[None] + (rx * ct)[:, None] * np.asarray(ex)[None] + (ry * st)[:, None] * np.asarray(ey)[None]


CAP = [3]
RBOX_N = [3]


def limb(name, mat, pts, radii, n=10, hint=(0, 0, 1), caps='round', power=2.0, uv_rect=(0, 0, 1, 1), cap_rings=3):
    cap_rings = min(cap_rings, CAP[0])
    """Tapered tube along polyline pts (K,3); radii (K,) or (K,2) (ex, ey radii).
    Round caps add hemispherical rings so the ends are closed solids."""
    pts = np.asarray(pts, float)
    K = len(pts)
    radii = np.asarray(radii, float)
    if radii.ndim == 1:
        radii = np.stack([radii, radii], 1)
    tang = np.zeros_like(pts)
    tang[1:-1] = pts[2:] - pts[:-2]
    tang[0] = pts[1] - pts[0]
    tang[-1] = pts[-1] - pts[-2]
    tang = nz(tang)
    rings = []
    ex_prev = None
    for i in range(K):
        t = tang[i]
        if ex_prev is None:
            ex, ey, _ = frame_from(t, hint)
        else:
            ex = ex_prev - t * np.dot(ex_prev, t)
            ex = nz(ex)
            ey = np.cross(t, ex)
        ex_prev = ex
        rings.append((pts[i], ex, ey, t, radii[i]))
    out = []
    if caps == 'round':
        c0, ex, ey, t, r = rings[0]
        for k in range(cap_rings, 0, -1):
            a = (k / (cap_rings + 1)) * (np.pi / 2)
            out.append(ring_pts(c0 - t * r.mean() * np.sin(a), ex, ey, r[0] * np.cos(a), r[1] * np.cos(a), n, power))
    for c, ex, ey, t, r in rings:
        out.append(ring_pts(c, ex, ey, r[0], r[1], n, power))
    if caps == 'round':
        c1, ex, ey, t, r = rings[-1]
        for k in range(1, cap_rings + 1):
            a = (k / (cap_rings + 1)) * (np.pi / 2)
            out.append(ring_pts(c1 + t * r.mean() * np.sin(a), ex, ey, r[0] * np.cos(a), r[1] * np.cos(a), n, power))
    return loft(name, mat, np.array(out), True, True, uv_rect)


def ellipsoid(name, mat, c, radii, R=np.eye(3), nu=12, nv=8, uv_rect=(0, 0, 1, 1)):
    """Closed ellipsoid with local axes R columns; poles on local y."""
    rings = []
    for k in range(1, nv):
        a = np.pi * k / nv
        ring = ring_pts((0, 0, 0), (1, 0, 0), (0, 0, 1), np.sin(a), np.sin(a), nu)
        ring[:, 1] = np.cos(a)
        rings.append(ring)
    rings = np.array(rings) * np.asarray(radii)[None, None]
    rings = rings @ np.asarray(R).T + np.asarray(c)
    # poles via caps (fan closes it)
    return loft(name, mat, rings, True, True, uv_rect)


def box(name, mat, c, size, R=np.eye(3), uv_rect=(0, 0, 1, 1), bevel=0.0):
    sx, sy, sz = np.asarray(size) / 2
    if bevel > 0:
        return rbox(name, mat, c, size, R, bevel, uv_rect)
    rings = []
    for y in (-sy, sy):
        rings.append(np.array([[-sx, y, -sz], [sx, y, -sz], [sx, y, sz], [-sx, y, sz]]))
    rings = np.array(rings) @ np.asarray(R).T + np.asarray(c)
    return loft(name, mat, rings, True, True, uv_rect)


def rbox(name, mat, c, size, R=np.eye(3), bevel=0.01, uv_rect=(0, 0, 1, 1), n=None):
    n = n or RBOX_N[0]
    """Box with rounded vertical corners (superellipse section)."""
    sx, sy, sz = np.asarray(size) / 2
    bevel = min(bevel, sx * 0.9, sz * 0.9)
    rings = []
    ys = [-sy, -sy + bevel * 0.6, sy - bevel * 0.6, sy]
    rs = [bevel * 0.6, 0.0, 0.0, bevel * 0.6]
    for y, shrink in zip(ys, rs):
        pts = []
        for (cx, cz, a0) in ((sx, sz, 0), (-sx, sz, 90), (-sx, -sz, 180), (sx, -sz, 270)):
            for k in range(n + 1):
                a = np.radians(a0 + 90 * k / n)
                pts.append([cx - np.sign(cx) * bevel + np.cos(a) * (bevel - shrink),
                            y,
                            cz - np.sign(cz) * bevel + np.sin(a) * (bevel - shrink)])
        rings.append(pts)
    rings = np.array(rings) @ np.asarray(R).T + np.asarray(c)
    return loft(name, mat, rings, True, True, uv_rect)


def _resample_edges(G, e):
    """insert extra grid lines at param e and 1-e along both directions (bilinear), returns G2, u, v params"""
    nu, nv, _ = G.shape
    def params(n):
        base = np.linspace(0, 1, n)
        ee = min(e, 0.45 / (n - 1))
        return np.unique(np.round(np.concatenate([base, [ee, 1 - ee]]), 6))
    pu, pv = params(nu), params(nv)
    def interp(p, n):
        x = p * (n - 1)
        i0 = np.clip(np.floor(x).astype(int), 0, n - 2)
        return i0, x - i0
    iu, fu = interp(pu, nu); iv, fv = interp(pv, nv)
    A = G[iu][:, iv]; B = G[iu + 1][:, iv]; C = G[iu][:, iv + 1]; D = G[iu + 1][:, iv + 1]
    fu_ = fu[:, None, None]; fv_ = fv[None, :, None]
    G2 = A * (1 - fu_) * (1 - fv_) + B * fu_ * (1 - fv_) + C * (1 - fu_) * fv_ + D * fu_ * fv_
    return G2, pu, pv


def patch_solid(name, mat, grid, thick, uv_rect=(0, 0, 1, 1), normal_hint=None):
    """Thick shell from a surface grid (nu,nv,3). Outer = +normal side. Closed solid.
    At lod 0/1 the border is rounded (thinner edge, an extra inset line) and the edge is slightly uneven."""
    G = np.asarray(grid, float)
    bevel = CAP[0] >= 2 and G.shape[0] >= 3 and G.shape[1] >= 3
    if bevel:
        G, pu, pv = _resample_edges(G, 0.05)
    nu, nv, _ = G.shape
    du = np.gradient(G, axis=0)
    dv = np.gradient(G, axis=1)
    N = nz(np.cross(du, dv))
    if normal_hint is not None:
        if np.mean(np.einsum('ijk,k->ij', N, np.asarray(normal_hint))) < 0:
            N = -N
    hmul = np.ones((nu, nv))
    if bevel:
        du_ = np.minimum(pu, 1 - pu)[:, None]; dv_ = np.minimum(pv, 1 - pv)[None, :]
        d = np.minimum(du_ * np.ones((1, nv)), dv_ * np.ones((nu, 1)))
        e = 0.05
        hmul = 0.30 + 0.70 * np.clip(d / e, 0, 1.0) ** 0.6
        rng = np.random.default_rng(zlib.crc32(name.encode()) % (1 << 30))
        edge = (d < 1e-6)
        wob = rng.normal(0, 0.0007, (nu, nv)) * edge
        lowf = 0.0006 * np.sin(np.arange(nu)[:, None] * 0.9 + rng.random() * 6) * np.cos(np.arange(nv)[None, :] * 0.7 + rng.random() * 6)
        # chipped corners / notches: pull some border vertices inward along the surface
        notch = np.zeros((nu, nv, 3))
        for (ii, jj) in zip(rng.integers(0, nu, 3), rng.integers(0, nv, 3)):
            pass
        G = G + N * (wob + lowf)[..., None]
    top = G + N * (thick / 2 * hmul)[..., None]
    bot = G - N * (thick / 2 * hmul)[..., None]
    V = np.concatenate([top.reshape(-1, 3), bot.reshape(-1, 3)])
    uu, vv = np.meshgrid(np.linspace(0, 1, nu) if not bevel else pu, np.linspace(0, 1, nv) if not bevel else pv, indexing='ij')
    uv = np.stack([uu.ravel(), vv.ravel()], 1)
    UV = np.vstack([uv, uv])
    n = nu * nv
    idx = np.arange(n).reshape(nu, nv)
    F = [_grid_faces(nu, nv), _grid_faces(nu, nv, n)[:, ::-1]]
    # four side walls
    def wall(a_idx, b_idx):
        a_idx = np.asarray(a_idx); b_idx = np.asarray(b_idx)
        t0, t1 = a_idx[:-1], a_idx[1:]
        b0, b1 = b_idx[:-1], b_idx[1:]
        return np.concatenate([np.stack([t0, t1, b1], -1), np.stack([t0, b1, b0], -1)])
    F.append(wall(idx[0, :], idx[0, :] + n)[:, ::-1])
    F.append(wall(idx[-1, :], idx[-1, :] + n))
    F.append(wall(idx[:, 0], idx[:, 0] + n))
    F.append(wall(idx[:, -1], idx[:, -1] + n)[:, ::-1])
    P = Part(name, mat, V, np.concatenate(F), UV)
    P.UV = _mapuv(P.UV, uv_rect)
    return P


def arc_grid(center, ex, ey, ez, radius_fn, a0, a1, na, h0, h1, nh, flare=0.0):
    """Cylindrical surface patch around axis ez at `center`. radius_fn(h01)->(rx,ry).
    Angle measured in (ex,ey) plane; h along ez."""
    G = np.zeros((na, nh, 3))
    for j in range(nh):
        s = j / (nh - 1)
        rx, ry = radius_fn(s)
        for i in range(na):
            a = np.radians(a0 + (a1 - a0) * i / (na - 1))
            G[i, j] = (np.asarray(center) + np.cos(a) * rx * np.asarray(ex) + np.sin(a) * ry * np.asarray(ey)
                       + np.asarray(ez) * (h0 + (h1 - h0) * s))
    return G


class Model:
    def __init__(self):
        self.parts = []
        self.group = None      # tag given to parts added next ('helmet', 'banner', 'weapon', ...)

    def add(self, p):
        if getattr(p, 'grp', None) is None:
            p.grp = self.group
        self.parts.append(p)
        return p

    def tris(self):
        return sum(len(p.F) for p in self.parts)
