"""Procedural PBR atlas (original work, no third-party sources): albedo, normal (GL), ORM.
Each material paints (rgb, height, rough, metal) into its atlas rectangle."""
import numpy as np
from scipy import ndimage as ndi
from PIL import Image, ImageDraw, ImageFilter
from atlas import RECTS, W as AW, H as AH, PAD as APAD
import os
HERO = os.environ.get('HERO_TEX') == '1'

PAL = {
    # one colour set: deep natural indigo cloth (faded, hem dirt), no red; skin, wood, iron, lacquer stay unsaturated
    1: dict(lacquer=(34, 30, 30), lacing=(52, 44, 38), kimono=(40, 60, 124), hakama=(32, 48, 108), tsuka=(30, 27, 30), banner=(78, 120, 204),
            cord=(150, 136, 108), brass=(150, 132, 90), wear=0.55, face_age=1, beard=False, tabi=(84, 74, 60), leather=(92, 62, 40), seed=11, skin=(188, 138, 100), expr='shout', paint_eyes=False),
    2: dict(lacquer=(30, 33, 40), lacing=(46, 42, 40), kimono=(72, 96, 146), hakama=(28, 42, 94), tsuka=(60, 44, 32), banner=(72, 112, 196),
            cord=(140, 128, 104), brass=(146, 130, 92), wear=0.8, face_age=0, beard=False, tabi=(92, 84, 70), leather=(84, 62, 46), seed=22, skin=(206, 158, 120), expr='snarl', paint_eyes=False),
    4: dict(lacquer=(36, 30, 28), lacing=(66, 54, 42), kimono=(62, 76, 112), hakama=(44, 56, 92), tsuka=(54, 38, 28), banner=(74, 116, 200),
            cord=(148, 130, 100), brass=(150, 132, 90), wear=0.9, face_age=2, beard=True, tabi=(70, 60, 48), leather=(76, 54, 38), seed=44, skin=(176, 124, 90), expr='hero_shout', hero=True, paint_eyes=False),
    3: dict(lacquer=(48, 38, 32), lacing=(60, 50, 40), kimono=(30, 44, 100), hakama=(58, 80, 130), tsuka=(62, 40, 28), banner=(84, 126, 210),
            cord=(158, 142, 112), brass=(150, 132, 90), wear=0.7, face_age=2, beard=True, tabi=(76, 66, 54), leather=(70, 50, 36), seed=33, skin=(168, 118, 84), expr='grim', paint_eyes=False),
}


def fbm(h, w, rng, base=4, octs=5, gain=0.5):
    out = np.zeros((h, w))
    amp, tot = 1.0, 0.0
    for o in range(octs):
        gh, gw = max(2, int(base * 2 ** o * h / 512)), max(2, int(base * 2 ** o * w / 512))
        g = rng.random((gh, gw))
        out += amp * ndi.zoom(g, (h / gh, w / gw), order=3, mode='reflect')[:h, :w]
        tot += amp
        amp *= gain
    out /= tot
    return (out - out.min()) / (np.ptp(out) + 1e-9)


def blur(a, s):
    return ndi.gaussian_filter(a, s)


def mix(a, b, m):
    return a * (1 - m[..., None]) + b * m[..., None]


def col(c):
    return np.array(c, float) / 255.0


def lin_grad(h, w, vertical=True):
    return np.tile(np.linspace(0, 1, h)[:, None], (1, w)) if vertical else np.tile(np.linspace(0, 1, w)[None], (h, 1))


class Tile:
    def __init__(self, rgb, height, rough, metal):
        self.rgb, self.height, self.rough, self.metal = rgb, height, rough, metal


def base_tile(h, w, c, rough=0.7, metal=0.0):
    return np.ones((h, w, 3)) * col(c), np.zeros((h, w)), np.full((h, w), rough), np.full((h, w), metal)


def scratches(h, w, rng, n, length, strength=1.0, vertical=False):
    im = Image.new('L', (w, h), 0)
    d = ImageDraw.Draw(im)
    for _ in range(n):
        x, y = rng.random() * w, rng.random() * h
        a = rng.normal(0 if not vertical else np.pi / 2, 0.35)
        l = length * (0.4 + rng.random())
        d.line([(x, y), (x + np.cos(a) * l, y + np.sin(a) * l)], fill=int(120 + 135 * rng.random()), width=1)
    return np.asarray(im, float) / 255.0 * strength


import os, functools
SCAN_DIR = os.environ.get('SCAN_DIR', '/tmp/scan')


@functools.lru_cache(maxsize=None)
def _scan(sid, kind):
    f = f'{SCAN_DIR}/{sid}/{sid}_2K-JPG_{kind}.jpg'
    return np.asarray(Image.open(f).convert('RGB' if kind in ('Color', 'NormalGL') else 'L'), float) / 255.0


def scan_crop(sid, kind, h, w, ox=0, oy=0):
    a = _scan(sid, kind)
    H, W = a.shape[:2]
    yi = (np.arange(h) + oy) % H
    xi = (np.arange(w) + ox) % W
    return a[yi][:, xi]


def paint_scan_cloth(P, h, w, rng, c, sid='Fabric062', dirt_bottom=0.0, stripes=0, tint_mix=1.0, gain=1.0):
    """Photoscanned CC0 weave (detail only) tinted to colour c; matte."""
    ox, oy = int(rng.integers(0, 1500)), int(rng.integers(0, 1500))
    lum = scan_crop(sid, 'Color', h, w, ox, oy).mean(-1)
    lum = lum / (blur(lum, 25) + 1e-3)                    # high-pass ratio: weave detail around 1
    lum = np.clip(1 + (lum - 1) * (0.7 if sid == 'Fabric062' else 1.1), 0.6, 1.5)
    ht = scan_crop(sid, 'Displacement', h, w, ox, oy)
    ro = np.clip(scan_crop(sid, 'Roughness', h, w, ox, oy) * 0.15 + 0.78, 0.78, 0.95)
    low = fbm(h, w, rng, 3, 4)
    yy = np.linspace(0, 1, h)[:, None] * np.ones((1, w))
    shade = 0.90 + 0.18 * low
    shade = shade * (1 - 0.30 * dirt_bottom * np.clip((yy - 0.72) / 0.28, 0, 1))
    if stripes:
        xx = np.linspace(0, 1, w)[None, :] * np.ones((h, 1))
        shade = shade * (1 - 0.18 * (np.sin(xx * np.pi * 2 * stripes) > 0.82))
    rgb = col(c) * (lum * shade * gain)[..., None]
    fade = np.clip((fbm(h, w, rng, 9, 4) - 0.6) * 3.0, 0, 1) * 0.55 * P.get('wear', 0.5)   # sun/wash fading
    rgb = mix(rgb, np.clip(rgb * 1.4 + 0.035, 0, 1), fade)
    return rgb, ht * 1.2, ro, np.zeros((h, w))


def paint_scan_metal(P, h, w, rng, c=(104, 104, 108)):
    ox, oy = int(rng.integers(0, 1500)), int(rng.integers(0, 1500))
    lum = scan_crop('Metal032', 'Color', h, w, ox, oy).mean(-1)
    lum = lum / (blur(lum, 40) + 1e-3)
    rust = np.clip(fbm(h, w, rng, 4, 5) - 0.55, 0, 1) * 1.6
    rgb = col(c) * np.clip(lum, 0.6, 1.4)[..., None]
    rgb = mix(rgb, col((112, 66, 40)), np.clip(rust, 0, 0.7))
    ro = np.clip(scan_crop('Metal032', 'Roughness', h, w, ox, oy) * 0.6 + 0.3, 0.3, 0.85)
    me = np.clip(0.85 - rust * 0.7, 0.1, 0.9)
    return rgb, scan_crop('Metal032', 'Displacement', h, w, ox, oy) * 0.6, ro, me


def paint_scan_leather(P, h, w, rng):
    ox, oy = int(rng.integers(0, 1500)), int(rng.integers(0, 1500))
    lum = scan_crop('Leather011', 'Color', h, w, ox, oy).mean(-1)
    lum = lum / (blur(lum, 25) + 1e-3)
    rgb = col(P['leather']) * np.clip(1 + (lum - 1) * 1.4, 0.5, 1.5)[..., None] * (0.88 + 0.2 * fbm(h, w, rng, 4, 4))[..., None]
    ro = np.clip(scan_crop('Leather011', 'Roughness', h, w, ox, oy) * 0.5 + 0.35, 0.4, 0.9)
    return rgb, scan_crop('Leather011', 'Displacement', h, w, ox, oy), ro, np.zeros((h, w))


# --------------------------------------------------------------------------- painters
def paint_lacquer(P, h, w, rng, lame=False):
    rgb, ht, ro, me = base_tile(h, w, P['lacquer'], 0.32, 0.0)
    mott = fbm(h, w, rng, 3, 5)
    rgb = rgb * (0.80 + 0.45 * mott[..., None])
    # warm brown tint in highlights of lacquer
    rgb = rgb + col((20, 11, 6)) * blur(mott, 6)[..., None] * 0.6
    wear = P['wear']
    wmask = (fbm(h, w, rng, 6, 5) > 1 - 0.20 * wear) * 1.0
    wmask = blur(wmask, 1.2)
    sc = scratches(h, w, rng, int(260 * wear), 70, 1.0)
    sc = blur(sc, 0.6)
    iron = col((88, 84, 80))
    rgb = mix(rgb, iron, np.clip(wmask * 0.8 + sc * 0.55, 0, 1))
    ro = np.where(wmask + sc > 0.4, 0.62, ro) + 0.1 * mott
    me = np.clip(wmask * 0.7 + sc * 0.5, 0, 1) * 0.8
    ht = -0.6 * (wmask + sc * 0.5) + 0.15 * blur(mott, 3)
    # dents
    dn = fbm(h, w, rng, 3, 3)
    ht += 0.4 * dn
    # dirt near bottom of tile
    return rgb, ht, ro, me


def paint_lace(P, h, w, rng, c=None, cross=True):
    c = col(c if c is not None else P['lacing'])
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    p = 16.0
    # diamond (hishi-toji) braid
    d1 = np.abs(((xx + yy) % p) - p / 2) / (p / 2)
    d2 = np.abs(((xx - yy) % p) - p / 2) / (p / 2)
    braid = np.minimum(d1, d2)
    bump = 1 - braid
    rgb = np.ones((h, w, 3)) * c
    mott = fbm(h, w, rng, 4, 4)
    rgb = rgb * (0.78 + 0.35 * mott[..., None]) * (0.62 + 0.55 * bump[..., None])
    rgb = rgb * (0.85 + 0.15 * (rng.random((h, w)))[..., None])
    ht = bump * 1.0 + 0.2 * (rng.random((h, w)))
    ro = np.full((h, w), 0.55)
    me = np.zeros((h, w))
    dirt = blur(fbm(h, w, rng, 6, 4), 2)
    rgb = rgb * (1 - 0.30 * (dirt[..., None] > 0.62) * 0.8)
    return rgb, ht, ro, me


def paint_lame(P, h, w, rng):
    """plate in the middle, braided lacing top and bottom."""
    rgb, ht, ro, me = paint_lacquer(P, h, w, rng, True)
    lr, lh, lro, lme = paint_lace(P, h, w, rng)
    band = 0.075
    yv = np.linspace(0, 1, h)
    m = np.clip((np.maximum(band - yv, yv - (1 - band))) * 40 + 0.5, 0, 1)
    m2 = np.tile(m[:, None], (1, w))
    # rivet row (kozane studs) just inside the lacing
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    rv = np.zeros((h, w))
    for yc in (h * 0.28, h * 0.72):
        for xc in np.arange(8, w, 22):
            rv = np.maximum(rv, np.clip(1 - np.hypot(xx - xc, yy - yc) / 3.5, 0, 1))
    rgb = mix(rgb, lr * 0.9, m2)
    ht = ht * (1 - m2) + lh * m2 + rv * 0.8
    ro = ro * (1 - m2) + lro * m2
    me = me * (1 - m2)
    rgb = mix(rgb, col((150, 122, 80)), rv * 0.8 * (1 - m2))
    # dark gap between lacing and plate
    edge = np.exp(-((np.abs(yv - band)) * h / 3.0) ** 2) + np.exp(-((np.abs(yv - (1 - band))) * h / 3.0) ** 2)
    rgb = rgb * (1 - 0.5 * np.tile(edge[:, None], (1, w))[..., None])
    return rgb, ht, ro, me


def paint_cloth(P, h, w, rng, c, weave=5.0, fold=True, dirt_bottom=0.0, stripes=0, vertical=True, wear_knee=False):
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    thread = (np.sin(2 * np.pi * xx / weave) * np.sin(2 * np.pi * yy / weave))
    thr2 = 0.5 + 0.5 * np.sin(2 * np.pi * (xx + yy * 0.5) / weave)
    big = fbm(h, w, rng, 3, 5)
    rgb = np.ones((h, w, 3)) * col(c)
    rgb = rgb * (0.80 + 0.35 * big[..., None]) * (0.93 + 0.07 * thread[..., None])
    ht = 0.35 * thread + 0.15 * thr2
    if fold:
        f = fbm(h, w, rng, 2, 4)
        # long soft fold shading
        fo = np.sin((xx / w * (7 if vertical else 2) + f * 3.0) * 2 * np.pi)
        rgb = rgb * (0.88 + 0.12 * fo[..., None])
        ht = ht + 0.8 * fo * 0.4
    if stripes:
        s = np.sin(xx / w * stripes * 2 * np.pi + 1.0 * fbm(h, w, rng, 3, 3))
        sm = np.clip(s * 3 - 1.8, 0, 1)
        rgb = rgb * (1 - 0.18 * sm[..., None])
        ht = ht + 0.5 * sm
    mild = fbm(h, w, rng, 12, 4)
    rgb = rgb * (0.92 + 0.12 * mild[..., None])
    yv = lin_grad(h, w)
    if dirt_bottom:
        dm = np.clip((yv - (1 - dirt_bottom)) / dirt_bottom, 0, 1) ** 1.5 * (0.5 + 0.7 * mild)
        rgb = mix(rgb, col((78, 62, 44)), dm * 0.6)
    # patches / mends
    pm = (fbm(h, w, rng, 5, 3) > 0.76) * 1.0
    pm = blur(pm, 1.0)
    rgb = mix(rgb, rgb * 0.82 + 0.03, pm * 0.7)
    # fading lighter along worn zones
    wornm = blur((fbm(h, w, rng, 8, 4) > 0.7) * 1.0, 3) * P['wear']
    rgb = mix(rgb, np.clip(rgb * 1.25 + 0.04, 0, 1), wornm * 0.5)
    ro = np.full((h, w), 0.88) - 0.05 * big
    me = np.zeros((h, w))
    return rgb, ht, ro, me


def paint_skin(P, h, w, rng):
    rgb = np.ones((h, w, 3)) * col(P['skin'])
    m = fbm(h, w, rng, 5, 5)
    rgb = rgb * (0.88 + 0.22 * m[..., None])
    rgb = rgb + col((22, 4, 0)) * blur(fbm(h, w, rng, 8, 3), 4)[..., None] * 0.5
    pores = rng.random((h, w))
    ht = 0.25 * pores + 0.4 * m
    # scars / veins
    sc = scratches(h, w, rng, 30, 60, 0.25)
    rgb = rgb * (1 - 0.15 * sc[..., None])
    ro = np.full((h, w), 0.58) - 0.1 * m
    me = np.zeros((h, w))
    return rgb, ht, ro, me


def paint_face(P, h, w, rng):
    rgb, ht, ro, me = paint_skin(P, h, w, rng)
    SS = 4
    W, H = w * SS, h * SS
    im = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    px = lambda x, y: ((0.5 + x / 0.20) * W, (0.5 - y / 0.27) * H)

    def ell(cx, cy, rx, ry, fill):
        a = px(cx - rx, cy + ry); b = px(cx + rx, cy - ry)
        d.ellipse([a, b], fill=fill)
    age = P['face_age']
    skin = P['skin']
    # soft shading layers drawn first on a separate layer
    sh = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    ds = ImageDraw.Draw(sh)
    def sell(cx, cy, rx, ry, fill):
        a = px(cx - rx, cy + ry); b = px(cx + rx, cy - ry)
        ds.ellipse([a, b], fill=fill)
    # brow-socket shadow, under-eye, nose side shadows, cheek warmth, chin shade
    for sx in (-1, 1):
        sell(sx * 0.034, 0.014, 0.032, 0.020, (80, 44, 36, 150))
        sell(sx * 0.034, -0.012, 0.028, 0.010, (110, 60, 50, 55))
        sell(sx * 0.052, -0.040, 0.020, 0.020, (200, 80, 70, 50))
        sell(sx * 0.016, -0.030, 0.007, 0.012, (70, 35, 30, 90))
        sell(sx * 0.07, -0.02, 0.02, 0.07, (60, 35, 28, 70))
    sell(0, -0.036, 0.014, 0.006, (60, 30, 25, 110))
    sell(0, -0.095, 0.03, 0.012, (70, 40, 30, 60))
    # forehead hairline / hair
    hair = (22, 18, 16, 255) if age != 1 else (60, 58, 56, 255)
    d.rectangle([0, 0, W, px(0, 0.058)[1]], fill=hair)
    for sx in (-1, 1):
        d.polygon([px(sx * 0.07, 0.058), px(sx * 0.098, 0.058), px(sx * 0.098, -0.01), px(sx * 0.082, 0.0)], fill=hair)
    # eyes: sclera, iris, lid lines (the hero's real eyes are modelled, so nothing is painted there)
    PE = P.get('paint_eyes', True)
    de = d if PE else ImageDraw.Draw(Image.new('RGBA', (8, 8)))
    ele = ell if PE else (lambda *a, **k: None)
    for sx in (-1, 1):
        ex = sx * 0.033
        de.polygon([px(ex - sx * 0.013, 0.0), px(ex, 0.0072), px(ex + sx * 0.013, 0.001), px(ex, -0.0050)], fill=(222, 214, 200, 255))
        ele(ex + sx * 0.0005, 0.0008, 0.0050, 0.0052, (38, 24, 18, 255))
        ele(ex + sx * 0.0005, 0.0008, 0.0022, 0.0022, (8, 6, 6, 255))
        ele(ex - sx * 0.0012, 0.0030, 0.0009, 0.0009, (250, 250, 250, 220))
        de.line([px(ex - sx * 0.0135, 0.0004), px(ex, 0.0074), px(ex + sx * 0.0135, 0.0012)], fill=(25, 15, 12, 255), width=int(1.8 * SS))
        de.line([px(ex - sx * 0.012, -0.0004), px(ex, -0.0055), px(ex + sx * 0.0125, 0.0004)], fill=(80, 45, 38, 200), width=int(1.2 * SS))
        # heavy upper lid (eyes half closed, not staring); battle faces narrow further
        lidy = {'calm': 0.0014, 'shout': 0.0006, 'hero_shout': 0.0006, 'snarl': 0.0000, 'grim': 0.0003}[P.get('expr', 'calm')]
        sk = tuple(int(v * 0.80) for v in skin) + (255,)
        de.polygon([px(ex - sx * 0.0140, 0.0006), px(ex - sx * 0.007, 0.0070), px(ex + sx * 0.007, 0.0072), px(ex + sx * 0.0140, 0.0014),
                   px(ex + sx * 0.0125, 0.0003), px(ex, lidy), px(ex - sx * 0.0125, -0.0004)], fill=sk)
        de.line([px(ex - sx * 0.0125, -0.0004), px(ex, lidy), px(ex + sx * 0.0125, 0.0000)], fill=(25, 15, 12, 255), width=int(2.0 * SS))
        # eyebrow
        xp = P.get('expr', 'calm')
        dyi, dym, dyo, bw_ = {'calm': (0, 0, 0, 3.4), 'shout': (-0.0090, -0.0050, 0.0010, 4.6), 'hero_shout': (-0.0090, -0.0050, 0.0010, 4.6), 'snarl': (-0.0110, -0.0060, 0.0, 4.8), 'grim': (-0.0045, -0.0040, -0.0020, 4.4)}[xp]
        br = [px(sx * 0.014, 0.0245 + dyi), px(sx * 0.030, 0.0315 + dym), px(sx * 0.050, 0.0285 + dyo), px(sx * 0.058, 0.0205 + dyo)]
        bm = [(sx * 0.014, 0.0245 + dyi), (sx * 0.030, 0.0315 + dym), (sx * 0.050, 0.0285 + dyo), (sx * 0.058, 0.0205 + dyo)]
        brng = np.random.default_rng(P['seed'] + 17 + (3 if sx > 0 else 0))
        seg = np.array(bm); cum = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(seg, axis=0), axis=1))]); cum /= cum[-1]
        hc = (20, 15, 12) if age != 1 else (84, 80, 76)
        thick = (0.0042 if age else 0.0032) * (bw_ / 4.0)
        for _ in range(520):
            tt = brng.random()
            bx = np.interp(tt, cum, seg[:, 0]); by = np.interp(tt, cum, seg[:, 1])
            tx = np.interp(min(tt + 0.05, 1), cum, seg[:, 0]) - np.interp(max(tt - 0.05, 0), cum, seg[:, 0]); ty = np.interp(min(tt + 0.05, 1), cum, seg[:, 1]) - np.interp(max(tt - 0.05, 0), cum, seg[:, 1])
            tl = np.hypot(tx, ty) + 1e-9; tx, ty = tx / tl, ty / tl
            off = (brng.random() - 0.5) * thick * (1.0 - 0.55 * tt)
            x0, y0 = bx - ty * off, by + tx * off
            ln = brng.uniform(0.0035, 0.0070)
            ang = brng.uniform(-0.35, 0.35) + (0.5 if tt < 0.4 else 0.0)
            ca, sa = np.cos(ang), np.sin(ang)
            x1, y1 = x0 + (tx * ca - ty * sa) * ln, y0 + (tx * sa + ty * ca) * ln
            g = int(brng.uniform(0.7, 1.35) * 20) if age != 1 else int(brng.uniform(60, 120))
            d.line([px(x0, y0), px(x1, y1)], fill=(hc[0] + g // 3, hc[1] + g // 4, hc[2] + g // 5, int(brng.uniform(150, 245))), width=max(1, int(brng.uniform(0.7, 1.3) * SS)))
        if xp != 'calm':   # shadow under the pulled-down brow, glabella furrow
            sell(sx * 0.030, 0.0195 + dym, 0.026, 0.006, (30, 14, 10, 120))
            d.line([px(sx * 0.008, 0.030), px(sx * 0.010, 0.0185)], fill=(90, 50, 40, 190), width=int(1.6 * SS))
    # nose: nostrils, nose line
    for sx in (-1, 1):
        ell(sx * 0.0075, -0.0335, 0.0040, 0.0025, (50, 22, 20, 230))
        if not P.get('hero'):
            d.line([px(sx * 0.010, -0.002), px(sx * 0.014, -0.022), px(sx * 0.0125, -0.0300)], fill=(150, 90, 70, 120), width=2 * SS)
    # mouth
    xp = P.get('expr', 'calm')
    if xp in ('shout', 'hero_shout'):      # mouth open in a roar: dark cavity, top teeth, tongue, stretched lips
        ell(0, -0.0585, 0.0235, 0.0165, (150, 70, 62, 255))
        ell(0, -0.0600, 0.0195, 0.0130, (34, 8, 10, 255))
        trng = np.random.default_rng(P['seed'] + 3)
        if xp == 'shout':
            xk = -0.0165
            while xk < 0.0165:
                wd = trng.uniform(0.0020, 0.0042); bt = -0.0572 + trng.uniform(-0.0010, 0.0006); g = int(trng.uniform(176, 214))
                d.polygon([px(xk, -0.0508), px(xk + wd, -0.0508), px(xk + wd * 0.9, bt), px(xk + wd * 0.1, bt - 0.0004)], fill=(g, g - 12, g - 44, 255))
                d.line([px(xk + wd, -0.0508), px(xk + wd * 0.95, bt)], fill=(70, 50, 40, 230), width=SS)
                xk += wd + trng.uniform(0.0, 0.0006)
        ell(0, -0.0660, 0.0120, 0.0055, (170, 70, 70, 255))
        d.line([px(-0.0235, -0.0585), px(0, -0.0470), px(0.0235, -0.0585)], fill=(90, 40, 36, 255), width=int(1.4 * SS))
        for sx in (-1, 1):
            d.line([px(sx * 0.014, -0.034), px(sx * 0.030, -0.052)], fill=(110, 60, 50, 200), width=int(1.6 * SS))
    elif xp == 'snarl':    # teeth bared and clenched
        d.polygon([px(-0.0215, -0.0525), px(0.0215, -0.0525), px(0.0235, -0.0618), px(-0.0235, -0.0618)], fill=(70, 26, 26, 255))
        d.polygon([px(-0.0190, -0.0535), px(0.0190, -0.0535), px(0.0200, -0.0612), px(-0.0200, -0.0612)], fill=(222, 214, 190, 255))
        d.line([px(-0.0205, -0.0574), px(0.0205, -0.0574)], fill=(90, 70, 60, 255), width=int(1.4 * SS))
        for k in range(-5, 6):
            d.line([px(k * 0.0035, -0.0538), px(k * 0.0036, -0.0610)], fill=(130, 110, 90, 190), width=SS)
        d.line([px(-0.0235, -0.0522), px(0, -0.0500), px(0.0235, -0.0522)], fill=(90, 40, 36, 255), width=int(1.6 * SS))
        for sx in (-1, 1):
            d.line([px(sx * 0.012, -0.030), px(sx * 0.026, -0.044), px(sx * 0.028, -0.055)], fill=(110, 60, 50, 220), width=int(2.0 * SS))
            d.line([px(sx * 0.006, -0.026), px(sx * 0.018, -0.030)], fill=(110, 60, 50, 160), width=int(1.4 * SS))
    elif xp == 'grim':     # jaw set, thin lips pulled down at the corners
        d.line([px(-0.022, -0.0610), px(-0.012, -0.0568), px(0, -0.0560), px(0.012, -0.0568), px(0.022, -0.0610)], fill=(60, 26, 24, 255), width=int(2.2 * SS))
        ell(0, -0.0625, 0.013, 0.0030, (130, 72, 64, 200))
        for sx in (-1, 1):
            d.line([px(sx * 0.014, -0.034), px(sx * 0.026, -0.050), px(sx * 0.030, -0.063)], fill=(100, 56, 46, 200), width=int(1.8 * SS))
            d.line([px(sx * 0.030, -0.075), px(sx * 0.020, -0.088)], fill=(100, 56, 46, 140), width=int(1.4 * SS))
        for fy in (0.043, 0.049):
            d.line([px(-0.030, fy), px(-0.010, fy + 0.002), px(0.010, fy + 0.002), px(0.030, fy)], fill=(100, 62, 50, 120), width=SS)
    else:
        d.line([px(-0.021, -0.0555), px(-0.008, -0.0575), px(0, -0.0560), px(0.008, -0.0575), px(0.021, -0.0555)], fill=(70, 30, 28, 255), width=int(1.6 * SS))
        ell(0, -0.0610, 0.016, 0.0042, (150, 80, 70, 210))
        ell(0, -0.0525, 0.012, 0.0030, (160, 88, 76, 200))
    # beard / moustache / stubble
    if P['beard']:
        # moustache and beard as many short hair strokes over a soft shadow, not flat polygons
        sell(0, -0.095, 0.034, 0.034, (40, 34, 32, 70))
        sell(0, -0.0485, 0.020, 0.006, (40, 34, 32, 90))
        hr = np.random.default_rng(P['seed'] + 5)
        for _ in range(9000):
            y = -hr.uniform(0.044, 0.130)
            half = 0.026 + (0.040 - 0.026) * np.clip((-y - 0.044) / 0.071, 0, 1) if -y < 0.115 else 0.040 * (1 - (-y - 0.115) / 0.02)
            x = hr.uniform(-1, 1) * half
            if (0.0480 < -y < 0.0740 and abs(x) < 0.026 and P.get('expr') in ('shout', 'snarl', 'hero_shout')) or (-0.0595 < y < -0.0500 and abs(x) < 0.019):
                continue
            if -y > 0.052 and -y < 0.070 and abs(x) < 0.030 and hr.random() < 0.55:
                continue
            g = int(hr.uniform(26, 78)); a = int(hr.uniform(120, 230))
            d.line([px(x, y), px(x + hr.uniform(-0.002, 0.002), y - hr.uniform(0.003, 0.007))], fill=(g, g - 3, g - 5, a), width=max(1, int(0.9 * SS)))
        for _ in range(900):
            x = hr.uniform(-0.024, 0.024); y = -hr.uniform(0.0435, 0.0525)
            g = int(hr.uniform(20, 50))
            d.line([px(x, y), px(x + hr.uniform(-0.003, 0.003), y - 0.004)], fill=(g, g, g, 230), width=max(1, int(1.1 * SS)))
    elif age == 0:
        sell(0, -0.075, 0.042, 0.032, (30, 22, 20, 60))
    if age == 1:
        for sx in (-1, 1):
            d.line([px(sx * 0.014, -0.013), px(sx * 0.03, -0.024)], fill=(120, 80, 62, 140), width=SS)
            d.line([px(sx * 0.022, -0.045), px(sx * 0.03, -0.060)], fill=(120, 80, 62, 130), width=SS)
    if age == 2:
        d.line([px(0.048, 0.022), px(0.036, -0.014)], fill=(150, 80, 72, 200), width=int(1.2 * SS))   # scar
    if P.get('hero'):
        crng = np.random.default_rng(P['seed'] + 9)
        for sx in (-1, 1):
            for k in range(5):
                a0 = np.radians(-30 + k * 26); L0 = crng.uniform(0.010, 0.017)
                x0 = sx * 0.0485; y0 = 0.001 + 0.0012 * (k - 2)
                d.line([px(x0, y0), px(x0 + sx * L0 * np.cos(a0), y0 + L0 * np.sin(a0))], fill=(96, 56, 46, 150), width=max(1, int(1.2 * SS)))
            for k in range(3):
                d.arc([px(sx * 0.033 - 0.014, -0.006 - 0.004 * k), px(sx * 0.033 + 0.014, -0.020 - 0.004 * k)], 20, 160, fill=(104, 62, 52, 90), width=max(1, SS))
        for fy in (0.044, 0.051, 0.058):
            d.line([px(-0.036, fy), px(-0.012, fy + 0.0025), px(0.012, fy + 0.0025), px(0.036, fy)], fill=(100, 60, 50, 110), width=max(1, int(1.3 * SS)))
        for _ in range(7000):
            x = crng.uniform(-0.074, 0.074); y = -crng.uniform(0.030, 0.150)
            ex_ = 0.040 + 0.020 * (y > -0.075)
            soft = np.clip((ex_ + 0.012 - abs(x)) / 0.022, 0, 1) * np.clip((-y - 0.030) / 0.022, 0, 1) * np.clip((0.130 + y) / 0.020, 0, 1)
            inside = crng.random() < soft and (y < -0.040 or abs(x) > 0.03)
            if not inside or (abs(x) < 0.02 and -0.058 < y < -0.040) or (abs(x) < 0.026 and -0.075 < y < -0.050):
                continue
            g = int(crng.uniform(34, 70))
            d.line([px(x, y), px(x + crng.uniform(-0.0012, 0.0012), y - crng.uniform(0.0015, 0.0035))], fill=(g, g - 4, g - 6, int(crng.uniform(70, 150))), width=max(1, int(0.8 * SS)))
    if P.get('hero'):
        mrng = np.random.default_rng(P['seed'] + 77)
        for _ in range(90):   # dried mud: flecks and a few crusts, heavier low and on the right (windward) cheek
            cx = mrng.normal(0.018, 0.045); cy = -abs(mrng.normal(0.045, 0.045)) + 0.02
            for _k in range(mrng.integers(2, 9)):
                x = cx + mrng.normal(0, 0.004); y = cy + mrng.normal(0, 0.004); r = mrng.uniform(0.0006, 0.0022)
                g = int(mrng.uniform(48, 92))
                ell(x, y, r, r * mrng.uniform(0.6, 1.0), (g, int(g * 0.8), int(g * 0.6), int(mrng.uniform(170, 235))))
        for (cx, cy, ang, ln) in ((0.045, 0.012, 1.2, 0.011), (-0.030, -0.052, 0.4, 0.008), (0.022, 0.040, 2.0, 0.009), (-0.050, -0.030, 1.7, 0.007), (0.012, -0.100, 0.1, 0.010)):
            p0 = (cx - np.cos(ang) * ln / 2, cy - np.sin(ang) * ln / 2); p1 = (cx + np.cos(ang) * ln / 2, cy + np.sin(ang) * ln / 2)
            d.line([px(*p0), px(*p1)], fill=(110, 30, 26, 235), width=max(1, int(1.4 * SS)))
            d.line([px(p0[0], p0[1] + 0.0013), px(p1[0], p1[1] + 0.0013)], fill=(214, 150, 130, 120), width=max(1, SS))
    sh = sh.filter(ImageFilter.GaussianBlur(5 * SS))
    full = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    full = Image.alpha_composite(full, sh)
    full = Image.alpha_composite(full, im.filter(ImageFilter.GaussianBlur(0.6)))
    full = full.resize((w, h), Image.LANCZOS)
    a = np.asarray(full, float) / 255.0
    al = a[..., 3:4]
    rgb = rgb * (1 - al) + a[..., :3] * al
    # edge columns forced to skin to avoid smear
    edge = np.clip(np.abs(np.linspace(-1, 1, w)) * 1.0 - 0.80, 0, 0.2) / 0.2
    rgb = rgb * (1 - edge[None, :, None] * 0.0)
    ht = ht * 0.5
    if P.get('hero'):
        prng = np.random.default_rng(P['seed'] + 21)
        pore = fbm(h, w, prng, 130, 3)
        pores = blur((pore > 0.72) * 1.0, 0.7 * w / 512.0)
        fine = fbm(h, w, prng, 260, 2)
        ht = ht + 0.55 * fine - 0.9 * pores
        rgb = rgb * (1 - 0.18 * pores[..., None]) * (0.96 + 0.08 * fine[..., None])
        yy, xx = np.mgrid[0:h, 0:w].astype(float)
        u = (xx / w - 0.5) * 0.20; v = (0.5 - yy / h) * 0.27 - 0.010
        zones = np.exp(-((u / 0.05) ** 2 + ((v - 0.055) / 0.05) ** 2)) + np.exp(-(((np.abs(u) - 0.045) / 0.02) ** 2 + ((v + 0.01) / 0.03) ** 2)) + np.exp(-((u / 0.012) ** 2 + ((v + 0.01) / 0.045) ** 2))
        sweat = np.clip(zones, 0, 1) * (0.5 + 0.7 * fbm(h, w, prng, 9, 4))
        ro = np.clip(ro + 0.26, 0, 1) * (1 - 0.30 * np.clip((sweat - 0.45) * 2.0, 0, 1))
        rgb = rgb * (1 - 0.10 * np.clip(sweat, 0, 1)[..., None])
        grime = np.clip(fbm(h, w, prng, 5, 5) * 1.6 - 0.75, 0, 1) * (0.4 + 0.6 * np.clip(-v / 0.12, 0, 1) + 0.3 * (np.abs(u) > 0.05))
        rgb = rgb * (1 - 0.35 * grime[..., None]) + col((64, 48, 36)) * 0.35 * grime[..., None]
    return rgb, ht, ro, me


def paint_metal(P, h, w, rng, c=(104, 104, 108), rust=0.35, rough=0.5):
    rgb, ht, ro, me = base_tile(h, w, c, rough, 0.85)
    m = fbm(h, w, rng, 4, 5)
    rgb = rgb * (0.75 + 0.5 * m[..., None])
    sc = blur(scratches(h, w, rng, 500, 90, 1.0), 0.5)
    rgb = mix(rgb, col((190, 190, 195)), sc * 0.5)
    r = blur((fbm(h, w, rng, 7, 5) > 1 - rust * 0.55) * 1.0, 2.0)
    rgb = mix(rgb, col((112, 62, 34)), r * 0.8)
    me = me * (1 - r * 0.8)
    ro = ro + r * 0.35 - sc * 0.15
    ht = -0.5 * r + 0.3 * m - 0.3 * sc
    return rgb, ht, ro, me


def paint_brass(P, h, w, rng):
    rgb, ht, ro, me = base_tile(h, w, P['brass'], 0.38, 1.0)
    m = fbm(h, w, rng, 4, 5)
    rgb = rgb * (0.78 + 0.4 * m[..., None])
    sc = blur(scratches(h, w, rng, 300, 60, 1.0), 0.5)
    rgb = mix(rgb, col((230, 205, 130)), sc * 0.4)
    d = blur((fbm(h, w, rng, 9, 4) > 0.78) * 1.0, 2)
    rgb = mix(rgb, col((90, 66, 28)), d * 0.5)
    return rgb, 0.2 * m - 0.3 * sc, ro + 0.2 * d, me * (1 - 0.3 * d)


def paint_leather(P, h, w, rng):
    rgb, ht, ro, me = base_tile(h, w, P['leather'], 0.6, 0.0)
    m = fbm(h, w, rng, 5, 5)
    rgb = rgb * (0.78 + 0.5 * m[..., None])
    grain = rng.random((h, w))
    grain = blur(grain, 1.2)
    grain = (grain - grain.min()) / np.ptp(grain)
    return rgb * (0.92 + 0.12 * grain[..., None]), grain * 0.6 + 0.2 * m, ro, me


def paint_hair(P, h, w, rng):
    rgb, ht, ro, me = base_tile(h, w, (22, 19, 18), 0.45, 0.0)
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    st = blur(rng.random((h, w)), (0.4, 5))
    st = (st - st.min()) / np.ptp(st)
    rgb = rgb * (0.5 + 1.4 * st[..., None])
    return rgb, st, ro - 0.1 * st, me


def paint_straw(P, h, w, rng):
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    p = 24.0
    wv = ((xx // (p / 2)) + (yy // (p / 2))) % 2
    sub = 0.5 + 0.5 * np.sin(2 * np.pi * np.where(wv > 0, xx, yy) / 4.0)
    base = col((192, 164, 96))
    rgb = np.ones((h, w, 3)) * base
    m = fbm(h, w, rng, 6, 5)
    rgb = rgb * (0.72 + 0.4 * m[..., None]) * (0.86 + 0.18 * sub[..., None]) * (0.86 + 0.14 * wv[..., None])
    return rgb, 0.6 * sub + 0.3 * wv, np.full((h, w), 0.9), np.zeros((h, w))


def paint_tsuka(P, h, w, rng):
    """rayskin pearls under diamond tsuka-ito wrap. u around, v along."""
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    pearl = blur(rng.random((h, w)), 0.9)
    rgb = np.ones((h, w, 3)) * col((205, 198, 180)) * (0.8 + 0.3 * pearl[..., None])
    ito = col(P['tsuka'])
    p = 64.0
    d1 = np.abs(((xx + yy) % p) - p / 2) / (p / 2)
    d2 = np.abs(((xx - yy) % p) - p / 2) / (p / 2)
    wrap = np.minimum(d1, d2) < 0.52          # wide ito bands, diamonds show rayskin
    wm = blur(wrap * 1.0, 0.8)
    wr = np.ones((h, w, 3)) * ito * (0.8 + 0.4 * blur(rng.random((h, w)), 1.5)[..., None])
    thread = 0.75 + 0.25 * np.sin((xx + yy) * 2 * np.pi / 5.0)
    wr = wr * thread[..., None]
    rgb = mix(rgb, wr, wm)
    ht = pearl * 0.5 * (1 - wm) + wm * (0.9 + 0.2 * np.sin((xx + yy) * 2 * np.pi / 5.0))
    ro = np.where(wm > 0.5, 0.75, 0.45)
    return rgb, ht, ro, np.zeros((h, w))


def paint_saya(P, h, w, rng):
    rgb, ht, ro, me = base_tile(h, w, (22, 20, 22), 0.22, 0.0)
    m = fbm(h, w, rng, 6, 4)
    rgb = rgb * (0.7 + 0.8 * m[..., None])
    sc = blur(scratches(h, w, rng, 120, 100, 1.0, vertical=False), 0.5)
    rgb = mix(rgb, col((70, 66, 66)), sc * 0.5)
    return rgb, 0.1 * m - 0.2 * sc, ro + 0.25 * sc, me


def paint_blade(P, h, w, rng):
    """w along blade length, h across the 6-segment section (see samurai.blade)."""
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    v = yy / h
    rgb = np.ones((h, w, 3)) * col((178, 184, 190))
    hada = blur(rng.random((h, w)), (6, 0.8))
    hada = (hada - hada.min()) / np.ptp(hada)
    rgb = rgb * (0.78 + 0.34 * hada[..., None])
    ro = np.full((h, w), 0.20)
    me = np.full((h, w), 1.0)
    ht = hada * 0.2
    seg = (v * 6).astype(int)
    segf = v * 6 - seg
    # seg0 mune (spine) darker, seg1/5 shinogi-ji bright, seg2/4 hira with hamon near edge, seg3 edge
    dark = col((120, 126, 134))
    rgb = np.where((seg == 0)[..., None], dark * (0.9 + 0.2 * hada[..., None]), rgb)
    for s, toward_edge in ((2, segf), (4, 1 - segf)):
        m = seg == s
        hamon_line = 0.62 + 0.10 * blur(fbm(h, w, rng, 40, 3), 1.0) * 1.0
        hm = np.clip((toward_edge - hamon_line) * 14 + 0.5, 0, 1)
        nie = (rng.random((h, w)) > 0.995) * 1.0
        milky = col((226, 230, 232))
        newrgb = mix(rgb, milky, hm * 0.85 * m)
        newrgb = newrgb + nie[..., None] * 0.15 * m[..., None]
        # dark steel in the body of the hira
        body = (1 - hm) * m
        newrgb = mix(newrgb, col((132, 140, 150)), body * 0.5)
        rgb = newrgb
        ro = np.where(m, 0.14 + 0.12 * hm, ro)
    rgb = np.where((seg == 3)[..., None], col((235, 238, 240)), rgb)
    return rgb, ht, ro, me


def paint_cord(P, h, w, rng):
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    tw = 0.5 + 0.5 * np.sin(2 * np.pi * (xx + yy * 0.7) / 9.0)
    rgb = np.ones((h, w, 3)) * col(P['cord']) * (0.6 + 0.55 * tw[..., None])
    rgb *= (0.85 + 0.3 * fbm(h, w, rng, 6, 3))[..., None]
    return rgb, tw, np.full((h, w), 0.6), np.zeros((h, w))


def paint_tabi(P, h, w, rng):
    rgb, ht, ro, me = paint_scan_cloth(P, h, w, rng, P['tabi'], 'Fabric045', 0.35)
    # wrapped leggings bands (kyahan): diagonal wraps along v
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    band = 0.5 + 0.5 * np.sin((yy / 22.0 + xx / w * 5.0) * 2 * np.pi * 0.5)
    rgb = rgb * (0.97 + 0.03 * band[..., None])
    ht = ht + 0.1 * band
    return rgb, ht, ro, me


def paint_eye(P, h, w, rng):
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    u = xx / w; v = yy / h
    n = fbm(h, w, rng, 10, 4)
    rgb = np.ones((h, w, 3)) * col((214, 204, 190)) * (0.88 + 0.16 * n[..., None])
    red = np.clip(fbm(h, w, rng, 18, 3) - 0.62, 0, 1) * 2.0
    rgb = rgb * (1 - 0.35 * red[..., None]) + col((150, 70, 60)) * 0.35 * red[..., None]
    r = np.hypot(u - 0.5, (v - 0.5) * 2.0)
    rim = np.clip((r - 0.12) / 0.05, 0, 1)
    iris_c = col((128, 88, 48)) * (0.55 + 0.9 * fbm(h, w, rng, 24, 3))[..., None]
    iris_c = iris_c * (1 - 0.55 * rim[..., None])
    rgb = np.where((r < 0.17)[..., None], iris_c, rgb)
    rgb = np.where((r < 0.065)[..., None], col((6, 5, 5)), rgb)
    return rgb, np.zeros((h, w)), np.full((h, w), 0.10), np.zeros((h, w))


def draw_crest(size=340):
    """Original crest: a ring with three leaves meeting in the centre (not a real clan mon). RGBA PIL image."""
    S4 = size * 4
    im = Image.new('L', (S4, S4), 0)
    d = ImageDraw.Draw(im)
    c = S4 / 2
    R = S4 * 0.48
    d.ellipse([c - R, c - R, c + R, c + R], fill=255)
    d.ellipse([c - R * 0.86, c - R * 0.86, c + R * 0.86, c + R * 0.86], fill=0)
    for k in range(5):
        a = np.radians(90 + 72 * k)
        ux, uy = np.cos(a), -np.sin(a)
        px, py = -uy, ux
        pts = []
        for tt in np.linspace(0, 1, 24):          # leaf outline: tip at 0.78R, widest at 0.4R
            w = np.sin(np.pi * tt) ** 0.8 * R * 0.17
            pts.append((c + ux * R * 0.78 * tt + px * w, c + uy * R * 0.78 * tt + py * w))
        for tt in np.linspace(1, 0, 24):
            w = np.sin(np.pi * tt) ** 0.8 * R * 0.17
            pts.append((c + ux * R * 0.78 * tt - px * w, c + uy * R * 0.78 * tt - py * w))
        d.polygon(pts, fill=255)
        d.line([(c, c), (c + ux * R * 0.74, c + uy * R * 0.74)], fill=0, width=int(S4 * 0.012))
    return im.resize((size, size), Image.LANCZOS)


def paint_banner(P, h, w, rng):
    rgb, ht, ro, me = paint_scan_cloth(P, h, w, rng, P.get('banner', P['lacing']), 'Fabric062', 0.15)
    crest = draw_crest(340).resize((227, 340), Image.LANCZOS)
    m = np.zeros((h, w))
    cx0, cy0 = int(w / 2 - 113), int(h / 2 - 170)
    ca = np.asarray(crest, float) / 255.0
    ys0, xs0 = max(cy0, 0), max(cx0, 0)
    ys1, xs1 = min(cy0 + 340, h), min(cx0 + 227, w)
    m[ys0:ys1, xs0:xs1] = ca[ys0 - cy0:ys1 - cy0, xs0 - cx0:xs1 - cx0]
    m = blur(m, 0.6)[..., None]
    rgb = rgb * (1 - m) + col((232, 224, 206)) * (0.88 + 0.16 * fbm(h, w, rng, 6, 3))[..., None] * m
    return rgb, ht - 0.3 * m[..., 0], ro, me


def paint_wood(P, h, w, rng):
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    g = 0.5 + 0.5 * np.sin(xx * 0.35 + 6 * fbm(h, w, rng, 3, 4))
    rgb = np.ones((h, w, 3)) * col((88, 62, 42)) * (0.75 + 0.35 * g[..., None])
    return rgb, g, np.full((h, w), 0.6), np.zeros((h, w))

def bright(t, g):
    return (np.clip(t[0] * g, 0, 1),) + tuple(t[1:])

def edge_chips(rgb, ht, ro, me, rng, under=(92, 58, 40)):
    """chipped lacquer along every edge of a plate's texture rect: undercoat, bare iron at the very rim, a worn bright lip, a few stray chips."""
    h, w = ht.shape
    s_ = w / 512.0
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    dist = np.minimum(np.minimum(xx, w - 1 - xx), np.minimum(yy, h - 1 - yy))
    n1 = fbm(h, w, rng, 12, 5); n2 = fbm(h, w, rng, 40, 3)
    depth = (3.0 + 15.0 * n1 ** 2) * s_ * (0.55 + 0.8 * n2)
    chip = blur((dist < depth) * 1.0, 0.7 * s_)
    bare = blur((dist < depth * 0.42) * 1.0, 0.6 * s_)
    stray = blur(((n2 > 0.80) & (dist < 46 * s_)) * 1.0, 0.8 * s_)
    chip = np.clip(np.maximum(chip, stray * 0.9), 0, 1)
    lip = blur((dist < 2.6 * s_) * 1.0, 0.8 * s_) * (1 - chip)
    und = col(under) * (0.8 + 0.4 * n2[..., None]); iron = col((112, 108, 104)) * (0.8 + 0.4 * n1[..., None])
    rgb = rgb * (1 - chip[..., None]) + (und * (1 - bare[..., None]) + iron * bare[..., None]) * chip[..., None]
    rgb = rgb * (1 + 0.22 * lip[..., None])
    ht = ht - 0.8 * chip - 0.25 * bare + 0.15 * lip
    ro = ro * (1 - chip) + 0.62 * chip * (1 - 0.35 * bare) - 0.06 * lip
    me = np.maximum(me, 0.85 * bare)
    return rgb, ht, ro, me


def paint_lamep(P, h, w, rng):
    r = paint_lame(P, h, w, rng)
    return edge_chips(*r, rng)


def paint_teeth(P, h, w, rng):
    base = col((196, 182, 146))
    n1 = fbm(h, w, rng, 6, 4); n2 = fbm(h, w, rng, 30, 3)
    rgb = base * (0.80 + 0.35 * n1[..., None])
    stain = np.clip((n2 - 0.55) * 3, 0, 1)
    rgb = rgb * (1 - 0.45 * stain[..., None]) + col((92, 66, 38)) * 0.45 * stain[..., None]
    v = np.linspace(0, 1, h)[:, None] * np.ones((1, w))
    rgb = rgb * (1 - 0.25 * np.clip(v * 2 - 1, 0, 1)[..., None])
    return rgb, 0.3 * n2, 0.35 + 0.2 * n1, np.zeros((h, w))


def paint_lacqp(P, h, w, rng):
    r = paint_lacquer(P, h, w, rng)
    return edge_chips(*r, rng)


PAINT = {
    'eye': paint_eye, 'banner': paint_banner, 'nobori': paint_banner, 'wood': paint_wood,
    'face': paint_face,
    'skin': paint_skin,
    'lacquer': paint_lacquer,
    'lacing': paint_lace,
    'lame': paint_lame, 'lamep': paint_lamep, 'lacqp': paint_lacqp, 'teeth': paint_teeth,
    'kimono': lambda P, h, w, r: paint_scan_cloth(P, h, w, r, P['kimono'], 'Fabric045', 0.15),
    'hakama': lambda P, h, w, r: paint_scan_cloth(P, h, w, r, P['hakama'], 'Fabric062', 0.7, stripes=0, gain=1.0),
    'leather': paint_scan_leather,
    'metal': paint_scan_metal,
    'hair': paint_hair,
    'straw': paint_straw,
    'tsuka': paint_tsuka,
    'saya': paint_saya,
    'blade': paint_blade,
    'brass': paint_brass,
    'cord': paint_cord,
    'tabi': paint_tabi,
}
NORMAL_STRENGTH = {'face': 0.9 if HERO else 0.4, 'skin': 0.5, 'lacquer': 1.4, 'lacing': 2.2, 'lame': 2.0, 'lamep': 2.0, 'lacqp': 1.4, 'kimono': 2.2 if HERO else 1.2, 'hakama': 1.4, 'leather': 1.5, 'metal': 1.2,
                   'hair': 1.0, 'straw': 2.0, 'tsuka': 2.2, 'saya': 0.5, 'blade': 0.4, 'brass': 0.8, 'cord': 2.0, 'tabi': 1.2}


MUD = {'hakama': 0.85, 'kimono': 0.45, 'tabi': 0.9, 'straw': 0.8, 'leather': 0.5, 'lame': 0.55, 'lamep': 0.55, 'lacqp': 0.4, 'lacquer': 0.4, 'lacing': 0.6, 'cord': 0.6, 'metal': 0.3, 'wood': 0.5, 'skin': 0.25, 'banner': 0.35, 'nobori': 0.35}


def mudify(name, rgb, ht, ro, me, rng, k):
    """wet, muddy wear: soaked darkening and sheen low on the rect (v grows downwards = lower on the garment), splatter and caked mud."""
    h, w = ht.shape
    v = np.linspace(0, 1, h)[:, None] * np.ones((1, w))
    n1 = fbm(h, w, rng, 5, 5); n2 = fbm(h, w, rng, 22, 4)
    wet = np.clip((v - 0.35) * 1.8 + (n1 - 0.5) * 0.9, 0, 1) * k
    mudm = np.clip((v - 0.62) * 3.0 + (n1 - 0.55) * 2.2, 0, 1) * (0.5 + 0.5 * n2) * k
    # splatter dots anywhere
    sp = np.zeros((h, w))
    ys, xs = rng.integers(0, h, int(h * w / 900)), rng.integers(0, w, int(h * w / 900))
    sp[ys, xs] = rng.random(len(ys))
    sp = np.clip(blur(sp, 2.2) * 40 * (0.6 + 0.4 * v) - 0.35, 0, 1) * k
    m = np.clip(np.maximum(mudm, sp), 0, 1)
    mud_c = col((58, 44, 32)) * (0.75 + 0.5 * n2[..., None])
    if name in ('kimono', 'hakama', 'banner'):
        wp = np.clip((fbm(h, w, rng, 4, 4) - 0.52) * 5.0, 0, 1) * k
        rgb = rgb * (1 - 0.38 * wp[..., None])
        ro = ro * (1 - 0.45 * wp)
    rgb = rgb * (1 - 0.35 * wet[..., None]) * 1.0
    rgb = rgb * (1 - m[..., None]) + mud_c * m[..., None]
    ro = ro * (1 - 0.55 * wet) * (1 - m) + (0.92 * m + 0.0)
    ht = ht + 0.35 * m * (0.4 + n2) + 0.05 * wet
    me = me * (1 - 0.7 * m)
    return rgb, ht, ro, me


def bake_variant(vid, outdir, scheme='red'):  # single colour set; scheme kept for future use
    P = dict(PAL[vid])
    if scheme == 'indigo':
        P.update(lacing=(38, 50, 92), cord=(38, 50, 92), hakama=(40, 52, 96))
    rng0 = np.random.default_rng(P['seed'])
    alb = np.zeros((AH, AW, 3))
    nrm = np.zeros((AH, AW, 3)); nrm[..., 2] = 1
    orm = np.zeros((AH, AW, 3)); orm[..., 0] = 1; orm[..., 1] = 1
    for name, (x, y, w, h) in RECTS.items():
        rng = np.random.default_rng(rng0.integers(1 << 30))
        rgb, ht, ro, me = PAINT[name](P, h, w, rng)
        if HERO and name in MUD:
            rgb, ht, ro, me = mudify(name, np.clip(rgb, 0, 1), ht, ro, me, np.random.default_rng(rng0.integers(1 << 30)), MUD[name])
        rgb = np.clip(rgb, 0, 1)
        ht = ht - blur(ht, 40) * 0.0
        # normal from height (GL: +Y up in image = decreasing row)
        gy, gx = np.gradient(blur(ht, 0.5))
        k = NORMAL_STRENGTH.get(name, 1.0)
        nx, ny = -gx * k, gy * k
        nz_ = np.ones_like(nx)
        l = np.sqrt(nx * nx + ny * ny + nz_ * nz_)
        n = np.stack([nx / l, ny / l, nz_ / l], -1) * 0.5 + 0.5
        # cheap AO: cavities from height
        cav = np.clip((blur(ht, 3) - ht) * 1.5 + 0.0, 0, 1)
        ao = 1 - 0.55 * cav
        alb[y:y + h, x:x + w] = rgb * (0.92 + 0.08 * ao[..., None])
        nrm[y:y + h, x:x + w] = n
        orm[y:y + h, x:x + w, 0] = ao
        orm[y:y + h, x:x + w, 1] = np.clip(ro, 0.05, 1)
        orm[y:y + h, x:x + w, 2] = np.clip(me, 0, 1)
    # dilate each rect's border into the pad area to avoid seams
    for arr in (alb, nrm, orm):
        for name, (x, y, w, h) in RECTS.items():
            pad = APAD
            arr[y:y + pad, x:x + w] = arr[y + pad:y + pad + 1, x:x + w]
            arr[y + h - pad:y + h, x:x + w] = arr[y + h - pad - 1:y + h - pad, x:x + w]
            arr[y:y + h, x:x + pad] = arr[y:y + h, x + pad:x + pad + 1]
            arr[y:y + h, x + w - pad:x + w] = arr[y:y + h, x + w - pad - 1:x + w - pad]
    import os
    os.makedirs(outdir, exist_ok=True)
    u8 = lambda a: (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)
    Image.fromarray(u8(alb)).save(f'{outdir}/albedo.png', optimize=True)
    Image.fromarray(u8(nrm)).save(f'{outdir}/normal.png', optimize=True)
    Image.fromarray(u8(orm)).save(f'{outdir}/orm.png', optimize=True)


if __name__ == '__main__':
    import sys
    for v in map(int, sys.argv[2:]):
        bake_variant(v, f'{sys.argv[1]}/v{v}')
        print('baked', v)
