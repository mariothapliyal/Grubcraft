"""Surface materials. Each takes texel data (Ctx) and returns c (sRGB), h (metres), r, m, team, e.
Scans are ambientCG CC0 1K sets in CG_DIR, box-mapped in the part's own frame, so every piece gets its own patch."""
import os
import numpy as np
from functools import lru_cache
from PIL import Image
from nk import noise, strands, cells

CG = os.environ.get('CG_DIR', '/tmp/cg')


def hx(s): return np.array([int(s[i:i + 2], 16) / 255 for i in (1, 3, 5)], np.float32)
def mix(a, b, t):
    t = np.clip(np.asarray(t, np.float32), 0, 1); t = t[..., None] if t.ndim else t; return a * (1 - t) + b * t
def ss(a, b, x): t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
def seedoff(c): return np.stack([np.sin(c.seed * 12.9 + k * 3.1) * 7.3 for k in range(3)], -1)


@lru_cache(None)
def scan(n):
    from glob import glob
    f = lambda k: (glob(f'{CG}/{n}/*_{k}.jpg') + [None])[0]; r = {}
    for k in ('Color', 'Displacement', 'Roughness', 'Metalness'):
        if f(k): a = np.asarray(Image.open(f(k)).convert('RGB' if k == 'Color' else 'L'), np.float32) / 255; r[k] = a
    r['mean'] = r['Color'].mean((0, 1)); return r


def tex(a, u, v):
    h, w = a.shape[:2]; x = (u % 1) * w - 0.5; y = (v % 1) * h - 0.5; x0 = np.floor(x).astype(int); y0 = np.floor(y).astype(int); fx, fy = (x - x0), (y - y0)
    if a.ndim == 3: fx, fy = fx[:, None], fy[:, None]
    g = lambda i, j: a[(y0 + j) % h, (x0 + i) % w]
    return (g(0, 0) * (1 - fx) + g(1, 0) * fx) * (1 - fy) + (g(0, 1) * (1 - fx) + g(1, 1) * fx) * fy


def boxmap(c, n, size, P=None, N=None):
    """scan n, one repeat every `size` metres, u along the part's local x"""
    s = scan(n); L = (c.L if P is None else P) ; N = np.abs(c.LN if N is None else N); o = np.asarray(c.seed) * 0.377
    ax = N.argmax(1); u = np.where(ax == 0, L[:, 2], L[:, 0]); v = np.where(ax == 1, L[:, 2], L[:, 1]); u = u / size + o; v = v / size + o * 1.7 + ax * 0.31
    d = tex(s['Displacement'], u, v) if 'Displacement' in s else 0 * u
    return tex(s['Color'], u, v), d, tex(s['Roughness'], u, v)


def tint(col, n, to, keep=1.0):
    """recolour a scan to a mean colour, keeping its variation"""
    return np.clip(to + (col - scan(n)['mean']) * keep, 0, 1)


def edges(c):
    """distance to the nearest arris of a box part (metres)"""
    d = np.sort(np.maximum(c.ext - np.abs(c.L), 0), 1); return d[:, 1]


def grime(c, col, y=0.35, amt=0.5, dirt='#3d3125'):
    n = noise(c.P.astype(np.float64), 5.0, 4, 77); g = ss(y, 0, c.P[:, 1] + (n - 0.5) * y) * amt + (1 - ss(0.3, 0.8, c.ao)) * 0.35
    return mix(col, hx(dirt) * (0.8 + 0.4 * n[:, None]), g)


# ------------------------------------------------------------------ building and prop stuff
def wood_(base, dark, size=0.7, weather=0.35, scanm='Planks039'):
    def f(c):
        o = seedoff(c); L = c.L + o; D = np.zeros_like(L); D[:, 0] = 1
        g = strands(L.astype(float), D, 160, 0.30, 14, 3); g2 = strands(L.astype(float), D, 38, 0.5, 12, 9); n = noise(L.astype(float), 3, 4, 5)
        kn = cells(L * [0.45, 1.6, 1.6], 2.2, 31); k = ss(0.14, 0.03, kn[:, 0]); col = mix(hx(dark), hx(base), g2 * 0.7 + g * 0.35)
        tone = 0.86 + 0.28 * np.modf(np.abs(np.sin(c.seed * 78.2)) * 43.7)[0]; col = col * tone[:, None]
        grey = hx('#8f8678') * (0.6 + 0.6 * g[:, None]); col = mix(col, grey, weather * ss(0.35, 0.75, n)); col = mix(col, hx(dark) * 0.45, k * 0.8)
        cr = ss(0.30, 0.16, g2) * ss(0.45, 0.6, n); col = mix(col, hx('#1c1410'), cr * 0.8)
        e = edges(c) + (n - 0.5) * 0.02; w = ss(0.014, 0.0, e) if np.any(c.ext) else 0 * n; col = mix(col, hx(base) * 1.28, w * 0.55)
        end = ss(0.75, 0.95, np.abs(c.LN[:, 0])); rg = np.sin(np.linalg.norm(L[:, 1:] * [1, 1], axis=1) * 420 + n * 9) * 0.5 + 0.5; col = mix(col, mix(hx(dark) * 0.8, hx(base) * 0.95, rg), end * 0.8)
        return dict(c=grime(c, col), h=g * 0.0011 + g2 * 0.0028 - cr * 0.004 - w * 0.002, r=0.82 - 0.1 * g)
    return f


timber = wood_('#6b4b30', '#2f1f14', weather=0.25)
plank = wood_('#87694a', '#48331f', weather=0.6)
pale = wood_('#b08a58', '#6e4c2a', weather=0.2)
darkwood = wood_('#4e3725', '#22160e', weather=0.3)


def daub(c):
    col, d, r = boxmap(c, 'Plaster007', 1.4); P = c.P.astype(float); n = noise(P, 1.6, 5, 3); f = noise(P, 14, 4, 8); col = tint(col, 'Plaster007', hx('#cbb487'), 1.3) * (0.84 + 0.3 * n[:, None])
    D = np.zeros_like(P); D[:, 1] = -1; run = strands(P, D, 9, 0.7, 14, 6); col = mix(col, hx('#7c6544'), ss(0.5, 0.85, run) * 0.4)
    # straw in the clay, cracks, and patches worn down to the wattle
    a = cells(P * [1, 1, 1], 26, 5); st = ss(0.1, 0.03, a[:, 0]); S = strands(P, np.stack([np.cos(a[:, 2] * 6), np.sin(a[:, 2] * 6), 0 * n], -1), 130, 0.03, 6, 2); sw = ss(0.72, 0.95, S); col = mix(col, hx('#e0c98e'), sw * 0.55)
    k = cells(P + (f[:, None] - 0.5) * 0.12, 2.6, 12); cr = ss(0.022, 0.004, k[:, 1]) * ss(0.42, 0.62, noise(P, 1.1, 2, 44)); col = mix(col, hx('#5a4630'), cr * 0.75)
    low = ss(0.55, 0.05, P[:, 1] + (n - .5) * .5); wo = ss(0.62, 0.70, noise(P, 1.3, 4, 91) + low * 0.12)
    yy = np.modf(P[:, 1] * 16 + 8)[0]; wv = np.sin(np.pi * yy) * (0.6 + 0.4 * np.sign(np.sin((P[:, 0] + P[:, 2]) * 18 + np.floor(P[:, 1] * 16) * np.pi)))
    wat = hx('#6b4e32') * (0.45 + 0.7 * np.clip(wv, 0, 1)[:, None]); col = mix(col, wat, wo)
    return dict(c=grime(c, col, 0.55, 0.65, '#4d3c28'), h=(d - .5) * 0.006 + n * 0.02 + f * 0.004 + sw * 0.0012 - cr * 0.006 + wo * (wv * 0.008 - 0.018), r=0.9 + 0 * n)


def thatch_(col1='#c29d5c', col2='#6d5431', old=0.45):
    def f(c):
        P = c.P.astype(float); D = c.flow.astype(float); s = strands(P, D, 190, 0.22, 40, 4); s2 = strands(P, D, 62, 0.42, 30, 14); s3 = strands(P, D, 17, 0.6, 16, 24); n = noise(P, 1.7, 5, 6)
        col = mix(hx(col2) * 0.62, hx(col1), s * 0.55 + s2 * 0.6 - 0.08); col = mix(col, hx('#e3cb93'), ss(0.74, 0.95, s) * 0.55); col = mix(col, hx('#6f6a5e') * (0.55 + 0.8 * s2[:, None]), old * ss(0.38, 0.72, n))
        mo = ss(0.60, 0.74, noise(P, 2.3, 5, 61)) * ss(0.2, 0.7, c.N[:, 1]) * old * 1.6; mt = noise(P, 60, 3, 3); col = mix(col, mix(hx('#3d4a1f'), hx('#7d8a3e'), mt), mo * 0.85)
        gap = ss(0.30, 0.12, s2); col = col * (1 - 0.55 * gap[:, None]); a = 0.55 + 0.45 * ss(0.1, 0.75, c.ao); under = ss(0.0, -0.4, c.N[:, 1]); col = col * (a * (1 - 0.45 * under))[:, None]
        return dict(c=col, h=s * 0.004 + s2 * 0.011 + s3 * 0.02 + mo * mt * 0.012, r=0.9 + 0 * n)
    return f


thatch = thatch_(); straw = thatch_('#d9b768', '#8b6a33', 0.12); hay = thatch_('#c9ad62', '#77602f', 0.25)


def stone_(base='#8b867b', moss=0.5, scanm='Rock030'):
    def f(c):
        o = seedoff(c); col, d, r = boxmap(c, scanm, 0.8, c.L + o); P = (c.P + o).astype(float); n = noise(P, 5, 5, 3); tone = 0.8 + 0.4 * np.modf(np.abs(np.sin(c.seed * 91.7)) * 91.3)[0]
        col = tint(col, scanm, hx(base), 1.1) * tone[:, None]; col = mix(col, hx('#a99a7c'), (np.modf(c.seed * 0.618)[0] > 0.6) * 0.35)
        li = ss(0.62, 0.7, noise(P, 11, 4, 9)); col = mix(col, hx('#b9b7a2'), li * 0.45); mo = ss(0.58, 0.72, noise(P, 4, 5, 22) + 0.25 * np.clip(c.N[:, 1], -1, 1) * 0.5) * moss; mt = noise(P, 90, 3, 2)
        col = mix(col, mix(hx('#38441d'), hx('#75823a'), mt), mo * 0.85)
        return dict(c=grime(c, col, 0.18, 0.55), h=(d - .5) * 0.022 + n * 0.012 + mo * mt * 0.008, r=0.86 + 0 * n)
    return f


stone = stone_(); darkstone = stone_('#5e5a55', 0.35); palestone = stone_('#a39c8c', 0.45)


def iron(c):
    col, d, r = boxmap(c, 'Metal064', 0.35); P = (c.P + seedoff(c)).astype(float); n = noise(P, 26, 5, 4); ru = ss(0.45, 0.65, n); col = mix(hx('#4b4a4a') * (0.7 + 0.6 * n[:, None]), hx('#6d3d22') * (0.6 + 0.8 * n[:, None]), ru * 0.8)
    return dict(c=col, h=n * 0.0012, r=0.5 + 0.38 * ru, m=0.9 * (1 - ru))


def cloth_(base, stripe=None, team=0.0, weave=620, dirt=0.4, sw=9.0):
    def f(c):
        P = c.P.astype(float); a, b = c.L[:, 0], np.where(np.abs(c.LN[:, 1]) > 0.7, c.L[:, 2], c.L[:, 1]); n = noise(P, 6, 5, 3); u, v = np.sin(a * weave), np.sin(b * weave); w = np.where((np.floor(a * weave / np.pi) + np.floor(b * weave / np.pi)) % 2 > 0, np.abs(u), np.abs(v))
        col = hx(base) * (0.78 + 0.22 * w + 0.28 * (n - 0.5))[:, None]
        if stripe: col = mix(col, hx(stripe) * (0.8 + 0.2 * w)[:, None], ss(-0.05, 0.05, np.sin(c.attr[:, 1] * np.pi * 2 * sw)))
        fd = ss(0.5, 0.8, noise(P, 2.2, 4, 50)); col = mix(col, col * 0.6 + 0.28, fd * 0.35)
        return dict(c=grime(c, col, 0.12, dirt), h=w * 0.0005 + n * 0.003, r=0.93 + 0 * n, team=team + 0 * n)
    return f


sack = cloth_('#a48c62', weave=420, dirt=0.35)
linen = cloth_('#cdbf9f')


def rope(c):
    P = c.P.astype(float); t = c.attr[:, 0] * 1.0; ln = np.abs(np.sin((c.attr[:, 1] + c.L[:, 0] * 9 + c.L[:, 1] * 9 + c.L[:, 2] * 9) * np.pi * 3)); n = strands(P, c.flow.astype(float), 420, 0.04, 6, 2)
    return dict(c=mix(hx('#4c3a22'), hx('#b49765'), ln * 0.7 + n * 0.3), h=ln * 0.003, r=0.92 + 0 * n)


def earth(c):
    P = c.P.astype(float); col, d, r = boxmap(c, 'Ground054', 1.1, c.P, c.N); n = noise(P, 3, 5, 2); return dict(c=tint(col, 'Ground054', hx('#5a4632'), 1.0) * (0.75 + 0.5 * n[:, None]), h=(d - .5) * 0.03 + n * 0.02, r=0.95 + 0 * n)


def turf(c):
    P = c.P.astype(float); D = np.tile([0.3, 1.0, 0.2], (len(P), 1)); s = strands(P, D, 120, 0.08, 8, 3); n = noise(P, 2.2, 5, 2); m = noise(P, 9, 4, 12); col = mix(hx('#2f3a17'), hx('#7f8a42'), s * 0.6 + n * 0.45); col = mix(col, hx('#9b8a50') * (0.6 + 0.6 * s[:, None]), ss(0.5, 0.75, m) * 0.6)
    col = mix(col, hx('#4a3826') * (0.7 + 0.6 * s[:, None]), ss(0.62, 0.72, noise(P, 3.1, 4, 71)) * 0.7); return dict(c=col, h=s * 0.018 + m * 0.02, r=0.95 + 0 * n)


def bone_(base='#d8c9a6', dark='#6e5a3b', team=0):
    def f(c):
        P = (c.P + seedoff(c)).astype(float); s = strands(P, c.flow.astype(float), 70, 0.4, 14, 3); n = noise(P, 4, 5, 6); p = cells(P, 95, 4); pit = ss(0.32, 0.1, p[:, 0]) * ss(0.5, 0.65, n)
        col = mix(hx(dark), hx(base), 0.35 + 0.45 * s + 0.6 * (n - 0.3)); cr = ss(0.24, 0.1, s) * ss(0.4, 0.55, n); col = mix(col, hx('#2f2417'), np.maximum(cr * 0.8, pit * 0.7)); mo = ss(0.6, 0.72, noise(P, 3, 5, 33)) * 0.5; col = mix(col, hx('#5d6534'), mo * 0.7)
        return dict(c=grime(c, col, 0.3, 0.6), h=s * 0.004 - cr * 0.006 - pit * 0.004 + n * 0.01, r=0.7 + 0.15 * n)
    return f


bone = bone_()


def leather(c):
    col, d, r = boxmap(c, 'Leather030', 0.3); P = c.P.astype(float); n = noise(P, 7, 4, 3); return dict(c=grime(c, tint(col, 'Leather030', hx('#5d4029'), 1.1) * (0.75 + 0.5 * n[:, None]), .1, .4), h=(d - .5) * 0.002 + n * 0.003, r=0.7 + 0 * n)


def black(c): return dict(c=np.tile(hx('#0b0806'), (len(c.P), 1)), h=0, r=0.95)
def eye_(col='#1c100a', r=0.07): return lambda c: dict(c=np.tile(hx(col), (len(c.P), 1)), h=0, r=r)


# ------------------------------------------------------------------ hair
def fur(colour, fine=420, length=0.03, clump=0.012, r=0.86, shag=1.0):
    """colour(P, N, n) -> sRGB. strands follow c.flow"""
    def f(c):
        P = c.P.astype(float); D = c.flow.astype(float); j = noise(P, 9, 2, 88)[:, None] - 0.5; k = noise(P + 5, 9, 2, 99)[:, None] - 0.5; side = np.cross(D, c.N); D = D + side * j * 0.9 + np.asarray(c.N) * 0; D /= np.linalg.norm(D, axis=1, keepdims=True) + 1e-9
        s = strands(P, D, fine, length, 12, 3); s2 = strands(P, D, fine * 0.3, length * 2, 12, 13); n = noise(P, 7, 4, 5); base = colour(P, c.N, n)
        col = base * (0.62 + 0.42 * s + 0.26 * s2)[:, None]; col = mix(col, base * 1.22 + 0.03, ss(0.78, 1.0, s) * 0.5); col = col * (0.72 + 0.28 * ss(0.1, 0.7, c.ao))[:, None]
        return dict(c=col, h=(s * 0.0014 + s2 * 0.003) * shag, r=r + 0.08 * (1 - s))
    return f


def plumage(colour, size=.018, r=.75, k_=.10):
    """small overlapping body feathers"""
    def f(c):
        P = c.P.astype(float); D = c.flow.astype(float); q = P - D * (P * D).sum(1, keepdims=True) * .45; k = cells(q + (noise(P, 60, 2, 9)[:, None] - .5) * .006, 1 / size, 12); s = strands(P, D, 700, .014, 8, 3); n = noise(P, 7, 4, 5); base = colour(P, c.N, n); e = ss(0, .22, k[:, 1])
        col = base * (.88 - k_ + k_ * e + .22 * s + .16 * (k[:, 2] - .5))[:, None] * (.72 + .28 * ss(.1, .7, c.ao))[:, None]; return dict(c=col, h=(1 - k[:, 0]) * .0011 * e + s * .0004, r=r + .08 * (1 - s))
    return f


def horn_(a='#3a2f26', b='#a8946f'):
    def f(c):
        t = c.attr[:, 0]; P = c.P.astype(float); rg = np.sin(t * 70 + noise(P, 40, 2, 3) * 5); return dict(c=mix(hx(a), hx(b), t * 0.8 + rg * 0.08), h=rg * 0.0015, r=0.5 + 0 * t)
    return f
def hoof(c): n = noise(c.P.astype(float), 60, 3, 3); return dict(c=hx('#221b16') * (0.7 + 0.7 * n[:, None]), h=n * 0.001, r=0.45 + 0 * n)
def nose(c): n = cells(c.P.astype(float), 330, 3)[:, 0]; return dict(c=hx('#1a1412') * (0.7 + 0.6 * n[:, None]), h=n * 0.0008, r=0.35 + 0 * n)
