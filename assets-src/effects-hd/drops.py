"""Embers, liquids and glass: python drops.py name [name ...]. 64 frames, 8 by 8. See README.md.
Liquids are thousands of drops thrown on real arcs and melted together; normals come from the melted surface."""
import sys, math
import numpy as np, numba as nb
from scipy.ndimage import gaussian_filter
from sheets import *
PX, SS = 128, 4; N = PX * SS
@nb.njit(fastmath=True, cache=True)
def splat(P, R, H, Zs):                                    # P: pixel x, pixel y, depth; H thickness, Zs thickness-weighted depth
    n = H.shape[0]
    for m in range(len(P)):
        r = R[m]
        if r < .35: continue
        x, y = P[m, 0], P[m, 1]; w = int(r * 2.2) + 1
        for i in range(max(0, int(y) - w), min(n, int(y) + w + 1)):
            for j in range(max(0, int(x) - w), min(n, int(x) + w + 1)):
                q = ((j + .5 - x) ** 2 + (i + .5 - y) ** 2) / (r * r)
                if q < 4.8: h = r * math.exp(-1.6 * q); H[i, j] += h; Zs[i, j] += h * P[m, 2]
def project(X, tilt, foot): t = math.radians(tilt); return np.stack([(X[:, 0] + .5) * N, (1 - (X[:, 1] * math.cos(t) - X[:, 2] * -math.sin(t) * -1 - foot)) * N, X[:, 2]], 1)
def small(a): return a.reshape(PX, SS, PX, SS, *a.shape[2:]).mean((1, 3))
def liquid(name, X0, V0, R, born, life, fps, g=2.6, drag=.35, tilt=20, foot=.08, tint=(.55, .68, .75), melt=1.6, floor=True, foam=0.):
    """each drop: start, throw (frame heights a second), radius, birth and life in seconds"""
    fr, pv = [], []
    for f in range(64):
        t = (f + 1) / fps - born; ok = (t > 0) & (t < life); a = t[ok][:, None]; k = drag; e = (1 - np.exp(-k * a)) / k; G = np.array([0, -g, 0]); X = X0[ok] + V0[ok] * e + G * (a - e) / k; r = R[ok] * np.clip(4 * (1 - t[ok] / life[ok]), 0, 1) ** .5 * np.clip(t[ok] * fps / 1.5, .3, 1)
        if floor: r = r * np.clip(1 + X[:, 1] * 30, 0, 1)
        P = project(X, tilt, foot); H = np.zeros((N, N), np.float32); Z = H.copy(); splat(P, r * N, H, Z); H = gaussian_filter(H, melt); lvl = 1.1; A = np.clip((H - lvl) / (lvl * .9) + .5, 0, 1); S = np.sqrt(np.maximum(H - lvl * .5, 0)) * 2.1; S = gaussian_filter(S, 1.2); gy, gx = np.gradient(S); n = np.stack([-gx, gy, np.ones_like(gx)], -1); n /= np.linalg.norm(n, axis=-1, keepdims=True)
        b = border(PX); al = small(A); w = np.maximum(al, 1e-3)[..., None]; nn = small(n * A[..., None]) / w; nn /= np.maximum(np.linalg.norm(nn, axis=-1, keepdims=True), 1e-3); th = small(np.clip(H / (.05 * N), 0, 1) * A) / w[..., 0]; al = al * b
        fr.append((fill(nn[..., 0] * .5 + .5, al), fill(nn[..., 1] * .5 + .5, al), fill(th, al), al))
        if f % 8 == 0:
            L = np.array([-.5, .7, .5]); L /= np.linalg.norm(L); d = np.clip(nn @ L, 0, 1); s = np.clip(nn @ np.array([-.27, .37, .89]), 0, 1) ** 40; c = np.array(tint) * (.45 + .6 * d)[..., None] + s[..., None] * .9; pv.append(np.array([.30, .31, .27]) * (1 - al[..., None]) + c * al[..., None])
    save(name, 'normal', [grid([f[i] for f in fr]) for i in range(4)]); show(name, pv)
def show(name, pv): os.makedirs(f'{OUT}/_preview', exist_ok=True); Image.fromarray((np.clip(np.hstack(pv), 0, 1) * 255).astype(np.uint8)).resize((1920, 240)).save(f'{OUT}/_preview/{name}.png'); print(name, 'done', flush=True)
def fingers(r, th, k, seed):                                # uneven crown: some fingers go high
    q = np.random.default_rng(seed); a = q.random(k); p = q.random(k) * 6.28; return sum(a[i] * np.cos((i + 3) * th + p[i]) for i in range(k)) / k
def splash_water():
    r = np.random.default_rng(1); n = 9000; th = r.random(n) * 2 * np.pi; f = fingers(r, th, 9, 2); u = r.random(n); up = 1.45 * (1.05 + 2.2 * f + r.normal(0, .05, n)) * (1 - .55 * u); out = (.40 + .2 * f) * (1 + .35 * u) + r.normal(0, .02, n); c = np.stack([np.cos(th), 0 * th, np.sin(th)], 1); X = c * .07; V = c * out[:, None] + np.array([0, 1, 0]) * up[:, None]; R = r.uniform(.003, .0085, n) * (1 - .4 * u); B = u * .16
    m = 500; j = r.random(m); X2 = r.normal(0, .012, (m, 3)); X2[:, 1] = 0; V2 = r.normal(0, .035, (m, 3)); V2[:, 1] = .5 + 1.35 * j; V2[:, [0, 2]] *= (1.3 - j)[:, None]; X2[:, [0, 2]] *= (1.4 - j)[:, None]; liquid('splash-water', np.r_[X, X2], np.r_[V, V2], np.r_[R, r.uniform(.005, .012, m)], np.r_[B, .42 + .12 * (1 - j)], np.r_[r.uniform(.7, 1.5, n), np.full(m, 1.5)], 48)
def spray_water():
    r = np.random.default_rng(5); n = 4200; a = r.normal(0, .33, n); s = r.gamma(5, .19, n); X = np.zeros((n, 3)); X[:, 0] = r.normal(0, .05, n); V = np.stack([np.sin(a) * s, np.cos(a) * s * 1.15, r.normal(0, .25, n)], 1); liquid('spray-water', X, V, r.gamma(2.2, .0019, n) + .0016, r.random(n) ** 1.5 * .30, r.uniform(.5, 1.2, n), 48, drag=1.1, melt=1.1)
def splash_acid():
    r = np.random.default_rng(8); n = 2600; th = r.random(n) * 2 * np.pi; f = fingers(r, th, 7, 9); u = r.random(n); c = np.stack([np.cos(th), 0 * th, np.sin(th)], 1); V = c * ((.55 + .5 * f) * (1 + .3 * u) + r.normal(0, .015, n))[:, None] + np.array([0, 1, 0]) * 1.5 * ((.95 + 2.2 * f) * (1 - .5 * u))[:, None]; X = c * .05
    m = 420; p = r.random(m) * 6.28; d = np.sqrt(r.random(m)) * .30; X2 = np.stack([np.cos(p) * d, 0 * p + .002, np.sin(p) * d], 1); V2 = np.stack([0 * p, r.uniform(.3, .75, m), 0 * p], 1)      # then the pool spits
    liquid('splash-acid', np.r_[X, X2], np.r_[V, V2], np.r_[r.uniform(.004, .010, n), r.uniform(.005, .012, m)], np.r_[u * .15, r.uniform(.35, 1.5, m)], np.r_[r.uniform(.6, 1.2, n), r.uniform(.25, .5, m)], 36, tint=(.62, .78, .16), melt=2.4)
def blood_hit():                                            # one short jet to the right and a few drops: as sparse as the game's own
    r = np.random.default_rng(11); n = 210; a = r.normal(.55, .22, n); s = r.gamma(6, .13, n); V = np.stack([np.cos(a) * s, np.sin(a) * s, r.normal(0, .10, n)], 1); X = r.normal(0, .008, (n, 3)) + np.array([-.22, .42, 0]); liquid('blood-hit', X, V, r.gamma(2.5, .0021, n) + .0028, r.random(n) * .09, r.uniform(.35, .85, n), 60, tint=(.42, .03, .03), tilt=0, foot=0, floor=False, melt=1.8)
def embers():                                               # loop: every ember lives a whole number of loops
    r = np.random.default_rng(14); n = 85; ph = r.random(n); x0 = r.normal(0, .15, n); h = r.uniform(.5, .95, n); w = r.uniform(.02, .07, n); k = r.integers(1, 4, n); p = r.random(n) * 6.28; sz = r.uniform(.0035, .0085, n); yy, xx = np.mgrid[0:N, 0:N] / N; fr, pv = [], []
    pos = lambda t, i: (.5 + x0[i] * (1 + .8 * t) + w[i] * math.sin(6.28 * k[i] * t + p[i]) * t ** .5 * 1.4, .97 - h[i] * t ** .85)
    for f in range(64):
        H = np.zeros((N, N))
        for i in range(n):
            t = (ph[i] + f / 64) % 1; a = np.array(pos(t, i)); b = np.array(pos(max(0, t - .022), i)); q = sz[i] * (1 - .6 * t); g = min(1, t * 12) * (1 - t) ** .8 * (.75 + .25 * math.sin(f * 6.28 / 64 * 9 + p[i])); m = int(q * 5 * N) + 4; x1, x2 = sorted((a[0], b[0])); y1, y2 = sorted((a[1], b[1])); sl = np.s_[max(0, int(y1 * N) - m):int(y2 * N) + m, max(0, int(x1 * N) - m):int(x2 * N) + m]; X, Y = xx[sl], yy[sl]; d = a - b; u = np.clip(((X - b[0]) * d[0] + (Y - b[1]) * d[1]) / (d @ d + 1e-9), 0, 1); z = ((X - b[0] - u * d[0]) ** 2 + (Y - b[1] - u * d[1]) ** 2) / q ** 2; H[sl] = np.maximum(H[sl], g * (np.exp(-z * 1.2) + .22 * np.exp(-z * .16)) * (.35 + .65 * u))
        H = small(H) * border(PX); H = np.clip(H * 1.5, 0, 1); fr.append(H)
        if f % 8 == 0: pv.append(1 - (1 - np.array([.30, .31, .27])) * (1 - fire_colour(H)))
    G = grid(fr); save('embers', 'fire', [G, G * 0, G * 0 + .5, G]); show('embers', pv)
@nb.njit(fastmath=True, cache=True)
def tri(P, n, e, Z, O):                                     # P 3x3 in pixels (z is depth), e: which edges are outer
    H = Z.shape[0]; a, b, c = P[0], P[1], P[2]; d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
    if abs(d) < .5: return
    for i in range(max(0, int(min(a[1], b[1], c[1]))), min(H, int(max(a[1], b[1], c[1])) + 2)):
        for j in range(max(0, int(min(a[0], b[0], c[0]))), min(H, int(max(a[0], b[0], c[0])) + 2)):
            x, y = j + .5, i + .5; w1 = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / d; w2 = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / d; w0 = 1 - w1 - w2
            if w0 < 0 or w1 < 0 or w2 < 0: continue
            z = w0 * a[2] + w1 * b[2] + w2 * c[2]
            if z <= Z[i, j]: continue
            q = 1e9; W = (w0, w1, w2); L = (abs(d) / math.hypot(c[0] - b[0], c[1] - b[1]), abs(d) / math.hypot(c[0] - a[0], c[1] - a[1]), abs(d) / math.hypot(b[0] - a[0], b[1] - a[1]))
            for k in range(3):
                if e[k]: q = min(q, W[k] * L[k])
            Z[i, j] = z; O[i, j, 0] = n[0]; O[i, j, 1] = n[1]; O[i, j, 2] = n[2]; O[i, j, 3] = 1. if q < 4.5 else .5
def glass_break():
    r = np.random.default_rng(17); n = 190; d = r.normal(0, 1, (n, 3)); d /= np.linalg.norm(d, axis=1)[:, None]; sz = r.gamma(2.2, .0125, n) + .008; V = d * (r.gamma(4, .17, n) / (1 + sz * 9))[:, None] + np.array([0, .35, 0]); X = d * .05 + np.array([0, .5, 0]); ax = r.normal(0, 1, (n, 3)); ax /= np.linalg.norm(ax, axis=1)[:, None]; w = r.uniform(4, 16, n); life = r.uniform(.55, 1.05, n); shp = []
    for i in range(n): k = r.integers(3, 6); a = np.sort(r.random(k) * 6.28); shp.append(np.stack([np.cos(a) * r.uniform(.4, .9), np.sin(a) * r.uniform(.8, 1.9), 0 * a], 1) * sz[i])
    yy, xx = np.mgrid[0:N, 0:N] / N - .5; fr, pv = [], []; S = np.array([-.45, .6, .66]); hv = S + np.array([0, 0, 1.]); hv /= np.linalg.norm(hv)
    for f in range(64):
        t = f / 60 + .012; e = (1 - math.exp(-1.6 * t)) / 1.6; Z = np.full((N, N), -9.); O = np.zeros((N, N, 4)); C = X + V * e + np.array([0, -1.5, 0]) * (t - e) / 1.6
        for i in range(n):
            g = np.clip((life[i] - t) * 5, 0, 1)
            if g <= 0: continue
            c, s = math.cos(w[i] * t + i), math.sin(w[i] * t + i); K = np.array([[0, -ax[i, 2], ax[i, 1]], [ax[i, 2], 0, -ax[i, 0]], [-ax[i, 1], ax[i, 0], 0]]); M = np.eye(3) + s * K + (1 - c) * K @ K; Q = shp[i] * g @ M.T + C[i]; P = np.stack([(Q[:, 0] + .5) * N, (1 - Q[:, 1]) * N, Q[:, 2]], 1); nn = M[:, 2] * np.sign(M[2, 2] or 1); k = len(P)
            for q in range(1, k - 1): tri(np.ascontiguousarray(P[[0, q, q + 1]]), nn, np.array([1, q == k - 2, q == 1]), Z, O)
        A = O[..., 3]; gl = np.clip(O[..., :3] @ hv, 0, 1) ** 60 * (A > 0) + .30 * (A > .9); q = np.hypot(xx, yy); fl = 1.3 * math.exp(-t * 9) * np.exp(-(q / (.07 + .5 * t)) ** 2); Lt = np.clip(gl * (.5 + .5 * math.exp(-t * 3)) + fl, 0, 1); b = border(PX); al = small(np.maximum(A, fl.clip(0, 1) * .0)); wa = np.maximum(al, 1e-3); nx, ny = (small(O[..., c] * A) / wa for c in (0, 1)); al = al * b; fr.append((fill(nx * .5 + .5, al), fill(ny * .5 + .5, al), small(Lt) * b, al))
        if f % 8 == 0 or f == 3: pv.append((np.array([.30, .31, .27]) * (1 - al[..., None] * .8) + np.array([.55, .82, .9]) * (al * .5 * (.6 + .4 * ny))[..., None]) + np.array([.6, .95, 1]) * (small(Lt) * b)[..., None])
    save('glass-break', 'normal', [grid([f[i] for f in fr]) for i in range(4)]); show('glass-break', [pv[0], *pv[1:8]])
if __name__ == '__main__':
    for n in sys.argv[1:]: globals()[n.replace('-', '_')]()
