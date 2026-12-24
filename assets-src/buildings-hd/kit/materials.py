"""Realistic building kit, part 2: materials.  Each is a function (patch, U, V, P, N) -> dict of
rgb (linear), h (height in metres, becomes the normal map), rough, metal, team, emis, cav (cavity 0..1).
Scans are CC0 from ambientCG (fetch_scans.py); shapes (tile rows, stones, boards) are original height fields."""
import os
import numpy as np
from PIL import Image
from scipy.spatial import cKDTree

TEX = os.environ.get('SCANS', '/tmp/scans')
_cache = {}


def lin(c):
    c = np.asarray(c, 'f4')
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def scan(name, kind):
    k = (name, kind)
    if k not in _cache:
        im = Image.open(f'{TEX}/{name}/{name}_1K-JPG_{kind}.jpg')
        a = np.asarray(im.convert('RGB' if kind == 'Color' else 'L'), 'f4') / 255
        _cache[k] = lin(a) if kind == 'Color' else a
    return _cache[k]


TEXEL = 0.001      # metres a texel, set by bake.py for each patch
_mips = {}


def _mip(a, k):
    if k == 0:
        return a
    q = (id(a), k)
    if q not in _mips:
        b = _mip(a, k - 1)
        H, W = b.shape[0] // 2 * 2, b.shape[1] // 2 * 2
        b = b[:H, :W]
        _mips[q] = (b[::2, ::2] + b[1::2, ::2] + b[::2, 1::2] + b[1::2, 1::2]) / 4
    return _mips[q]


def samp(a, x, y, size, turn=False):
    """Bilinear, tiling every `size` metres, from a copy shrunk to the texel size being painted (no speckle).
    turn: swap axes (grain along v)."""
    k = int(np.clip(np.floor(np.log2(max(TEXEL * a.shape[1] / size, 1))), 0, 6))
    a = _mip(a, k)
    if turn:
        x, y = y, x
    H, W = a.shape[:2]
    x = (x / size) % 1 * W
    y = (y / (size * H / W)) % 1 * H
    i, j = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = (x - i).astype('f4'), (y - j).astype('f4')
    if a.ndim == 3:
        fx, fy = fx[..., None], fy[..., None]
    i0, i1, j0, j1 = i % W, (i + 1) % W, j % H, (j + 1) % H
    return (a[j0, i0] * (1 - fx) + a[j0, i1] * fx) * (1 - fy) + (a[j1, i0] * (1 - fx) + a[j1, i1] * fx) * fy


def tint(name, x, y, size, target, turn=False, contrast=1.0, colour=0.35):
    """A scan's detail recoloured: keeps its light and dark (and a share of its hue shifts) round `target`."""
    a = samp(scan(name, 'Color'), x, y, size, turn)
    m = scan(name, 'Color').reshape(-1, 3).mean(0)
    r = a / m
    g = r.mean(-1, keepdims=True)
    r = np.clip(g + (r - g) * colour, 0.02, 6) ** contrast
    return lin(target) * r


_n = np.random.RandomState(5).rand(256, 256).astype('f4')


def noise(x, y, f, oct=4, seed=0):
    """Smooth value noise 0..1, f features a metre."""
    out, amp, tot = 0, 1.0, 0
    for o in range(oct):
        X, Y = x * f + seed * 7.13 + o * 31.7, y * f + seed * 3.71 + o * 17.3
        i, j = np.floor(X).astype(int), np.floor(Y).astype(int)
        a, b = X - i, Y - j
        a, b = a * a * (3 - 2 * a), b * b * (3 - 2 * b)
        n = (_n[j & 255, i & 255] * (1 - a) + _n[j & 255, (i + 1) & 255] * a) * (1 - b) + \
            (_n[(j + 1) & 255, i & 255] * (1 - a) + _n[(j + 1) & 255, (i + 1) & 255] * a) * b
        out, tot, amp, f = out + n * amp, tot + amp, amp / 2, f * 2
    return (out / tot).astype('f4')


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return (t * t * (3 - 2 * t)).astype('f4')


def mix(a, b, t):
    t = np.asarray(t, 'f4')
    if np.ndim(a) and np.shape(a)[-1:] == (3,) or np.ndim(b) and np.shape(b)[-1:] == (3,):
        t = t[..., None]
    return a * (1 - t) + b * t


def edge(p, U, V, r=0.012, ends=True):
    """Distance to the nearest rim, and a rounded-corner height for it."""
    d = np.minimum(U, p.W - U)
    if ends:
        d = np.minimum(d, np.minimum(V, p.H - V))
    d = np.maximum(d, 0)
    r = max(min(r, p.W * 0.35), 1e-5)
    q = np.clip(1 - d / r, 0, 1)
    return d, -(1 - np.sqrt(np.maximum(1 - q * q * 0.92, 0))) * r * 0.8


def ground_dirt(P, U, V, seed, top=0.45):
    return step(top, 0.0, P[..., 2] + (noise(P[..., 0] + P[..., 1], P[..., 2], 5, seed=seed % 97) - 0.5) * 0.35)


SOOT = np.array([0.006, 0.0055, 0.005], 'f4')


def soot(p, P, out):
    """Scorching round the fire seats listed in the patch's `burn` = [(x, y, z, radius)]."""
    b = 0
    for x, y, z, r in p.par.get('burn', ()):
        d = np.sqrt((P[..., 0] - x) ** 2 + (P[..., 1] - y) ** 2 + (np.maximum(P[..., 2] - z, 0) * 0.55 + np.maximum(z - P[..., 2], 0) * 1.6) ** 2)
        d = d + (noise(P[..., 0] * 1.0 + P[..., 1], P[..., 2] + P[..., 1] * 0.5, 6, 5, seed=3) - 0.5) * r * 1.1
        b = np.maximum(b, step(r, r * 0.35, d))
    if np.ndim(b):
        keep = 0.9 * b
        out['rgb'] = mix(out['rgb'], SOOT * (0.6 + 1.6 * noise(P[..., 0] + P[..., 1], P[..., 2], 40)[..., None]), keep)
        out['rough'] = mix(out['rough'], 0.95, keep)
        out['metal'] = out.get('metal', 0) * (1 - keep)
        out['team'] = out.get('team', 0) * (1 - keep)
    return out


# ------------------------------------------------------------------ wood
def wood(p, U, V, P, N, colour=(0.285, 0.215, 0.16), wear=(0.50, 0.40, 0.31), rough=0.72, contrast=1.15, worn=0.8,
         cracks=1.0, bevel=0.012, ends=True):
    s = p.seed % 1000
    x, y = U + s * 0.137, V + s * 0.311
    c = tint('Wood060', x, y, 0.62, colour, turn=True, contrast=contrast)
    h = (samp(scan('Wood060', 'Displacement'), x, y, 0.62, True) - 0.5) * 0.006
    big = noise(x * 1, y * 0.25, 9, 3, s)
    c = c * (0.72 + 0.56 * big)[..., None]
    # long drying cracks along the grain
    k = noise(x, y * 0.06, 34, 2, s + 3)
    crack = step(0.035, 0.0, np.abs(k - 0.5)) * step(0.45, 0.62, noise(x, y * 0.4, 5, 2, s + 9)) * cracks
    h = h - crack * 0.004
    d, eh = edge(p, U, V, bevel, ends)
    w = step(0.022, 0.002, d + (noise(x, y, 40, 3, s) - 0.45) * 0.03) * worn
    c = mix(c, tint('Wood060', x, y, 0.62, wear, turn=True, contrast=1.3), w)
    c = mix(c, c * 0.25, crack)
    dirt = ground_dirt(P, U, V, s, 0.75) * 0.5
    c = mix(c, lin((0.30, 0.25, 0.19)) * 0.7, dirt * noise(x, y, 14, 3, s))
    return soot(p, P, dict(rgb=c, h=h + eh, rough=np.clip(rough + 0.25 * (samp(scan('Wood060', 'Roughness'), x, y, 0.62, True) - 0.5) + 0.1 * w, 0.3, 1), cav=1 - 0.6 * crack))


def raw_wood(p, U, V, P, N):
    return wood(p, U, V, P, N, colour=(0.60, 0.46, 0.30), wear=(0.72, 0.60, 0.43), rough=0.8, contrast=0.9, worn=0.35)


def lacquer(p, U, V, P, N):
    s = p.seed % 1000
    base = wood(p, U, V, P, N, worn=0)
    n = noise(U + s, V * 0.5, 7, 4, s)
    red = lin((0.50, 0.085, 0.05)) * (0.6 + 0.8 * n)[..., None]
    d, eh = edge(p, U, V, 0.012)
    chip = step(0.62, 0.70, noise(U + s, V * 0.35, 16, 4, s + 2) + step(0.03, 0.0, d) * 0.16 + ground_dirt(P, U, V, s, 0.8) * 0.1)
    c = mix(red, base['rgb'] * 1.3, chip)
    return soot(p, P, dict(rgb=c, h=mix(0.0012 * n, base['h'], chip) + eh, rough=mix(0.38 + 0.2 * n, 0.8, chip)))


def charred(p, U, V, P, N):
    s = p.seed % 1000
    x, y = U + s * .1, V + s * .37
    a, b = noise(x, y * 0.5, 26, 3, s), noise(x, y, 60, 2, s + 5)
    g = step(0.10, 0.0, np.abs(a - 0.5)) # alligator cracking
    c = mix(np.ones(U.shape + (3,), 'f4') * lin((0.13, 0.12, 0.115)), lin((0.34, 0.33, 0.31)) * np.ones(U.shape + (3,), 'f4'), step(0.6, 0.85, b) * 0.6)
    c = c * (1 - 0.7 * g)[..., None]
    return dict(rgb=c, h=-0.006 * g + 0.003 * b, rough=0.85 - 0.2 * step(.5, .8, a), cav=1 - 0.5 * g)


def splinter(p, U, V, P, N):
    """Freshly torn wood."""
    r = wood(p, U, V, P, N, colour=(0.66, 0.50, 0.32), wear=(0.8, 0.66, 0.46), contrast=1.6, bevel=0.002, worn=0.2)
    return r


def boards(p, U, V, P, N, w=0.19, colour=(0.33, 0.26, 0.195), along='v', gap=0.005, lap=0.0, wear=(0.46, 0.38, 0.29)):
    """Boards w wide side by side, running along v (or u)."""
    s = p.seed % 1000
    a, l = (U, V) if along == 'v' else (V, U)
    i = np.floor(a / w)
    f = a / w - i
    rnd = lambda k: _n[(i.astype(int) * 13 + k + s) & 255, (i.astype(int) * 7 + k * 5) & 255]
    x, y = a + rnd(1) * 5, l + rnd(2) * 9
    c = tint('Wood060', y, x, 0.62, colour, contrast=1.2) * (0.6 + 0.8 * rnd(3))[..., None]
    d = np.minimum(f, 1 - f) * w
    g = step(gap, gap * 0.3, d)
    e = step(gap * 4, gap, d + (noise(x, y * .5, 30, 3, s) - .5) * 0.02)
    c = mix(c, tint('Wood060', y, x, 0.62, wear), e * 0.55)
    c = mix(c, c * 0.12, g)
    # nail heads
    m = (np.abs(((l + rnd(5) * 0.1) % 0.62) - 0.31))
    nail = step(0.007, 0.004, np.hypot(m, (f - 0.5) * w))
    c = mix(c, lin((0.16, 0.13, 0.12)) * np.ones(3, 'f4'), nail)
    c = mix(c, lin((0.33, 0.28, 0.21)) * (0.5 + noise(U, V, 20)[..., None]), ground_dirt(P, U, V, s, 0.75) * 0.45)
    h = (samp(scan('Wood060', 'Displacement'), y, x, 0.62) - 0.5) * 0.005 - g * 0.012 + rnd(6) * 0.004 + lap * f
    return soot(p, P, dict(rgb=c, h=h, rough=0.75 + 0.1 * rnd(7), cav=1 - 0.8 * g))


def plank_new(p, U, V, P, N):
    return boards(p, U, V, P, N, w=0.17, colour=(0.62, 0.48, 0.32), wear=(0.74, 0.62, 0.45), along=p.par.get('along', 'v'))


def plank_old(p, U, V, P, N):
    return boards(p, U, V, P, N, w=p.par.get('w', 0.19), along=p.par.get('along', 'v'))


# ------------------------------------------------------------------ walls
def plaster(p, U, V, P, N, colour=(0.90, 0.875, 0.81)):
    s = p.seed % 1000
    x, y = P[..., 0] + P[..., 1] + s * 0.21, P[..., 2] + s * 0.13
    c = tint('Plaster007', x, y, 1.15, colour, contrast=0.8, colour=0.9)
    h = (samp(scan('Plaster007', 'Displacement'), x, y, 1.15) - 0.5) * 0.012
    # rain streaks from the top, splash dirt at the foot, dirt where it meets timber
    st = noise(x, y * 0.05, 16, 3, s) * step(0.0, 1.0, noise(x, y * 0.3, 3, 2, s + 4) * 1.4)
    c = c * (1 - 0.38 * step(0.38, 0.72, st))[..., None]
    d, _ = edge(p, U, V)
    grime = step(0.13, 0.0, d + (noise(x, y, 11, 4, s) - 0.5) * 0.14)
    c = mix(c, c * lin((0.66, 0.58, 0.47)), grime * 0.85)
    c = mix(c, lin((0.42, 0.35, 0.27)) * (0.7 + 0.6 * noise(x, y, 18)[..., None]), ground_dirt(P, U, V, s, 0.95) * 0.6)
    k = step(0.012, 0.0, np.abs(noise(x, y, 3.2, 5, s + 8) - 0.5)) * step(0.5, 0.65, noise(x, y, 2, 2, s))
    c = mix(c, c * 0.35, k)
    return soot(p, P, dict(rgb=c, h=h - k * 0.003, rough=0.88, cav=1 - .4 * k))


def lath(p, U, V, P, N):
    """The wall's core: split bamboo tied in a grid, half covered in brown mud daub."""
    s = p.seed % 1000
    rows = lambda a, w: np.sqrt(np.maximum(1 - ((a / w) % 1 * 2 - 1) ** 2 * 1.35, 0))
    v1, h1 = rows(U + 0.004 * noise(U, V, 5), 0.052), rows(V + .006 * noise(U, V, 4, seed=2), 0.045)
    over = ((np.floor(U / 0.052) + np.floor(V / 0.045)) % 2) * 0.5
    hh = np.maximum(v1 * (0.6 + over), h1 * (1.1 - over))
    c = lin((0.56, 0.44, 0.27)) * (0.35 + 0.8 * hh)[..., None] * (0.6 + 0.8 * noise(U, V * 3, 12, 3, s))[..., None]
    c = mix(lin((0.07, 0.055, 0.04)) * np.ones(3, 'f4'), c, step(0.15, 0.5, hh))
    mud = step(0.47, 0.53, noise(U, V, 5, 5, s + 1))
    mc = tint('Ground054', U, V, 0.5, (0.40, 0.30, 0.20), contrast=1.6) * (0.6 + 0.8 * noise(U, V, 25, 3, s))[..., None]
    return soot(p, P, dict(rgb=mix(c, mc, mud), h=mix(hh * 0.012, 0.014 + 0.012 * noise(U, V, 22, 4, s), mud), rough=0.92, cav=mix(0.4 + 0.6 * hh, 1.0, mud)))


def shoji(p, U, V, P, N):
    """Paper window with its lattice; lit from inside."""
    nx, ny = p.par.get('nx', 4), p.par.get('ny', 4)
    a, b = np.abs((U / p.W * nx) % 1 - 0.5) * p.W / nx, np.abs((V / p.H * ny) % 1 - 0.5) * p.H / ny
    lat = step(0.011, 0.008, np.minimum(p.W / nx / 2 - a, p.H / ny / 2 - b))
    d, _ = edge(p, U, V)
    lat = np.maximum(lat, step(0.03, 0.027, d))
    pap = lin((0.86, 0.76, 0.56)) * (0.75 + 0.4 * noise(U, V, 12, 4, p.seed % 99))[..., None]
    wd = tint('Wood060', V, U, 0.6, (0.20, 0.14, 0.10))
    glow = p.par.get('glow', 1.0) * (0.55 + 0.45 * np.exp(-((U / p.W - 0.5) ** 2 + (V / p.H - 0.4) ** 2) * 5)) * (1 - lat)
    out = soot(p, P, dict(rgb=mix(pap, wd, lat), h=lat * 0.012, rough=mix(0.7, 0.75, lat), cav=1 - 0.0 * lat))
    out['emis'] = lin((1.0, 0.62, 0.27)) * (glow * 0.55)[..., None]
    return out


def dark(p, U, V, P, N):
    return dict(rgb=np.ones(U.shape + (3,), 'f4') * 0.006, h=np.zeros_like(U), rough=0.95)


# ------------------------------------------------------------------ stone
def _stones(W, H, sx, sy, seed, jit=0.34):
    r = np.random.RandomState(seed % 2**31)
    pts = []
    ny = max(1, int(round(H / sy)))
    for j in range(-2, ny + 2):
        y = (j + 0.5) * H / ny
        x = -2 * sx + r.rand() * sx
        while x < W + 2 * sx:
            pts.append((x, y + (r.rand() - 0.5) * jit * sy * 1.2))
            x += sx * (0.62 + r.rand() * 0.85)
    return np.array(pts)


def stone_field(p, U, V):
    """Distance from the joints and the id of each fitted stone; also used to displace the closest level."""
    sx, sy = p.par.get('sx', 0.36), p.par.get('sy', 0.21)
    key = ('st', p.key)
    if key not in _cache:
        q = _stones(p.W, p.H, sx, sy, p.seed)
        _cache[key] = cKDTree(q * [1, sx / sy])
    t = _cache[key]
    s = p.seed % 100
    wu = U + (noise(U, V, 9, 3, s) - 0.5) * 0.07
    wv = V + (noise(U, V, 9, 3, s + 5) - 0.5) * 0.05
    d, i = t.query(np.stack([wu, wv * sx / sy], -1).reshape(-1, 2), k=2)
    a, b = t.data[i[:, 0]], t.data[i[:, 1]]
    g = ((d[:, 1] ** 2 - d[:, 0] ** 2) / (2 * np.maximum(np.linalg.norm(a - b, axis=1), 1e-6))).reshape(U.shape)
    i = i[:, 0].reshape(U.shape)
    r1 = _n[(i * 13) & 255, (i * 29 + 7) & 255]
    r2 = _n[(i * 41 + 3) & 255, (i * 5 + 11) & 255]
    h = 0.055 * (1 - np.exp(-np.maximum(g, 0) / 0.022)) + (r1 - 0.5) * 0.03
    return h, g, i, r1, r2


def rock(x, y, colour, size=0.9, contrast=0.55):
    a = tint('Rock035', x, y, size, colour, contrast=contrast, colour=0.12)
    return a, (samp(scan('Rock035', 'Displacement'), x, y, size) - 0.5)


def stone_wall(p, U, V, P, N):
    h, g, i, r1, r2 = stone_field(p, U, V)
    c, d = rock(U + r1 * 7, V + r2 * 5, (0.47, 0.455, 0.425))
    c = c * (0.55 + 0.75 * r2)[..., None]
    c = mix(c, c * lin((1.0, 0.90, 0.76)) * 1.15, step(0.5, 0.9, r1))
    lichen = step(0.60, 0.70, noise(U, V, 14, 4, 3) * 0.7 + r1 * 0.3)
    c = mix(c, lin((0.58, 0.58, 0.50)) * np.ones(3, 'f4'), lichen * 0.45)
    j = step(0.016, 0.002, g)
    c = mix(c, lin((0.13, 0.115, 0.095)) * np.ones(3, 'f4'), j * 0.9)
    m = step(0.52, 0.70, noise(U, V, 5, 4, 8) + 0.16 * j + 0.20 * step(0.35, 0.0, P[..., 2]))
    c = mix(c, tint('Moss002', U, V, 0.35, (0.27, 0.29, 0.13), contrast=1.2), m * 0.65)
    c = mix(c, lin((0.30, 0.25, 0.19)) * (0.6 + 0.8 * noise(U, V, 20)[..., None]), ground_dirt(P, U, V, 5, 0.16) * 0.7)
    return soot(p, P, dict(rgb=c, h=h + d * 0.016 + m * 0.006 * noise(U, V, 60), rough=0.86 + 0.1 * m, cav=1 - 0.75 * j))


def stone_block(p, U, V, P, N, colour=(0.50, 0.485, 0.455)):
    s = p.seed % 1000
    r = (p.par.get('tone', s % 17 / 17.0))
    c, d = rock(U + s * .37, V + s * .71, colour)
    c = c * (0.72 + 0.5 * r)
    e, eh = edge(p, U, V, 0.02)
    chip = step(0.02, 0.0, e + (noise(U + s, V, 25, 3) - 0.5) * 0.05)
    c = mix(c, c * 1.35, chip * 0.7)
    n = noise(U + s, V, 6, 4)
    c = mix(c, tint('Moss002', U, V, 0.35, (0.27, 0.29, 0.13)), step(0.60, 0.74, n) * 0.5)
    c = mix(c, lin((0.32, 0.27, 0.21)) * np.ones(3, 'f4'), ground_dirt(P, U, V, s, 0.2) * 0.55)
    # feet have polished the middle of treads
    if p.par.get('tread'):
        q = step(0.9, 0.2, np.abs(U / p.W - 0.5) * 2)
        c = mix(c, c * 1.35 + 0.02, q * 0.6 * (1 - step(0.6, 0.74, n)))
    return soot(p, P, dict(rgb=c, h=d * 0.014 + eh * 1.3 - chip * 0.006, rough=0.84))


def paving(p, U, V, P, N):
    h, g, i, r1, r2 = stone_field(p, U, V)
    r = stone_block(p, U, V, P, N)
    j = step(0.014, 0.003, g)
    r['rgb'] = mix(r['rgb'] * (0.75 + 0.5 * r2)[..., None], lin((0.20, 0.17, 0.13)) * np.ones(3, 'f4'), j)
    r['h'] = r['h'] * .6 + h * 0.3
    r['cav'] = 1 - .5 * j
    return r


def earth(p, U, V, P, N):
    s = p.seed % 100
    c = tint('Ground054', U + s, V, 0.8, (0.40, 0.32, 0.23), contrast=1.5) * (0.6 + 0.8 * noise(U, V, 7, 5, s))[..., None]
    peb = step(0.72, 0.8, noise(U, V, 32, 2, s))
    c = mix(c, lin((0.45, 0.42, 0.37)) * np.ones(3, 'f4'), peb * 0.6)
    return dict(rgb=c, h=0.03 * noise(U, V, 7, 5, s) + 0.008 * peb, rough=0.95)


# ------------------------------------------------------------------ roof tiles
def tile_profile(u, pitch=0.15):
    """Height of a round-tile roof across its rows: half-round cover tiles over shallow pans."""
    f = np.abs((u / pitch) % 1 - 0.5) * pitch     # 0 at the middle of a cover tile
    r = pitch * 0.27
    return np.where(f < r, np.sqrt(np.maximum(r * r - f * f, 0)) * 1.05, 0.10 * (f - r))


def tiles(p, U, V, P, N, metal=0.0):
    pitch, course = p.par.get('pitch', 0.15), p.par.get('course', 0.2)
    s = p.seed % 100
    off = p.par.get('off', 0.0)
    i = np.floor((U + off) / pitch)
    fr = (U + off) / pitch - i
    cover = np.abs(fr - 0.5) < 0.27
    jj = V / course + np.where(cover, 0.0, 0.5)
    j = np.floor(jj)
    f = jj - j                                     # 0 at a tile's lower lip
    ii = (i * 2 + cover).astype(int)
    rn = lambda k: _n[(ii * 17 + j.astype(int) * 7 + k * 11 + s) & 255, (j.astype(int) * 23 + ii * 3 + k * 5) & 255]
    h = tile_profile(U + off, pitch) + (1 - f) * 0.013 + (rn(1) - .5) * 0.006
    lip = step(0.05, 0.0, f) + step(0.93, 1.0, f)
    seam = step(0.10, 0.0, np.abs(np.abs(fr - 0.5) - 0.27) / 0.27)
    x, y = U + rn(2) * 3, V + rn(3) * 3
    c = tint('Plaster007', x, y, 0.8, (0.265, 0.285, 0.315), contrast=1.5, colour=0.4)
    c = c * (0.55 + 0.85 * rn(4))[..., None]
    c = mix(c, c * lin((1.0, 0.86, 0.74)) * 1.25, step(0.72, 0.95, rn(5)) * 0.7)
    c = mix(c, c * 0.18, np.clip(step(0.88, 0.99, f) + seam * 0.75, 0, 1))
    c = mix(c, c * 1.8 + 0.01, step(0.10, 0.02, f) * step(0.3, 0.7, noise(x, y, 30)) * 0.8)   # worn lips
    # moss creeping up from the eaves and along the pans, pale lichen spots, rain streaks
    m = noise(U, V, 3.2, 5, s) + 0.13 * seam + 0.12 * step(0.7, 0.0, V) - 0.06
    m = step(0.60, 0.72, m)
    c = mix(c, tint('Moss002', U, V, 0.3, (0.25, 0.27, 0.13), contrast=1.4), m * 0.72)
    l = step(0.70, 0.76, noise(U, V, 21, 3, s + 2))
    c = mix(c, lin((0.52, 0.53, 0.48)) * np.ones(3, 'f4'), l * 0.45)
    c = c * (0.78 + 0.44 * noise(U, V * 0.15, 5, 3, s + 7))[..., None]
    h = h + (samp(scan('Plaster007', 'Displacement'), x, y, 0.8) - 0.5) * 0.004 + m * 0.005 * noise(U, V, 50)
    return soot(p, P, dict(rgb=c, h=h, rough=0.52 + 0.3 * m + 0.15 * rn(6), cav=1 - 0.55 * np.clip(seam + step(0.9, 1, f), 0, 1)))


def ridge(p, U, V, P, N):
    """Stacked ridge courses topped with round tiles; v runs along the ridge."""
    s = p.seed % 100
    f = (V / 0.2) % 1
    j = np.floor(V / 0.2).astype(int)
    r = _n[(j * 17 + s) & 255, (j * 5) & 255]
    c = tint('Plaster007', U + r * 3, V, 0.8, (0.25, 0.27, 0.30), contrast=1.5, colour=0.4) * (0.65 + 0.6 * r)[..., None]
    lay = (U / 0.045) % 1
    side = np.abs(U / p.W - 0.5) > p.par.get('cap', 0.22)
    g = np.maximum(step(0.08, 0.0, f), np.where(side, step(0.16, 0.0, np.minimum(lay, 1 - lay)), 0))
    c = mix(c, c * 0.2, g)
    n = step(0.6, 0.72, noise(U, V, 9, 4, s))
    c = mix(c, tint('Moss002', U, V, 0.3, (0.27, 0.28, 0.15)), n * 0.5)
    return soot(p, P, dict(rgb=c, h=-g * 0.012 + 0.012 * f, rough=0.6 + 0.2 * n, cav=1 - .6 * g))


def tile_end(p, U, V, P, N):
    """Round eave-end tile with a raised rim and a comma-flame crest."""
    x, y = U / p.W * 2 - 1, V / p.H * 2 - 1
    r, a = np.hypot(x, y), np.arctan2(y, x)
    rim = step(0.70, 0.78, r) * step(1.02, 0.95, r)
    sw = step(0.15, 0.35, np.cos(3 * a + r * 4.0) - r * 0.5 + .2) * step(0.62, 0.55, r)
    c = tint('Plaster007', U + p.seed % 31, V, 0.3, (0.30, 0.32, 0.345), contrast=1.3) * (0.6 + 0.6 * np.maximum(rim, sw))[..., None]
    return soot(p, P, dict(rgb=c, h=0.010 * np.maximum(rim, sw), rough=0.6))


def tile_block(p, U, V, P, N):
    """Moulded ridge-end tile: a plain grey block with a raised comma-flame boss."""
    r = max(p.W, p.H) * 0.30 if min(p.W, p.H) > 0.15 else 0.001
    x, y = (U - p.W / 2) / r, (V - p.H * 0.5) / r
    q = np.hypot(x, y)
    m = np.maximum(step(1.05, 0.95, q) * step(0.78, 0.86, q), step(0.6, 0.5, q) * step(0.1, 0.4, np.cos(3 * np.arctan2(y, x) + q * 4)))
    d, eh = edge(p, U, V, 0.02)
    c = tint('Plaster007', U + p.seed % 31, V, 0.6, (0.28, 0.30, 0.33), contrast=1.4) * (0.7 + 0.5 * np.maximum(m, step(0.03, 0.0, d)))[..., None]
    return soot(p, P, dict(rgb=c, h=0.012 * m + eh, rough=0.62))


# ------------------------------------------------------------------ metal, cloth, odds and ends
def bronze(p, U, V, P, N, colour=(0.66, 0.46, 0.20)):
    s = p.seed % 100
    n = noise(U + s, V, 14, 5, s)
    c = tint('Metal017', U + s, V, 0.5, colour, contrast=0.7, colour=0.2)
    pat = step(0.56, 0.72, n)
    c = mix(c, lin((0.26, 0.36, 0.30)) * (0.6 + 0.8 * noise(U, V, 40)[..., None]), pat * 0.7)
    d, eh = edge(p, U, V, 0.008)
    if p.par.get('scales'):      # overlapping fish scales
        a, b = U / 0.026, V / 0.022
        j = np.floor(b); f = b - j
        g = np.hypot(((a + 0.5 * (j % 2)) % 1 - 0.5) * 1.1, f * 0.8)
        eh = eh + 0.005 * np.clip(1 - g, 0, 1) - 0.002 * step(0.55, 0.62, g)
        c = c * (0.55 + 0.6 * step(0.65, 0.35, g))[..., None]
    return soot(p, P, dict(rgb=c, h=0.003 * n + eh, rough=0.36 + 0.4 * pat, metal=1 - 0.8 * pat))


def iron(p, U, V, P, N):
    n = noise(U + p.seed % 31, V, 18, 5)
    c = mix(lin((0.24, 0.235, 0.23)) * np.ones(U.shape + (3,), 'f4'), lin((0.33, 0.19, 0.11)) * np.ones(3, 'f4'), step(0.5, 0.75, n))
    return dict(rgb=c, h=0.002 * n, rough=0.45 + 0.4 * n, metal=1 - 0.8 * step(0.5, 0.75, n))


def steel(p, U, V, P, N):
    n = noise(U + p.seed % 31, V, 30, 4)
    return dict(rgb=lin((0.62, 0.63, 0.65)) * (0.75 + 0.35 * n)[..., None], h=n * 0.0005, rough=0.28 + 0.25 * n, metal=np.ones_like(U))


def crest(x, y):
    """The Ember mark used on cloth: three flame-leaves in a ring. x, y in -1..1."""
    r, a = np.hypot(x, y), np.arctan2(x, y)
    ring = step(1.0, 0.96, r) * step(0.82, 0.86, r)
    k = np.abs(((a / (2 * np.pi) * 3) % 1) - 0.5) * 2          # 1 on a petal axis
    lim = 0.70 * np.clip(k, 0, 1) ** 0.75
    leaf = step(0.02, -0.02, r - lim) * step(0.12, 0.17, r)
    vein = step(0.985, 0.995, k) * step(0.5, 0.45, r)
    return np.clip(ring + leaf - vein, 0, 1)


def cloth(p, U, V, P, N, mark=None):
    """Team cloth: neutral light albedo under a team mask, with the crest left pale."""
    s = p.seed % 100
    w = samp(scan('Fabric030', 'Color'), U + s, V, 0.28).mean(-1)
    w = w / scan('Fabric030', 'Color').mean()
    big = noise(U + s, V * 0.4, 6, 4, s)
    v = 0.62 * (0.8 + 0.2 * w) * (0.72 + 0.5 * big)
    fold = p.par.get('foldshade')
    c = np.ones(U.shape + (3,), 'f4') * v[..., None]
    m = np.zeros_like(U)
    for (cx, cy, r) in p.par.get('crests', ()):
        m = np.maximum(m, (mark or crest)((U - cx) / r, (V - cy) / r))
    d, _ = edge(p, U, V)
    hem = step(0.028, 0.024, d)
    c = c * (1 - 0.25 * step(0.004, 0.0, np.abs(d - 0.026)))[..., None] * (1 - 0.06 * hem)[..., None]
    dirt = step(0.45, 0.0, V / p.H + (noise(U, V, 8, 4, s) - 0.5) * 0.5) * 0.4
    c = mix(c, lin((0.80, 0.76, 0.66)) * v[..., None] * 1.45, m)
    c = mix(c, c * lin((0.62, 0.52, 0.42)), dirt)
    team = (1 - m) * (1 - dirt * 0.45)
    return soot(p, P, dict(rgb=c, h=0.0012 * w + 0.002 * hem, rough=0.9, team=team))


def straw(p, U, V, P, N):
    s = p.seed % 100
    a = noise(U, V * 0.08, 90, 2, s)
    b = noise(U + 3, V * 0.12, 50, 2, s + 1)
    c = lin((0.68, 0.56, 0.32)) * (0.25 + 1.2 * a * b * 2)[..., None]
    band = step(0.02, 0.012, np.abs((V % 0.24) - 0.12))
    c = mix(c, lin((0.38, 0.27, 0.16)) * (0.6 + a[..., None]), band)
    return dict(rgb=c, h=0.012 * a + 0.01 * band, rough=0.95, cav=0.5 + 0.5 * a)


def rope(p, U, V, P, N):
    t = ((U * 1.4 + V) / 0.03) % 1
    k = np.sin(t * np.pi)
    c = lin((0.62, 0.51, 0.34)) * (0.3 + 0.8 * k)[..., None]
    return dict(rgb=c, h=0.005 * k, rough=0.95)


def bark(p, U, V, P, N):
    s = p.seed % 100
    c = tint('Wood060', U + s, V, 0.7, (0.55, 0.43, 0.30), turn=True, contrast=1.3) * (0.7 + 0.6 * noise(U, V * .3, 8, 4, s))[..., None]
    knot = step(0.80, 0.86, noise(U, V, 7, 2, s))
    return dict(rgb=mix(c, c * .35, knot), h=0.006 * noise(U, V * .2, 20, 3, s), rough=0.85)


def paper_lantern(p, U, V, P, N, mark=None, paper=(0.88, 0.70, 0.46), ink=(0.30, 0.06, 0.04), glow=(1.0, 0.55, 0.2)):
    rib = np.abs(((V / 0.028) % 1) - 0.5) * 2
    c = lin(paper) * (0.6 + 0.4 * rib)[..., None]
    m = (mark or crest)((U - p.W * 0.25) / 0.06, (V - p.H / 2) / 0.06)
    c = mix(c, lin(ink) * np.ones(3, 'f4'), m)
    return dict(rgb=c, h=0.004 * rib, rough=0.7, emis=lin(glow) * ((0.6 + 0.4 * rib) * (1 - 0.7 * m) * 0.9)[..., None])


# ------------------------------------------------------------------ works in water and earth (bridges, dams, ramps)
def wet(r, P, U, V, top=0.10):
    """Below the water line: dark, shiny and green."""
    z = P[..., 2] + (noise(P[..., 0] + P[..., 1], P[..., 2] * 2, 7, 4, 5) - 0.5) * 0.22
    a = step(top, top - 0.16, z)
    g = a * step(0.35, 0.65, noise(U, V, 9, 4, 6)) * step(-0.9, -0.05, z)
    c = r['rgb'] * mix(1.0, 0.55, a)[..., None]
    c = mix(c, lin((0.20, 0.24, 0.10)) * (0.5 + noise(U, V, 40)[..., None]), g * 0.6)
    line = step(0.05, 0.0, np.abs(z - top)) * 0.35          # the pale scum left at the last high water
    c = mix(c, lin((0.52, 0.50, 0.42)) * np.ones(3, 'f4'), line)
    return {**r, 'rgb': c, 'rough': mix(r['rough'], 0.38, a)}


def wet_stone(p, U, V, P, N):
    return wet(stone_wall(p, U, V, P, N), P, U, V)


def wet_block(p, U, V, P, N):
    return wet(stone_block(p, U, V, P, N), P, U, V)


def wet_wood(p, U, V, P, N):
    return wet(wood(p, U, V, P, N), P, U, V, -0.12)


def wet_pole(p, U, V, P, N):
    return wet(wood(p, U, V, P, N, colour=(0.36, 0.28, 0.20), wear=(0.5, 0.4, 0.3), bevel=0.0, worn=0.0, ends=False), P, U, V, -0.12)


def trodden(p, U, V, P, N, colour=(0.44, 0.37, 0.29)):
    """A walkway plank: grey, polished by feet along the middle, mud in the grain, nailed at both ends."""
    r = wood(p, U, V, P, N, colour=colour, wear=(0.62, 0.54, 0.44), rough=0.78, contrast=1.3, bevel=0.004)
    c = r['rgb'] * (0.8 + 0.4 * (p.seed % 13) / 13)
    x = (V / p.H - 0.5) * 2
    mud = step(0.50, 0.68, noise(P[..., 0] + 3, P[..., 1] + 7, 4.5, 5, 2)) * step(1.0, 0.5, np.abs(x))
    c = mix(c, tint('Ground054', P[..., 0], P[..., 1], 0.6, (0.33, 0.27, 0.20)), mud * 0.75)
    nail = 0
    if p.H > 0.45:
        a = (U % (p.W / 4)) - p.W / 8
        for q in (0.075, p.H - 0.075):
            nail = np.maximum(nail, step(0.011, 0.007, np.hypot(a, V - q)))
        c = mix(c, lin((0.13, 0.11, 0.10)) * np.ones(3, 'f4'), nail)
    return {**r, 'rgb': c, 'h': r['h'] + 0.002 * mud}


def packed_earth(p, U, V, P, N):
    """Tamped earth with trampled straw and stones in it."""
    s = p.seed % 100
    x, y = P[..., 0] + s, P[..., 1] + P[..., 2]
    big = noise(x, y, 2.2, 5, s)
    c = tint('Ground054', x, y, 0.8, (0.42, 0.33, 0.23), contrast=1.6) * (0.55 + 0.9 * big)[..., None]
    st = step(0.055, 0.0, np.abs(noise(x + y * 0.4, y * 0.12 - x * 0.05, 46, 2, s + 4) - 0.5)) * step(0.5, 0.6, noise(x, y, 6, 3, s + 1))
    c = mix(c, lin((0.62, 0.52, 0.31)) * np.ones(3, 'f4'), st * 0.7)
    peb = step(0.76, 0.86, noise(x, y, 58, 1, s + 2)) * step(0.45, 0.6, noise(x, y, 5, 3, s + 6))
    c = mix(c, lin((0.46, 0.43, 0.38)) * np.ones(3, 'f4'), peb * 0.5)
    foot = step(0.52, 0.80, noise(x, y, 8, 2, s + 8))
    return soot(p, P, dict(rgb=c * (1 - 0.25 * foot)[..., None], h=0.022 * big + 0.005 * peb + 0.003 * st - 0.012 * foot, rough=0.95 - 0.25 * step(0.6, 0.8, big) * foot))


def burnt_earth(p, U, V, P, N):
    r = packed_earth(p, U, V, P, N)
    x, y = P[..., 0], P[..., 1]
    a = step(0.62, 0.40, noise(x, y, 3.0, 5, 31))
    c = mix(r['rgb'] * 0.45, SOOT * 2.2 * np.ones(3, 'f4'), a)
    return {**r, 'rgb': mix(c, lin((0.42, 0.41, 0.39)) * np.ones(3, 'f4'), step(0.66, 0.8, noise(x, y, 12, 4, 9)) * 0.5)}


def fascine(p, U, V, P, N):
    """A bundle of brushwood: thin branches lying along v, tied every half metre."""
    s = p.seed % 100
    w = U + 0.010 * (noise(U, V * 0.4, 8, 2, s) - 0.5) + 0.02 * np.sin(V * 3 + s)
    i = np.floor(w / 0.021)
    f = w / 0.021 - i
    k = _n[(i.astype(int) * 37 + s) & 255, (i.astype(int) * 11 + 5) & 255]
    r = np.sqrt(np.maximum(1 - (2 * f - 1) ** 2, 0))
    c = tint('Wood060', U * 2 + k * 3, V, 0.6, (0.42, 0.31, 0.20), turn=True, contrast=1.2) * ((0.45 + 0.9 * k) * (0.25 + 0.85 * r))[..., None]
    b = step(0.030, 0.022, np.abs((V + 0.25) % 0.5 - 0.25))
    c = mix(c, rope(p, U, V, P, N)['rgb'], b)
    return dict(rgb=c, h=0.010 * r + 0.008 * k + 0.012 * b, rough=0.92, cav=mix(0.35 + 0.65 * r, 1.0, b))


def stick_ends(p, U, V, P, N):
    """The cut end of a bundle: packed stick ends (a fine close pack reads as straw)."""
    d = p.par.get('stick', 0.024)
    j = np.floor(V / (d * 0.87)); x = U / d + 0.5 * (j % 2); i = np.floor(x)
    k = _n[(i.astype(int) * 37 + p.seed) & 255, (j.astype(int) * 91 + 7) & 255]
    q = np.hypot(x - i - 0.5, (V / (d * 0.87) - j - 0.5)) * 2 + 0.25 * (k - 0.5)
    m = step(1.0, 0.8, q)
    c = lin((0.60, 0.47, 0.31)) * ((0.35 + 0.9 * k) * (0.12 + 0.88 * m) * (0.8 + 0.2 * np.cos(q * 14)))[..., None]
    return dict(rgb=c, h=0.012 * m * (0.4 + k), rough=0.93, cav=0.3 + 0.7 * m)


def wattle(p, U, V, P, N):
    """Withies woven round upright stakes (which stand every 0.2 along u)."""
    s = p.seed % 100
    v = V + 0.006 * (noise(U, V, 6, 2, s) - 0.5)
    i = np.floor(v / 0.034)
    r = np.sqrt(np.maximum(1 - (2 * (v / 0.034 - i) - 1) ** 2, 0))
    o = 0.5 + 0.5 * np.cos(np.pi * (U - 0.1) / 0.2 + np.pi * i)
    k = _n[(i.astype(int) * 37 + s) & 255, (i.astype(int) * 11 + 5) & 255]
    c = tint('Wood060', V * 3 + k, U + k * 4, 0.6, (0.46, 0.34, 0.21), contrast=1.2) * ((0.55 + 0.7 * k) * (0.2 + 0.45 * r + 0.45 * o * r))[..., None]
    return soot(p, P, dict(rgb=c, h=0.014 * r * o + 0.006 * r, rough=0.9, cav=0.3 + 0.7 * r * (0.4 + 0.6 * o)))


MATS = {k: v for k, v in globals().items() if callable(v) and getattr(v, '__code__', None) is not None
        and v.__code__.co_varnames[:5] == ('p', 'U', 'V', 'P', 'N')}
