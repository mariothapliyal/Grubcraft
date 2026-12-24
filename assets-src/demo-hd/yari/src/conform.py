"""Garments and armour that wrap the posed body: radial ray casts against the skinned MakeHuman mesh."""
import numpy as np
from scipy.ndimage import gaussian_filter, maximum_filter1d, gaussian_filter1d
from scipy.interpolate import CubicSpline
import bpy
from mathutils.bvhtree import BVHTree
from hdlib import Part, unit, _frames

NTH = 64
def make_bvh(V, F): return BVHTree.FromPolygons([tuple(map(float, v)) for v in V], [tuple(map(int, f)) for f in F])

def path_samples(path, up_ref, n=240):
    path = np.asarray(path, float)
    ch = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))])
    if len(path) > 2: C = CubicSpline(ch, path)(np.linspace(0, ch[-1], n))
    else: C = path[0] + (path[1] - path[0]) * np.linspace(0, 1, n)[:, None]
    T, N, B = _frames(C, up_ref)
    return C, T, N, B, ch[-1]

def ray_table(path, up_ref, bvh, n=200, rmin=.012, rmax=.45, fallback=None):
    C, T, N, B, L = path_samples(path, up_ref, n)
    th = np.linspace(0, 2 * np.pi, NTH, endpoint=False)
    R = np.zeros((n, NTH)); miss = np.zeros((n, NTH), bool)
    for i in range(n):
        for j, a in enumerate(th):
            d = np.cos(a) * N[i] + np.sin(a) * B[i]
            hit = bvh.ray_cast(tuple(C[i]), tuple(d), rmax)
            if hit[0] is None: miss[i, j] = True; R[i, j] = np.nan
            else: R[i, j] = hit[3]
    # fill misses from neighbours / row mean
    for i in range(n):
        row = R[i]; ok = ~np.isnan(row)
        if ok.any(): row[~ok] = np.interp(np.where(~ok)[0], np.where(ok)[0], row[ok], period=NTH)
        else: row[:] = np.nan
    for j in range(NTH):
        col = R[:, j]; ok = ~np.isnan(col)
        col[~ok] = np.interp(np.where(~ok)[0], np.where(ok)[0], col[ok]) if ok.any() else rmin
    return C, T, N, B, L, np.clip(R, rmin, rmax)

def conformal(name, mat, path, up_ref, bvh, ease, t0=0.0, t1=1.0, loose=0.0, smooth=(1.0, 1.5), cap0=.006, cap1=.006,
              extra=None, n=200, rmin=.012, rmax=.45, **kw):
    """ease: callable(t)->metres or float; extra: callable(th[nt,nth], t[nt,nth], R)->metres added to the radius."""
    C, T, N, B, L, R = ray_table(path, up_ref, bvh, n, rmin, rmax)
    t = np.linspace(0, 1, n)
    if loose > 0:
        env = maximum_filter1d(R, size=9, axis=1, mode='wrap'); env = gaussian_filter1d(env, 2.5, axis=1, mode='wrap')
        R = R * (1 - loose) + np.maximum(env, R) * loose
    R = gaussian_filter(R, smooth, mode=('nearest', 'wrap'))
    e = np.broadcast_to(np.asarray(ease(t) if callable(ease) else ease, float), (n,)).copy()
    R = R + e[:, None]
    if extra is not None:
        th = np.linspace(0, 2 * np.pi, NTH, endpoint=False)
        R = R + extra(th[None, :] + 0 * t[:, None], t[:, None] + 0 * th[None, :], R)
    return from_table(name, mat, C, N, B, L, R, cap0, cap1, **kw)

def from_table(name, mat, C, N, B, L, R, cap0=.006, cap1=.006, loop=False, **kw):
    n = len(C)
    def fn(t):
        t = np.asarray(t, float); idx = t * (n - 1)
        i0 = np.clip(np.floor(idx).astype(int), 0, n - 2); f = (idx - i0)[:, None]
        Cc = C[i0] * (1 - f) + C[i0 + 1] * f
        Nn = unit(N[i0] * (1 - f) + N[i0 + 1] * f); Bb = unit(B[i0] * (1 - f) + B[i0 + 1] * f)
        Rr = R[i0] * (1 - f) + R[i0 + 1] * f
        s = t * L; m = np.ones_like(t)
        if cap0 > 0:
            x = np.clip(s / cap0, 0, 1); m *= np.sqrt(np.clip(1 - (1 - x) ** 2, 0, 1))
        if cap1 > 0:
            x = np.clip((L - s) / cap1, 0, 1); m *= np.sqrt(np.clip(1 - (1 - x) ** 2, 0, 1))
        if cap0 > 0: m[t <= 0] = 0
        if cap1 > 0: m[t >= 1] = 0
        rm = Rr.mean(1)
        return dict(C=Cc, N=Nn, B=Bb, rx=rm * m, ry=rm * m, pw=np.full_like(t, 2.0), R=Rr, m=m)
    return Part(name, mat, fn, **kw)
