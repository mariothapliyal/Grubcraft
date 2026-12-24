"""Carrion Concord pieces for the war machine kit: bone, coffin lacquer with gilt, verdigris, grave cloth, mint light, skulls, femurs, coffins, chains, lanterns.
Colours follow the Concord army's SPEC. Skull and long bones are radius maps of real bones (BodyParts3D, CC BY 4.0; bones_prep.py)."""
import sys, os
sys.path.append(os.environ.get('WM_KIT', '/tmp/w/src_wm'))
import numpy as np, scipy.ndimage as ndi
import wm, bake as B, parts
from wm import V3, nz, rngof
from bake import C, ss, noise, mix
Z = np.load(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'bones_maps.npz'))
def H(h): c = np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)]) / 255; return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
BONE, BDK, BCR, BED = H('#cbb98f'), H('#8f7647'), H('#2c1c0d'), H('#e6dcbd'); GOLD = H('#d9a53c'); MINT = H('#a5f0c8'); CREAM = H('#d9cdae')

# ------------------------------------------------------------------ painters
def bonep(x, base=BONE):
    r = x.r; n = noise(x.s * 9 + 3, x.t * 3 + 3, r.integers(99)); n2 = noise(x.s * 70, x.t * 9, r.integers(99), 3); n3 = noise(x.s * 120, x.t * 120, 5, 2); st = noise(x.s * 26, x.t * 2, r.integers(99), 3)
    d = ss(.50, .78, n * .55 + st * .45) * .75 + ss(.75, .35, x.ao) * .6; col = mix(base * (.86 + .28 * n2)[..., None], BDK + 0 * n[..., None], np.clip(d, 0, 1)); cr = ss(.012, .0, np.abs(st - .5)) * ss(.5, .7, n); pit = ss(.70, .8, n3) * ss(.4, .7, n2)
    col = mix(col, BCR + 0 * col, np.clip(cr * .8 + pit * .45 + ss(.5, .2, x.ao) * .6, 0, .9)); col = mix(col, BED + 0 * col, ss(.012, 0, x.ed) * .5)
    return col, .56 + .16 * n2 + .1 * d, 0 * n, (n2 - .5) * .0010 - cr * .0016 - pit * .0010, None, None
def blackwood(x): col, ro, me, h, a, b = B.wood(x, H('#3a281c') * 1.15, .22); return col, ro, me, h, None, None
def coat(x, chips=.9): return B.lacquer(x, C(.017, .0135, .0125), C(.060, .032, .018), chips)
def gilt(x):
    n = noise(x.s * 14 + 3, x.t * 14 + 3, x.r.integers(99)); n2 = noise(x.s * 80, x.t * 80, 5, 3); w = ss(.62, .72, n * .5 + n2 * .5); return mix(GOLD * (.75 + .4 * n2)[..., None], C(.07, .035, .015) + 0 * n[..., None], w * .8), .30 + .3 * n2 + .3 * w, .95 - .7 * w, (n2 - .5) * .0005 - w * .0004, None, None
def verd(x):
    n = noise(x.s * 8 + 3, x.t * 8 + 3, x.r.integers(99)); n2 = noise(x.s * 50, x.t * 50, x.r.integers(99), 3); run = noise(x.s * 30, x.t * 2, x.r.integers(99), 3)
    p = ss(.30, .62, n * .5 + n2 * .2 + run * .3 + .15 * (1 - x.ao)); g = mix(H('#2c5a4a') + 0 * n[..., None], H('#62a892') + 0 * n[..., None], n2 * .6 + run * .4); br = H('#8a5a2c') * (.6 + .6 * n2)[..., None]; col = mix(br, g, p); e = ss(.012, .002, x.ed + .008 * (n2 - .5)); col = mix(col, H('#c08a4a') + 0 * col, e * .8); p = p * (1 - e)
    return mix(col, H('#0f1c17') + 0 * col, ss(.45, .15, x.ao) * .7), .36 + .4 * p + .1 * n2, .92 - .75 * p, (n2 - .5) * .0016 * (1 + p), None, None
def tallies(s, t, w, h, seed, per=.30, size=.085, full=False):
    """scratched counts in fives, laid along t; s, t in metres"""
    k = np.floor(t / per); u = t - k * per - per * .22; r = noise(k * 3.7 + seed, k * 0 + 2.1, 5) + full; v = s - w / 2; j = np.round(u / (size * .28)); on = (j >= 0) & (j <= 3) & (r > .28)
    m = ss(.0065, .0035, np.abs(u - j * size * .28 + .06 * v)) * ss(size * .55, size * .50, np.abs(v)) * on; q = np.abs((u - size * .42) - v * .95) * .72; return np.maximum(m, ss(.0065, .0035, q) * ss(size * .62, size * .56, np.abs(v)) * (r > .40))
def coffinp(gl=.045, tally=True, lw=.007):
    """black lacquer with a gilt line in from the edge and the dead counted down the middle"""
    def f(x):
        col, ro, me, h, a, b = coat(x); n2 = noise(x.s * 55, x.t * 55, 5, 3); w = ss(.35, .5, n2 + .25 * noise(x.s * 4, x.t * 4, 8)); g = np.maximum(ss(lw, lw * .6, np.abs(x.ed - gl)), ss(lw * .5, lw * .3, np.abs(x.ed - gl - lw * 2.4))) * w
        gc = gilt(x); col = mix(col, gc[0], g); ro = ro * (1 - g) + .34 * g; me = me * (1 - g) + .9 * g; h = h + g * .0008
        if tally:
            S, T = (x.s, x.t) if x.size[1] >= x.size[0] else (x.t, x.s); m = tallies(S, T, min(x.size), max(x.size), x.r.random() * 9, size=min(.12, min(x.size) * .42)) * (x.ed > gl + .03) * ss(.25, .4, n2); col = mix(col, H('#e8dfc6') * .8 + 0 * col, m); ro = ro + .3 * m; h = h - m * .0008
        return col, np.clip(ro, 0, 1), me, h, None, None
    return f
def ledger(n=3, tone=H('#7a674a')):
    def f(x):
        col, ro, me, h, a, b = B.wood(x, tone, .5, checks=1.2); m = tallies(x.s, x.t, x.size[0], x.size[1], x.r.random() * 9, .26, min(.09, x.size[0] * .55)); return mix(col, C(.018, .013, .010) + 0 * col, m * .85), ro, me, h - m * .0012, None, None
    return f
def shroud(x):
    col, ro, me, h, t, e = B.cloth(x, H('#cfc4a8') * 1.05, False, dirt=.55); n = noise(x.s * 3, x.t * 3, 6); st = ss(.55, .75, n); return mix(col, H('#7a6440') + 0 * col, st * .35), ro, me, h * 1.6, None, None
def teamc(x):
    k = x.kw; col, ro, me, h, t, e = B.cloth(x, dirt=k.get('dirt', .3)); g = k.get('hem')
    if g:
        d = x.size[1] - x.t if k.get('hemside', 'b') == 'b' else np.minimum(np.minimum(x.s, x.size[0] - x.s), np.minimum(x.t, x.size[1] - x.t)); n2 = noise(x.s * 60, x.t * 60, 5, 3); m = ss(g * .5, g * .42, np.abs(d - g)) * ss(.25, .4, n2 + .1); m = np.maximum(m, ss(g * .12, g * .06, np.abs(d - g * 1.9))); col = mix(col, GOLD * (.6 + .5 * n2)[..., None], m); t = t * (1 - m); ro = ro * (1 - m) + .5 * m; me = me + .6 * m; h = h + m * .0008
    return col, ro, me, h, t, None
def mintp(x):
    v = np.clip(x.t / x.size[1], 0, 1); n = noise(x.s * 25, x.t * 25, x.r.integers(99)); hot = (.30 + .75 * np.sin(v * np.pi) ** 1.5) * (.75 + .5 * n); return H('#c8f2dc') * (.55 + .3 * n)[..., None], .25 + 0 * n, 0 * n, 0 * n, None, MINT * (hot * .85)[..., None]
def waxp(x): return B.plain(x, H('#7a1512'), .4, 0, .003, .3)
def paperp(x): col, ro, me, h, a, b = B.plain(x, H('#cbb685'), .9, 0, .0006, .5); l = ss(.35, .2, np.abs((x.t / .016) % 1 - .5)) * ss(.3, .5, noise(x.s * 90, x.t * 62, 4)) * (x.ed > .012); return mix(col, C(.03, .02, .015) + 0 * col, l * .75), ro, me, h, None, None
def rubblep(x): col, ro, me, h, a, b = B.stone(x); return col * 1.25, ro, me, h, None, None
def darkp(x): return B.plain(x, C(.010, .008, .007), .95)
_hi = Z['skull'].astype(float); _hi = np.concatenate([_hi[:, 70:], _hi[:, :70]], 1); _hi = _hi[::-1]     # row 0 = under the jaw, seam moved to the side of the head
_lo = ndi.gaussian_filter(_hi, (2.2, 2.6), mode=('nearest', 'wrap')); _wd = ndi.gaussian_filter(_hi, (12, 14), mode=('nearest', 'wrap')); _cav = np.clip((_wd - _hi) * 6, 0, 1)
def smap(M, u, v): return ndi.map_coordinates(M, [np.clip(v, 0, 1) * (M.shape[0] - 1), np.asarray(u) * M.shape[1]], order=1, mode='grid-wrap')
def skullp(x):
    u, v = x.s / x.size[0], x.t / x.size[1]; X = B.Tx(); X.__dict__.update(x.__dict__); X.ed = 0 * x.ed + 9; col, ro, me, h, a, b = bonep(X); cv = smap(_cav, u, v); col = mix(col, BCR * .5 + 0 * col, np.clip(cv * 1.5 - .12, 0, .96)); hh = (smap(_hi, u, v) - smap(_lo, u, v)) * x.kw['R'] * .8; e = None
    if x.kw.get('eyes'):
        e = np.zeros(u.shape + (3,)); uc = _EY
        for cu, cv_ in uc: d = np.hypot((u - cu) * 6.28 * .9, (v - cv_) * 3.0); e += MINT * (1.3 * np.exp(-(d / .075) ** 2) + .35 * np.exp(-(d / .16) ** 2))[..., None] * (cv > .10)[..., None]
        e = np.clip(e, 0, 1); col = col * (.62 + .38 * np.clip(x.ao * 1.25, 0, 1))[..., None]
    return col, ro, me, h + hh, None, e
_f = (1 - (70 / 280)) % 1  # column 0 of the moved map was angle 70/280
_EY = [((c / 280 - .25) % 1, 1 - r / 200) for c, r in ((122, 111), (158, 111))]
PAINT = dict(bone=bonep, timber=blackwood, dark=blackwood, black=coat, coat=coat, gilt=gilt, verd=verd, coffin=coffinp(), lid=coffinp(), ledger=ledger(), shroud=shroud, teamc=teamc, mint=mintp, wax=waxp, paper=paperp, skull=skullp, rubble=rubblep, void=darkp, plank=lambda x: B.wood(x, H('#5a4330'), .45), leather=lambda x: B.hide(x, H('#3a271a'), .3), rust=lambda x: B.iron(x, .6))
B.PAINT.update(PAINT)

# ------------------------------------------------------------------ shapes
def skull(K, name, c, R, fwd, up, bone, eyes=True, lods=(0, 1, 2), uvkey=None, n=(34, 24), squash=1.0):
    """R = half the height; the face looks along fwd"""
    f = nz(fwd); u = nz(np.asarray(up, float) - f * (np.asarray(up, float) @ f)); X = np.cross(u, f); a0 = 2 * np.pi * 70 / 280
    U = np.linspace(0, 1, 401); w = 1 + 2.2 * np.exp(-((U - .25) / .13) ** 2); q = np.r_[0, np.cumsum((w[1:] + w[:-1]) / 2)]; su = np.interp(np.linspace(0, 1, n[0] + 1), q / q[-1], U); su[-1] = 1
    V = np.linspace(0, 1, 401); w = 1 + 1.6 * np.exp(-((V - .42) / .17) ** 2); q = np.r_[0, np.cumsum((w[1:] + w[:-1]) / 2)]; sv = np.interp(np.linspace(0, 1, n[1]), q / q[-1], V)
    p = np.pi - .06 - sv * (np.pi - .12); UU, VV = np.meshgrid(su, sv); r = smap(_lo, UU % 1, VV) * R; a = UU * 2 * np.pi + a0; PP = p[:, None]
    P = np.asarray(c) + r[..., None] * (np.sin(PP) * np.sin(a + np.pi))[..., None] * X + r[..., None] * (np.sin(PP) * np.cos(a + np.pi))[..., None] * f * squash + r[..., None] * (np.cos(PP) * np.ones_like(a))[..., None] * u
    P[-1] = P[-1].mean(0); P[0] = P[0].mean(0); C_ = [np.arange(n[0] + 1)] + [wm.pick(n[0] + 1, k) for k in (19, 10, 7)]; Rw = [np.arange(n[1])] + [wm.pick(n[1], k) for k in (13, 7, 5)]
    K.grid(name, P, su, sv, 'skull', bone, C_, Rw, True, lods=lods, uvkey=uvkey, R=R, eyes=eyes, size=(R * 5.2, R * 3.2), dens=1.6)

_TS = dict(femur=[0, .025, .055, .09, .14, .22, .5, .78, .86, .91, .945, .975, 1], humerus=[0, .03, .07, .12, .2, .5, .8, .88, .93, .97, 1], tibia=[0, .02, .06, .12, .25, .55, .8, .9, .95, .98, 1])
def femur(K, name, p, q, r, bone, kind='femur', roll=0., ends=.72, n=12, uvkey=None, lods=(0, 1, 2, 3), rows=(None, 7, 5, 2), **kw):
    """a real long bone stretched from p to q; r = shaft radius. The hip end is at q"""
    p, q = np.asarray(p, float), np.asarray(q, float); d = nz(q - p); x = nz(np.cross(d, [0, 0, 1.] if abs(d[2]) < .9 else [0, 1., 0])); y = np.cross(d, x); M, Cc = Z[kind], Z[kind + '_c']; t = np.array(_TS[kind]); an = np.arange(n) * 2 * np.pi / n; rings = []
    for i, T in enumerate(t):
        R = ndi.map_coordinates(M, [np.full(n, np.clip(T, .012, .988) * (M.shape[0] - 1)), an / (2 * np.pi) * M.shape[1]], order=1, mode='grid-wrap'); R = r * (1 + (R - 1) * ends) * (.62 if i in (0, len(t) - 1) else 1); o = Cc[int(T * (len(Cc) - 1))] * r * .8; c, s = np.cos(roll), np.sin(roll)
        qx, qy = R * np.cos(an) + o[0], R * np.sin(an) + o[1]; rings.append(p + (q - p) * T + x * (qx * c - qy * s)[:, None] + y * (qx * s + qy * c)[:, None])
    K.loft(name, rings, 'bone', bone, secs=(None, 7, 5, 3), rows=rows, caps=(1, 1), uvkey=uvkey, lods=lods, **kw)

def hexa(L, w, sh=.3, foot=.52, head=.70):
    """coffin plan, along +v from the foot; six corners"""
    return np.array([(-w / 2 * foot, -L / 2), (w / 2 * foot, -L / 2), (w / 2, L / 2 - L * sh), (w / 2 * head, L / 2), (-w / 2 * head, L / 2), (-w / 2, L / 2 - L * sh)])
def coffin(K, name, c, u, v, L, w, h, bone, sh=.3, lid=True, lods=(0, 1, 2, 3), dens=1.0, top='lid', foot=.52, head=.70, bev=.014, sidemat='coat', uvkey=None, bottom=True):
    """solid coffin or lid: plan axes u (across) and v (to the head), thickness h along u x v, c = middle of the underside"""
    u, v = nz(u), nz(v); n = np.cross(u, v); q = hexa(L, w, sh, foot, head); c = np.asarray(c, float); R = lambda k, z: c + n * z + u * (q[:, :1] * k) + v * (q[:, 1:] * (1 - (1 - k) * w / L)); b = 1 - 2 * bev / w
    rings = [R(b, 0), R(1, bev), R(1, h - bev), R(b, h)] if h > 3 * bev else [R(1, 0), R(1, h * .6), R(b, h)]
    m = len(rings); K.loft(name, rings, sidemat, bone, secs=(None, 6, 6, 4), rows=(None, m, 2, 2), caps=(1 if bottom else 0, 1), capmat=top, corners=[0, 1, 2, 3, 4, 5], lods=lods, dens=dens, uvkey=uvkey)

def chain(K, name, pts, bone, link=.095, r=.0085, sag=0., mat='rust', lods=(0, 1), up=(0, 0, 1), k=None):
    """flat-sided links, each turned a quarter from the last; a plain rod from lod1"""
    p = np.asarray(pts, float)
    if len(p) == 2: t = np.linspace(0, 1, 15)[:, None]; p = p[0] + (p[1] - p[0]) * t; p[:, 2] -= sag * 4 * (t * (1 - t))[:, 0]
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]; N = k or max(2, int(round(s[-1] / (link * .74)))); at = lambda x: np.array([np.interp(x, s, p[:, i]) for i in range(3)])
    for i in range(N):
        a, b = at(s[-1] * i / N), at(s[-1] * (i + 1) / N); d = nz(b - a); c = (a + b) / 2; x = np.cross(d, up); x = nz(x) if np.linalg.norm(x) > .1 else nz(np.cross(d, [1, 0, 0])); y = np.cross(d, x)
        if i % 2: x, y = y, -x
        an = np.arange(6) * np.pi / 3 + np.pi / 6; path = c + d * (np.sin(an) * link * .56)[:, None] + x * (np.cos(an) * link * .30)[:, None]
        Q = []; rr = np.arange(4) * np.pi / 2 + np.pi / 4
        for j in range(7): e = nz(path[j % 6] - c); Q.append(path[j % 6] + r * 1.3 * (e * np.cos(rr)[:, None] + y * np.sin(rr)[:, None]))
        Q = np.array(Q)[:, ::1]; Q = np.concatenate([Q, Q[:, :1]], 1); w = np.cross(Q[1, 0] - Q[0, 0], Q[0, 1] - Q[0, 0]) @ (Q[0, 0] - path[0]); 
        if w > 0: Q = Q[:, ::-1]
        Q = Q.transpose(1, 0, 2); 
        g = np.cross(Q[0, 1] - Q[0, 0], Q[1, 0] - Q[0, 0]) @ (Q[0, 0] + Q[1, 0] - 2 * path[0]); Q = Q if g > 0 else Q[::-1]
        K.grid(f'{name}l{i}', Q, np.linspace(0, 1, 7), np.linspace(0, 1, 5), mat, bone, [np.arange(7)] * 4, [np.arange(5)] * 4, True, lods=(0,), uvkey=f'chainlink{i % 3}{bone[:3]}', size=(link * 2.4, r * 9), occ=False)
    if len(lods) > 1: q = p[np.unique(np.round(np.linspace(0, len(p) - 1, 5)).astype(int))]; K.tube(name + 'r', q, r * 1.5, mat, bone, n=4, secs=(None, 3, 3, 3), rows=(None, 3, 2, 2), caps=(0, 0), lods=[l for l in lods if l], occ=False, dens=.5)

def padlock(K, name, c, fwd, s, bone, lods=(0, 1)):
    f = nz(fwd); c = np.asarray(c, float); x = nz(np.cross([0, 0, 1.], f)); K.beam(name, c - V3(0, 0, s * .5), c + V3(0, 0, s * .45), s * .95, s * .42, 'gilt', bone, up=f, bev=s * .1, nseg=2, rough=.2, capmat='gilt', lods=lods, dens=1.5)
    a = np.linspace(0, np.pi, 7); K.tube(name + 's', [c + x * np.cos(q) * s * .30 + V3(0, 0, s * .42 + np.sin(q) * s * .45) for q in a], s * .07, 'iron', bone, n=5, lods=(0,), caps=(0, 0)); K.disc(name + 'k', c + f * s * .215, s * .13, f, 'void', bone, n=6, lods=(0,), uvkey='keyhole')

def lantern(K, name, top, bone, s=1.0, hang=None, lods=(0, 1, 2), uvkey='ml'):
    """iron cage round a mint flame; top = where the hook sits"""
    t = np.asarray(top, float); z = lambda q: t - V3(0, 0, q * s); ax = V3(0, 0, 1); kw = dict(n=6, bone=bone)
    K.lathe(name + 'g', [(.050 * s, 0), (.060 * s, .03 * s), (.060 * s, .15 * s), (.046 * s, .19 * s)], z(.30), ax, 'mint', secs=(None, 6, 4, 3), rows=(None, 3, 2, 2), lods=lods, uvkey=uvkey + 'g', **kw)
    K.lathe(name + 'r', [(.045 * s, 0), (.092 * s, .004 * s), (.088 * s, .025 * s), (.030 * s, .075 * s), (.018 * s, .10 * s), (.001, .105 * s)], z(.125), ax, 'iron', secs=(None, 6, 4, 3), rows=(None, 4, 3, 2), lods=lods, uvkey=uvkey + 'r', **kw)
    K.lathe(name + 'b', [(.001, 0), (.062 * s, .002 * s), (.080 * s, .015 * s), (.080 * s, .038 * s), (.05 * s, .045 * s)], z(.335), ax, 'iron', secs=(None, 6, 4, 3), rows=(None, 4, 3, 2), lods=lods, uvkey=uvkey + 'b', **kw)
    for i in range(3): a = i * 2 * np.pi / 3 + .5; d = V3(np.cos(a), np.sin(a), 0) * .070 * s; K.pole(f'{name}c{i}', z(.30) + d, z(.115) + d, .0065 * s, mat='iron', bone=bone, n=4, nseg=2, caps=(0, 0), lods=(0, 1), secs=(None, 3, 3, 3), uvkey=uvkey + 'c', rough=.2, dens=.7)
    if hang is not None: K.pole(name + 'h', z(.03), hang, .008 * s, mat='iron', bone=bone, n=4, nseg=2, caps=(0, 0), lods=(0, 1), uvkey=uvkey + 'h', rough=.2, dens=.6)

def seal(K, name, c, fwd, bone, w=.10, h=.24, lods=(0, 1)):
    f = nz(fwd); c = np.asarray(c, float); x = nz(np.cross([0, 0, 1.], f)); j = rngof(name); a = j.normal(0, .10); dn = V3(0, 0, -1) * np.cos(a) + x * np.sin(a); xx = np.cross(-dn, f)
    P = np.array([[c + xx * (i - .5) * w * -1 + dn * h * t + f * (.012 + .012 * np.sin(t * 3)) for i in (1, 0)] for t in np.linspace(0, 1, 4)]); g = np.cross(P[0, 1] - P[0, 0], P[1, 0] - P[0, 0]) @ f
    if g < 0: P = P[:, ::-1]
    K.sheet(name, P, 'paper', bone, th=.004, lods=lods, rim=False, cols=(None, 2, 2, 2), rows=(None, 2, 2, 2)); K.lathe(name + 'w', [(.030, 0), (.033, .006), (.022, .013), (.0005, .012)], c + f * .012, f, 'wax', bone, n=8, secs=(None, 5), lods=lods, uvkey='waxseal')

def hang(K, name, a, b, drop, bone, tabs=5, nu=None, nv=6, fold=.016, waves=None, hem=.045, n=None, scallop=.45, lods=(0, 1, 2, 3), mat='teamc', dens=1.1, cols=None, rows=None, seed=1, wind=0.):
    """team cloth hung from a to b, its lower edge cut in pointed tongues"""
    a, b = np.asarray(a, float), np.asarray(b, float); nu = nu or tabs * 6 + 1; s = np.linspace(0, 1, nu); t = np.linspace(0, 1, nv); L = np.linalg.norm(b - a); f = nz(np.cross(b - a, [0, 0, -1.])); waves = waves or L * 3.2; r = rngof(name); ph = r.random(3) * 6
    tongue = 1 - scallop * np.abs(((s * tabs) % 1) - .5) * 2; tongue[-1] = tongue[0]; P = np.zeros((nv, nu, 3))
    for j, v in enumerate(t): P[j] = a + (b - a) * s[:, None] - V3(0, 0, 1) * (drop * v * (tongue if scallop else 1) * np.ones(nu))[:, None] + f * ((fold * (np.sin(s * waves * 2 * np.pi + ph[0] + .5 * v) + .4 * np.sin(s * waves * 4.4 + ph[1])) + .004) * (.35 + .65 * v) + wind * v ** 1.5)[:, None]
    K.sheet(name, P, mat, bone, th=.006, hem=hem, dens=dens, cols=cols or (None, tabs * 2 + 1, tabs + 1, 2), rows=rows or (None, 3, 2, 2), lods=lods)

def flag(K, name, base, H_, L_, dirn, bone, seed=1, lods=(0, 1, 2, 3), taper=.45, dens=1.0, nu=11, nv=6):
    """pennant flying along dirn from a pole at base"""
    b = np.asarray(base, float); d = nz(dirn); f = np.cross(d, [0, 0, 1.]); r = rngof(name + str(seed)); ph = r.random(3) * 6; s = np.linspace(0, 1, nu); P = np.zeros((nv, nu, 3))
    for j, v in enumerate(np.linspace(0, 1, nv)): h = 1 - (1 - taper) * s; P[j] = b + d * (L_ * s)[:, None] - V3(0, 0, 1) * (H_ * (.5 - .5 * h + v * h) + .10 * L_ * s ** 2)[:, None] + f * (.085 * L_ * s ** .7 * np.sin(s * 8 + ph[0] + v * .9) + .03 * L_ * np.sin(s * 15 + ph[1]) * s)[:, None]
    K.sheet(name, P, 'teamc', bone, th=.006, hem=.030, hemside='a', cols=(None, 6, 4, 2), rows=(None, 3, 2, 2), dens=dens, lods=lods)

def cwheel(K, name, c, sx, R, w, bone, spokes=10, hub=.085, share='cw', **kw):
    k0 = set(K.charts); parts.wheel(K, name, c, sx, R, w, bone, spokes=spokes, hub=hub, share=share, **kw)
    for k in set(K.charts) - k0:
        if k.endswith('_rim'): K.charts[k].kw['paint'] = parts.ringwood(5, H('#3a281c') * 1.1)
        if k.endswith('_hub'): K.charts[k].mat = 'bone'
def band(K, name, c, ax, r, w, bone, mat='gilt', n=12, th=.010, lods=(0, 1), secs=(None, 7, 5, 4)): K.lathe(name, [(r, -w / 2), (r + th, -w / 2 + .003), (r + th, w / 2 - .003), (r, w / 2)], c, ax, mat, bone, n=n, secs=secs, rows=(None, 4, 2, 2), lods=lods, uvkey=f'band{mat}{round(r, 2)}{round(w, 2)}')
