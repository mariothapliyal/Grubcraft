"""Procedural PBR atlas painter (original work, no scanned sources). Output: albedo, normal (GL), ORM."""
import numpy as np
from scipy.ndimage import gaussian_filter
from PIL import Image
from hdlib import unit

AT = 2048
def _field(rng, sx, sy=None):
    sy = sx if sy is None else sy
    f = gaussian_filter(rng.standard_normal((AT, AT)).astype(np.float32), (sy, sx), mode='wrap')
    return f / (f.std() + 1e-9)

class Noise:
    def __init__(self, seed):
        r = np.random.RandomState(seed)
        self.f = dict(n1=_field(r, 1), n3=_field(r, 3), n8=_field(r, 8), n24=_field(r, 24), n80=_field(r, 80),
                      sx=_field(r, 1.0, 14), sy=_field(r, 14, 1.0), sxx=_field(r, .8, 40), syy=_field(r, 40, .8))
    def __call__(self, name, X, Y, ox=0, oy=0):
        return self.f[name][(Y + oy) % AT, (X + ox) % AT]

def srgb(c): return np.array(c, np.float32)

def smooth(a, b, x): t = np.clip((x - a) / (b - a + 1e-9), 0, 1); return t * t * (3 - 2 * t)

def lerp3(a, b, m): return a + (b - a) * m[..., None]

class Ctx: pass

def paint_part(p, rect, d, cfg, nz, J):
    x0, y0, W, H = rect
    PAD = 6
    xs = np.arange(-PAD, W + PAD); ys = np.arange(-PAD, H + PAD)
    XX, YY = np.meshgrid(xs, ys)
    c = Ctx()
    c.X = (XX + x0) % AT; c.Y = (YY + y0) % AT                # atlas coords for noise lookup
    c.u = (XX / W) % 1.0; c.v = np.clip(YY / H, 0, 1)
    c.th = 2 * np.pi * c.u
    c.t = p.t_of_v(c.v)
    pxm = 1.0 / (d * p.uvs)                                       # metres per px
    c.pxm = pxm; c.UM = XX * pxm; c.VM = YY * pxm
    c.W, c.H = W, H
    # rest 3D position of every texel
    st = p.fn(c.t.ravel())
    pos = st['C'] + (st['rx'] * np.cos(c.th.ravel()))[:, None] * st['N'] + (st['ry'] * np.sin(c.th.ravel()))[:, None] * st['B']
    c.pos = pos.reshape(c.t.shape + (3,))
    c.p = p; c.cfg = cfg; c.nz = nz; c.rng = np.random.RandomState(cfg['seed'] * 131 + (hash(p.name) % 9973))
    kind = p.mat.split(':')[0]
    fn = PAINT[kind]
    out = fn(c, p.mat)
    alb, rough, metal, hgt, ao = out
    # normal from height (mm); px size in mm
    pxmm = pxm * 1000.0
    gx = (np.roll(hgt, -1, 1) - np.roll(hgt, 1, 1)) / (2 * pxmm)
    gy = (np.roll(hgt, -1, 0) - np.roll(hgt, 1, 0)) / (2 * pxmm)
    # u wraps; v does not (clamped edges)
    gy[0] = (hgt[1] - hgt[0]) / pxmm; gy[-1] = (hgt[-1] - hgt[-2]) / pxmm
    n = np.stack([-gx, gy, np.ones_like(gx)], -1); n = n / np.linalg.norm(n, axis=-1, keepdims=True)
    # cavity AO from height
    cav = gaussian_filter(hgt, 2.5) - hgt
    ao = np.clip(ao * (1 - np.clip(cav * 0.5, 0, .5)), 0, 1)
    return alb, rough, metal, n, ao

# ---------------------------------------------------------------- materials
def cloth_base(c, col, weave_px=3.0, patchy=0.0, fade=0.5, dirt=0.4, stripes=None):
    nz = c.nz; X, Y = c.X, c.Y
    col = srgb(col)
    wv = (np.sin(2 * np.pi * c.X / weave_px) * np.sin(2 * np.pi * c.Y / weave_px) + 1) * .5
    streak = nz('sx', X, Y) * .6 + nz('sy', X, Y) * .6
    big = nz('n24', X, Y, 91, 17) * .07 + nz('n80', X, Y) * .06
    tone = 1 + big + streak * .05 + (wv - .5) * .1
    alb = col[None, None, :] * tone[..., None]
    # faded / worn toward both ends (hem, cuff) and at random patches
    edge = smooth(0.0, .22, np.minimum(c.v, 1 - c.v))
    wear = (1 - edge) * (.35 + .65 * (nz('n8', X, Y) * .5 + .5)) * fade
    alb = lerp3(alb, np.clip(alb * 1.25 + .06, 0, 1) * .85 + .1 * np.array([.5, .45, .35]), np.clip(wear, 0, 1))
    # dirt: dark mud toward the bottom of the whole figure
    y = c.pos[..., 1]
    mud = np.clip((0.55 - y) / .55, 0, 1) * (.4 + .6 * (nz('n8', X, Y, 7, 33) * .5 + .5))
    alb = lerp3(alb, alb * .55 * np.array([.9, .8, .65]) + .03, np.clip(mud * dirt * 1.3, 0, 1))
    stain = smooth(.9, 1.7, nz('n24', X, Y, 300, 20)) * dirt
    alb = alb * (1 - .35 * stain[..., None])
    h = (wv - .5) * .25 + streak * .06
    # stitched hem line
    stitch = ((np.abs(c.v * c.H - 8) < 1.2) | (np.abs(c.v * c.H - (c.H - 8)) < 1.2)) & (np.sin(2 * np.pi * c.X / 7) > 0)
    alb = np.where(stitch[..., None], np.clip(alb * 1.35 + .05, 0, 1), alb)
    h = h + stitch * .2
    # patches (sewn rectangles in another colour)
    if patchy > 0:
        for _ in range(int(patchy)):
            px0 = c.rng.randint(0, max(c.W - 30, 1)); py0 = c.rng.randint(0, max(c.H - 30, 1)); pw = c.rng.randint(18, 40); ph = c.rng.randint(18, 40)
            mask = ((np.arange(-6, c.W + 6)[None, :] >= px0) & (np.arange(-6, c.W + 6)[None, :] < px0 + pw) & (np.arange(-6, c.H + 6)[:, None] >= py0) & (np.arange(-6, c.H + 6)[:, None] < py0 + ph))
            pcol = np.clip(col * c.rng.uniform(.6, 1.6, 3) + c.rng.uniform(-.05, .08, 3), 0, 1)
            alb = np.where(mask[..., None], pcol[None, None] * tone[..., None], alb)
            rim = mask & ~(np.roll(mask, 1, 0) & np.roll(mask, -1, 0) & np.roll(mask, 1, 1) & np.roll(mask, -1, 1))
            alb = np.where(rim[..., None], alb * .7, alb); h = h + mask * .35 + rim * .15
    rough = .88 - .04 * wv + 0 * wv
    if stripes is not None:
        per, wd, scol = stripes
        m = ((c.VM % per) < wd)[..., None]
        alb = np.where(m, np.array(scol, np.float32)[None, None], alb)
    return alb, rough, np.zeros_like(rough), h, np.ones_like(rough)

def paint_cloth(c, mat):
    cfg = c.cfg; kind = mat.split(':')[1]
    col = {'kimono': cfg['kimono'], 'sleeve': cfg['sleeve'], 'legs': cfg['legs'], 'obi': cfg['obi'], 'hband': cfg['hband'], 'tabi': (.78, .74, .64)}[kind]
    patchy = {'B': 3, 'C': 2, 'A': 1}[[k for k, v in __import__('yari').VARIANTS.items() if v is cfg][0]] if kind in ('sleeve', 'legs', 'kimono') else 0
    stripes = None
    if kind == 'obi': stripes = (.012, .003, tuple(np.clip(np.array(col) * .55, 0, 1)))
    alb, rough, metal, h, ao = cloth_base(c, col, patchy=patchy, fade=.4 + .6 * cfg['wear'], dirt=cfg['dirt'], stripes=stripes)
    if kind == 'tabi':
        # split toe seam + dirt on soles
        pass
    return alb, rough, metal, h, ao

def paint_skin(c, mat):
    cfg = c.cfg; nz = c.nz; X, Y = c.X, c.Y
    base = srgb(cfg['skin'])
    var = nz('n24', X, Y, 5, 5) * .035 + nz('n8', X, Y) * .015
    alb = base[None, None] * (1 + var)[..., None]
    red = np.clip(nz('n24', X, Y, 40, 90), -1, 2) * .025
    alb = alb + np.stack([red * .7, -red * .2, -red * .3], -1)
    pores = nz('n1', X, Y) * .5 + nz('n3', X, Y) * .35
    alb = alb * (1 - .045 * np.clip(pores, -1, 2)[..., None])
    h = pores * .045
    rough = .58 + .08 * nz('n8', X, Y, 11, 3) * .5
    ao = np.ones_like(rough)
    if mat.endswith('head'): alb, rough, h = paint_face(c, alb, rough, h)
    return alb, rough, np.zeros_like(rough), h, ao

def paint_face(c, alb, rough, h):
    cfg = c.cfg; nz = c.nz
    Rinv, Hp = c.p.params['inv']
    loc = (c.pos - Hp) @ Rinv.T          # head-local, +z forward, +x left
    x, y, z = loc[..., 0], loc[..., 1], loc[..., 2]
    hair = srgb(cfg['hair']); skin = srgb(cfg['skin'])
    front = z > 0.0
    ax = np.abs(x)
    # hair on sides and back, shaved front scalp
    hm = ((y > .07) & (z < -.04)) | ((ax > .058) & (y > .105) & (z < .035)) | ((y > .145) & (z < .02 + .5 * (y - .145)) & (np.hypot(x, z) > .035))
    hm = smooth(0, 1, hm.astype(np.float32) + .15 * nz('n3', c.X, c.Y))
    scalp = np.clip(1 - hm, 0, 1) * smooth(.11, .135, y) * (z > -.03)
    alb = lerp3(alb, alb * np.array([.82, .86, .95]), scalp * .6)     # shaved bluish scalp
    streak = .5 + .5 * np.sin(c.X * 1.9 + nz('n3', c.X, c.Y) * 2)
    hair_c = hair[None, None] * (.8 + .5 * streak[..., None]) + .02
    alb = lerp3(alb, hair_c, hm)
    h = h + hm * (streak * .25 + nz('n1', c.X, c.Y) * .08)
    rough = np.where(hm > .5, .55, rough)
    # eyes
    for sg in (1, -1):
        ex, ey = sg * .033 * cfg['jaw'] ** .3, .085
        dx, dy = (x - ex), (y - ey)
        ell = (dx / .0115) ** 2 + (dy / .0052) ** 2
        sclera = (ell < 1) & front
        alb = lerp3(alb, np.array([.82, .78, .70], np.float32)[None, None] + 0 * alb, sclera.astype(np.float32))
        iris = ((dx - sg * .001) ** 2 + dy ** 2 < .0046 ** 2) & front & sclera
        alb = np.where(iris[..., None], np.array([.09, .06, .04], np.float32)[None, None] + 0 * alb, alb)
        lid = (np.abs(ell - 1.15) < .5) & front
        alb = np.where(lid[..., None], alb * .35, alb)
        crease = (np.abs(dy - .0095) < .0013) & (np.abs(dx) < .012) & front
        alb = np.where(crease[..., None], alb * .75, alb)
        # eyebrows
        by = .102 + .0035 * (ax - .014) / .03 * (1 if True else 0)
        bx = ax - .014 * 0
        bm = (np.abs(y - (by - .001 * 0)) < .0042 * cfg['brow']) & (ax > .014) & (ax < .047) & front & (np.sign(x) == sg)
        bm = bm & (nz('n1', c.X, c.Y, 3, 4) > -.9)
        alb = np.where(bm[..., None], hair[None, None] * .9 + .02, alb)
        h = h + bm * .2
    # lips + mouth line
    mx = np.abs(x) < .021
    lipu = (np.abs(y - .0235) < .0032) & mx & front
    lipl = (np.abs(y - .0135) < .0036) & mx & front
    lipc = skin * np.array([1.1, .65, .6])
    alb = np.where((lipu | lipl)[..., None], lipc[None, None] * 0.9 + 0 * alb, alb)
    line = (np.abs(y - .0185) < .0011) & (np.abs(x) < .023) & front
    alb = np.where(line[..., None], alb * .35, alb)
    # stubble / beard shadow
    if cfg['beard']:
        sb = smooth(.045, .02, np.hypot(x * .8, y - (-.01) * 0 - .025) ) * front * (np.abs(x) < .06)
        sb = sb * (y < .035)
        alb = lerp3(alb, alb * .55, np.clip(sb, 0, 1) * .5)
    if cfg['stache']:
        sm = (np.abs(y - .034) < .006) & (np.abs(x) < .035) & front
        alb = np.where(sm[..., None], alb * .6, alb)
    # age lines: nasolabial, forehead, crow's feet
    age = cfg['age']
    for sg in (1, -1):
        nl = (np.abs((ax - .019 - (.04 - y) * .45)) < .0012) & (y > .02) & (y < .06) & (np.sign(x) == sg) & front
        alb = np.where(nl[..., None], alb * (1 - .25 * age), alb)
    for yy in (.122, .13, .138):
        fl = (np.abs(y - yy - .0015 * np.sin(x * 120)) < .0009) & (ax < .04) & front & (y < .15)
        alb = np.where(fl[..., None], alb * (1 - .16 * age), alb)
    if cfg['scar']:
        sc = np.abs((x - .052) + (y - .068) * .25 - (.0 * y)) < .0013
        sc = sc & (y > .04) & (y < .095) & front & (x > 0)
        alb = np.where(sc[..., None], lerp3(alb, np.array([.78, .55, .5]) + 0 * alb, sc.astype(np.float32) * 1.0), alb)
        h = h - sc * .15
    return alb, rough, h

def paint_hair(c, mat):
    cfg = c.cfg; nz = c.nz
    s = .5 + .5 * np.sin(c.X * 1.7 + nz('n3', c.X, c.Y) * 2)
    alb = srgb(cfg['hair'])[None, None] * (.7 + .6 * s[..., None]) + .02
    return alb, np.full(s.shape, .5), np.zeros_like(s), s * .3 + nz('sy', c.X, c.Y) * .1, np.ones_like(s)

def paint_lamellae(c, mat, rows=9, kind='do'):
    cfg = c.cfg; nz = c.nz; X, Y = c.X, c.Y
    lac = srgb(cfg['lacquer']); lace = srgb(cfg['lacing']); wear = cfg['wear']; rust = cfg['rust']
    length = c.p.length; ppm = 1 / c.pxm
    rowh = length / rows if kind == 'do' else .043
    colw = .019
    vr = (c.VM / rowh) % 1.0; ur = (c.UM / colw) % 1.0
    plate = (vr > .06) & (vr < .94)
    # kozane scale: rounded top edge
    topedge = smooth(.06, .16, vr) * smooth(1, .9, vr)
    sidee = smooth(0, .09, ur) * smooth(1, .91, ur)
    body = topedge * sidee
    # lacing cord: vertical pairs at scale boundaries and a horizontal band mid-row
    cord_v = (np.abs(ur - .5) < .16) & (vr > .1)
    cord_h = (np.abs(vr - .78) < .06)
    cord = (cord_v | cord_h) & plate
    wr = np.clip(nz('n8', X, Y, 40, 5) * .4 + nz('n3', X, Y) * .15 + .3 - .4, -2, 2)
    chip = smooth(.8 - wear * .4, 1.25 - wear * .4, nz('n24', X, Y, 9, 77) * .6 + nz('n3', X, Y) * .5)
    edgewear = (1 - body) * wear * 1.6 * (.5 + nz('n3', X, Y))
    chipm = np.clip(chip * wear + edgewear * .6, 0, 1)
    rusty = np.array([.30, .14, .07], np.float32)
    alb = lac[None, None] * (1 + nz('n24', X, Y, 3, 3)[..., None] * .12)
    alb = alb * (.78 + .22 * body[..., None])
    alb = np.where(cord[..., None], lace[None, None] * (.8 + .2 * nz('n3', X, Y)[..., None]) * (.88 + .12 * np.sin(c.UM * 700)[..., None]), alb)
    alb = lerp3(alb, rusty[None, None] * (.8 + .4 * nz('n8', X, Y)[..., None]), np.clip(chipm * rust * 1.4, 0, 1))
    gap = ~plate
    alb = np.where(gap[..., None], alb * .25, alb)
    rough = np.where(cord, .85, .33 + chipm * .45)
    metal = np.clip(chipm * rust * .4, 0, 1)
    h = body * .9 + cord * .5 - gap * .6 + nz('n1', X, Y) * .03 - chipm * .08
    return alb, rough, metal, h, np.ones_like(rough) * (.6 + .4 * body)

def paint_kote(c, mat):
    cfg = c.cfg; nz = c.nz; X, Y = c.X, c.Y
    cloth = srgb(cfg['sleeve']) * .55
    # kikko hex plates
    s = .013
    q = np.stack([c.UM / s, c.VM / s * 1.1547], -1)
    row = np.floor(q[..., 1]); off = (row % 2) * .5
    gx = (q[..., 0] + off) % 1.0 - .5; gy = (q[..., 1] % 1.0) - .5
    dist = np.maximum(np.abs(gx) * 1.1, (np.abs(gx) * .5 + np.abs(gy) * .866) * 1.15)
    plate = dist < .42
    iron = np.array([.12, .115, .11], np.float32) * (1 + nz('n3', X, Y)[..., None] * .2)
    rusty = np.clip(.5 + nz('n24', X, Y, 3, 90) * .5, 0, 1) * cfg['rust']
    iron = lerp3(iron + 0 * X[..., None], np.array([.32, .16, .08], np.float32)[None, None] + 0 * iron, np.clip(rusty * .7, 0, 1))
    alb = np.where(plate[..., None], iron, cloth[None, None] * (1 + nz('n3', X, Y)[..., None] * .12))
    rough = np.where(plate, .5 - .15 * (1 - rusty), .9)
    metal = np.where(plate, .6 * (1 - rusty * .6), 0.0)
    h = np.where(plate, .5, 0.) + nz('n1', X, Y) * .03
    return alb, rough, metal, h, np.where(plate, 1.0, .55)

def paint_iron(c, mat):
    cfg = c.cfg; nz = c.nz; X, Y = c.X, c.Y
    kind = mat.split(':')[1]
    if kind == 'blade':
        t = c.u  # across the blade (ellipse angle)
        # edge/ridge shading: lighter polished flats, dark ridge line, hamon wave near edge
        edge = np.abs(np.cos(c.th))
        steel = np.array([.62, .64, .66], np.float32)
        wav = np.abs(edge - (.78 + .04 * np.sin(c.VM * 300)))
        hamon = smooth(.03, 0, wav)
        alb = steel[None, None] * (.8 + .25 * nz('sy', X, Y)[..., None]) * (1 - .15 * hamon[..., None] * 0 + 0)
        alb = alb * (1 - .35 * smooth(.9, 1, edge))[..., None] + .08 * hamon[..., None]
        spots = smooth(.9, 1.7, nz('n8', X, Y, 12, 19) + nz('n3', X, Y) * .4) * cfg['rust']
        alb = lerp3(alb, np.array([.32, .18, .10], np.float32)[None, None] + 0 * alb, np.clip(spots, 0, .85))
        rough = .22 + .5 * spots + .08 * nz('n3', X, Y)
        return alb, np.clip(rough, .1, .9), np.clip(1 - spots * .8, 0, 1), nz('n1', X, Y) * .01 + hamon * .005, np.ones_like(rough)
    base = np.array([.10, .10, .105], np.float32) if kind in ('plain',) else np.array([.14, .135, .13], np.float32)
    rusty = smooth(.6, 1.6, nz('n8', X, Y, 33, 8) * .8 + nz('n3', X, Y) * .3) * cfg['rust']
    alb = lerp3(base[None, None] * (1 + nz('n3', X, Y)[..., None] * .2) + 0 * X[..., None], np.array([.33, .17, .09], np.float32)[None, None] + 0 * X[..., None], np.clip(rusty, 0, 1))
    # three splints + rivets for shin plates
    h = nz('n1', X, Y) * .04
    if kind == 'plate':
        spl = (np.abs(((c.UM) % .028) - .014) < .0012)
        alb = np.where(spl[..., None], alb * .4, alb); h = h - spl * .3
        riv = ((c.VM % .045) - .02) ** 2 + (((c.UM) % .028) - .014) ** 2 < .0022 ** 2
        alb = np.where(riv[..., None], alb * 1.6 + .03, alb); h = h + riv * .6
    rough = .5 + .3 * rusty; metal = .85 * (1 - rusty * .7)
    return alb, rough, metal, h, np.ones_like(rough)

def paint_plate(c, mat):
    return paint_lamellae(c, mat, rows=1, kind='kus')

def paint_wood(c, mat):
    cfg = c.cfg; nz = c.nz; X, Y = c.X, c.Y
    grain = nz('sxx', X, Y) * .5 + nz('sx', X, Y) * .5
    # the part runs along v (rows): grain along rows axis = vertical -> use syy-type via transposed lookup
    g = nz('syy', X, Y) * .5 + nz('sy', X, Y) * .35
    base = np.array([.36, .26, .16], np.float32)
    alb = base[None, None] * (1 + g[..., None] * .22)
    ring = .5 + .5 * np.sin(c.UM * 380 + nz('n8', X, Y) * 2)
    alb = alb * (.92 + .08 * ring[..., None])
    # dark lacquered bands, bound-cord wrap at the grips
    band = ((c.VM % .55) < .045)
    alb = np.where(band[..., None], np.array([.07, .05, .04], np.float32)[None, None] + 0 * alb, alb)
    dirt = np.clip(nz('n24', X, Y, 7, 7) * .5 + .3, 0, 1) * cfg['dirt']
    alb = alb * (1 - .35 * dirt[..., None])
    return alb, np.full(g.shape, .62) - .15 * band, np.zeros_like(g), g * .05 + ring * .02, np.ones_like(g)

def paint_hat(c, mat):
    cfg = c.cfg; nz = c.nz; X, Y = c.X, c.Y
    lac = srgb(cfg['hat'])
    outer = c.v < .5
    ribs = (np.abs(((c.th * 12 / np.pi) % 1.0) - .5) < .06) | (np.abs(((c.v * 40) % 1.0) - .5) < .04)
    alb = lac[None, None] * (1 + nz('n24', X, Y, 1, 1)[..., None] * .1)
    wear = smooth(.8 - cfg['wear'] * .3, 1.4, nz('n8', X, Y, 99, 17) * .7 + nz('n3', X, Y) * .3)
    straw = np.array([.55, .42, .22], np.float32)
    alb = lerp3(alb, straw[None, None] + 0 * alb, np.clip(wear * cfg['wear'], 0, 1))
    alb = np.where(ribs[..., None], alb * 1.25 + .01, alb)
    inner = ~outer
    alb = np.where(inner[..., None], straw[None, None] * (.55 + .2 * nz('sx', X, Y)[..., None]) + 0 * alb, alb)
    # crest: pale mon on the front of the outer cone
    if cfg['hatcrest']:
        cx = (np.abs(ad_(c.th, np.pi / 2)) < .22) & (np.abs(c.v - .16) < .09) & outer
        rr = np.hypot(ad_(c.th, np.pi / 2) * 1.0, (c.v - .16) * 2.1)
        ring = (rr < .18) & (rr > .1)
        alb = np.where(ring[..., None], np.array([.78, .76, .70], np.float32)[None, None] + 0 * alb, alb)
    rough = np.where(inner, .9, .28 + wear * .5)
    return alb, rough, np.zeros_like(rough), ribs * .3 + nz('n1', X, Y) * .03, np.ones_like(rough)

def ad_(th, c): return (th - c + np.pi) % (2 * np.pi) - np.pi

def paint_cord(c, mat):
    nz = c.nz; s = .5 + .5 * np.sin(c.UM * 900 + c.VM * 120)
    alb = np.array([.6, .5, .32], np.float32)[None, None] * (.7 + .3 * s[..., None])
    return alb, np.full(s.shape, .9), np.zeros_like(s), s * .1, np.ones_like(s)

def paint_straw(c, mat):
    nz = c.nz; X, Y = c.X, c.Y
    b = (np.sin(c.UM * 520 + c.VM * 260) * .5 + .5) * (np.sin(c.UM * 260 - c.VM * 520) * .5 + .5)
    alb = np.array([.50, .38, .20], np.float32)[None, None] * (.75 + .35 * b[..., None] + nz('n3', X, Y)[..., None] * .08)
    mud = np.clip(nz('n8', X, Y, 3, 4) * .5 + .45, 0, 1) * c.cfg['dirt']
    alb = alb * (1 - .45 * mud[..., None])
    return alb, np.full(b.shape, .95), np.zeros_like(b), b * .6, np.ones_like(b)

PAINT = dict(cloth=paint_cloth, skin=paint_skin, hair=paint_hair, lamellae=paint_lamellae, kote=paint_kote, iron=paint_iron, plate=paint_plate,
             wood=paint_wood, hat=paint_hat, cord=paint_cord, straw=paint_straw)

def bake_atlas(parts, rects, d, cfg, J):
    nz = Noise(cfg['seed'])
    A = np.full((AT, AT, 3), .25, np.float32); R = np.full((AT, AT), .8, np.float32); M = np.zeros((AT, AT), np.float32)
    N = np.zeros((AT, AT, 3), np.float32); N[..., 2] = 1; O = np.ones((AT, AT), np.float32)
    for p in parts:
        x0, y0, W, H = rects[p.name]
        alb, rough, metal, n, ao = paint_part(p, rects[p.name], d, cfg, nz, J)
        sl = (slice(y0 - 6, y0 + H + 6), slice(x0 - 6, x0 + W + 6))
        A[sl] = np.clip(alb, 0, 1); R[sl] = rough; M[sl] = metal; N[sl] = n; O[sl] = ao
    return A, R, M, N, O

def save_maps(prefix, A, R, M, N, O):
    Image.fromarray((np.clip(A, 0, 1) * 255 + .5).astype(np.uint8)).save(prefix + '_albedo.png')
    Image.fromarray(((N * .5 + .5) * 255 + .5).astype(np.uint8)).save(prefix + '_normal.png')
    orm = np.stack([O, np.clip(R, 0, 1), np.clip(M, 0, 1)], -1)
    Image.fromarray((orm * 255 + .5).astype(np.uint8)).save(prefix + '_orm.png')
