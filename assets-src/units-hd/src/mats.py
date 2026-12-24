"""Painted materials. Each takes the chart context c (metric X,Y in metres, U,V 0..1, c.pos rest position, c.rng, c.px)
and returns a layer dict: h height in metres, a albedo (sRGB 0..1), r roughness, m metal, t team mask."""
import os
import numpy as np
from PIL import Image
from scipy import ndimage as ndi
from core import fbm, smooth

SCAN = os.environ.get('SCAN_DIR', '/tmp/scan'); SETS = '/mnt/project-files/assets-src/detail-ultra-sets/ambientcg_'
_S = {}


def scan(c, name, size, what='Displacement', rot=False):
    """sample a CC0 scan at real scale (size = metres per tile), random offset per chart; returns -1..1 grey"""
    if (name, what) not in _S:
        p = f'{SCAN}/{name}/{name}_1K-JPG_{what}.jpg'
        if not os.path.exists(p): p = f'{SETS}{name}/{name}_1K-JPG_{what}.jpg'
        im = np.asarray(Image.open(p).convert('L'), float); im = (im - ndi.gaussian_filter(im, 90, mode='wrap')); _S[name, what] = im / (im.std() + 1e-9)
    im = _S[name, what]; n = im.shape[0]; ox, oy = c.rng.random(2) * n
    x, y = (c.Y, c.X) if rot else (c.X, c.Y)
    step = max(c.px / size * n, 1); src = ndi.gaussian_filter(im, step * .45, mode='wrap') if step > 1.3 else im
    return ndi.map_coordinates(src, [y / size * n + oy, x / size * n + ox], order=1, mode='grid-wrap') / 2.5


def L(c, h=0., a=(.5, .5, .5), r=.6, m=0., t=0.):
    s = c.shape; f = lambda q: np.broadcast_to(np.asarray(q, float), s).copy()
    a = np.asarray(a, float); a = np.broadcast_to(a, s + (3,)).copy()
    return dict(h=f(h), a=a, r=f(r), m=f(m), t=f(t))


def over(b, o, k):
    """lay o over b with mask k"""
    return {q: b[q] * (1 - (k[..., None] if q == 'a' else k)) + o[q] * (k[..., None] if q == 'a' else k) for q in b}


def tint(l, k): l['a'] = l['a'] * np.asarray(k)[..., None]; return l


def N(c, scale, octs=5, **k): return fbm(c.shape, c.px, scale, c.rng, octs, **k)


def iron(c, a=(.30, .29, .28), rust=.4, r=.42):
    n = N(c, .06); g = scan(c, 'Metal032', .25, 'Roughness'); l = L(c, h=.00012 * n + .00008 * g, a=a, r=r + .07 * n + .08 * g, m=.95)
    tint(l, 1 + .08 * n + .08 * g)
    return over(l, L(c, h=.00015 * N(c, .01, 3), a=(.27, .15, .09), r=.85, m=.15), rust * smooth(.7, 1.9, N(c, .05) + .4 * g))


def gold(c, a=(.80, .60, .28)):
    n = N(c, .03); l = L(c, h=.00005 * n, a=a, r=.32 + .06 * n, m=.95)
    return over(tint(l, 1 + .06 * n), L(c, a=(.24, .17, .09), r=.7, m=.5), .38 * smooth(.9, 2.6, N(c, .02)))


def lacquer(c, a=(.40, .055, .04), wear=.5, edge=None, r=.30, under=(.10, .07, .055)):
    """urushi over iron: broad gloss changes, brushed dust, fine scratches, chips to dark undercoat then iron along `edge`"""
    n = N(c, .10); f = N(c, .012, 4); g = scan(c, 'Leather011', .22)
    l = L(c, h=.00010 * n + .00005 * g, a=a, r=r + .05 * n + .05 * g + .03 * f)
    tint(l, 1 + .10 * n + .05 * f)
    dust = smooth(.2, 2.0, N(c, .16)); l = over(l, L(c, h=l['h'], a=np.array(a) * .55 + np.array([.17, .14, .10]), r=.68), .45 * dust)
    sc = smooth(2.1, 2.9, N(c, .05, 6, stretch=(6, .12))) + smooth(2.2, 3.0, N(c, .05, 6, stretch=(.12, 6))); l = over(l, L(c, h=-.0001, a=np.array(a) * .6 + .12, r=.6), .6 * np.clip(sc, 0, 1))
    if edge is not None and wear > 0:
        k = edge * 1.6 + .55 * N(c, .02, 5) + .35 * N(c, .06, 3); lo = 2.35 - 1.1 * wear
        l = over(l, L(c, h=-.00018, a=under, r=.75), smooth(lo, lo + .15, k)); l = over(l, iron(c, a=(.36, .34, .32), rust=.8), smooth(lo + .35, lo + .55, k))
    return l


def cloth(c, a, weave='Fabric062', size=.09, team=0., amp=.00022, fade=.35, r=.88, rot=False, thread=True):
    """dyed cloth: scanned weave at true scale, uneven dye, sun fade on raised folds"""
    w = scan(c, weave, size, rot=rot); n = N(c, .18); f = N(c, .03, 4)
    l = L(c, h=amp * w + .0004 * N(c, .05, 3), a=a, r=r + .04 * w, t=team); tint(l, 1 + .16 * w + .10 * n + .06 * f)
    fd = smooth(-.3, 2., N(c, .25)) * fade; l['a'] = l['a'] * (1 - fd[..., None]) + (l['a'] * .6 + np.mean(a) * .4 + .06) * fd[..., None]
    return l


def leather(c, a=(.20, .12, .075), r=.6):
    g = scan(c, 'Leather011', .20); g2 = scan(c, 'Leather011', .20, 'Roughness'); n = N(c, .08)
    return tint(L(c, h=.0003 * g, a=a, r=r + .08 * g2 + .05 * n), 1 + .14 * n + .12 * g)


def wood(c, a=(.24, .13, .08), r=.45, along='y', ring=.012):
    st = (.25, 9) if along == 'y' else (9, .25); g = N(c, ring, 5, stretch=st); n = N(c, .3)
    return tint(L(c, h=.00012 * g, a=a, r=r + .06 * g), 1 + .16 * g + .10 * n)


def straw(c, a=(.62, .50, .29), pitch=.007):
    n = N(c, .02, 4); p = 2 * np.pi * (c.X / pitch + .25 * np.sin(2 * np.pi * c.Y / .011)); w = np.sin(p) * np.cos(2 * np.pi * c.Y / .011)
    f = N(c, .008, 4, stretch=(4, .4))
    return tint(L(c, h=.0009 * w + .0002 * f, a=a, r=.9), .86 + .16 * w + .10 * n + .10 * f)


def skin(c, img):
    a = img; g = ndi.gaussian_filter(a.mean(2), 1.0) - ndi.gaussian_filter(a.mean(2), 5)
    return dict(h=.0035 * g, a=a.copy(), r=np.clip(.52 + .05 * N(c, .02), .3, .8), m=np.zeros(c.shape), t=np.zeros(c.shape))


def cord(c, x, y, wid, hgt=.0016, pitch=.006, a=(.86, .84, .80), team=1.):
    """braided flat cord layer whose centre line is x=0 (metres), running along y; returns layer, mask"""
    q = np.clip(1 - (x / (wid / 2)) ** 2, 0, 1); k = smooth(0, .22, q)
    b = np.abs(((y / pitch + np.abs(x) / wid * 1.3) % 1) - .5) * 2; d = 1 - smooth(.0, .2, np.abs(x) / wid)
    l = L(c, h=hgt * np.sqrt(q) * (.78 + .22 * smooth(.05, .5, b)) - .0004 * d, a=a, r=.82, t=team)
    return tint(l, (.62 + .38 * smooth(.02, .5, b)) * (1 - .25 * d) * (1 + .07 * N(c, .05, 4))), k


def lames(c, n, base, lace=None, plate=.0125, trim=None, pair=.052, f0=.0, team=1., dense=False, off=0.):
    """rows of laced scale plates. n rows over V. base: callable(c, edge) -> plate layer. lace colour, trim colour"""
    v = c.V * n; k = np.floor(np.clip(v, 0, n - 1e-6)); f = v - k; rowh = c.hm / n
    jx = c.rng.random(n)[k.astype(int)] * .3 * plate; xx = (c.X + jx) / plate; g = np.abs(xx - np.round(xx)) * plate
    top = .0022 * np.sin(np.pi * ((c.X + jx) / plate % 1)) ; dy0 = f * rowh; dy1 = (.955 - f) * rowh
    e = np.clip(1 - np.minimum(np.abs(dy1), 9) / .006, 0, 1) + .35 * np.clip(1 - g / .0015, 0, 1) + .3 * np.clip(1 - dy0 / .008, 0, 1)
    l = base(c, e); l['h'] += -.0009 * np.exp(-(g / .0011) ** 2) + .0008 * np.cos(np.pi * (g / plate)) - .0012 * smooth(.0025, 0, dy0)
    l['a'] *= (1 - .45 * np.exp(-(g / .0009) ** 2))[..., None]
    l['a'] *= (1 - .55 * smooth(.012, 0, dy0))[..., None]                                 # shade under the row above
    if trim is not None:
        kt = smooth(.0045, .0035, np.abs(dy1 - .003)); l = over(l, {**trim(c)}, kt * .95)
    if lace is not None:
        for s in ((-1, 1) if not dense else (0,)):
            pp = pair if not dense else .0085
            x = ((c.X + off + s * .0052) / pp % 1 - .5) * pp; y = dy0
            on = (y < .62 * rowh) | (dy1 < .010) if not dense else y < .9 * rowh
            q, m = cord(c, x, c.Y, .0072 if not dense else .0078, a=lace, team=team); m = m * on
            hole = smooth(.0045, .003, np.hypot(x, (y - .62 * rowh))) if not dense else 0 * m
            l = over(l, L(c, h=-.001, a=(.03, .025, .02), r=.9), hole); q['h'] += l['h'] * .3 + .0006
            sh = ndi.gaussian_filter(m, .0022 / c.px); l['a'] *= (1 - .45 * sh * (1 - m))[..., None]; l = over(l, q, m)
    return l


def stitched(c, l, edges=('v0', 'v1'), inset=.006, a=(.75, .72, .65)):
    for e in edges:
        d = {'v0': c.Y, 'v1': c.hm - c.Y, 'u0': c.X, 'u1': c.wm - c.X}[e]; al = c.X if e[0] == 'v' else c.Y
        s = smooth(.0009, .0003, np.abs(d - inset)) * smooth(.25, .35, np.abs((al / .006) % 1 - .5) + .1); l = over(l, L(c, h=.0003, a=a, r=.8), s); l['h'] -= .0006 * np.exp(-((d - inset) / .003) ** 2)
    return l


def grime(c, l, mud=0., dust=.25, y0=.0, y1=.55):
    """mud climbing from the ground, dust settled on up-facing and low parts; uses the rest-pose height"""
    y = c.pos[..., 1]
    if mud:
        k = smooth(y1, y0, y + .07 * N(c, .10) + .02 * N(c, .015, 3)) * mud; sp = smooth(1.9, 2.3, N(c, .02, 4) + .9 * smooth(y1 * 1.4, y0, y)) * mud
        l = over(l, L(c, h=l['h'] + .0004 + .0003 * N(c, .01, 3), a=np.array([.23, .175, .12]) * (1 + .15 * N(c, .03, 4))[..., None], r=.92), np.clip(k * .85 + sp * .35, 0, .92)); l['t'] *= 1 - np.clip(k * .6 + sp * .6, 0, .8)
    if dust:
        k = dust * smooth(-.2, 1.8, N(c, .14)); l['a'] = l['a'] * (1 - k[..., None]) + (l['a'] * .55 + np.array([.21, .18, .13]) * .75) * k[..., None]; l['r'] = l['r'] * (1 - k) + .8 * k
    return l


def mon(c, cx, cy, R):
    """original crest: ring round a five-petal bellflower with an ember in the middle; 0..1 mask"""
    x, y = c.X - cx, c.Y - cy; r = np.hypot(x, y) / R; th = np.arctan2(x, -y); aa = 1.2 * c.px / R
    ring = smooth(.10 + aa, .10 - aa, np.abs(r - .9)); p = np.abs(((th / (2 * np.pi) * 5) % 1) - .5) * 2      # 0 mid-gap.. 1
    pet = .28 + .44 * (1 - np.abs(1 - 2 * np.clip(1 - p, 0, 1) * .5 - .0)) ** .8; edge = .26 + .46 * (1 - p) ** .65
    fl = smooth(edge + aa, edge - aa, r) * smooth(.17 - aa, .17 + aa, r); vein = smooth(.018, .010, np.abs(r * np.sin((1 - np.abs(((th / (2 * np.pi) * 5) % 1))) * 0 + (((th / (2 * np.pi) * 5 + .5) % 1) - .5) * 2 * np.pi / 5))) * (r > .2) * (r < .6)
    return np.clip(ring + fl * (1 - .9 * vein) + smooth(.11 + aa, .11 - aa, r), 0, 1)
