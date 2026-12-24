"""Small 3D smoke and fire simulator, and the renderer that turns a run into picture-sheet channels.
Lengths are frame heights, times are seconds. Arrays are [x, y, z]: y up, z toward the camera."""
import numpy as np, numba as nb, scipy.fft as sf, math
F = np.float32
@nb.njit(parallel=True, fastmath=True, cache=True)
def _advect(S, V, dt, out, lo, hi):
    nx, ny, nz, c = S.shape
    for i in nb.prange(nx):
        for j in range(ny):
            for k in range(nz):
                x = i - dt * V[i, j, k, 0]; y = j - dt * V[i, j, k, 1]; z = k - dt * V[i, j, k, 2]
                x = min(max(x, 0.), nx - 1.001); y = min(max(y, 0.), ny - 1.001); z = min(max(z, 0.), nz - 1.001); a = int(x); b = int(y); d = int(z); fx = x - a; fy = y - b; fz = z - d
                for q in range(c):
                    s = 0.; mn = 1e9; mx = -1e9
                    for e in range(8):
                        u = e & 1; v = (e >> 1) & 1; w = e >> 2; g = S[a + u, b + v, d + w, q]; mn = min(mn, g); mx = max(mx, g); s += g * (fx if u else 1 - fx) * (fy if v else 1 - fy) * (fz if w else 1 - fz)
                    out[i, j, k, q] = s; lo[i, j, k, q] = mn; hi[i, j, k, q] = mx
def advect(S, V, dt, sharp=True):
    a, lo, hi = np.empty_like(S), np.empty_like(S), np.empty_like(S); _advect(S, V, F(dt), a, lo, hi)
    if not sharp: return a
    b, l2, h2 = np.empty_like(S), np.empty_like(S), np.empty_like(S); _advect(a, V, F(-dt), b, l2, h2); return np.clip(a + .5 * (S - b), lo, hi)      # MacCormack, clamped
@nb.njit(parallel=True, fastmath=True, cache=True)
def swirl(V, eps, dt):
    nx, ny, nz, _ = V.shape; W = np.zeros((nx, ny, nz, 4), np.float32); O = V.copy()
    for i in nb.prange(1, nx - 1):
        for j in range(1, ny - 1):
            for k in range(1, nz - 1):
                a = .5 * (V[i, j + 1, k, 2] - V[i, j - 1, k, 2] - V[i, j, k + 1, 1] + V[i, j, k - 1, 1]); b = .5 * (V[i, j, k + 1, 0] - V[i, j, k - 1, 0] - V[i + 1, j, k, 2] + V[i - 1, j, k, 2]); c = .5 * (V[i + 1, j, k, 1] - V[i - 1, j, k, 1] - V[i, j + 1, k, 0] + V[i, j - 1, k, 0])
                W[i, j, k, 0] = a; W[i, j, k, 1] = b; W[i, j, k, 2] = c; W[i, j, k, 3] = math.sqrt(a * a + b * b + c * c)
    for i in nb.prange(1, nx - 1):
        for j in range(1, ny - 1):
            for k in range(1, nz - 1):
                x = W[i + 1, j, k, 3] - W[i - 1, j, k, 3]; y = W[i, j + 1, k, 3] - W[i, j - 1, k, 3]; z = W[i, j, k + 1, 3] - W[i, j, k - 1, 3]; n = eps * dt / (math.sqrt(x * x + y * y + z * z) + 1e-5); a, b, c = W[i, j, k, 0], W[i, j, k, 1], W[i, j, k, 2]
                O[i, j, k, 0] += n * (y * c - z * b); O[i, j, k, 1] += n * (z * a - x * c); O[i, j, k, 2] += n * (x * b - y * a)
    return O
@nb.njit(parallel=True, fastmath=True, cache=True)
def _noise(P, r, octaves, out):
    n = P.shape[0]
    for m in nb.prange(n):
        s = 0.; a = .5; t = 0.; f = 1.
        for o in range(octaves):
            x = P[m, 0] * f + o * 7.3; y = P[m, 1] * f + o * 7.3; z = P[m, 2] * f + o * 7.3; i = math.floor(x); j = math.floor(y); k = math.floor(z); x -= i; y -= j; z -= k; x = x * x * (3 - 2 * x); y = y * y * (3 - 2 * y); z = z * z * (3 - 2 * z); i = int(i); j = int(j); k = int(k); v = 0.
            for e in range(8):
                u = e & 1; w = (e >> 1) & 1; q = e >> 2; v += r[(i + u) & 31, (j + w) & 31, (k + q) & 31] * (x if u else 1 - x) * (y if w else 1 - y) * (z if q else 1 - z)
            s += a * v; t += a; a *= .5; f *= 2
        out[m] = s / t
def noise(P, seed, octaves=3):
    """smooth 3D noise at points P (..., 3), about 0 to 1"""
    Q = np.ascontiguousarray(P, F).reshape(-1, 3); o = np.empty(len(Q), F); _noise(Q, np.random.default_rng(seed).random((32, 32, 32)).astype(F), octaves, o); return o.reshape(P.shape[:-1])
class Gas:
    """S channels: 0 smoke, 1 heat, 2 fire still burning"""
    def __init__(s, w, h, d, res, wind=(0, 0, 0)):
        s.r = res; s.n = tuple(sf.next_fast_len(int(round(a * res)), True) for a in (w, h, d)); s.V = np.zeros((*s.n, 3), F); s.S = np.zeros((*s.n, 3), F); s.src = None; s.t = 0.; s.wind = np.array(wind, F)
        s.x, s.y, s.z = np.meshgrid(*[(np.arange(n) + .5) / res - (n / res / 2 if i != 1 else 0) for i, n in enumerate(s.n)], indexing='ij', sparse=True); s.x, s.y, s.z = (a.astype(F) for a in (s.x, s.y, s.z)); s.P = np.stack(np.broadcast_arrays(s.x, s.y, s.z), -1)
        kx = 2 * np.pi * np.fft.fftfreq(s.n[0]); kz = 2 * np.pi * np.fft.rfftfreq(s.n[2]); q = np.pi * np.arange(s.n[1]) / s.n[1]; s.k = [kx[:, None, None].astype(F), q[None, :, None].astype(F), kz[None, None, :].astype(F)]; k2 = s.k[0] ** 2 + s.k[1] ** 2 + s.k[2] ** 2; k2[0, 0, 0] = 1; s.k2 = k2
        e = lambda a, n: np.clip(np.minimum(np.arange(n), n - 1 - np.arange(n)) / (.07 * n), 0, 1); s.edge = (e(0, s.n[0])[:, None, None] * e(0, s.n[2])[None, None, :] * np.clip((s.n[1] - 1 - np.arange(s.n[1])) / (.08 * s.n[1]), 0, 1)[None, :, None]).astype(F)
    def project(s):
        f = lambda a: sf.rfftn(a, axes=(0, 2), workers=4); g = lambda a: sf.irfftn(a, s=(s.n[0], s.n[2]), axes=(0, 2), workers=4); kx, q, kz = s.k
        U, W = (f(sf.dct(s.V[..., c], 2, axis=1, workers=4)) for c in (0, 2)); D = f(sf.dst(s.V[..., 1], 2, axis=1, workers=4)); Y = np.zeros_like(D); Y[:, 1:] = D[:, :-1]; div = 1j * kx * U + 1j * kz * W + q * Y
        if s.src is not None: div = div - f(sf.dct(s.src, 2, axis=1, workers=4)); s.src = None
        p = -div / s.k2; p[0, 0, 0] = 0; U -= 1j * kx * p; W -= 1j * kz * p; Y += q * p; D[:, :-1] = Y[:, 1:]; D[:, -1] = 0
        s.V = np.stack([sf.idct(g(U), 2, axis=1, workers=4), sf.idst(g(D), 2, axis=1, workers=4), sf.idct(g(W), 2, axis=1, workers=4)], -1).astype(F)
    def step(s, dt, emit, buoy=2., weight=0., cool=1., burn=1.5, fade=.2, curl=3., drag=.1, soot=1.):
        V = s.V * s.r                                     # to cells a second
        s.S = advect(s.S, V, dt); s.V = advect(s.V, V, dt, False); S = s.S; b = np.minimum(S[..., 2], burn * dt); S[..., 2] -= b; S[..., 0] += b * soot; S[..., 0] *= math.exp(-fade * dt); S[..., 1] *= math.exp(-cool * dt); np.maximum(S, 0, out=S); S *= s.edge[..., None]
        s.V[..., 1] += dt * (buoy * S[..., 1] - weight * S[..., 0]); s.V += (s.wind - s.V) * (1 - math.exp(-drag * dt)) if s.wind.any() else -s.V * (1 - math.exp(-drag * dt))
        if curl: s.V = swirl(s.V * s.r, F(curl), F(dt)) / s.r
        emit(s, s.t, dt); s.src = None if s.src is None else (s.src / s.r).astype(F) * 1; s.V *= .3 + .7 * s.edge[..., None]; s.project(); s.t += dt
    def add(s, m, smoke=0., heat=0., fire=0., vel=None, dt=1.):
        """fill the soft shape m (0 to 1) toward these amounts"""
        for c, a in enumerate((smoke, heat, fire)):
            if a: s.S[..., c] = np.maximum(s.S[..., c], a * m)
        if vel is not None: s.V += (np.asarray(vel, F) - s.V) * m[..., None]
def ball(g, c, r, soft=.35): d = np.sqrt((g.x - c[0]) ** 2 + (g.y - c[1]) ** 2 + (g.z - c[2]) ** 2) / r; return np.clip((1 - d) / soft, 0, 1).astype(F)
@nb.njit(parallel=True, fastmath=True, cache=True)
def _view(S, r, org, X, Y, Z, out):
    nx, ny, nz, c = S.shape; w, h, d, _ = out.shape
    for i in nb.prange(w):
        for j in range(h):
            for k in range(d):
                px = org[0] + (i + .5) * X[0] + (j + .5) * Y[0] + k * Z[0]; py = org[1] + (i + .5) * X[1] + (j + .5) * Y[1] + k * Z[1]; pz = org[2] + (i + .5) * X[2] + (j + .5) * Y[2] + k * Z[2]
                x = px * r + nx / 2 - .5; y = py * r - .5; z = pz * r + nz / 2 - .5
                if x < 0 or y < -.5 or z < 0 or x >= nx - 1 or y >= ny - 1 or z >= nz - 1:
                    for q in range(c): out[i, j, k, q] = 0
                    continue
                y = max(y, 0.); a = int(x); b = int(y); e = int(z); fx = x - a; fy = y - b; fz = z - e
                for q in range(c):
                    out[i, j, k, q] = ((S[a, b, e, q] * (1 - fx) + S[a + 1, b, e, q] * fx) * (1 - fy) + (S[a, b + 1, e, q] * (1 - fx) + S[a + 1, b + 1, e, q] * fx) * fy) * (1 - fz) + ((S[a, b, e + 1, q] * (1 - fx) + S[a + 1, b, e + 1, q] * fx) * (1 - fy) + (S[a, b + 1, e + 1, q] * (1 - fx) + S[a + 1, b + 1, e + 1, q] * fx) * fy) * fz
def render(g, px, view=(1., 0., .5), tilt=20., sigma=40., hot=30.):
    """one picture, camera tilt degrees above level. view = (frame width in units, foot height, share of depth). Returns dict of [row, col] arrays, top row first"""
    w, y0, _ = view; s = w / px; t = math.radians(tilt); D = int(g.n[2] / g.r / s * 1.15); X = np.array([s, 0, 0]); Y = np.array([0, math.cos(t), -math.sin(t)]) * s; Z = np.array([0, math.sin(t), math.cos(t)]) * s
    org = -X * px / 2 + np.array([0, y0, 0]) - Z * D / 2; o = np.empty((px, px, D, 3), F); _view(g.S, float(g.r), org, X, Y, Z, o); d = o[..., 0] * sigma * s; f = np.clip(o[..., 2], 0, 1)
    # light reaching each point from six sides: direct, plus a softer part that scattered its way in
    def lit(a, rev):
        e = np.flip(d, a) if rev else d; c = np.cumsum(e, a) - e * .5; c = np.flip(c, a) if rev else c; return .65 * np.exp(-c) + .35 * np.exp(-c * .22)
    e = np.flip(d, 2); T = np.exp(-(np.cumsum(e, 2) - e)); W = T * (1 - np.exp(-e)); A = W.sum(2); q = np.maximum(A, 1e-4); P = lambda v: np.flipud((np.flip(v, 2) * W).sum(2).T / q.T)
    R = {'alpha': np.flipud(A.T), 'depth': P(np.broadcast_to(np.linspace(0, 1, D, dtype=F), d.shape))}
    for n, a, r in (('left', 0, 0), ('right', 0, 1), ('bottom', 1, 0), ('top', 1, 1), ('back', 2, 0), ('front', 2, 1)): R[n] = P(lit(a, r))
    h = np.flip(f, 2) * hot * s; R['fire'] = np.flipud((h * T).sum(2).T); return R
