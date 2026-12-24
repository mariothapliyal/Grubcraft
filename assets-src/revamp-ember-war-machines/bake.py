"""Paints the atlas: every chart is a small image with a known 3D place for each texel, so grain follows each timber,
wear sits on real edges, dirt gathers near the ground and in corners (ray-cast shading), and nothing is stamped twice."""
import os, functools
import numpy as np
from scipy import ndimage as ndi
from PIL import Image
from wm import nz, rngof
SCAN = os.environ.get('SCAN_DIR', '/tmp/scan')
lin = lambda c: np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
srgb = lambda c: np.where(c <= .0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - .055)
C = lambda *a: np.array(a, float)                       # colours below are linear

@functools.lru_cache(None)
def scan(sid, kind, k):
    im = Image.open(f'{SCAN}/{sid}/{sid}_2K-JPG_{kind}.jpg').convert('RGB' if kind == 'Color' else 'L')
    if k > 1: im = im.resize((im.width // k, im.height // k), Image.BOX)
    a = np.asarray(im, np.float32) / 255
    return (lin(a) if kind == 'Color' else a).astype(np.float32)

def samp(a, x, y):
    """wrapped bilinear, x and y in tiles"""
    h, w = a.shape[:2]; return np.stack([ndi.map_coordinates(a[..., i], [(y * h) % h, (x * w) % w], order=1, mode='grid-wrap') for i in range(a.shape[2])], -1) if a.ndim == 3 else ndi.map_coordinates(a, [(y * h) % h, (x * w) % w], order=1, mode='grid-wrap')

@functools.lru_cache(None)
def _noise(seed):
    r = np.random.default_rng(seed); return r.random((64, 64)).astype(np.float32)
def noise(x, y, seed=0, oct=4, gain=.5):
    """smooth 2D noise 0..1, one cell per unit"""
    o = 0; t = 0; a = 1.
    for i in range(oct):
        g = _noise(seed * 7 + i); o = o + a * ndi.map_coordinates(g, [(y * 2 ** i + 17.3 * i) % 64, (x * 2 ** i + 5.1 * i) % 64], order=1, mode='grid-wrap'); t += a; a *= gain
    return o / t
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
def mix(a, b, m): return a * (1 - m[..., None]) + b * m[..., None]


class Tx:
    """what a painter sees: s, t in metres across and along; P, N; ao; ed = metres to the nearest hard edge"""
    pass

def grain(x, sid='PaintedWood006C', m=1.0, rot=True, k=None):
    """scan laid with its grain along t. The scans' grain runs along image x"""
    r = x.r; k = k or max(1, int(round(2048 / m / x.ppm * .8))); k = min([1, 2, 4, 8], key=lambda q: abs(q - k)); ox, oy = r.random(2)
    u, v = (x.t / m + ox, x.s / m + oy) if rot else (x.s / m + ox, x.t / m + oy)
    return lambda kind: samp(scan(sid, kind, k), u, v)

# --------------------------------------------------------------------------------------------- painters: rgb, rough, metal, height(m), team, glow
def wood(x, tone=C(.30, .205, .12), grey=.45, dark=.0, sid='PaintedWood006C', wet=1.0, checks=1.0, knots=1.0):
    r = x.r; f = grain(x, sid, 1.3); c = f('Color'); L = c.mean(-1); L = L / L.mean(); h = f('Displacement')
    n1 = noise(x.s * 3, x.t * .8, r.integers(99)); n2 = noise(x.s * 40, x.t * 3, r.integers(99), 3)
    col = tone * (0.35 + .65 * L[..., None] ** 1.3) * (r.uniform(.82, 1.14)) * (1 + r.normal(0, .03, 3))
    # sun-greyed skin, stronger on top faces and worn off at edges
    g = np.clip(grey * (.35 + .9 * n1) * (0.55 + .6 * np.clip(x.N[..., 2], -.3, 1)), 0, 1); lum = col.mean(-1, keepdims=True); col = mix(col, lum * C(1.02, 1.0, .95) * 1.05, g)
    col = col * (.80 + .40 * n2)[..., None]
    # drying checks: long thin cracks along the grain
    ck = noise(x.s * 26, x.t * .9, r.integers(99), 2); ck = ss(.012, .0, np.abs(ck - .5)) * ss(.45, .62, noise(x.s * 4, x.t * 1.3, r.integers(99), 2)) * checks
    col = col * (1 - .72 * ck)[..., None]; H = (h - .5) * .0016 - ck * .0022 + (n2 - .5) * .0004
    # adze marks: shallow scallops across the grain
    ad = np.sin(x.t * 2 * np.pi / .11 + 5 * noise(x.s * 6, x.t * 3, r.integers(99), 2)); H = H + .0007 * ad
    if dark: col = mix(col, col * C(.16, .13, .11), np.full(L.shape, dark))
    e = ss(.022, .0, x.ed + .012 * (n2 - .5)) * (.35 + .65 * n1); col = mix(col, col * 1.45 + .02, .55 * e)
    ro = .80 - .10 * L.clip(0, 1.5) + .06 * g
    return col, ro, 0 * L, H, None, None

def bark(x):
    f = grain(x, 'Bark014', .9, rot=False); c = f('Color'); h = f('Displacement'); n = noise(x.s * 5, x.t * 2, 3)
    return c * C(.8, .72, .66) * (.75 + .5 * n)[..., None], .92 + 0 * n, 0 * n, (h - .5) * .012, None, None

def endgrain(x):
    q = x.uvn * x.size / 2; d = np.hypot(q[..., 0] + .15 * x.size[0] * (x.r.random() - .5), q[..., 1] + .15 * x.size[1] * (x.r.random() - .5)); a = np.arctan2(q[..., 1], q[..., 0]); n = noise(q[..., 0] * 20 + 9, q[..., 1] * 20 + 9, x.r.integers(99))
    ring = .5 + .5 * np.sin(d * 2 * np.pi / .011 + 4 * n); ck = ss(.10, .0, np.abs(np.sin(a * 1.5 + x.r.random() * 6 + 2 * n))) * ss(.0, .06, d) * ss(.45, .6, noise(a * 2 + 9, d * 3, x.r.integers(99), 2))
    col = C(.24, .165, .10) * (.62 + .5 * ring * .6 + .4 * n)[..., None]; col = mix(col, col.mean(-1, keepdims=True) * C(1, .97, .9), .45 + 0 * n) * (1 - .75 * ck)[..., None]
    return col, .9 + 0 * n, 0 * n, ring * .0006 - ck * .003, None, None

def iron(x, rust=.35, bright=1.0):
    r = x.r; n = noise(x.s * 9 + 3, x.t * 9 + 3, r.integers(99)); n2 = noise(x.s * 60, x.t * 60, r.integers(99), 3)
    ham = noise(x.s * 28, x.t * 28, r.integers(99), 1)                         # hammer facets
    col = C(.105, .10, .098) * (.7 + .6 * n)[..., None] * bright; rs = ss(.62 - .25 * rust, .82, n * .6 + n2 * .4 + .10 * (1 - x.ao)) ; col = mix(col, C(.20, .075, .028) * (.6 + .8 * n2)[..., None], rs * .85)
    e = ss(.012, 0, x.ed + .006 * (n2 - .5)) * (1 - rs); col = mix(col, C(.42, .41, .40), e * .7)
    return col, .50 + .18 * n2 + .28 * rs - .15 * e, np.clip(.92 - .85 * rs, 0, 1), (ham - .5) * .0022 + (n2 - .5) * .0006 + rs * .0005, None, None

def brass(x):
    n = noise(x.s * 12 + 3, x.t * 12 + 3, x.r.integers(99)); n2 = noise(x.s * 70, x.t * 70, 5, 3); d = ss(.45, .8, n * .6 + (1 - x.ao) * .6)
    col = mix(C(.62, .40, .13) * (.8 + .4 * n2)[..., None], C(.10, .065, .03) * (1 + 0 * n)[..., None], d * .8); e = ss(.01, 0, x.ed)
    return mix(col, C(.95, .72, .32), .5 * e), .34 + .25 * n2 + .25 * d, .95 - .4 * d, (n2 - .5) * .0004, None, None

def lacquer(x, base=C(.235, .017, .010), under=C(.030, .012, .008), chips=1.0):
    r = x.r; n = noise(x.s * 5 + 3, x.t * 5 + 3, r.integers(99)); n2 = noise(x.s * 45, x.t * 45, r.integers(99), 3); w = noise(x.s * 30, x.t * 2.5, r.integers(99), 3)
    f = grain(x, 'PaintedWood006C', 1.2); wd = f('Color') * C(.55, .5, .45)
    col = base * (.72 + .5 * n)[..., None] * (.9 + .2 * w)[..., None]
    m = x.ed + .004 + .03 * (n - .5) + .022 * (n2 - .5); c1 = ss(.014, .006, m) * chips; c2 = ss(.007, .001, m) * chips
    sp = ss(.71, .76, n2 * .55 + n * .45) * chips; c1 = np.maximum(c1, sp); c2 = np.maximum(c2, ss(.78, .82, n2 * .55 + n * .45) * chips)
    col = mix(col, under + 0 * col, c1); col = mix(col, wd, c2); du = ss(.35, .9, noise(x.s * 2, x.t * 2, 4)) * np.clip(x.N[..., 2], 0, 1); col = mix(col, C(.17, .135, .10) + 0 * col, du * .10)
    return col, .24 + .16 * n2 + .45 * c1 + .15 * du, 0 * n, -.0010 * c1 - .0008 * c2 + (w - .5) * .0004, None, None

def crest(px, py, r):
    """original clan crest: a ring holding three curling flames. px, py in metres from its centre; returns 0..1"""
    d = np.hypot(px, py) / r; a = np.arctan2(py, px); aa = .02
    m = ss(1.0 + aa, 1.0 - aa, d) * ss(.86 - aa, .86 + aa, d)
    for k in range(3):
        b = np.pi / 2 + k * 2 * np.pi / 3; cx, cy = .36 * np.cos(b), .36 * np.sin(b); qx, qy = px / r - cx, py / r - cy
        c, s = np.cos(-b - .9), np.sin(-b - .9); u, v = qx * c - qy * s, qx * s + qy * c; u = u + .1
        v = v - .55 * (u - .05) ** 2 * np.sign(1); wd = .20 * np.sqrt(np.clip(1 - ((u - .02) / .40) ** 2, 0, 1)) * np.clip(1 - .75 * ss(-.05, .42, u), .02, 1)
        m = np.maximum(m, ss(aa, -aa, np.abs(v) - wd) * (np.abs(u - .02) < .37))
    return m

def cloth(x, base=C(.74, .73, .70), team=True, marks=(), band=None, sid='Fabric045', dirt=.5, mark_col=C(.70, .66, .55), stripes=None):
    """hung cotton. base stays pale under the team colour, which the game lays over it"""
    f = grain(x, sid, .5, rot=False); c = f('Color'); L = c.mean(-1); L = L / L.mean(); h = f('Displacement'); r = x.r
    n = noise(x.s * 2.2, x.t * 2.2, r.integers(99)); n2 = noise(x.s * 14, x.t * 14, r.integers(99)); run = noise(x.s * 18, x.t * 1.1, r.integers(99), 3)
    fold = noise(x.s * 6 + 1.2 * n, x.t * 1.5, r.integers(99), 3)
    sh = (.55 + .45 * L) * (.80 + .34 * n) * (.93 + .14 * n2) * (.94 + .12 * run); col = base * sh[..., None]; tm = np.ones(L.shape) * (1. if team else 0)
    rag = 0
    for (cx, cy, rr) in marks:                                              # crest, painted: slightly broken, thin at the edges
        qx, qy = x.s - (cx * x.size[0]), x.t - (cy * x.size[1]); m = crest(qx, -qy, rr) if not x.kw.get('mflip') else crest(-qx, -qy, rr)
        m = m * (1 - .75 * ss(.60, .72, n2 * .7 + .3 * L)); col = mix(col, mark_col * sh[..., None], m); tm = tm * (1 - m)
    if band:
        for lo, hi in band: b = ss(lo - .004, lo + .004, x.t) * ss(hi + .004, hi - .004, x.t) ; col = mix(col, C(.018, .016, .016) * sh[..., None] * 1.4, b); tm = tm * (1 - b)
    hem = ss(.022, .014, np.minimum(np.minimum(x.s, x.size[0] - x.s), np.minimum(x.t, x.size[1] - x.t))); H = (h - .5) * .0010 + .0045 * fold + .0009 * hem
    H = H - .0006 * ss(.003, 0, np.abs(np.minimum(np.minimum(x.s, x.size[0] - x.s), np.minimum(x.t, x.size[1] - x.t)) - .02))
    low = ss(.55, 1.0, x.t / x.size[1]) if x.kw.get('hang', True) else 0 * n; d = np.clip(dirt * (low * (.3 + .9 * run) + .35 * ss(.55, .8, n)), 0, .85)
    col = mix(col, C(.10, .075, .05) * (0.7 + .6 * n2)[..., None], d * .6); tm = tm * (1 - .45 * d)
    return col, .90 - .05 * L.clip(0, 1.4), 0 * L, H, tm, None

def hide(x, tone=C(.115, .058, .028), wet=.5):
    f = grain(x, 'Leather030', .55); c = f('Color'); L = c.mean(-1); L = L / L.mean(); h = f('Displacement'); r = x.r
    n = noise(x.s * 2.5 + 2, x.t * 2.5 + 2, r.integers(99)); n2 = noise(x.s * 11, x.t * 11, r.integers(99)); n3 = noise(x.s * 3, x.t * 14, r.integers(99), 3)
    col = tone * (.45 + .55 * L)[..., None] * (.5 + 1.0 * n)[..., None]; pale = ss(.56, .8, n2 * .5 + n * .5); col = mix(col, C(.24, .15, .085) * (.7 + .5 * n2)[..., None], pale * .6)
    e = np.minimum(np.minimum(x.s, x.size[0] - x.s), np.minimum(x.t, x.size[1] - x.t)); st = ss(.006, .002, np.abs(e - .035)) * (np.sin((x.s + x.t) * 2 * np.pi / .045) > 0); col = mix(col, C(.30, .23, .14) + 0 * col, st * .8)
    w = wet * ss(.40, .62, n3 * .6 + n * .4); col = col * (1 - .42 * w)[..., None]
    return col, .70 - .36 * w + .1 * n2, 0 * n, (h - .5) * .0012 + .005 * n2 + .003 * n3 + .0012 * st - .0015 * ss(.02, .05, e) * ss(.05, .03, e), None, None

def rope(x, tone=C(.27, .20, .11)):
    per = max(x.size[0], .01); a = (x.s / per * 3 + x.t / per * 1.05) % 1.0; st = np.sin(a * np.pi); fb = noise(x.s / per * 22 + x.t / per * 8, x.t / per * 1.4, x.r.integers(99), 3); n = noise(x.t * 3, x.s * 3, x.r.integers(99))
    col = tone * (.30 + .85 * st ** .6)[..., None] * (.6 + .7 * fb)[..., None] * (.8 + .4 * n)[..., None]
    return col, .93 + 0 * a, 0 * a, st * per * .055 + fb * .0004, None, None

def lashing(x, tone=C(.29, .215, .12)):
    k = x.kw.get('turns', 4); T = x.t / x.size[1] * k + x.s / x.size[0] * 1.0; a = T % 1.0; st = np.sin(a * np.pi); tw = np.sin(2 * np.pi * (x.s / .022 + a * .8)); fb = noise(x.s * 160, T * 5, x.r.integers(99), 2); n = noise(x.s * 6, T * .8, x.r.integers(99))
    col = tone * (.16 + .95 * st ** .55)[..., None] * (.80 + .22 * tw)[..., None] * (.65 + .6 * fb)[..., None] * (.8 + .4 * n)[..., None]
    return col, .93 + 0 * a, 0 * a, st * .010 + tw * .0010, None, None

def bamboo(x, tone=C(.34, .25, .09), node=.28):
    r = x.r; p = (x.t + r.random() * node) / node; a = np.abs((p % 1) - .5) * node; nd = ss(.010, .003, a); n = noise(x.s * 30, x.t * 1.5, r.integers(99), 3); n1 = noise(x.s * 4, x.t * 2, r.integers(99)); 
    col = tone * (.7 + .5 * n)[..., None] * (.75 + .45 * n1)[..., None]; col = mix(col, C(.10, .06, .03) + 0 * col, nd * .55 + .25 * ss(.05, .0, a))
    return col, .52 + .15 * n, 0 * n, nd * .003 + (n - .5) * .0004, None, None

def straw(x):
    n = noise(x.s * 160, x.t * 5, x.r.integers(99), 2); n1 = noise(x.s * 5, x.t * 5, x.r.integers(99)); return C(.32, .24, .11) * (.35 + 1.0 * n)[..., None] * (.75 + .5 * n1)[..., None], .95 + 0 * n, 0 * n, n * .004, None, None

def plain(x, col=C(.03, .028, .03), ro=.6, me=0., bump=.0004, var=.4):
    n = noise(x.s * 12 + 3, x.t * 12 + 3, x.r.integers(99)); n2 = noise(x.s * 90, x.t * 90, 3, 2); return col * (1 - var / 2 + var * n)[..., None] * (.9 + .2 * n2)[..., None], ro + .1 * (n2 - .5), me + 0 * n, n2 * bump, None, None

def stone(x):
    n = noise(x.s * 6 + 3, x.t * 6 + 3, x.r.integers(99)); n2 = noise(x.s * 45, x.t * 45, x.r.integers(99)); n3 = noise(x.s * 150, x.t * 150, 7, 2); pit = ss(.62, .75, n2)
    col = C(.23, .22, .20) * (.55 + .8 * n)[..., None] * (.7 + .6 * n3)[..., None]; col = mix(col, C(.14, .15, .08) + 0 * col, .5 * ss(.55, .75, n) * np.clip(x.N[..., 2] + .3, 0, 1))
    return col * (1 - .4 * pit)[..., None], .92 + 0 * n, 0 * n, n2 * .006 - pit * .004 + n3 * .001, None, None

def lantern(x):
    v = x.t / x.size[1]; rib = np.abs(((v * 9) % 1) - .5) * 2; n = noise(x.s * 25, x.t * 25, x.r.integers(99)); hot = np.sin(np.clip(v, 0, 1) * np.pi).clip(0, 1) ** 1.2 * (.75 + .4 * n) * (.72 + .28 * rib)
    return C(.55, .36, .17) * (.6 + .4 * rib)[..., None] * (.8 + .4 * n)[..., None], .8 + 0 * n, 0 * n, -.002 * (1 - rib), None, C(.55, .215, .045) * hot[..., None]

def glow(x, col=C(.75, .20, .025)):
    n = noise(x.s * 30 + 2, x.t * 30 + 2, x.r.integers(99)); n2 = noise(x.s * 90, x.t * 90, 2, 2); h = ss(.36, .72, n * .7 + n2 * .3); return mix(C(.03, .025, .022) + 0 * n[..., None], C(.3, .08, .02) + 0 * n[..., None], h), .9 + 0 * n, 0 * n, n * .006, None, col * (h ** 1.3)[..., None]

def fireburst(x):
    v = x.t / x.size[1]; n = noise(x.s * 22, x.t * 10, x.r.integers(99)); k = np.clip((1 - v) * 1.2 + .5 * (n - .5), 0, 1); return C(.9, .45, .12) * (.4 + .6 * k)[..., None], .9 + 0 * n, 0 * n, 0 * n, None, mix(C(.45, .06, .005) + 0 * n[..., None], C(1, .62, .20) + 0 * n[..., None], k)

PAINT = dict(timber=wood, pole=lambda x: wood(x, C(.33, .235, .14), .35, checks=.8), dark=lambda x: wood(x, C(.115, .075, .045), .30), plank=lambda x: wood(x, C(.27, .19, .115), .6), board=lambda x: wood(x, C(.20, .155, .11), .85, checks=1.3),
             splinter=lambda x: wood(x, C(.42, .30, .16), 0), bark=bark, endgrain=endgrain, iron=iron, brass=brass, red=lacquer, black=lambda x: lacquer(x, C(.016, .014, .014), C(.06, .028, .015), .8), team=lambda x: cloth(x, **{k: x.kw[k] for k in ('marks', 'band', 'dirt', 'mark_col', 'stripes', 'base', 'team') if k in x.kw}), hide=hide, rope=rope, lashing=lashing,
             bamboo=bamboo, straw=straw, stone=stone, lantern=lantern, coals=glow, burst=fireburst, soot=plain)


def ao_rays(P, N, tris, rays=40, far=1.6, ground=True):
    import trimesh
    from trimesh.ray.ray_pyembree import RayMeshIntersector
    V = tris.reshape(-1, 3); F = np.arange(len(V)).reshape(-1, 3)
    if ground: g = np.array([[-50, -50, 0], [50, -50, 0], [50, 50, 0], [-50, -50, 0], [50, 50, 0], [-50, 50, 0.]]); V = np.r_[V, g]; F = np.arange(len(V)).reshape(-1, 3)
    I = RayMeshIntersector(trimesh.Trimesh(V, F, process=False)); r = np.random.default_rng(1); out = np.zeros(len(P)); x = nz(np.cross(N, np.where(np.abs(N[:, 2:]) < .9, [[0, 0, 1.]], [[1., 0, 0]]))); y = np.cross(N, x)
    for i in range(rays):
        u = (i + r.random(len(P))) / rays; a = r.random(len(P)) * 2 * np.pi; s = np.sqrt(u)[:, None]; D = x * s * np.cos(a)[:, None] + y * s * np.sin(a)[:, None] + N * np.sqrt(1 - u)[:, None]
        O = P + N * .004 + D * .002; loc, ri, ti = I.intersects_location(O, D, multiple_hits=False); d = np.full(len(P), far); d[ri] = np.linalg.norm(loc - O[ri], axis=1); out += np.clip(d / far, 0, 1) ** .6
    return out / rays


def bake(K, out, mud=.55, height_gain=1.0, painters=None, aofar=1.4):
    W = K.W; paint = dict(PAINT); paint.update(painters or {}); os.makedirs(out, exist_ok=True)
    A = np.full((W, W, 3), .1, np.float32); Nm = np.zeros((W, W, 3), np.float32); Nm[..., 2] = 1; O = np.ones((W, W, 3), np.float32); O[..., 1] = .8; O[..., 2] = 0; Tm = np.zeros((W, W), np.float32); E = np.zeros((W, W, 3), np.float32); em = False
    tris = np.concatenate(K.occ + [r['tri'] for r in K.raw[0] if 'tri' in r]) if K.occ else np.zeros((0, 3, 3)); cs = list(K.charts.values())
    # shading points, a coarse grid per chart
    pts = []; nms = []; shp = []
    for c in cs:
        x, y, w, h = c.rect; w, h = (h, w) if c.rot else (w, h); gw, gh = max(2, min(40, w // 7 + 2)), max(2, min(90, h // 7 + 2)); s, t = np.meshgrid(np.linspace(.02, .98, gw), np.linspace(.01, .99, gh)); p, n = place(c, s, t); pts.append(p.reshape(-1, 3)); nms.append(n.reshape(-1, 3)); shp.append((gh, gw))
    ao = ao_rays(np.concatenate(pts), np.concatenate(nms), tris, far=aofar); i = 0; pd = K.pad
    for c, (gh, gw) in zip(cs, shp):
        a = ao[i:i + gh * gw].reshape(gh, gw); i += gh * gw; x, y, w, h = c.rect; w, h = (h, w) if c.rot else (w, h)
        s1 = np.clip((np.arange(-pd, w + pd) + .5) / w, 0, 1); t1 = np.clip((np.arange(-pd, h + pd) + .5) / h, 0, 1); s, t = np.meshgrid(s1, t1)
        X = Tx(); X.P, X.N = place(c, s, t); X.ao = ndi.map_coordinates(a, [t * (gh - 1), s * (gw - 1)], order=1); X.size = np.array([c.w, c.h]); X.ppm = w / c.w; X.kw = c.kw; X.r = rngof(c.key)
        # metres, unclamped so patterns run on through the padding
        S, T = np.meshgrid((np.arange(-pd, w + pd) + .5) / w * c.w, (np.arange(-pd, h + pd) + .5) / h * c.h); X.s, X.t = S, T; X.uvn = np.stack([s * 2 - 1, t * 2 - 1], -1)
        if 'cap' in c.kw:
            q = c.kw['cap'] * X.size; b = np.roll(q, -1, 0); d = np.full(s.shape, 9.); pp = np.stack([s * c.w, t * c.h], -1)
            for u, v in zip(q, b):
                e = v - u; k = np.clip(((pp - u) @ e) / max(e @ e, 1e-9), 0, 1); d = np.minimum(d, np.linalg.norm(pp - u - k[..., None] * e, axis=-1))
            X.ed = d
        else:
            X.ed = np.full(s.shape, 9.)
            if c.edge is not None:
                for e in c.edge: X.ed = np.minimum(X.ed, np.abs(s - e) * c.w)
                X.ed = np.minimum(X.ed, np.minimum(t, 1 - t) * c.h)
        fn = c.kw.get('paint') or paint[c.mat]; col, ro, me, H, tm, em_ = fn(X); tm = np.zeros(s.shape) if tm is None else tm
        occ = np.clip(X.ao * 1.25, 0, 1); z = X.P[..., 2]; nn = noise(X.P[..., 0] * 5 + X.P[..., 1] * 3 + 9, z * 5 + 9, 11)
        if em_ is None:
            md = mud * ss(.75, .05, z + .5 * (nn - .5)) * (.35 + .8 * nn); md = np.maximum(md, .45 * ss(.55, .15, occ) * (.4 + .8 * nn)); md = np.clip(md * c.kw.get('mud', 1.), 0, .9)
            col = mix(col, C(.105, .078, .050) * (.65 + .7 * nn)[..., None], md); ro = ro * (1 - md) + .92 * md; me = me * (1 - md); tm = tm * (1 - .6 * md)
            col = col * (.55 + .45 * occ)[..., None]
        hh = H * height_gain; gy, gx = np.gradient(hh, c.h / h, c.w / w); 
        if c.kw.get('flip'): pass
        nx, ny = -gx, gy                                                     # image right, image up
        if c.rot: col, ro, me, tm, occ = (np.swapaxes(q, 0, 1) for q in (col, ro, me, tm, occ)); nx, ny = -gy.T, gx.T; em_ = None if em_ is None else np.swapaxes(em_, 0, 1)
        n = nz(np.stack([np.clip(nx, -2, 2), np.clip(ny, -2, 2), np.ones_like(nx)], -1)); hgt, wid = tm.shape; sl = np.s_[y - pd:y - pd + hgt, x - pd:x - pd + wid]
        A[sl] = col; Nm[sl] = n; O[sl] = np.stack([occ, np.clip(ro, .05, 1), np.clip(me, 0, 1)], -1); Tm[sl] = tm
        if em_ is not None: E[sl] = em_; em = True
    for im in K.images.values():                                          # ready-made pieces (the crew's maps)
        x, y, w, h = im['rect']
        for dst, k in ((A, 'albedo'), (Nm, 'normal'), (O, 'orm'), (Tm, 'team')):
            q = im[k]; 
            if im['rot']: q = np.swapaxes(q, 0, 1)
            if k == 'normal' and im['rot']: q = np.stack([-q[..., 1], -q[..., 0], q[..., 2]], -1)
            dst[y - pd:y + h + pd, x - pd:x + w + pd] = np.pad(q, ((pd, pd), (pd, pd)) + ((0, 0),) * (q.ndim - 2), mode='edge')
    P8 = lambda a: (np.clip(a, 0, 1) * 255 + .5).astype(np.uint8)
    Image.fromarray(P8(srgb(np.clip(A, 0, 1)))).save(out + '/albedo.png'); Image.fromarray(P8(Nm * .5 + .5)).save(out + '/normal.png'); Image.fromarray(P8(O)).save(out + '/orm.png'); Image.fromarray(P8(Tm)).save(out + '/team.png')
    if em: Image.fromarray(P8(srgb(np.clip(E, 0, 1)))).save(out + '/emissive.png')
    return em


def place(c, s, t):
    """3D point and outward normal of chart coordinates"""
    P = c.P; nv, nu = P.shape[:2]; i = np.interp(s, c.su, np.arange(nu)); j = np.interp(t, c.sv, np.arange(nv))
    q = np.stack([ndi.map_coordinates(P[..., k], [j, i], order=1, mode='nearest') for k in range(3)], -1)
    if 'capn' in c.kw: return q, np.broadcast_to(c.kw['capn'], q.shape)
    i0 = np.clip(i.astype(int), 0, nu - 2); j0 = np.clip(j.astype(int), 0, nv - 2); n = nz(np.cross(P[j0, i0 + 1] - P[j0, i0] + P[j0 + 1, i0 + 1] - P[j0 + 1, i0], P[j0 + 1, i0] - P[j0, i0] + P[j0 + 1, i0 + 1] - P[j0, i0 + 1]))
    return q, -n if c.kw.get('flip') else n
