"""The Brood Chitin Guard, rebuilt for the realistic art set on its first skeleton and clips.

    python chitin_guard.py OUT_DIR [--size 2048] [--ss 2] [--rays 64] [--no-tex]

A rhino beetle that stands guard: a wing-case of overlapping plates in two halves with team lacquer bands, a
humped neck shield with an amber lip, one great horn, and two arms carrying toothed shell shields.
Lengths below are the first model's design numbers; everything is scaled by S.
"""
import argparse, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from creature_kit import *

S = 0.92
RIG = os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/brood/chitinguard/chitinguard.glb')
cr = Creature('chitinguard', RIG)
ROLL = float(os.environ.get('ROLL', 130))      # the old death ended propped on the great horn
def D(*a): return V(*a) * S
def rows(*a): return tuple(a)
SIDES = (('L', 1), ('R', -1))
mirror = lambda f, sx: (lambda u, v: f(u, v) * V(sx, 1, 1))

# ------------------------------------------------------------------ the body's own axis (abdomen)
AX0, AX1 = V(0, .02, .68), V(0, 1.06, .46); AD = unit(AX1 - AX0); AU = V(0, -AD[2], AD[1])
prof = lambda s: np.maximum(0, 1 - np.abs(2 * s - 1) ** 2.5) ** (1 / 2.1)
def shell_pt(s, phi, a, b, lift=0.0):
    """A point on the round wing-case: s along the body, phi from the side (0) over the top (90 deg)."""
    k = prof(s); C = AX0 + (AX1 - AX0) * s[..., None]
    return (C + V(1, 0, 0) * ((a * k + lift) * np.cos(phi))[..., None] + AU * ((b * k + lift) * np.sin(phi))[..., None]) * S

# wing-cases: five overlapping lames a side; each rises toward its back edge and tucks over the next
EDGES = np.array([.055, .235, .415, .60, .78, .975]); DROP = .010
def lame(s):
    i = clamp(np.searchsorted(EDGES, s, 'right') - 1, 0, 4).astype(int)
    f = (s - EDGES[i]) / (EDGES[i + 1] - EDGES[i]); return i, clamp(f), EDGES[i + 1] - s
def es(v): return EDGES[0] + v * (EDGES[-1] - EDGES[0])
def lame_lift(s):
    i, f, back = lame(s); up = .004 + .024 * f ** 1.6
    return np.where((i < 4), up * (1 - smooth(DROP, 0, back) * .5) , up * .7), i, f, back
def elytron(sx):
    def Q(v, t):
        s0 = es(v)
        bow = (.030 * np.sin(np.pi * t) + .006 * np.sin(9 * t) + .005 * np.sin(17 * t + 2 * sx) * smooth(0, .2, t)) * np.sin(np.pi * v)
        lift, i, f, back = lame_lift(s0); s = s0 + bow
        gap = np.radians(.6 + 3.5 * smooth(.80, 1.0, v) ** 2)
        arch = 33 * np.exp(-((s - .575) / .115) ** 2) + 26 * smooth(.16, .04, s)
        ph1 = np.radians(-6 + arch); ph0 = np.pi / 2 - gap; ph = ph0 + (ph1 - ph0) * t
        lift = lift + .016 * np.exp(-((t - 1) / .06) ** 2) + .009 * np.exp(-(t / .035) ** 2) + .016 * np.exp(-((s - .13) / .07) ** 2 - ((t - .62) / .16) ** 2)
        p = shell_pt(s, ph, .475, .425, lift); d = lambda ds, dp: shell_pt(clamp(s + ds, .01, .985), ph + dp, .475, .425)
        n = unit(np.cross(d(0, -.01) - d(0, .01), d(.004, 0) - d(-.004, 0))); n = n * np.sign((n * (p / S - (AX0 + AX1) / 2)).sum(-1, keepdims=True))
        return p * V(sx, 1, 1), n * V(sx, 1, 1)
    f = slab(Q, .040 * S, share=.76, edge=.045, edge_s=.03)
    def feat(u, v):
        t = np.where(u <= .76, u / .76, 1 - (u - .76) / .24); s = es(v); l, i, f_, back = lame_lift(s)
        e = np.minimum(np.minimum(t * .62, (1 - t) * .62), np.minimum(back * .95 + .001, .98 - s) ) * S
        rib = np.sin(t * 11 * 2 * np.pi)                                  # long furrows, as on a real wing-case
        return dict(edge=np.maximum(e, 0), back=back, i=i, t=t, f=f_, growth=np.sin(f_ * 9 * np.pi + 2 * np.sin(5 * t)) * smooth(.45, 1, f_) * .8, rib=rib, dirt=.55 * smooth(.10, .0, f_) * (i > 0), inner=(u > .76) * 1.0)
    return f, feat
def furrows(c):
    r = c.get('rib'); return -.0016 * smooth(.55, 1.0, r) * smooth(.0, .02, c.get('edge')) * (.7 + .5 * noise(c.P, 9, 2, 2))
def bands(c):
    i = c.get('i'); j = noise(c.P, 24, 3, 3) * .06; f = c.get('f') + j
    return ((i == 1) | (i == 3)) * smooth(.16, .24, f) * smooth(.97, .90, f) * (1 - c.get('inner'))
def v_knots(per):
    k = [0]
    w = EDGES[-1] - EDGES[0]
    for a, b in zip(EDGES, EDGES[1:]):
        x = (a - EDGES[0]) / w; y = (b - EDGES[0]) / w
        k += list(np.linspace(x + .004, y - DROP * .9, per)) + ([y - .0015] if b < .97 else [])
    k += [.004, .015, .965, .985, .996, 1]; return np.unique(np.round(k, 5))
for s, sx in SIDES:
    f, ft = elytron(sx)
    cr.add('Elytron' + s, f, rows((slab_us(17, .76, .045, 3), v_knots(4)), (slab_us(11, .76, .045, 2), v_knots(2)), ([0, .02, .25, .5, .74, .76, 1], [0, .02, .22, .42, .62, .81, 1]), ([0, .38, .76, 1], [0, .25, .7, 1])),
           chitin(ribs=furrows, team=bands, rim=.026, grain=(3, .5, 3), pit=.020), 'Abd', feat=ft, dens=1.0)

# the abdomen under them: ringed belly plates with soft skin between
bp = Path([D(*(AX0 + (AX1 - AX0) * t)) for t in (.03, .5, .985)], straight=True)
def belly_prof():
    pr = [(0, 0), (0.0, .16)]; n = 7
    for k in range(n):
        a, b = k / n, (k + 1) / n; R = lambda t: .425 * max(prof(.03 + .955 * t), .30 if t < .5 else .16)
        pr += [(a + .012, R(a + .02) - .022), (a + .035, R(a + .05) + .000), (b - .02, R(b - .01) + .016), (b - .004, R(b - .01) + .010)]
        if k < n - 1: pr += [(b - .010, R(b) - .020)]
    return pr + [(1.0, 0)]
BPR = [(t, r * S) for t, r in belly_prof()]
bel = sweep(bp, BPR, rx=1.0, ry=1.0, xs=lambda a, t: np.where(np.sin(a) < 0, 1 - .20 * np.abs(np.sin(a)) ** 1.5, 1 - .10 * np.sin(a)))
def bel_feat(u, v):
    t = bel.t_of(v); k = np.mod(t * 7, 1.0); r = (1 - k) / 7 * bp.length
    return dict(t=t, k=k, edge=np.where(t > .88, .05 + .1 * (1 - t), np.maximum(r - .004, 0)), skin=np.maximum(smooth(.20, .10, k), smooth(.955, .985, k) * (t < .9)), dirt=.4 * smooth(.3, .1, k))
def blend_mat(a, b, key):
    """Two surfaces on one part, mixed by a feature."""
    def m(c):
        x, y = a(c), b(c); w = c.get(key); o = {k: mix(x[k], y[k], w) for k in x}; return o
    return m
def spir(c):          # breathing holes down each flank, with the Brood's light in them
    r = blend_mat(chitin(tone=BLACKENED, rim=.022, pit=.016, mud=.5), flesh(), 'skin')(c)
    a = np.minimum(np.abs(c.u - .02), np.abs(c.u - .48)) * 2.5; k = (c.get('k') - .5) / 7 * bp.length; d = np.hypot(a / 1.0, k) ; w = smooth(.019, .011, d)
    r['h'] = r['h'] - .004 * w + .0025 * np.exp(-((d - .022) / .005) ** 2); r['col'] = mix(r['col'], srgb('#6d9a35'), w); r['emis'] = r['emis'] + (w * .35)[..., None] * srgb('#a8e05a'); return r
cr.add('Belly', bel, rows((20, np.delete(bel.kv, [5 + 5 * k for k in range(6)])), (13, bel.kv[np.r_[0, 1, [i for k in range(7) for i in (2 + 5 * k, 4 + 5 * k)], -1]]), (9, bel.kv[[0, 3, 9, 16, 23, 29, 34, -1]]), (5, bel.kv[[0, 3, 16, 32, -1]])),
       spir, 'Abd', feat=bel_feat, dens=.75)

# ------------------------------------------------------------------ neck, chest: soft, wrinkled
core = Path([D(0, -.40, .98), D(0, -.18, .92), D(0, .08, .78), D(0, .30, .64), D(0, .46, .60)])
cp = [(0, 0), (.0, .10), (.05, .15), (.2, .185), (.38, .25), (.55, .29), (.72, .30), (.88, .26), (.97, .16), (1, 0)]
cf = sweep(core, [(t, r * S) for t, r in cp], ry=lambda t: 1.0 + .1 * np.sin(np.pi * t))
def cw(P):
    y = P[:, 1] / S; h = smooth(-.18, -.36, y); a = smooth(.20, .42, y); return {'Head': h, 'Abd': a, 'Thorax': 1 - h - a}
def chest_feat(u, v):    # three breastplates below, bare skin up the sides
    t = cf.t_of(v); a = np.abs(np.mod(u + .25, 1.0) - .0); a = np.minimum(a, 1 - a) * 2 * np.pi * .27 * S; k = np.mod(t * 4.2 + .25 * np.cos(2 * np.pi * u) ** 2, 1.0)
    return dict(len=core.length, side=.30 * S * (1 - .25 * (1 - k)) - a, k=k, edge=np.maximum(np.minimum(.30 * S * (1 - .25 * (1 - k)) - a, (.93 - k) * .2), 0), dirt=.4 * smooth(.2, 0, k))
def chest_mat(c):
    x = flesh(fold=30, amp=.005)(c); y = chitin(tone=BLACKENED, rim=.02, mud=.6)(c); y['h'] = y['h'] + .007
    w = smooth(-.002, .003, c.get('side') + .010 * noise(c.P, 12, 2, 2)) * smooth(.95, .93, c.get('k')) * smooth(.0, .02, c.get('k')); return {k: mix(x[k], y[k], w) for k in x}
cr.add('Chest', cf, rows((20, 14), (12, 8), (7, [0, .1, .4, .75, 1]), (4, [0, .15, .6, 1])), chest_mat, cw, feat=chest_feat, dens=.75)
# ------------------------------------------------------------------ the neck shield (pronotum)
PC = V(0, -.02, .98); PR = V(.365, .345, .335)
def rim_angle(az):       # how far down the shield reaches: az 0 = front
    d = np.abs((np.degrees(az) + 180) % 360 - 180)
    return np.radians(np.interp(d, [0, 22, 42, 62, 95, 130, 155, 180], [60, 66, 77, 98, 112, 100, 84, 80]))
from scipy.interpolate import PchipInterpolator
_ang = np.arange(0, 361, 5.0); _sm = ndimage.gaussian_filter1d(rim_angle(np.radians(_ang[:-1])), 2.0, mode='wrap'); _RA = PchipInterpolator(_ang, np.r_[_sm, _sm[0]])
# outline of the shield's cut: fraction of the way to the rim, height above the ellipsoid
PV = np.array([(0, .0), (.12, .003), (.30, .008), (.52, .020), (.600, .032), (.612, .024), (.618, .004), (.70, .004), (.86, .012), (.95, .030), (.985, .036), (1.0, .026), (1.003, .010), (.985, -.006), (.93, -.022), (.75, -.040)])
_q = np.c_[PV[:, 0] * .62, PV[:, 1]]; PK = np.r_[0, np.cumsum(np.linalg.norm(np.diff(_q, axis=0), axis=1))]; PK = PK / PK[-1] * .985; PK = np.r_[PK, 1.0]
PF = np.r_[PV[:, 0], .74]; PH = np.r_[PV[:, 1], -.05]
def pron(u, v):
    az = 2 * np.pi * u; ra = _RA(np.degrees(np.mod(az, 2 * np.pi))); f = np.interp(v, PK, PF); h = np.interp(v, PK, PH)
    wob = (.010 * np.sin(5 * az + 1) + .007 * np.sin(11 * az)) * smooth(.4, .7, f); th = (f + wob) * ra
    n = np.stack([np.sin(th) * np.sin(az), -np.sin(th) * np.cos(az), np.cos(th)], -1)
    # a low keel down the middle, two brow humps in front
    h = h + .020 * np.exp(-(n[..., 0] / .10) ** 2) * smooth(.05, .5, th) * smooth(1.6, .9, th) + .018 * np.exp(-((np.abs(n[..., 0]) - .42) / .16) ** 2 - ((n[..., 1] + .45) / .22) ** 2)
    P = PC + n * PR + unit(n / PR) * h[..., None]
    return P * S
def pclosed(u, v):       # the inside ends on a hidden ring drawn to a point
    p = pron(u, np.minimum(v, .985)); k = smooth(.985, 1.0, v)[..., None]; return p * (1 - k) + D(0, 0, 1.06) * k
def pf(u, v):
    f = np.interp(v, PK, PF); out_ = v < PK[11]; e = np.where(f < .612, (.612 - f) * .55, (1.0 - f) * .55); e = np.where(out_, e, .004 + .3 * np.maximum(1 - f, 0))
    return dict(edge=np.maximum(e, 0), growth=np.sin(f * 62 + 1.5 * np.sin(2 * np.pi * u * 3)) * (smooth(.40, .6, f) * (f < .612) + smooth(.72, .95, f)) * .7, dirt=.6 * np.exp(-((f - .625) / .012) ** 2) * out_)
KP = np.r_[PK]; cr.add('Pronotum', pclosed, rows((38, np.unique(np.r_[KP, (KP[3] + KP[4]) / 2, (KP[7] + KP[8]) / 2])), (26, KP[[0, 1, 2, 3, 4, 6, 8, 9, 10, 12, 14, 16]]), (12, KP[[0, 2, 4, 6, 9, 11, 16]]), (6, KP[[0, 3, 11, 16]])),
       chitin(rim=.034, pit=.021, pit_h=.0016), 'Thorax', feat=pf)
# scutellum: the small plate where neck shield and wing-cases meet
def Qsc(v, t):
    x = (t - .5) * 2 * .11 * (1 - v ** 1.8 * .96); y = .24 + .20 * v; s = (y - .02) / 1.04; ph = np.arccos(clamp(x / .45, -1, 1))
    return shell_pt(s, ph, .475, .425, .040 + .012 * (1 - (2 * t - 1) ** 2)), unit(np.stack([x * 2, 0 * x, 1 + 0 * x], -1) + V(0, -.05, 0))
cr.add('Scutellum', slab(Qsc, .030 * S, share=.7, edge=.12, edge_s=.10), rows((slab_us(8, .7, .12, 2), slab_vs(7, .1)), (slab_us(6, .7, .12, 1), [0, .1, .5, .9, 1]), None, None), chitin(tone=BLACKENED, rim=.018), 'Thorax',
       feat=lambda u, v: dict(edge=np.minimum(np.minimum(np.where(u < .7, u / .7, (1 - u) / .3), 1 - np.where(u < .7, u / .7, (1 - u) / .3)) * .2 * (1 - v * .9), (1 - v) * .18)))

# ------------------------------------------------------------------ head
hp = Path([D(0, -.28, .985), D(0, -.40, .985), D(0, -.52, .955), D(0, -.62, .91), D(0, -.715, .855)])
hr = [(0, 0), (0, .11), (.04, .145), (.22, .195), (.42, .210), (.56, .195), (.68, .165), (.72, .172), (.745, .150), (.84, .125), (.92, .095), (.97, .060), (.995, .02), (1, 0)]
def hx(a, t):            # cheeks, brow ridges over the eyes, a flat scooped face
    up = np.sin(a); sd = np.cos(a)
    return 1 + .10 * np.exp(-((np.abs(sd) - .80) / .16) ** 2 - ((t - .50) / .16) ** 2) * (up > 0) - .10 * np.exp(-((up - .75) / .3) ** 2) * smooth(.7, 1, t) + .05 * np.exp(-((t - .30) / .025) ** 2)
hf = sweep(hp, [(t, r * S) for t, r in hr], rx=1.04, ry=.82, xs=hx)
hknots = lambda n: np.unique(np.r_[hf.kv, (hf.kv[3:6] + hf.kv[4:7]) / 2]) if n > 9 else hf.kv[[0, 1, 2, 3, 4, 5, 7, 9, 11, -1]]
cr.add('Head', hf, rows((24, hknots(12)), (14, hknots(7)), (8, [0, .12, .35, .6, .85, 1]), (5, [0, .2, .6, 1])), chitin(tone=BLACKENED, rim=.03, pit=.013), 'Head', feat=lambda u, v: dict(edge=np.abs(hf.t_of(v) - .30) * hp.length + .006, dirt=.3 * smooth(.8, 1, v)))
def blob(c, r, R=None, q=2.0):
    c = np.array(c, float); r = np.array(r, float); R = np.eye(3) if R is None else R
    def fn(u, v):
        a = 2 * np.pi * u; th = np.pi * v; p = np.stack([np.sin(th) * np.cos(a), np.sin(th) * np.sin(a), np.cos(th)], -1); return c + (p * r) @ R.T
    return fn
def rz(deg):
    a = np.radians(deg); return np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1.0]])
for s, sx in SIDES:
    cr.add('Eye' + s, blob(D(sx * .188, -.535, 1.0), V(.044, .070, .056) * S, rz(-20 * sx)), rows((16, 10), (10, 6), (6, 4), None), eye_mat(), 'Head', dens=1.5)
    # heavy lids: a rolled socket ring round each eye
    ep = [D(sx * (.188 + .012 * 0), -.535, 1.0) + rz(-20 * sx) @ (V(sx * .012, .083 * np.cos(a), .066 * np.sin(a)) * S) for a in np.linspace(0, 2 * np.pi, 17)]
    pth = Path(ep, up=(sx, 0, 0))
    cr.add('Socket' + s, sweep(pth, [(0, .015 * S), (.25, .021 * S), (.5, .014 * S), (.75, .016 * S), (1, .015 * S)]), rows((6, 14), (4, 9), None, None), chitin(tone=BLACKENED, rim=.0, pit=.009, pit_h=.0007), 'Head', dens=1.0)
    # biting jaws, with teeth on the inner edge
    jaw = spike(D(sx * .075, -.655, .855), D(sx * .018, -.865, .765), .046 * S, bend=(sx * .26, 0, -.02), flat=.62, sink=.03, tip_r=.004, xs=lambda a, t, k=sx: 1 + .34 * np.exp(-((np.cos(a) * k * -1 - 1) / .25) ** 2) * np.maximum(0, np.sin(t * 3.4 * 2 * np.pi)) * smooth(.15, .3, t) * smooth(.95, .8, t))
    cr.add('Jaw' + s, jaw, rows((9, skn(jaw, np.linspace(.05, .96, 12))), (7, skn(jaw, [.15, .3, .45, .62, .8])), (3, skn(jaw, [.5])), None), horn_mat('#3c1a0d', '#8f5220', '#140a07', rings=8, tip_at=.6), 'Head', feat=lambda u, v: dict(t=v), dens=1.2)
    # feelers by the mouth
    pp = Path([D(sx * .06, -.67, .83), D(sx * .10, -.74, .79), D(sx * .095, -.79, .73), D(sx * .07, -.80, .68)])
    cr.add('Palp' + s, sweep(pp, [(0, 0), (0, .014 * S), (.28, .017 * S), (.33, .010 * S), (.38, .015 * S), (.62, .017 * S), (.68, .009 * S), (.73, .014 * S), (.93, .015 * S), (1, 0)]), rows((6, 11), None, None, None), chitin(tone=MAHOGANY, rim=.0, pit=.008, pit_h=.0004), 'Head', dens=.8)
    # antennae: a jointed stalk, then a fan of three clubbed leaves
    ap = Path([D(sx * .085, -.565, 1.045), D(sx * .115, -.62, 1.10), D(sx * .145, -.665, 1.145)])
    cr.add('Scape' + s, sweep(ap, [(0, 0), (0, .020 * S), (.10, .024 * S), (.45, .017 * S), (.50, .012 * S), (.55, .018 * S), (.74, .019 * S), (.78, .011 * S), (.82, .017 * S), (.97, .018 * S), (1, 0)]), rows((7, 11), (5, 5), (3, 1 + 1), None), chitin(tone=BLACKENED, rim=0, pit=.008, pit_h=.0004), f'Ant.{s}1', dens=.9)
    b = D(sx * .143, -.662, 1.142); leaf = []
    for k in range(3):
        d = unit(V(sx * (.75 - .42 * k), -.62 - .22 * k, .42 + .20 * k)); leaf.append((spike(b, b + d * .135 * S, .011 * S, flat=2.6, up=(sx, .3, .4), tip_r=.007 * S, sink=.008, xs=lambda a, t: .55 + 1.0 * np.sin(np.pi * clamp(t * .92 + .06)) ** .7), f'Ant.{s}2'))
    cr.add('Club' + s, leaf[0][0], rows((8, skn(leaf[0][0], [.1, .3, .55, .8, .94])), (5, skn(leaf[0][0], [.4, .85])), (3, skn(leaf[0][0], [.6])), None), chitin(tone=('#8a4a12', '#c9832e'), rim=0, pit=.007, pit_h=.0004), f'Ant.{s}2', inst=leaf, dens=1.1)
cr.add('Mouth', blob(D(0, -.675, .825), V(.085, .06, .055) * S), rows((10, 6), (7, 4), None, None), flesh(fold=30, amp=.002), 'Head', feat=lambda u, v: dict(len=.15), dens=.7)
def lab(v, t):
    a = (t - .5) * 2.0; w = .096 * (1 - .28 * v ** 2); return S * np.stack([w * np.sin(a) / .84, -.645 - .120 * v + .035 * a * a, .890 - .050 * v - .040 * a * a], -1)
def Qlab(v, t): n = plate_normal(lab, v, t); return lab(v, t), n * np.sign(n[..., 2:3])
cr.add('Labrum', slab(Qlab, .026 * S, share=.7, edge=.1, edge_s=.12), rows((slab_us(8, .7, .1, 2), slab_vs(6, .12)), (slab_us(6, .7, .1, 1), 4), None, None), chitin(rim=.016, pit=.010, pit_h=.0007), 'Head', feat=lambda u, v: dict(edge=(1 - v) * .085))

# the great horn (its first path), keeled and toothed along the top; two cheek prongs
hornT = lambda c: None
def keel(a, t):
    up = np.exp(-((np.sin(a) - 1) / .28) ** 2); dn = np.exp(-((np.sin(a) + 1) / .35) ** 2)
    teeth = np.maximum(0, np.sin((np.maximum(t, 0) ** .85) * 7 * 2 * np.pi - .6)) ** .8
    return 1 + up * (.20 + .26 * teeth * smooth(.22, .32, t) * smooth(.80, .62, t)) + dn * .10
H = spike(None, None, .118 * S, up=(0, -1, 0), power=.80, xs=keel, tip_r=.004, n=14, flare=.045 * S, pts=[D(0, -.52, .92), D(0, -.475, 1.05), D(0, -.445, 1.16), D(0, -.465, 1.30), D(0, -.66, 1.46), D(0, -.98, 1.62)])
def hkn(f, n): return skn(f, np.linspace(.03, .985, n))
cr.add('Horn', H, rows((14, hkn(H, 26)), (10, hkn(H, 14)), (5, skn(H, [.12, .3, .5, .75])), (3, skn(H, [.45]))), horn_mat(base_at=.40), 'Head', feat=lambda u, v: dict(t=v), dens=1.15)
for s, sx in SIDES:
    p = spike(D(sx * .125, -.60, .955), D(sx * .22, -.96, 1.22), .058 * S, bend=(sx * .10, .25, 0), up=(0, 0, 1), sink=.05, tip_r=.003, flare=.022 * S, xs=lambda a, t: 1 + .14 * np.sin(a * 2 + 1) * (1 - t))
    cr.add('Prong' + s, p, rows((9, hkn(p, 8)), (7, hkn(p, 4)), (4, skn(p, [.4])), (3, skn(p, []))), horn_mat(rings=12, base_at=.46), 'Head', feat=lambda u, v: dict(t=v), dens=1.0)
sh = spike(D(0, -.19, 1.28), D(0, -.14, 1.535), .062 * S, bend=(0, -.20, 0), up=(0, -1, 0), sink=.05, flare=.05 * S, tip_r=.003, xs=lambda a, t: 1 + .15 * np.exp(-((np.sin(a) + 1) / .3) ** 2))
cr.add('NeckHorn', sh, rows((11, hkn(sh, 8)), (8, hkn(sh, 4)), (4, skn(sh, [.4])), (3, skn(sh, []))), horn_mat('#35150c', '#9a5a22', '#1a0d08', rings=9), 'Thorax', feat=lambda u, v: dict(t=v))

# ------------------------------------------------------------------ limbs
LEG = {'L1': ((.22, -.26, .98), (.31, -.28, 1.00), (.60, -.34, .78), (.54, -.58, .80), (.50, -.72, .86)),
       'L2': ((.28, .08, .62), (.36, .08, .62), (.62, .04, .82), (.72, .02, .34), (.74, .00, .0)),
       'L3': ((.28, .58, .58), (.36, .60, .58), (.62, .66, .76), (.70, .74, .32), (.72, .78, .0))}
def chain(bones, P, bl):
    """Weights of soft skin along a jointed limb, blending over +-bl metres at each joint."""
    P = np.array(P); d = np.diff(P, axis=0); L = np.linalg.norm(d, axis=1); st = np.r_[0, np.cumsum(L)]
    def w(X):
        best = np.full(len(X), 1e9); s = np.zeros(len(X))
        for i in range(len(L)):
            t = clamp(((X - P[i]) @ d[i]) / L[i] ** 2); r = np.linalg.norm(P[i] + t[:, None] * d[i] - X, axis=1); k = r < best; best[k] = r[k]; s[k] = (st[i] + t * L[i])[k]
        o = {}; up = np.ones(len(X))
        for i, b in enumerate(bones):
            nx = smooth(st[i + 1] - bl, st[i + 1] + bl, s) if i < len(bones) - 1 else np.zeros(len(X)); o[b] = up * (1 - nx); up = up * nx
        return o
    return w
def sl(kv):               # a sleeve's outline for level 1: keeps the lips, drops the inside rounding
    n = len(kv); return kv[np.r_[0, 1, 4, 5:n - 5, n - 5, n - 2, n - 1]]
def pole(path, r0, r1):   # a plain prism from joint to joint for the far levels, so a leg never breaks up
    f = sweep(path, [(-.03, 0), (-.03, r0 * S), (1.03, r1 * S), (1.03, 0)]); return f.kv, f
def s2(kv): return kv[[0, 4, len(kv) // 2, -5, -1]]
def s3(kv): return kv[[0, 5, -6, -1]]
def ridged(k, amt, ph=0.0): return lambda a, t: 1 + amt * np.abs(np.cos(k * a / 2 + ph)) ** 6
def limb_feat(f, L):
    def g(u, v):
        t = f.t_of(v); lo, hi = f.t_of(np.array(.0)), f.t_of(np.array(1.0)); a, b = min(lo, hi), max(lo, hi)
        ins = np.minimum(v, 1 - v); return dict(edge=np.maximum(np.minimum(t - f.a, f.b - t), 0) * L, t=t, dirt=.5 * (ins < .12), growth=.6 * np.sin(t * L * 420) * smooth(.05, .0, np.minimum(t - f.a, f.b - t) * L))
    return g
SEG = chitin(tone=BLACKENED, rim=.022, pit=.015, mud=.5, grain=(1, 1, .4))
AMB = chitin(tone=('#6b3310', '#a8662a'), edge=('#4a2210', '#8a5222'), rim=.016, pit=.012, pit_h=.0008, mud=.25)
for n0, pts in LEG.items():
    arm = n0 == 'L1'; k_ = .85 if arm else 1.0
    for s, sx in SIDES:
        n = s + n0[1]; hip, co, kn, an, ft = [D(sx * p[0], p[1], p[2]) for p in pts]; bn = [f'{n}.{x}' for x in ('coxa', 'femur', 'tibia', 'tarsus')]
        up = (0, 0, 1) if not arm else (0, 0, 1)
        # soft inner limb, seen only at the joints
        inner = Path([hip, co, kn, an, ft], straight=True); q = inner.knots
        r = [(0, 0), (0, .085), (q[1] * .6, .085), (q[1], .070), (q[1] + .06, .058), (q[2] - .05, .052), (q[2], .058), (q[2] + .05, .044), (q[3] - .03, .036), (q[3], .036), (q[3] + .04, .026), (.93 if not arm else .72, .014), (.95 if not arm else .76, 0)]
        ff = sweep(inner, [(a, b * k_ * S) for a, b in r])
        kn0 = np.unique(ff.kv)
        cr.add('Flesh' + n, ff, rows((8, kn0), (6, kn0[[0, 1, 3, 5, 6, 7, 9, 12]]), None, None), flesh(fold=85, amp=.0028), chain(bn, [hip, co, kn, an, ft], .045), feat=lambda u, v, L=inner.length: dict(len=L), dens=.62)
        # a soft ball in the knee keeps it whole when the leg folds right up
        cr.add('Ball' + n, blob(kn, V(.074, .074, .074) * k_ * S), rows((8, 5), (6, 4), None, None), flesh(fold=60, amp=.002), bn[2], feat=lambda u, v: dict(len=.17), dens=.4)
        # hip: a thick collar plate
        hpth = Path([hip, co], straight=True)
        cx = sleeve(hpth, [(0, .105 * k_ * S), (.4, .118 * k_ * S), (.8, .108 * k_ * S), (1, .098 * k_ * S)], -.1, 1.15, lip=.014, depth=.045, xs=ridged(3, .06, sx)); cx.a, cx.b = -.1, 1.15
        cr.add('Coxa' + n, cx, rows((9, np.delete(cx.kv, [2, 3, -3, -4])), (7, sl(cx.kv)[[0, 2, 4, 5, 7, -1]] if len(cx.kv) > 13 else sl(cx.kv)), (5, s2(cx.kv)), None), SEG, bn[0], feat=limb_feat(cx, hpth.length), dens=.7)
        # thigh
        fp = Path([co, co + (kn - co) * .5 + V(0, 0, .028 * S), kn])
        fe = sleeve(fp, [(0, .078 * k_ * S), (.18, .094 * k_ * S), (.45, .106 * k_ * S), (.72, .096 * k_ * S), (.9, .082 * k_ * S), (1, .080 * k_ * S)], .10, .90, lip=.012, depth=.04, rx=.86, ry=1.10, xs=ridged(3, .09, .5 + sx)); fe.a, fe.b = .10, .90
        cr.add('Femur' + n, fe, rows((11, np.delete(fe.kv, [3, -4])), (8, sl(fe.kv)), (5, *pole(fp, .092 * k_, .085 * k_)), (3, *pole(fp, .10 * k_, .09 * k_))), SEG, bn[1], feat=limb_feat(fe, fp.length), dens=.95)
        # kneecap
        kd = unit(unit(kn - co) - unit(an - kn)); out_ = unit(kd + V(sx * .15, 0, .25)); sd = unit(np.cross(out_, unit(an - co))); al = np.cross(sd, out_); R = np.stack([sd, al, out_], 1)
        def cap(u, v, c=kn + out_ * .006, R=R, k=k_):
            a = 2 * np.pi * u; f = np.interp(v, [0, .2, .45, .62, .70, .76, .84, .985, 1], [0, .42, .80, 1.0, 1.03, 1.0, .90, .70, 0]); h = np.interp(v, [0, .2, .45, .62, .70, .76, .84, .985, 1], [1.0, .93, .66, .22, .02, -.10, -.02, .30, .5])
            m = 1 + .05 * np.sin(3 * a + 1) + .03 * np.sin(7 * a)
            h = h + .10 * np.exp(-(np.cos(a) * f / .16) ** 2) * (v < .6) * smooth(0, .3, f)
            return c + (np.stack([f * m * np.cos(a) * .082, f * m * np.sin(a) * .104, h * .072], -1) * k * S) @ R.T
        cr.add('Knee' + n, cap, rows((12, [0, .2, .33, .45, .58, .70, .77, 1]), (8, [0, .25, .5, .70, 1]), (5, [0, .35, .70, 1]), None), AMB, bn[1],
               feat=lambda u, v: dict(edge=np.abs(v - .70) * .17, growth=np.sin(v * 60) * smooth(.3, .6, v) * (v < .7)), dens=1.0)
        # shin: keeled, thorns down the outside
        tp = Path([kn, kn + (an - kn) * .5 + V(sx * .012, 0, 0) * S, an]); rr = [(0, .056), (.12, .066), (.4, .058), (.75, .064), (.93, .076), (1, .078)] if not arm else [(0, .064), (.2, .070), (.6, .062), (1, .060)]
        ti = sleeve(tp, [(a, b * k_ * S) for a, b in rr], .09 if not arm else .16, .93 if not arm else .92, lip=.010, depth=.035, xs=ridged(4, .10, .3 * sx)); ti.a, ti.b = (.09, .93) if not arm else (.16, .92)
        cr.add('Tibia' + n, ti, rows((10, np.delete(ti.kv, [3, -4])), (7, sl(ti.kv)), (4, *pole(tp, .070 * k_, .072 * k_)), (3, *pole(tp, .074 * k_, .062 * k_))), SEG, bn[2], feat=limb_feat(ti, tp.length), dens=.95)
        th = []; outw = unit(V(sx, -.15, .12)); rng = np.random.default_rng(hash_ := (ord(s) * 7 + int(n0[1])))
        if not arm:
            for j, t in enumerate(np.linspace(.22, .84, 4)):
                for side in (0, 1):
                    dr = unit(outw * (.9 if side == 0 else .25) + V(0, (.35 if side == 0 else 1.0) * (1 if j % 2 else -1) * (.6 if side == 0 else 1), 0) + unit(an - kn) * .45)
                    b = kn + (an - kn) * (t + rng.uniform(-.03, .03)); ln = rng.uniform(.075, .12) * S * (.8 + .4 * t); e0 = b + unit(dr - unit(an - kn) * dr.dot(unit(an - kn))) * .046 * S
                    th.append((spike(e0, e0 + dr * ln, .0175 * S, bend=unit(an - kn) * .12, sink=.012, tip_r=.0012, n=4), bn[2]))
            cr.add('Thorns' + n, th[0][0], rows((5, skn(th[0][0], [.45])), (3, skn(th[0][0], [])), None, None), horn_mat('#3b1b10', '#b87530', '#1a0d08', rings=3), bn[2], inst=th, feat=lambda u, v: dict(t=v), dens=1.0)
            # foot: a tapering run of beads, then two hooked claws and a pad on the ground
            tq = Path([an, ft + V(0, 0, .030 * S)], straight=True); pr = [(.02, 0), (.02, .036)]; nb = 5
            for j in range(nb):
                a, b = .02 + .93 * j / nb, .02 + .93 * (j + 1) / nb; R0 = .048 - .0042 * j
                pr += [(a + .012, R0 * .66), (a + .05, R0 * .78), (b - .02, R0 * 1.16), (b - .004, R0 * 1.06)] + ([(b - .002, R0 * .55)] if j < nb - 1 else [])
            ta = sweep(tq, [(a, b * S) for a, b in pr] + [(.985, 0)], xs=ridged(4, .10, .3)); ta.a, ta.b = .02, .98
            cr.add('Tarsus' + n, ta, rows((8, np.delete(ta.kv, [3 + 5 * j for j in range(5)])), (6, ta.kv[np.r_[0, [i for j in range(5) for i in (2 + 5 * j, 4 + 5 * j)], -2, -1]]), (4, *pole(tq, .052, .034)), (3, *pole(tq, .056, .036))), SEG, bn[3],
                   feat=lambda u, v, f=ta: dict(edge=.05 * (1 - np.mod((f.t_of(v) - .02) / .93 * nb, 1.0)), dirt=.35 + .5 * smooth(.55, 1, v)), dens=.9)
            g = ft + V(0, 0, .034 * S); cl = []
            for ang in (-38, 26, 160):
                d = rz(ang * sx) @ V(0, -1, 0); L = (.135 if ang != 160 else .085) * S; cl.append((spike(g, g + d * L - V(0, 0, .034 * S), .021 * S, bend=(0, 0, .24), sink=.012, tip_r=.0016, n=6), bn[3]))
            cr.add('Claws' + n, cl[0][0], rows((6, skn(cl[0][0], [.25, .5, .78])), (4, skn(cl[0][0], [.45])), (3, skn(cl[0][0], [])), None), horn_mat('#3b1b10', '#a86a2a', '#120a07', rings=5), bn[3], inst=cl, feat=lambda u, v: dict(t=v), dens=1.1)

# ------------------------------------------------------------------ the shields
def shield(sx):
    c = D(sx * .50, -.70, .90); R = rz(-35 * sx); rng = np.random.default_rng(5 + sx); nt = 13
    ph = np.sort((np.arange(nt) + rng.uniform(-.22, .22, nt)) / nt); amp = rng.uniform(.7, 1.15, nt); amp[rng.integers(0, nt, 1)] = .3
    w = np.diff(np.r_[ph, ph[0] + 1])
    def tooth(u):          # hooked teeth cut into the rim itself; no two the same size
        x = np.mod(u - ph[0], 1.0) + ph[0]; i = clamp(np.searchsorted(ph, x, 'right') - 1, 0, nt - 1).astype(int); f = (x - ph[i]) / w[i]
        return np.where(f < .62, f / .62, (1 - f) / .38) ** 1.25 * amp[i]
    # outline from the middle of the face to the rim and back behind: (reach, height)
    pv = np.array([(0, .070), (.10, .069), (.20, .060), (.30, .050), (.335, .046), (.345, .030), (.36, .024), (.50, .030), (.62, .036), (.655, .032), (.665, .014), (.70, .010), (.82, .012), (.93, .012), (1.0, .000), (.93, -.014), (.75, -.022), (.40, -.030), (0, -.034)])
    q = np.c_[pv[:, 0] * .26, pv[:, 1]]; kv = np.r_[0, np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]; kv /= kv[-1]
    def fn(u, v):
        a = 2 * np.pi * u; f = np.interp(v, kv, pv[:, 0]); h = np.interp(v, kv, pv[:, 1])
        r = 1 + .26 * tooth(u) * smooth(.84, 1.0, f) + (.03 * np.sin(3 * a + sx) + .02 * np.sin(5 * a)) * smooth(.2, .4, f) * smooth(1, .7, f)
        x = f * r * np.cos(a) * .188; z = f * r * np.sin(a) * (.355 + .02 * np.sin(a) * -1)
        x = x * (1 - .16 * smooth(0, .4, -z)) ; y = -h + 1.35 * x * x + .22 * z * z - .010 * np.exp(-(x / .03) ** 2) * (f < .95) * (v < kv[14])
        return c + (np.stack([x, y, z], -1) * S) @ R.T
    def feat(u, v):
        a = 2 * np.pi * u; f = np.interp(v, kv, pv[:, 0]); front = v < kv[14]; e = np.where(f < .34, .34 - f, np.where(f < .66, .66 - f, 1.02 - f)) * .24
        return dict(edge=np.maximum(np.where(front, e, .05), 0), f=f, front=front * 1.0, x=f * np.cos(a) * .188, z=f * np.sin(a) * .355, growth=.6 * np.sin(f * 70 + 2.2 * np.sin(2 * a + 1) + 1.3 * np.sin(5 * a)) * (.6 + .4 * np.sin(3 * a + f * 9)) * front * smooth(.36, .5, f), dirt=front * .7 * (np.exp(-((f - .355) / .015) ** 2) + np.exp(-((f - .68) / .015) ** 2)))
    us = np.unique(np.mod(np.r_[ph, ph + w * .3, ph + w * .62], 1.0)); us = np.unique(np.round(np.r_[0, us[(us > .004) & (us < .996)], 1], 5))
    u1 = np.unique(np.mod(np.r_[ph, ph + w * .62], 1.0)); u1 = np.unique(np.round(np.r_[0, u1[(u1 > .004) & (u1 < .996)], 1], 5))
    return fn, feat, kv, us, u1
shell_a = chitin(rim=.026, pit=.018, pit_h=.0015, grain=(2, 2, .5), wear=1.35)
def shield_mat(c):
    f = c.get('f'); fr = c.get('front'); x, z = c.get('x'), c.get('z'); j = noise(c.P, 26, 3, 3) * .010
    band = smooth(.052, .040, np.abs(z - .150 - 1.1 * np.abs(x) * .35 + j)) * fr * smooth(1.02, .92, f)          # a team stripe across the top
    base = chitin(rim=.026, pit=.018, pit_h=.0015, grain=(2, 2, .5), wear=1.35, team=lambda _: band)(c); am = chitin(tone=('#6f3711', '#b27230'), edge=('#a56a2a', '#dcae66'), rim=.014, pit=.014, team=lambda _: band)(c)
    w = smooth(.665, .655, f) * fr; r = {k: mix(base[k], am[k], w) for k in base}
    # the living window in the middle: thick, wet, lit from inside, with veins
    g = smooth(.215, .185, f + noise(c.P, 30, 1, 2) * .012) * fr; ve = np.maximum(1 - np.abs(noise(c.P, 24, 2, 3)) / .10, 0); lime = mix(srgb('#4c6f1f'), srgb('#a9d24e'), clamp(.5 + .4 * noise(c.P, 18, 4, 2) - .55 * ve))
    r['col'] = mix(r['col'], lime, g); r['rough'] = mix(r['rough'], .10, g); r['h'] = r['h'] * (1 - g) + g * .0022 * ve; r['team'] = r['team'] * (1 - g)
    r['emis'] = ((g * clamp(.42 - .3 * ve))[..., None]) * srgb('#a8e05a'); return r
for s, sx in SIDES:
    fn, ft_, kv, us, u1 = shield(sx); n = s + '1'
    cr.add('Shield' + s, fn, rows((us, kv[[0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 13, 14, 15, 17, 18]]), (u1, kv[[0, 2, 4, 6, 9, 11, 14, 16, 18]]), (u1[::2] if u1[::2][-1] == 1 else np.r_[u1[::2], 1], kv[[0, 5, 14, 18]]), (6, kv[[0, 14, 18]])), shield_mat, f'{n}.tarsus', feat=ft_, dens=1.15)
    # the forearm grips the back of the shield: a flared mount
    an, ft = D(sx * .54, -.58, .80), D(sx * .50, -.72, .86); mp = Path([an + (an - ft) * .1, an + (ft - an) * .5, ft], straight=True)
    mt = sleeve(mp, [(0, .058 * S), (.35, .060 * S), (.7, .075 * S), (1, .100 * S)], .04, .60, lip=.010, depth=.03, xs=ridged(4, .10)); mt.a, mt.b = .04, .60
    cr.add('Mount' + s, mt, rows((10, sl(mt.kv)), (7, s2(mt.kv)), (4, s3(mt.kv)), None), SEG, f'{n}.tarsus', feat=limb_feat(mt, mp.length), dens=.8)

if __name__ == '__main__':
    a = argparse.ArgumentParser(); a.add_argument('out'); a.add_argument('--size', type=int, default=2048); a.add_argument('--ss', type=int, default=1); a.add_argument('--rays', type=int, default=48); a.add_argument('--no-tex', action='store_true')
    a = a.parse_args(); lie_down(cr, roll=ROLL, pitch=-10, rest=('Elytron', 'Pronotum', 'Horn', 'Head'), bend={'Abd': 20})
    cr.build(a.out, a.size, a.ss, a.rays, not a.no_tex)
    if '-v' in os.environ.get('KIT', ''):
        for l in range(4):
            print(l, {m: sum(len(x['F']) for x in cr.mesh(l) if x['name'] == m) for m in dict.fromkeys(x['name'] for x in cr.mesh(l))})
