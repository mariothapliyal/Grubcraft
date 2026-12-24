"""Mesh pieces in numpy. Y up, metres. Every function returns (V, F) with F triangles or quads as a list of index tuples."""
import numpy as np
from mathutils import noise as _mn, Vector as _V


def nz(v): v = np.asarray(v, float); return v / (np.linalg.norm(v, axis=-1, keepdims=True) + 1e-12)
def rx(d): a = np.radians(d); c, s = np.cos(a), np.sin(a); return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])
def ry(d): a = np.radians(d); c, s = np.cos(a), np.sin(a); return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
def rz(d): a = np.radians(d); c, s = np.cos(a), np.sin(a); return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])
def aa(ax, d):
    ax = nz(ax); a = np.radians(d); K = np.array([[0, -ax[2], ax[1]], [ax[2], 0, -ax[0]], [-ax[1], ax[0], 0]]); return np.eye(3) + np.sin(a) * K + (1 - np.cos(a)) * K @ K
def frame(y, hint=(0, 0, 1)):
    """rotation whose columns are x, y, z with y along the given direction"""
    y = nz(y); h = np.asarray(hint, float)
    if abs(np.dot(nz(h), y)) > .97: h = np.array([1., 0, 0])
    x = nz(np.cross(y, h)); return np.stack([x, y, np.cross(x, y)], 1)
def fbm(P, sc=1, octv=3, seed=0): return np.array([_mn.fractal(_V(p * sc) + _V((seed * 7.1, seed * 3.3, seed * 1.7)), 1.0, 2.0, octv) for p in np.asarray(P, float)])
def join(*ms):
    V, F, o = [], [], 0
    for v, f in ms: V.append(np.asarray(v, float)); F += [tuple(int(i) + o for i in q) for q in f]; o += len(v)
    return np.concatenate(V), F
def tf(m, R=None, t=None, s=None):
    V = np.asarray(m[0], float)
    if s is not None: V = V * np.asarray(s)
    if R is not None: V = V @ np.asarray(R).T
    if t is not None: V = V + np.asarray(t)
    F = m[1]
    if s is not None and np.prod(np.broadcast_to(s, 3)) < 0: F = [tuple(reversed(q)) for q in F]
    return V, F
def grid(P, close=False):
    """sheet from an (m, n, 3) array; close joins the last column to the first"""
    P = np.asarray(P, float); m, n = P.shape[:2]; F = []
    for i in range(m - 1):
        for k in range(n if close else n - 1): a, b = i * n + k, i * n + (k + 1) % n; F.append((a, b, b + n, a + n))
    return P.reshape(-1, 3), F
def loft(rings, cap=(True, True)):
    R = np.asarray(rings, float); m, n = R.shape[:2]; V, F = grid(R, True); V = list(V)
    if cap[0]: V.append(R[0].mean(0)); F += [(len(V) - 1, (k + 1) % n, k) for k in range(n)]
    if cap[1]: V.append(R[-1].mean(0)); o = (m - 1) * n; F += [(len(V) - 1, o + k, o + (k + 1) % n) for k in range(n)]
    return fix(np.array(V), F)
def vol(V, F): return sum(np.dot(V[f[0]], np.cross(V[f[i]], V[f[i + 1]])) for f in F for i in range(1, len(f) - 1))
def fix(V, F): return (V, F) if vol(V, F) > 0 else (V, [tuple(reversed(f)) for f in F])
def tube(pts, r, n=10, cap=(True, True), flat=1.0, hint=(0, 0, 1), twist=0):
    P = np.asarray(pts, float); r = np.broadcast_to(r, len(P)); rings = []; T = np.gradient(P, axis=0) if len(P) > 2 else np.repeat((P[1] - P[0])[None], 2, 0); X = None
    for k, (p, t) in enumerate(zip(P, T)):
        t = nz(t)
        if X is None: fr = frame(t, hint); X = fr[:, 0]
        X = nz(X - t * np.dot(X, t)); Z = np.cross(X, t); a = np.linspace(0, 2 * np.pi, n, endpoint=False) + twist * k
        rings.append(p + r[k] * (np.cos(a)[:, None] * X + np.sin(a)[:, None] * Z * flat))
    return loft(rings, cap)
def lathe(prof, n=32, c=(0, 0, 0), sx=1, sz=1, cap=(False, False)):
    """prof: (radius, y) list; open unless capped"""
    a = np.linspace(0, 2 * np.pi, n, endpoint=False); P = np.array([[(r * np.sin(t) * sx, y, r * np.cos(t) * sz) for t in a] for r, y in prof]) + c
    if any(cap) : return loft(P, cap)
    return grid(P, True)
def box(c, s, R=None):
    x, y, z = np.asarray(s, float) / 2; V = np.array([(a * x, b * y, d * z) for a in (-1, 1) for b in (-1, 1) for d in (-1, 1)]); R = np.eye(3) if R is None else R
    return fix(V @ np.asarray(R).T + c, [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)])
def ball(c, r, n=16, m=10, s=(1, 1, 1)):
    P = [[(np.sin(t) * np.sin(a), np.cos(t), np.sin(t) * np.cos(a)) for a in np.linspace(0, 2 * np.pi, n, endpoint=False)] for t in np.linspace(np.pi * .999, np.pi * .001, m)]
    V, F = loft(np.array(P)); return V * r * np.asarray(s) + c, F
def ring(c, R, r, ax=(0, 1, 0), n=16, m=8, s=(1, 1)):
    fr = frame(ax); a = np.linspace(0, 2 * np.pi, n, endpoint=False); P = []
    for t in a:
        d = fr[:, 0] * np.cos(t) * s[0] + fr[:, 2] * np.sin(t) * s[1]; dn = nz(d); b = np.linspace(0, 2 * np.pi, m, endpoint=False)
        P.append(np.asarray(c) + d * R + r * (np.cos(b)[:, None] * dn + np.sin(b)[:, None] * fr[:, 1]))
    P = np.array(P); V, F = grid(np.concatenate([P, P[:1]]), True); n_ = m; k = len(V) - m; F = [tuple(i - k if i >= k else i for i in f) for f in F]; return fix(V[:k], F)
def chain(pts, link=.03, thick=.004, n=12, m=6):
    P = np.asarray(pts, float); L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; step = link * .72; out = []
    for k in range(max(1, int(L[-1] / step))):
        s = (k + .5) * step; c = np.array([np.interp(s, L, P[:, q]) for q in range(3)]); d = np.array([np.interp(s + .005, L, P[:, q]) for q in range(3)]) - np.array([np.interp(s - .005, L, P[:, q]) for q in range(3)])
        f = frame(d); ax = f[:, 0] if k % 2 else f[:, 2]; R = np.stack([np.cross(f[:, 1], ax), f[:, 1], ax], 1)
        v, q = ring((0, 0, 0), 1, thick, (0, 0, 1), n, m, (link * .30, link * .5)); out.append((v @ (R @ np.array([[1, 0, 0], [0, 1, 0], [0, 0, 1.]])).T + c, q))
    return join(*out)
def blade(prof, th, n_edge=2):
    """flat diamond-section blade: prof = (y, half width) list, th = half thickness at the ridge; along +Y, flat in XY"""
    return loft([[(w, y, 0), (0, y, th * min(1, w * 40 + .15)), (-w, y, 0), (0, y, -th * min(1, w * 40 + .15))] for y, w in prof])
def bez(pts, n=16):
    """smooth curve through the points (Catmull-Rom)"""
    P = np.asarray(pts, float); P = np.vstack([2 * P[0] - P[1], P, 2 * P[-1] - P[-2]]); out = []; S = len(P) - 3
    for t in np.linspace(0, S - 1e-6, n):
        i = int(t); f = t - i; a, b, c, d = P[i:i + 4]; out.append(.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f * f + (3 * b - a - 3 * c + d) * f ** 3))
    return np.array(out)
def smooth(x, a, b): t = np.clip((np.asarray(x, float) - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
