"""Numba kernels: noise, line-integral strands, SDF bodies, UV rasteriser."""
import numpy as np
from numba import njit, prange


@njit(cache=True, inline='always')
def _h(ix, iy, iz, s):
    h = (ix * 374761393 + iy * 668265263 + iz * 2147483647 + s * 1274126177) & 0xffffffff
    h = ((h ^ (h >> 13)) * 1274126177) & 0xffffffff
    h = ((h ^ (h >> 16)) * 2246822519) & 0xffffffff
    return ((h ^ (h >> 13)) & 0xffffff) / 16777215.0


@njit(cache=True)
def _vn(x, y, z, s):
    fx, fy, fz = np.floor(x), np.floor(y), np.floor(z)
    ix, iy, iz = int(fx), int(fy), int(fz)
    x -= fx; y -= fy; z -= fz
    u, v, w = x * x * (3 - 2 * x), y * y * (3 - 2 * y), z * z * (3 - 2 * z)
    a = 0.0
    for i in range(2):
        for j in range(2):
            for k in range(2):
                a += (u if i else 1 - u) * (v if j else 1 - v) * (w if k else 1 - w) * _h(ix + i, iy + j, iz + k, s)
    return a


@njit(parallel=True, cache=True)
def noise(P, f, octaves, seed):
    """fbm value noise 0..1, mean 0.5"""
    o = np.zeros(len(P), np.float32)
    for n in prange(len(P)):
        a, amp, tot, ff = 0.0, 1.0, 0.0, f
        for k in range(octaves):
            a += amp * _vn(P[n, 0] * ff, P[n, 1] * ff, P[n, 2] * ff, seed + k * 17); tot += amp; amp *= 0.5; ff *= 2.03
        o[n] = a / tot
    return o


@njit(parallel=True, cache=True)
def strands(P, D, f, length, steps, seed):
    """noise smeared along D: hair, straw, grain. Rescaled to about 0..1."""
    o = np.zeros(len(P), np.float32)
    for n in prange(len(P)):
        a = 0.0
        for k in range(steps):
            t = ((k + 0.5) / steps - 0.5) * length
            a += _vn((P[n, 0] + D[n, 0] * t) * f, (P[n, 1] + D[n, 1] * t) * f, (P[n, 2] + D[n, 2] * t) * f, seed)
        a = (a / steps - 0.5) * np.sqrt(min(steps, length * f)) * 1.25 + 0.5
        o[n] = min(1.0, max(0.0, a))
    return o


@njit(parallel=True, cache=True)
def cells(P, f, seed):
    """Worley: distance to nearest, gap to second, id of nearest"""
    o = np.zeros((len(P), 3), np.float32)
    for n in prange(len(P)):
        x, y, z = P[n, 0] * f, P[n, 1] * f, P[n, 2] * f
        ix, iy, iz = int(np.floor(x)), int(np.floor(y)), int(np.floor(z))
        d1, d2, idd = 9.0, 9.0, 0.0
        for i in range(-1, 2):
            for j in range(-1, 2):
                for k in range(-1, 2):
                    a, b, c = ix + i, iy + j, iz + k
                    dx = a + _h(a, b, c, seed) - x; dy = b + _h(a, b, c, seed + 1) - y; dz = c + _h(a, b, c, seed + 2) - z
                    d = np.sqrt(dx * dx + dy * dy + dz * dz)
                    if d < d1: d2 = d1; d1 = d; idd = _h(a, b, c, seed + 3)
                    elif d < d2: d2 = d
        o[n, 0] = d1; o[n, 1] = d2 - d1; o[n, 2] = idd
    return o


@njit(cache=True)
def _prim(px, py, pz, q):
    # q: kind, a(3), b(3), ra, rb, side axis(3), squash, k, sign
    if q[0] == 0:                      # round cone with squash along the side axis
        s = (px - q[1]) * q[9] + (py - q[2]) * q[10] + (pz - q[3]) * q[11]
        c = s * (1.0 / q[12] - 1.0)
        px += q[9] * c; py += q[10] * c; pz += q[11] * c
        bx, by, bz = q[4] - q[1], q[5] - q[2], q[6] - q[3]
        ax, ay, az = px - q[1], py - q[2], pz - q[3]
        l2 = bx * bx + by * by + bz * bz + 1e-12
        t = min(1.0, max(0.0, (ax * bx + ay * by + az * bz) / l2))
        dx, dy, dz = ax - bx * t, ay - by * t, az - bz * t
        return (np.sqrt(dx * dx + dy * dy + dz * dz) - (q[7] + (q[8] - q[7]) * t)) * min(1.0, q[12])
    # ellipsoid: centre a, frame rows b, (9..11), cross; radii in 7,8,12
    x, y, z = px - q[1], py - q[2], pz - q[3]
    u = x * q[4] + y * q[5] + z * q[6]; v = x * q[9] + y * q[10] + z * q[11]
    wx, wy, wz = q[5] * q[11] - q[6] * q[10], q[6] * q[9] - q[4] * q[11], q[4] * q[10] - q[5] * q[9]
    w = x * wx + y * wy + z * wz
    a, b, c = u / q[7], v / q[8], w / q[12]
    k0 = np.sqrt(a * a + b * b + c * c) + 1e-9
    a /= q[7]; b /= q[8]; c /= q[12]
    k1 = np.sqrt(a * a + b * b + c * c) + 1e-9
    return k0 * (k0 - 1.0) / k1


@njit(parallel=True, cache=True)
def sdf(P, Q):
    o = np.zeros(len(P), np.float32)
    for n in prange(len(P)):
        d = 1e3
        for i in range(len(Q)):
            e = _prim(P[n, 0], P[n, 1], P[n, 2], Q[i]); k = Q[i, 13]
            if Q[i, 14] > 0:
                h = max(k - abs(d - e), 0.0) / k
                d = min(d, e) - h * h * k * 0.25
            else:
                h = max(k - abs(d + e), 0.0) / k
                d = max(d, -e) + h * h * k * 0.25
        o[n] = d
    return o


@njit(cache=True)
def raster(UV, F, W, H, pad):
    """UV in pixels. Returns triangle id (-1 empty) and barycentrics; inside texels win over padded ones."""
    tid = np.full((H, W), -1, np.int32); bc = np.zeros((H, W, 3), np.float32); best = np.full((H, W), -1e9, np.float32)
    for t in range(len(F)):
        a, b, c = UV[F[t, 0]], UV[F[t, 1]], UV[F[t, 2]]
        ar = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
        if abs(ar) < 1e-9: continue
        x0 = max(0, int(min(a[0], b[0], c[0]) - pad)); x1 = min(W - 1, int(max(a[0], b[0], c[0]) + pad))
        y0 = max(0, int(min(a[1], b[1], c[1]) - pad)); y1 = min(H - 1, int(max(a[1], b[1], c[1]) + pad))
        la = np.hypot(b[0] - c[0], b[1] - c[1]); lb = np.hypot(c[0] - a[0], c[1] - a[1]); lc = np.hypot(a[0] - b[0], a[1] - b[1])
        A = abs(ar)
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                qx, qy = x + 0.5, y + 0.5
                u = ((b[0] - qx) * (c[1] - qy) - (c[0] - qx) * (b[1] - qy)) / ar
                v = ((c[0] - qx) * (a[1] - qy) - (a[0] - qx) * (c[1] - qy)) / ar
                w = 1 - u - v
                m = min(u * A / la, v * A / lb, w * A / lc)     # pixels inside the nearest edge
                if m > -pad and min(m, 0.0) > best[y, x]:
                    best[y, x] = min(m, 0.0) if m < 0 else 1e9 if False else 0.0
                    tid[y, x] = t; bc[y, x, 0] = u; bc[y, x, 1] = v; bc[y, x, 2] = w
    return tid, bc
