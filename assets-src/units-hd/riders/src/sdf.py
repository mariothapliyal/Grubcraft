"""Small signed-distance sculpting kit: primitives, smooth unions, marching cubes (numpy, metres)."""
import numpy as np
from skimage.measure import marching_cubes


class Grid:
    def __init__(self, lo, hi, h):
        self.lo = np.array(lo, float); self.h = h
        self.n = np.ceil((np.array(hi) - self.lo) / h).astype(int) + 1
        self.ax = [(self.lo[i] + h * np.arange(self.n[i])).astype('f4') for i in range(3)]
        self.d = np.full(self.n, 0.25, 'f4')

    def box(self, lo, hi):
        s = []
        for i in range(3):
            a = int(np.clip(np.floor((lo[i] - self.lo[i]) / self.h), 0, self.n[i])); b = int(np.clip(np.ceil((hi[i] - self.lo[i]) / self.h) + 1, 0, self.n[i]))
            s.append(slice(a, max(a, b)))
        return tuple(s)

    def xyz(self, s):
        return self.ax[0][s[0]][:, None, None], self.ax[1][s[1]][None, :, None], self.ax[2][s[2]][None, None, :]

    def add(self, f, lo, hi, k):
        """smooth union with field f(x,y,z), evaluated in the box grown by the blend"""
        m = k + 0.02; s = self.box(np.array(lo) - m, np.array(hi) + m)
        if 0 in self.d[s].shape: return
        self.d[s] = smin(self.d[s], f(*self.xyz(s)).astype('f4'), k)

    def mesh(self):
        v, f, _, _ = marching_cubes(self.d, 0.0, spacing=(self.h,) * 3)
        return v + self.lo, f[:, ::-1]


def smin(a, b, k):
    if k <= 0: return np.minimum(a, b)
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * h * k / 6


def cone(a, b, ra, rb, sq=None):
    """rounded cone a->b; sq = scale of the x direction (flattening)"""
    a, b = np.array(a, float), np.array(b, float); ab = b - a; L = ab @ ab; q = 1.0 if sq is None else sq
    def f(x, y, z):
        px, py, pz = (x - a[0]) , y - a[1], z - a[2]
        t = np.clip((px * ab[0] + py * ab[1] + pz * ab[2]) / L, 0, 1)
        dx = (px - t * ab[0]) / q; r = ra + (rb - ra) * t
        return (np.sqrt(dx * dx + (py - t * ab[1]) ** 2 + (pz - t * ab[2]) ** 2) - r) * min(q, 1)
    R = max(ra, rb) * max(q, 1)
    return f, np.minimum(a, b) - R, np.maximum(a, b) + R


def ell(c, r, tilt=0.0):
    """ellipsoid, turned about x by tilt degrees"""
    c, r = np.array(c, float), np.array(r, float); ca, sa = np.cos(np.radians(tilt)), np.sin(np.radians(tilt))
    def f(x, y, z):
        px, y0, z0 = x - c[0], y - c[1], z - c[2]; py = ca * y0 + sa * z0; pz = -sa * y0 + ca * z0
        k0 = np.sqrt((px / r[0]) ** 2 + (py / r[1]) ** 2 + (pz / r[2]) ** 2); k1 = np.sqrt((px / r[0] ** 2) ** 2 + (py / r[1] ** 2) ** 2 + (pz / r[2] ** 2) ** 2)
        return k0 * (k0 - 1) / np.maximum(k1, 1e-6)
    m = r.max(); return f, c - m, c + m
