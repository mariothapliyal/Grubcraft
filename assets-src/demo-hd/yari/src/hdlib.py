"""Parametric closed-solid mesh library for the yari demo models (numpy only).
Every part is a loft of elliptic rings along a path; the two ends close to a point,
so each part is a watertight solid with outward faces. UVs are parametric
(u = around, v = along) so every level of detail shares one texture atlas."""
import numpy as np
from scipy.interpolate import CubicSpline

def unit(v):
    v = np.asarray(v, float)
    n = np.linalg.norm(v, axis=-1, keepdims=True)
    return v / np.maximum(n, 1e-12)

def rot_x(a):
    c, s = np.cos(a), np.sin(a); return np.array([[1,0,0],[0,c,-s],[0,s,c]])
def rot_y(a):
    c, s = np.cos(a), np.sin(a); return np.array([[c,0,s],[0,1,0],[-s,0,c]])
def rot_z(a):
    c, s = np.cos(a), np.sin(a); return np.array([[c,-s,0],[s,c,0],[0,0,1]])
def rot_axis(axis, a):
    axis = unit(axis); x, y, z = axis; c, s = np.cos(a), np.sin(a); C = 1 - c
    return np.array([[c+x*x*C, x*y*C-z*s, x*z*C+y*s],
                     [y*x*C+z*s, c+y*y*C, y*z*C-x*s],
                     [z*x*C-y*s, z*y*C+x*s, c+z*z*C]])

class Part:
    """fn(t[n]) -> dict(C,N,B,rx,ry,pw) stations for t in 0..1 (closed solids).
    perim/length are metres, used for the atlas rectangle."""
    def __init__(self, name, mat, fn, density=1.0, min_lod=0, loop=False, uvs=1.0, disp=None, params=None):
        self.name, self.mat, self.fn = name, mat, fn
        self.density, self.min_lod, self.loop, self.uvs, self.disp = density, min_lod, loop, uvs, disp
        self.params = params or {}
        t = np.linspace(0, 1, 400)
        st = fn(t)
        self.dense = st
        r = np.sqrt((st['rx']**2 + st['ry']**2) / 2)
        C = st['C']
        d = np.sqrt(np.sum(np.diff(C, axis=0)**2, axis=1) + np.diff(r)**2)
        if loop:
            d = np.sqrt(np.sum(np.diff(C, axis=0)**2, axis=1))
        cum = np.concatenate([[0], np.cumsum(d)])
        self.length = max(cum[-1], 1e-4)
        self.vtab = cum / self.length            # v(t) on dense t
        self.ttab = t
        self.perim = max(2 * np.pi * r.max(), 1e-3)

    def v_of_t(self, t): return np.interp(t, self.ttab, self.vtab)
    def t_of_v(self, v): return np.interp(v, self.vtab, self.ttab)

def _frames(C, up_ref, loop=False):
    T = np.gradient(C, axis=0)
    if loop:
        T = np.roll(C, -1, axis=0) - np.roll(C, 1, axis=0)
    T = unit(T)
    up = unit(up_ref)
    N = np.zeros_like(T)
    prev = up
    for i in range(len(T)):
        n = prev - np.dot(prev, T[i]) * T[i]
        if np.linalg.norm(n) < 1e-6:
            alt = np.array([1.0, 0, 0]) if abs(T[i][0]) < .9 else np.array([0, 1.0, 0])
            n = alt - np.dot(alt, T[i]) * T[i]
        N[i] = n / np.linalg.norm(n); prev = N[i]
    B = unit(np.cross(N, T))
    return T, N, B

def loft(path, rx, ry, up_ref, cap0=0.0, cap1=0.0, power=2.0, loop=False):
    """path: control points (k,3); rx, ry: callables of t in 0..1 (or floats).
    cap0/cap1: metres of rounded end cap (radius goes to 0 at the very end)."""
    path = np.asarray(path, float)
    if loop:
        path = np.vstack([path, path[:1]])
    ch = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))])
    cs = CubicSpline(ch, path, bc_type='periodic' if loop else 'not-a-knot') if len(path) > 2 else None
    L = ch[-1]
    sd = np.linspace(0, L, 600)
    Cd = cs(sd) if cs is not None else path[0] + (path[1] - path[0]) * (sd / L)[:, None]
    Td, Nd, Bd = _frames(Cd, up_ref, loop)
    rxf = rx if callable(rx) else (lambda t, v=rx: np.full_like(t, v))
    ryf = ry if callable(ry) else (lambda t, v=ry: np.full_like(t, v))
    def fn(t):
        t = np.asarray(t, float); s = t * L
        C = np.stack([np.interp(s, sd, Cd[:, k]) for k in range(3)], 1)
        N = unit(np.stack([np.interp(s, sd, Nd[:, k]) for k in range(3)], 1))
        B = unit(np.stack([np.interp(s, sd, Bd[:, k]) for k in range(3)], 1))
        m = np.ones_like(t)
        if not loop:
            if cap0 > 0:
                x = np.clip(s / cap0, 0, 1); m *= np.sqrt(np.clip(1 - (1 - x)**2, 0, 1))
            if cap1 > 0:
                x = np.clip((L - s) / cap1, 0, 1); m *= np.sqrt(np.clip(1 - (1 - x)**2, 0, 1))
            m[0] = 0 if cap0 > 0 else m[0]; m[-1] = 0 if cap1 > 0 else m[-1]
        return dict(C=C, N=N, B=B, rx=rxf(t) * m, ry=ryf(t) * m, pw=np.full_like(t, power))
    return fn

def revolve(profile, axis_o, axis_d, up_ref):
    """profile: list of (h, r) from one axis point round the outside and back to the axis."""
    prof = np.asarray(profile, float)
    ch = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(prof, axis=0), axis=1))])
    a = unit(axis_d); N = unit(up_ref - np.dot(up_ref, a) * a); B = unit(np.cross(N, a))
    def fn(t):
        s = np.asarray(t) * ch[-1]
        h = np.interp(s, ch, prof[:, 0]); r = np.interp(s, ch, prof[:, 1])
        r = np.where((np.asarray(t) <= 0) | (np.asarray(t) >= 1), 0.0, r)
        C = np.asarray(axis_o)[None] + h[:, None] * a[None]
        return dict(C=C, N=np.tile(N, (len(h), 1)), B=np.tile(B, (len(h), 1)), rx=r, ry=r.copy(), pw=np.full(len(h), 2.0))
    return fn

def transform_pts(M, o, pts):
    return (np.asarray(pts) @ np.asarray(M).T) + np.asarray(o)

def gen_part(p, h, lod_min=(10, 4), nu=None, nv=None):
    """Return verts (n,3), uv (n,2 in part-local 0..1), tris (m,3) for a part."""
    if nu is None:
        nu = int(np.clip(round(p.perim / (h / p.density)), lod_min[0], 64))
        nu += nu % 2
    if nv is None:
        nv = int(np.clip(round(p.length / (h / p.density)), lod_min[1], 400))
    k = np.arange(nv + (0 if p.loop else 1)) / (nv if p.loop else nv)
    t = 0.5 * (1 - np.cos(np.pi * k)) if not p.loop else k.copy()
    if not p.loop:
        # blend cosine spacing with uniform so long straight parts keep even rings
        t = 0.5 * t + 0.5 * k
    st = p.fn(t)
    th = np.linspace(0, 2 * np.pi, nu + 1)
    c, s = np.cos(th), np.sin(th)
    if 'R' in st:
        Rt = st['R']; ng = Rt.shape[1]; tg = np.linspace(0, 2 * np.pi, ng, endpoint=False)
        Rp_ = np.concatenate([Rt, Rt[:, :1]], 1); tg_ = np.concatenate([tg, [2 * np.pi]])
        Rr = np.stack([np.interp(th, tg_, Rp_[i]) for i in range(len(Rt))]) * np.where(st['m'] > 0, 1, 0)[:, None] * st['m'][:, None]
        X = Rr * c[None]; Y = Rr * s[None]
    else:
        pw = st['pw'][:, None]
        px = np.sign(c)[None] * np.abs(c)[None] ** (2.0 / pw)
        py = np.sign(s)[None] * np.abs(s)[None] ** (2.0 / pw)
        X = st['rx'][:, None] * px
        Y = st['ry'][:, None] * py
    if p.disp is not None:
        d = p.disp(th[None, :] + 0 * t[:, None], t[:, None] + 0 * th[None, :])
        d = np.array(d, float); d[:, -1] = d[:, 0]
        mag = np.sqrt(X**2 + Y**2)
        fade = np.clip(mag / 0.02, 0, 1)
        f = 1 + d * fade / np.maximum(mag, 1e-4)
        X, Y = X * f, Y * f
    P = st['C'][:, None, :] + X[..., None] * st['N'][:, None, :] + Y[..., None] * st['B'][:, None, :]
    nvr = len(t)
    V = P.reshape(-1, 3)
    uu = np.tile(th / (2 * np.pi), nvr)
    vv = np.repeat(p.v_of_t(t), nu + 1)
    idx = np.arange(nvr * (nu + 1)).reshape(nvr, nu + 1)
    tris = []
    rows = nvr if p.loop else nvr - 1
    for i in range(rows):
        i2 = (i + 1) % nvr
        a = idx[i, :-1]; b = idx[i, 1:]; c2 = idx[i2, 1:]; d2 = idx[i2, :-1]
        tris.append(np.stack([a, b, c2], 1)); tris.append(np.stack([a, c2, d2], 1))
    tris = np.concatenate(tris)
    if p.loop:
        # v wraps: last ring uses v=1 at the seam
        vv2 = vv.reshape(nvr, nu + 1).copy()
        V3 = V
        # duplicate the first ring as an extra ring with v=1 to keep UVs continuous
        ring0 = V.reshape(nvr, nu + 1, 3)[0]
        V = np.concatenate([V, ring0], 0)
        uu = np.concatenate([uu, uu[:nu + 1]])
        vv = np.concatenate([vv, np.ones(nu + 1)])
        # retarget last row's i2 to the extra ring
        extra = nvr * (nu + 1)
        last_rows = tris[tris.shape[0] - 2 * nu:]
        mapped = last_rows.copy()
        for q in range(mapped.shape[0]):
            for z in range(3):
                if mapped[q, z] < nu + 1 and q >= 0:
                    pass
        # simpler: rebuild last row explicitly
        tris = tris[:tris.shape[0] - 2 * nu]
        i = nvr - 1
        a = idx[i, :-1]; b = idx[i, 1:]; c2 = extra + np.arange(1, nu + 1); d2 = extra + np.arange(0, nu)
        tris = np.concatenate([tris, np.stack([a, b, c2], 1), np.stack([a, c2, d2], 1)])
    uv = np.stack([uu, vv], 1)
    return V, uv, tris, (nu, nvr)

def clean_orient(V, tris):
    """drop zero-area tris, flip so signed volume > 0 (outward faces)."""
    a, b, c = V[tris[:, 0]], V[tris[:, 1]], V[tris[:, 2]]
    area = np.linalg.norm(np.cross(b - a, c - a), axis=1)
    tris = tris[area > 1e-10]
    a, b, c = V[tris[:, 0]], V[tris[:, 1]], V[tris[:, 2]]
    vol = np.sum(np.einsum('ij,ij->i', a, np.cross(b, c))) / 6
    if vol < 0:
        tris = tris[:, [0, 2, 1]]
    return tris, abs(vol)
