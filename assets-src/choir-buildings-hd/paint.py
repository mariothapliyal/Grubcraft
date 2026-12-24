"""Choir crystal kit, part 2: the painter. Every chart is painted from CC0 scans plus the part's own shape:
milky foot, clear tip, veils and fracture planes inside the glass, chipped bright edges, thin cyan veins.
Glow goes only into emissive.png. Glass is opaque in the maps."""
import glob, os
import numpy as np
from PIL import Image
from cx import Chart, seed_of, TAU
import trimesh
from trimesh.ray.ray_pyembree import RayMeshIntersector

SCAN = os.environ.get('SCAN_DIR', '/tmp/scan')
CYAN, VIOLET = np.array([0.25, 0.85, 0.91]), np.array([0.54, 0.36, 0.96])
_s = {}


def scan(sid, kind='Color', n=1024):
    k = sid, kind
    if k not in _s:
        im = Image.open(glob.glob(f'{SCAN}/{sid}/*_{kind}.jpg')[0]).convert('RGB').resize((n, n), Image.LANCZOS)
        a = np.asarray(im, np.float32) / 255
        if kind != 'Color' or sid.startswith(('Ice', 'Marble')):
            a = a.mean(2); lo, hi = np.percentile(a, [1, 99]); a = np.clip((a - lo) / max(hi - lo, 1e-3), 0, 1)
        _s[k] = a
    return _s[k]


def samp(a, x, y):
    n = a.shape[0]
    x, y = (x % 1) * n, (y % 1) * n
    i, j = y.astype(int) % n, x.astype(int) % n; fy, fx = y - np.floor(y), x - np.floor(x)
    if a.ndim == 3: fy, fx = fy[..., None], fx[..., None]
    i1, j1 = (i + 1) % n, (j + 1) % n
    return (a[i, j] * (1 - fx) + a[i, j1] * fx) * (1 - fy) + (a[i1, j] * (1 - fx) + a[i1, j1] * fx) * fy


def sm(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)


_tile = None
def noise(x, y, seed=0):
    """Smooth tileable value noise, about one bump a unit."""
    global _tile
    if _tile is None:
        g = np.random.RandomState(5); from scipy.ndimage import zoom
        t = g.rand(32, 32).astype(np.float32); t = np.pad(t, 3, mode='wrap'); t = zoom(t, 16, order=3)[48:48 + 512, 48:48 + 512]; _tile = t
    return samp(_tile, x / 32 + (seed % 97) / 97, y / 32 + (seed % 89) / 89)


def fbm(x, y, seed=0, o=4):
    r = 0; a = 0.5
    for i in range(o):
        r = r + a * noise(x * 2 ** i, y * 2 ** i, seed + i * 7); a *= 0.5
    return r / (1 - 0.5 ** o)


def ramp(t, *cols):
    t = np.clip(t, 0, 1) * (len(cols) - 1); i = np.minimum(t.astype(int), len(cols) - 2); f = (t - i)[..., None]
    c = np.array(cols, np.float32); return c[i] * (1 - f) + c[i + 1] * f


class T:      # what a material sees of its chart
    pass


def glass(t, dark, mid, light, vein=1.0, milkk=1.0, glow=0.0):
    g = np.random.RandomState(t.seed % (2 ** 31)); ox, oy = g.rand(2) * 9; k = g.uniform(0.45, 0.8)
    a = g.uniform(-0.5, 0.5); x = t.x * np.cos(a) - t.y * np.sin(a); y = t.x * np.sin(a) + t.y * np.cos(a)
    wob = fbm(x * 3, y * 3, t.seed) * 0.12
    veil = samp(scan('Ice001'), x * k + ox + wob, y * k * 0.6 + oy)       # fracture planes, stretched along the crystal
    deep = samp(scan('Ice003'), x * k * 0.55 + oy, y * k * 0.35 + ox + wob)
    cloud = fbm(x * 2.2, y * 0.9, t.seed + 3)
    milk = sm(0.55, -0.05, t.up + (cloud - 0.5) * 0.7) * milkk
    face = g.uniform(-0.11, 0.11)
    edge = np.exp(-t.d / 0.016) * 0.38 + np.exp(-t.d / 0.06) * 0.14
    v = 0.12 + face + 0.40 * veil ** 1.3 + 0.16 * deep + 0.22 * (cloud - 0.35) + 0.38 * milk + edge
    col = ramp(v, dark, mid, light)
    bub = samp(scan('Ice003'), x * 2.1 + 3, y * 2.1); col = col + ((bub > 0.93) * 0.12)[..., None]
    stri = (noise(np.zeros_like(t.y) + 1, t.y * 55, t.seed) - 0.5) * 0.0011 * sm(0.35, 0.7, noise(t.x * 4, t.y * 5, t.seed + 9))
    h = stri + 0.0007 * (veil - 0.5) + 0.004 * (fbm(t.x * 4, t.y * 1.3, t.seed + 5, 2) - 0.5)
    rough = 0.10 + 0.30 * milk + 0.10 * veil + 0.10 * np.abs(face) + 0.25 * np.exp(-t.d / 0.006)
    m = samp(scan('Marble016'), x * 0.33 + ox, y * 0.2 + oy)
    ve = sm(0.55, 0.85, m) * sm(0.42, 0.62, fbm(x * 1.1, y * 0.7, t.seed + 21)) * vein
    em = ve[..., None] * CYAN * 0.55 + (glow * (0.35 + 0.65 * (1 - veil)) * (0.4 + 0.6 * sm(0, 0.05, t.d)))[..., None] * CYAN if np.ndim(glow) or glow else ve[..., None] * CYAN * 0.55
    t.glass = np.stack([np.clip(0.85 - 0.45 * milk - 0.35 * veil - 0.15 * cloud, 0, 1), np.clip(t.d / 0.25, 0, 1), np.clip(0.15 + 0.5 * veil * (1 - milk) + 0.3 * t.up, 0, 1)], -1)
    col = col * (1 - 0.5 * ve[..., None]) + CYAN * 0.5 * ve[..., None]
    return col, h, rough, 0.0, em, 0.0, 0.009


FD, FM, FL = (0.20, 0.33, 0.41), (0.53, 0.68, 0.76), (0.93, 0.97, 0.985)


def m_frost(t): return glass(t, FD, FM, FL)
def m_smoke(t): return glass(t, (0.12, 0.20, 0.27), (0.33, 0.46, 0.55), (0.72, 0.82, 0.88), vein=1.3)
def m_unlit(t): return glass(t, (0.13, 0.17, 0.21), (0.30, 0.36, 0.42), (0.58, 0.64, 0.69), vein=0.0, milkk=0.6)


def m_core(t):
    c, h, r, m, e, te, b = glass(t, (0.10, 0.50, 0.60), (0.35, 0.85, 0.92), (0.90, 1, 1), vein=0, milkk=0.2)
    lum = c.mean(-1, keepdims=True)
    return c, h, np.clip(r * 0.7, 0.06, 1), 0.0, CYAN * (0.35 + 0.9 * lum) + 0.12 * lum, 0.0, b


def m_violet(t):
    c, h, r, m, e, te, b = glass(t, (0.13, 0.06, 0.34), (0.40, 0.25, 0.80), (0.82, 0.74, 1.0), vein=0, milkk=0.3)
    lum = c.mean(-1, keepdims=True)
    return c, h, np.clip(r * 0.8, 0.07, 1), 0.0, VIOLET * (0.10 + 0.75 * lum), 0.0, b


def m_dead(t): return glass(t, (0.09, 0.15, 0.18), (0.22, 0.34, 0.38), (0.55, 0.68, 0.71), vein=0, milkk=0.4)


def m_stone(t):
    g = np.random.RandomState(t.seed % (2 ** 31)); ox, oy = g.rand(2); k = 0.55
    c = samp(scan('Rock035'), t.x * k + ox, t.y * k + oy); d = samp(scan('Rock035', 'Displacement'), t.x * k + ox, t.y * k + oy)
    lum = np.clip(c.mean(-1) * 3.2, 0, 1); n = fbm(t.x * 1.6, t.y * 1.6, t.seed)
    v = 0.18 + g.uniform(-0.07, 0.07) + 0.42 * lum + 0.35 * (d - 0.5) + 0.25 * (n - 0.5)
    v = v + 0.34 * np.exp(-t.d / 0.012) * sm(0.3, 0.6, noise(t.x * 14, t.y * 14, t.seed + 1))
    col = ramp(v, (0.10, 0.135, 0.175), (0.27, 0.34, 0.41), (0.60, 0.69, 0.75))
    col = col * (1 - 0.30 * sm(0.45, 0.0, t.z)[..., None] * n[..., None]) + np.array([0.05, 0.035, 0.02]) * (sm(0.25, 0.0, t.z) * n)[..., None]
    fl = samp(scan('Marble016'), t.x * 0.5 + oy, t.y * 0.5 + ox); fleck = sm(0.7, 0.95, fl)
    col = col + fleck[..., None] * np.array([0.10, 0.17, 0.19])
    return col, 0.012 * d + 0.004 * n, np.clip(0.62 - 0.22 * lum + 0.1 * n - 0.2 * fleck, 0.2, 1), 0.0, 0.0, 0.0, 0.014


def m_paving(t):
    """Polished slab: the same dark stone, honed, with crystal veins."""
    c, h, r, m, e, te, b = m_stone(t)
    fl = sm(0.5, 0.8, samp(scan('Marble016'), t.x * 0.42 + 0.3, t.y * 0.42 + 0.7))
    wear = sm(0.4, 0.75, fbm(t.x * 1.2, t.y * 1.2, 77))
    return c * 1.12 + 0.25 * fl[..., None] * np.array([0.7, 0.9, 1.0]) + 0.05 * wear[..., None], h * 0.35, np.clip(r - 0.22 + 0.15 * wear, 0.16, 1), 0.0, 0.0, 0.0, b


def m_pewter(t, k=1.0):
    n = fbm(t.x * 5, t.y * 5, t.seed); f = fbm(t.x * 38, t.y * 38, t.seed + 3, 3)
    s = samp(scan('Metal032'), t.x * 0.6 + n * 0.1, t.y * 0.6).mean(-1); sc = samp(scan('Ice003'), t.x * 1.7 + 0.2, t.y * 1.7)
    dirt = sm(0.42, 0.66, n) * 0.6 + 0.4 * (1 - t.ao)
    v = 0.50 + 0.5 * (s - 0.5) + 0.12 * (f - 0.5) - 0.24 * dirt + 0.10 * sm(0.8, 0.95, sc) + 0.33 * np.exp(-t.d / 0.007)
    col = ramp(v * k, (0.13, 0.14, 0.16), (0.47, 0.50, 0.54), (0.86, 0.88, 0.90))
    h = 0.0022 * (fbm(t.x * 11, t.y * 11, t.seed + 8, 2) - 0.5) + 0.0004 * f
    rough = np.clip(0.34 + 0.35 * dirt + 0.12 * (f - 0.5) - 0.1 * np.exp(-t.d / 0.007), 0.18, 1); em = 0.0
    wave = getattr(t.ch, 'wave', 0)
    if wave:     # a standing wave cut along the metal, with light in the groove
        yc = t.vm; A = t.vw * 0.30
        env = 0.35 + 0.65 * np.sin(t.x / t.ch.w * np.pi * getattr(t.ch, 'nodes', 3)) ** 2
        e = np.abs(t.y - yc - A * env * np.sin(t.x * TAU / wave)) / np.sqrt(1 + (A * env * TAU / wave * np.cos(t.x * TAU / wave)) ** 2)
        gw = 0.0065; gr = sm(gw, gw * 0.45, e) * t.wide
        h = h - 0.004 * gr; col = col * (1 - 0.6 * gr[..., None]) + 0.35 * gr[..., None] * CYAN; em = gr[..., None] * CYAN * 0.9
    return col, h, rough, 0.92 - 0.3 * dirt, em, 0.0, 0.006


def m_pewter_dark(t):
    return m_pewter(t, 0.62)


def m_wood(t): return m_pewter_dark(t)


def m_team(t):
    n = fbm(t.x * 6, t.y * 6, t.seed); cr = samp(scan('Ice001'), t.x * 3, t.y * 3)
    crack = sm(0.75, 0.95, cr) * 0.35; wear = np.exp(-t.d / 0.005) * sm(0.4, 0.6, noise(t.x * 40, t.y * 40, t.seed))
    v = 0.78 + 0.12 * (n - 0.5) - 0.25 * crack
    col = v[..., None] * np.ones(3) * (1 - wear[..., None]) + wear[..., None] * np.array([0.7, 0.72, 0.75])
    return col, -0.0006 * crack, 0.16 + 0.3 * crack + 0.2 * n * 0.5 + 0.2 * wear, 0.0, 0.0, 1 - wear, 0.005


def m_pool(t):
    n = fbm(t.x * 7 + fbm(t.x * 4, t.y * 4, 3) * 2, t.y * 7, t.seed); v = samp(scan('Ice001'), t.x * 1.3, t.y * 1.3)
    w = 0.35 + 0.5 * v + 0.4 * (n - 0.5); col = ramp(w, (0.03, 0.30, 0.38), (0.25, 0.80, 0.88), (0.9, 1, 1))
    return col, 0.004 * n, 0.05 + 0.05 * n, 0.0, col * (0.35 + 0.5 * w[..., None]), 0.0, 0.0


def m_curtain(t):
    """Woven light: bright threads on a cool dim ground."""
    th = np.abs(np.sin(t.x * 60 + 3 * np.sin(t.y * 2 + t.x))) ** 9; sc = 0.5 + 0.5 * np.sin(t.y * 28 + 5 * fbm(t.x * 2, t.y * 2, 4))
    v = 0.25 + 0.55 * th + 0.22 * sc * fbm(t.x * 3, t.y * 1.0, 9) + 0.3 * samp(scan('Ice001'), t.x * 0.8, t.y * 0.5) * 0.6
    col = ramp(v, (0.10, 0.34, 0.44), (0.35, 0.80, 0.90), (0.93, 1, 1)); return col, 0.001 * th, 0.12 + 0 * th, 0.0, col * (0.25 + 0.55 * v[..., None]), 0.0, 0.0


def m_light(t):
    """A pane of standing light: soft streaks running up it, brighter at its edges, over faint frost."""
    a, b = (t.x, t.y) if t.ch.w > t.ch.h else (t.y, t.x)      # a runs up the pane
    st = fbm(b * 26, a * 0.9, t.seed); wd = fbm(b * 7 + a, a * 1.6, t.seed + 5); ice = samp(scan('Ice001'), t.x * 0.7, t.y * 0.7); ed = np.exp(-t.d / 0.014)
    v = 0.10 + 0.55 * sm(0.35, 0.8, st) + 0.35 * (wd - 0.4) + 0.22 * ice + 0.45 * ed
    col = ramp(v, (0.10, 0.38, 0.50), (0.36, 0.78, 0.88), (0.90, 1, 1)); return col, 0.001 * ice, 0.10 + 0.1 * ice, 0.0, col * (0.16 + 0.50 * v[..., None]), 0.0, 0.0


def b_glass(t):
    """A fresh conchoidal break: ripples spreading from the point struck."""
    g = np.random.RandomState(t.seed % (2 ** 31)); h = 0; v = 0
    best = np.full(t.x.shape, 9.0); bid = np.zeros(t.x.shape, int); P = g.rand(9, 2) * [t.ch.w, t.ch.h]
    warp = fbm(t.x * 4, t.y * 4, 2) * 0.25
    for i, p in enumerate(P):
        d = np.hypot(t.x - p[0], t.y - p[1]) + warp; k = d < best; best = np.where(k, d, best); bid = np.where(k, i, bid)
    rip = np.sin(best * 170 + 6 * warp) * np.exp(-best * 5)
    ice = samp(scan('Ice001'), t.x * 0.9, t.y * 0.9); tone = np.random.RandomState(3).rand(9)[bid]
    v = 0.52 + 0.22 * (tone - 0.5) + 0.25 * ice + 0.10 * rip
    col = ramp(v, FD, (0.62, 0.77, 0.83), (0.97, 1, 1))
    return col, 0.0022 * rip + 0.04 * best, 0.16 + 0.25 * ice, 0.0, CYAN * (0.05 + 0.10 * ice[..., None]), 0.0, 0.0


def b_growth(t):
    c, h, r, m, e, te, b = b_glass(t); ice = samp(scan('Ice001'), t.x * 1.4, t.y * 1.4)[..., None]
    return c * 0.5 + CYAN * 0.5, h, r, 0.0, CYAN * (0.45 + 0.6 * ice), 0.0, 0.0


def b_stone(t):
    d = samp(scan('Rock035', 'Displacement'), t.x * 0.9, t.y * 0.9); c = np.clip(samp(scan('Rock035'), t.x * 0.9, t.y * 0.9).mean(-1) * 3, 0, 1)
    return ramp(0.25 + 0.4 * d + 0.35 * c, (0.12, 0.15, 0.18), (0.36, 0.42, 0.47), (0.66, 0.72, 0.76)), 0.03 * d, 0.82 - 0.2 * c, 0.0, 0.0, 0.0, 0.0


def b_metal(t):
    n = fbm(t.x * 60, t.y * 60, 2); return ramp(0.3 + 0.6 * n, (0.2, 0.2, 0.22), (0.5, 0.52, 0.55), (0.85, 0.86, 0.88)), 0.003 * n, 0.5 + 0.2 * n, 0.85, 0.0, 0.0, 0.0


MATS = {'frost': m_frost, 'smoke': m_smoke, 'unlit': m_unlit, 'core': m_core, 'violet': m_violet, 'dead': m_dead, 'stone': m_stone,
        'paving': m_paving, 'pewter': m_pewter, 'pewter_dark': m_pewter_dark, 'team': m_team, 'pool': m_pool, 'curtain': m_curtain, 'light': m_light,
        'break_glass': b_glass, 'break_growth': b_growth, 'break_stone': b_stone, 'break_metal': b_metal}


def poly_dist(q, x, y):
    """Distance inside a convex polygon to its nearest edge."""
    d = np.full(x.shape, 9.0); m = len(q)
    c = q.mean(0)
    for i in range(m):
        a, b = q[i], q[(i + 1) % m]; e = b - a; L = np.hypot(*e)
        if L < 1e-5: continue
        n = np.array([-e[1], e[0]]) / L
        if (c - a) @ n < 0: n = -n
        d = np.minimum(d, (x - a[0]) * n[0] + (y - a[1]) * n[1])
    return d


def occlusion(b):
    """Occlusion per chart on a coarse grid, against the finished building (or, for a part it lacks, its first look)."""
    from cx import Item
    def scene(state):
        ns, _ = b.mesh(b.items(state), 0, 10 ** 9); P, N, T_, U, F = ns[0]
        return RayMeshIntersector(trimesh.Trimesh(P, F, process=False))
    own = {}
    for p in b.parts:
        st = p.looks[0] if hasattr(b, 'derived') else '4' if '4' in p.looks else ('d' if 'd' in p.looks else p.looks[-1])
        for c in p.charts.values(): own.setdefault(st, []).append(c)
    g = np.random.RandomState(1); K = 40
    for st, ch in own.items():
        S = scene(st); step = max(0.03, 0.03 * (len(ch) / 2500) ** 0.5); O, D, idx = [], [], []
        for c in ch:
            nx, ny = max(2, min(40, int(c.w / step))), max(2, min(60, int(c.h / step)))
            x, y = np.meshgrid((np.arange(nx) + 0.5) / nx * c.w, (np.arange(ny) + 0.5) / ny * c.h); P = c.P(x, y)
            if c.kind == 'poly':
                q = c.poly; ins = poly_dist(q, x, y); cx_, cy_ = q.mean(0)
                k = np.clip(-ins / np.maximum(np.hypot(x - cx_, y - cy_), 1e-6) * 1.3, 0, 0.9) * (ins < 0); P = c.P(x + (cx_ - x) * k, y + (cy_ - y) * k); N = np.broadcast_to(c.n, P.shape)
            else:
                e = 0.004; N = np.cross(c.P(np.clip(x + e, 0, c.w), y) - c.P(np.clip(x - e, 0, c.w), y), c.P(x, np.clip(y + e, 0, c.h)) - c.P(x, np.clip(y - e, 0, c.h)))
                N = N / np.maximum(np.linalg.norm(N, axis=-1, keepdims=True), 1e-12) * (-1 if c.part.flip else 1)
            c.aog = (ny, nx); n = nx * ny; idx.append((c, n)); O.append(P.reshape(-1, 3) + N.reshape(-1, 3) * 0.006); D.append(N.reshape(-1, 3))
        O, D = np.concatenate(O), np.concatenate(D); acc = np.zeros(len(O))
        for k in range(K):
            r = g.normal(size=O.shape); r /= np.linalg.norm(r, axis=1, keepdims=True); d = D * 1.001 + r; d /= np.linalg.norm(d, axis=1, keepdims=True)
            hit = S.intersects_any(O, d)
            gr = (d[:, 2] < -1e-3) & (O[:, 2] / np.maximum(-d[:, 2], 1e-3) < 1.5)
            acc += ~hit & ~gr
        acc /= K; i = 0
        for c, n in idx:
            a = acc[i:i + n].reshape(c.aog); i += n
            c.ao = np.clip(a * 1.25, 0, 1) ** 0.8


def zoomto(a, x, y, c):
    fy, fx = np.clip(y / c.h * a.shape[0] - 0.5, 0, a.shape[0] - 1.001), np.clip(x / c.w * a.shape[1] - 0.5, 0, a.shape[1] - 1.001)
    i, j = fy.astype(int), fx.astype(int); i1, j1 = np.minimum(i + 1, a.shape[0] - 1), np.minimum(j + 1, a.shape[1] - 1); u, v = fy - i, fx - j
    return (a[i, j] * (1 - v) + a[i, j1] * v) * (1 - u) + (a[i1, j] * (1 - v) + a[i1, j1] * v) * u


def paint(b, out):
    A = b.atlas; occlusion(b)
    alb = np.zeros((A, A, 3), np.uint8); alb[:] = (120, 140, 150); nor = np.zeros((A, A, 3), np.uint8); nor[:] = (128, 128, 255)
    orm = np.zeros((A, A, 3), np.uint8); orm[:] = (255, 128, 0); emi = np.zeros((A, A, 3), np.uint8); team = np.zeros((A, A), np.uint8); gla = np.zeros((A, A, 3), np.uint8)
    to8 = lambda a: (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)
    for c in b.charts:
        x0, y0, k = c.rect; pad = 2
        W, H = int(np.ceil(c.w * k)) + 2 * pad, int(np.ceil(c.h * k)) + 2 * pad; X0, Y0 = int(x0) - pad, int(y0) - pad
        x, y = np.meshgrid((np.arange(W) + 0.5 - pad) / k, c.h - (np.arange(H) + 0.5 - pad) / k)
        t = T(); t.x, t.y, t.ch, t.seed = x, y, c, c.seed
        P = c.P(np.clip(x, 0, c.w), np.clip(y, 0, c.h)) if c.kind != 'break' else np.zeros(x.shape + (3,)) + 1.0
        t.z = P[..., 2]; t.ao = np.ones(x.shape); t.up = np.full(x.shape, 0.6); t.d = np.full(x.shape, 9.0); t.wide = 1.0; t.vm, t.vw = c.h / 2, c.h
        if hasattr(c, 'ao'): t.ao = zoomto(c.ao, x, y, c)
        if c.kind == 'poly':
            p = c.part; t.d = np.maximum(poly_dist(c.poly, x, y), 0); L = max(p.z1 - p.foot, 1e-3); t.up = (P @ p.axis - p.foot) / L
        elif c.kind == 'grid':
            t.up = np.clip(P[..., 2] / 3, 0, 1)
            if c.sharp:
                e = c.vs; i = np.clip(np.searchsorted(e, y) - 1, 0, len(e) - 2); t.vm, t.vw = (e[i] + e[i + 1]) / 2, e[i + 1] - e[i]
                t.d = np.minimum(np.abs(y - e[i]), np.abs(e[i + 1] - y)); t.wide = t.vw > (np.diff(e).max() * 0.6)
        col, h, rough, metal, em, tm, bev = MATS[c.mat](t)
        h = np.broadcast_to(h, x.shape).astype(np.float64)
        if bev:      # worn, unevenly rounded edges with little chips
            r = bev * (0.55 + 0.9 * noise(x * 16, y * 16, c.seed)) + bev * 2.2 * sm(0.70, 0.86, noise(x * 9, y * 9, c.seed + 4))
            h = h - np.where(t.d < r, (r - t.d) ** 2 / (2 * r) * 1.3, 0)
        gy, gx = np.gradient(h) if min(h.shape) > 1 else (np.zeros_like(h),) * 2
        nx, ny = -gx * k, gy * k; s = 1 / np.sqrt(1 + nx * nx + ny * ny)
        ao = t.ao; sh = (0.55 + 0.45 * ao)[..., None]
        sl = (slice(Y0, Y0 + H), slice(X0, X0 + W))
        full = lambda v: np.broadcast_to(v, x.shape)
        e3 = lambda v: np.broadcast_to(v if np.ndim(v) else np.zeros(3), x.shape + (3,))
        alb[sl] = to8(col * sh); nor[sl] = to8(np.stack([nx * s, ny * s, s], -1) * 0.5 + 0.5)
        orm[sl] = to8(np.stack([ao, full(rough), full(metal)], -1)); emi[sl] = to8(e3(em)); team[sl] = to8(full(tm))
        if hasattr(t, 'glass'): gla[sl] = to8(t.glass)
    for n, a in (('albedo', alb), ('normal', nor), ('orm', orm), ('emissive', emi), ('team', team), ('glass', gla)):
        Image.fromarray(a).save(f'{out}/{n}.png', compress_level=6)
