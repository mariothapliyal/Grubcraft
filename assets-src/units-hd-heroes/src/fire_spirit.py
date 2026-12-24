"""The Fire Spirit: a kitsune of living fire. White lacquer Inari fox mask with scarlet markings, an ember hide under layered
tongues of flame, black forelegs like a fox's stockings, five burning tails, a team bib with bells and three circling fox-fires."""
import os, sys
os.environ['GAME_SKEL'] = OLD = '/mnt/project-files/assets-src/grubcraft/ember/fire-spirit/fire-spirit.glb'
import numpy as np
import rv
from rv import *
from skimage.measure import marching_cubes
OUT = sys.argv[1]; rng = np.random.default_rng(9); rv.reset(); u = Unit('fire-spirit', OLD); u.fillin = False; A = lambda *a: np.array(a, float)
# ---------------------------------------------------------------- distance fields
def ell(P, c, r): q = (P - c) / r; k = np.linalg.norm(q, axis=1); return (k - 1) * min(r)
def cone(P, a, b, ra, rb, s=(1, 1, 1)):
    s = A(*s); a, b = A(*a), A(*b); d = (b - a) / s; q = (P - a) / s; t = np.clip(q @ d / (d @ d), 0, 1); return (np.linalg.norm(q - t[:, None] * d, axis=1) - (ra + (rb - ra) * t)) * min(s)
def smin(k, *D):
    r = D[0]
    for d in D[1:]: h = np.clip(.5 + .5 * (d - r) / k, 0, 1); r = d * (1 - h) + r * h - k * h * (1 - h)
    return r
def smax(k, a, b): return -smin(k, -a, -b)
def march(f, lo, hi, vox):
    lo, hi = A(*lo), A(*hi); n = np.ceil((hi - lo) / vox).astype(int) + 1; g = np.stack(np.meshgrid(*[lo[i] + np.arange(n[i]) * vox for i in range(3)], indexing='ij'), -1)
    D = np.concatenate([f(s.reshape(-1, 3)) for s in np.array_split(g, 24)]).reshape(n); v, t, *_ = marching_cubes(D, 0.); v = v * vox + lo; return v, outward(v, t.astype(int))
def grad(f, P, e=.002): return nz(np.stack([f(P + e * np.eye(3)[i]) - f(P - e * np.eye(3)[i]) for i in range(3)], 1))
def onto(f, P, off=0., it=12):
    P = np.array(P, float)
    for _ in range(it): P = P - grad(f, P) * (f(P) - off)[:, None] * .8
    return P
def spl(P, n):
    from scipy.interpolate import CubicSpline
    P = np.asarray(P, float); s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; return CubicSpline(s / s[-1], P)(np.linspace(0, 1, n))
def polyd(P, L, w):
    """distance to a polyline divided by its local half width"""
    r = np.full(len(P), 9.); w = np.broadcast_to(w, len(L))
    for a, b, wa, wb in zip(L, L[1:], w, w[1:]): d = b - a; t = np.clip((P - a) @ d / (d @ d), 0, 1); r = np.minimum(r, np.linalg.norm(P - a - t[:, None] * d, axis=1) / (wa + (wb - wa) * t))
    return r
# ---------------------------------------------------------------- weights
def bw(P): t = np.clip((-P[:, 2] + .10) / .30, 0, 1); n = sm(P[:, 2] + .6 * (P[:, 1] - .70), .23, .34) * (P[:, 1] > .60); W = np.zeros((len(P), NB)); W[:, SK.i['Body']] = (1 - t) * (1 - n); W[:, SK.i['Hip']] = t * (1 - n); W[:, SK.i['Neck']] = n; return W
def lw(s):
    def f(P):
        W = np.zeros((len(P), NB)); a = sm(P[:, 1], .56, .47); b = sm(P[:, 1], .34, .26); W[:, SK.i['Body']] = 1 - a; W[:, SK.i['Fore1.' + s]] = a * (1 - b); W[:, SK.i['Fore2.' + s]] = a * b; return W
    return f
# ---------------------------------------------------------------- materials
CORE, MID, DEEP, CHAR = A(.50, .25, .022), A(.40, .068, .003), A(.15, .009, .001), A(.012, .007, .006)
def ramp(t): t = np.clip(t, 0, 1)[:, None]; return np.where(t < .45, CORE + (MID - CORE) * t / .45, MID + (DEEP - MID) * (t - .45) / .55)
fire = Mat('flame', (0, 0, 0), (.55, .75), vcol=True, var=.05, dirt=None, emit='col')
mask = Mat('mask', (0, 0, 0), (.22, .42), scan='Wood026', scale=5, amt=.10, bump=.12, bdist=.0008, var=.10, varf=9, dirt=(.75, (.16, .10, .055)), vcol=True)
char = Mat('nose', (.012, .010, .010), (.18, .3), dirt=None)
gold = Mat('gold', (.62, .42, .15), (.26, .45), metal=1., scan='Metal032', scale=5, amt=.4, bump=.3, bdist=.001, dirt=(.8, (.05, .03, .012)))
team = Mat('team', (.62, .62, .62), (.55, .75), scan='Fabric062', scale=9, amt=.55, bump=.7, bdist=.0014, var=.14, dirt=(.6, (.12, .10, .09)), team=True)
rope = Mat('cord', (.48, .40, .27), (.75, .9), scan='Rope001', scale=9, amt=.6, bump=.8, bdist=.0018, dirt=(.8, (.09, .06, .03)))
# ---------------------------------------------------------------- body
def bodyf(P):
    Q = P * [1, 1, 1]; L = [ell(Q, A(0, .635, .13), A(.125, .165, .165)), ell(Q, A(0, .665, -.05), A(.105, .125, .20)), ell(Q, A(0, .665, -.23), A(.098, .115, .14)), cone(Q, (0, .70, .17), (0, .875, .41), .105, .085)]
    for s in (1, -1): L += [cone(Q, (s * .075, .66, .12), (s * .09, .50, .185), .075, .058), ell(Q, A(s * .06, .63, -.22), A(.065, .10, .11))]
    return smin(.05, *L)
def hidecol(P, hot=0.):
    c = 1 - np.abs(noise(P * [1, 1, .55], 13, 3, 4)) * 3.2; c2 = 1 - np.abs(noise(P, 34, 2, 8)) * 4; g = np.clip(.8 * sm(c, .72, 1.) + .35 * sm(c2, .7, 1.) + hot, 0, 1)[:, None]; h = noise(P, 6, 2, 1); return CHAR + .05 * MID + (ramp(.75 - .45 * g[:, 0] + .15 * h) - CHAR) * g
v, f = march(bodyf, (-.26, .36, -.42), (.26, 1.02, .54), .006); bV, bT = v, f
u.add('Hide', v, f, fire, bw, 1100, .8, sub=0, disp=lambda P, N: .004 * noise(P * [1, 1, .5], 22, 3, 5), vcol=lambda P, N: hidecol(P, .25 * sm(P[:, 2], .0, -.35)))
# ---------------------------------------------------------------- flame locks
def locks(name, L, W, dens=.55, drop=True, keep=True, grp=None):
    """L: list of (base, dir, bend, length, width, face normal, heat 0..1, seed)"""
    H = []; Lo = []; C = []
    prof = lambda t: (np.interp(t, [0, .12, .32, .62, .86, 1], [.55, .88, 1., .62, .24, .02]))
    for b, d, bend, ln, w, n, heat, sd in L:
        side = nz(np.cross(d, n)); g = np.random.default_rng(int(sd)); ph, am = g.uniform(0, 6.3), g.uniform(.05, .12); tw = g.uniform(-.8, .8)
        cv = lambda t: b + np.outer(t * ln, d) + np.outer(ln * t * t, bend) + np.outer(ln * am * (np.sin(t * 5.2 + ph) - np.sin(ph)) * t, side)
        t = np.linspace(0, 1, 15); v, f = tube(cv(t), w * prof(t), 10, up=n, flat=.42, twist=tw, shape=lambda a: 1 + .13 * np.cos(3 * a)); H.append((v, f)); C.append(ramp(np.repeat(t, 10) * (1.15 - .75 * heat) - .10 * heat + .10 * np.cos(np.tile(np.arange(10), 15) * 1.88 + ph)))
        t = np.array([0, .30, .66, 1.]); Lo.append(tube(cv(t), w * prof(t) * [1, 1, 1.05, 1], 4, cap=False, up=n, flat=.5, twist=tw))
    v, f = merge(*H); C = np.concatenate(C); a, q = merge(*Lo)
    p = u.add(name, v, f, fire, W, 400, dens, grp or name, sub=0, vcol=lambda P, N: C, keep=keep); k = np.asarray([t for x in q for t in ((x[0], x[1], x[2]), (x[0], x[2], x[3]))]); p['LV'], p['LT'] = a, k; p['uv'] = (a, q, q.vt, q.ft); p['drop'] = drop
def scatter(P, r, seed=0):
    g = np.random.default_rng(seed); o = []; t = None
    for i in g.permutation(len(P)):
        if all(np.linalg.norm(P[i] - P[k]) > r for k in o): o.append(i)
    return np.array(o)
N_ = vnormals(bV, bT); sel = np.where((bodyf(bV) < .01) & (bV[:, 2] < .33) & ~((bV[:, 1] < .53) & (bV[:, 2] > .08)))[0]; sel = sel[rng.permutation(len(sel))[:5000]]; i = sel[scatter(bV[sel], .047, 2)]; L = []
for k in i:
    p, n = bV[k], N_[k]; low = sm(p[1], .60, .50); fl = A(0, .22 - .75 * low, -1.); d = nz(fl - n * (fl @ n)); back = sm(p[2], .05, -.30); top = sm(n[1], .5, .95); ln = .10 + .05 * rng.random() + .07 * back + .05 * top + .05 * low
    L.append((p - n * .010, nz(d + n * (.24 + .35 * top + .15 * back)), A(0, .42, -.12), ln, .021 + .008 * rng.random() + .006 * back, n, .15 + .5 * rng.random() + .25 * top, len(L)))
locks('BodyFire', L, bw); nb = len(L)
# mane behind the mask, chest ruff, trailing haunch
L = []; hc = A(0, .925, .45)
for r_, m, ln in ((.108, 17, .17), (.090, 13, .23), (.065, 9, .27)):
    for k in range(m):
        a = 2 * np.pi * (k + .5 * (m % 3)) / m; o = A(np.sin(a), np.cos(a), 0); dn = np.clip(-o[1], 0, 1); p = hc + o * [r_ * 1.05, r_ * .95, 1] + A(0, 0, -.02 - .25 * (.108 - r_)); L.append((p, nz(o * (.75 - .1 * dn) + A(0, .15, -.8)), A(0, .40 + .1 * dn, -.15), ln * rng.uniform(.8, 1.15), .030, nz(o + A(0, 0, .4)), .45 + .4 * rng.random(), 300 + len(L)))
locks('Mane', L, 'Head'); nm_ = len(L)
L = []
for k in range(26):
    s = rng.uniform(-1, 1); y = rng.uniform(.56, .66); p = onto(bodyf, [A(s * .12, y, .29)])[0]; n = grad(bodyf, p[None])[0]; L.append((p - n * .01, nz(n * .4 + A(.2 * s, -1., -.05)), A(0, .25, .22), rng.uniform(.10, .15), .024, n, .8, 400 + k))
for k in range(20):
    a = rng.uniform(-1.9, 1.9); z = rng.uniform(-.34, -.14); q = A(np.sin(a) * .1, .665 - np.cos(a) * .12, z); p = onto(bodyf, [q])[0]; n = grad(bodyf, p[None])[0]; L.append((p - n * .02, nz(n * .55 + A(0, -.62, -.65)), A(0, .22, -.42), rng.uniform(.24, .38), .040, n, .35 + .3 * rng.random(), 500 + k))
locks('Trail', L, bw, .6, drop=False)
# ---------------------------------------------------------------- forelegs: black stockings with fire in the cracks
for s, x in (('L', 1), ('R', -1)):
    def leg(P):
        L = [cone(P, (x * .088, .56, .175), (x * .09, .42, .20), .056, .040), cone(P, (x * .09, .42, .20), (x * .09, .30, .21), .040, .029), cone(P, (x * .09, .30, .21), (x * .09, .10, .235), .029, .0215), cone(P, (x * .09, .085, .24), (x * .09, .040, .275), .026, .027)]
        return smin(.012, smin(.03, *L), *[cone(P, (x * .09 + o, .040, .285), (x * .09 + o * 1.35, .022, .325 - abs(o) * .5), .0145, .0125) for o in (-.027, -.009, .009, .027)])
    v, f = march(leg, (x * .09 - .08, -.01, .10), (x * .09 + .08, .64, .36), .0035); v[:, 1] = np.maximum(v[:, 1], .004)
    def lc(P, N): h = sm(P[:, 1], .20, .40)[:, None]; return hidecol(P) * (.45 + .65 * h) * (1 - .3 * (1 - h))
    u.add('Leg' + s, v, f, fire, lw(s), 420, .9, 'Leg', sub=0, disp=lambda P, N: .0014 * noise(P * [1, .4, 1], 60, 3, 5), vcol=lc)
    v, f = merge(*[tube(spl([(x * .09 + o * 1.35, .030, .333 - abs(o) * .5), (x * .09 + o * 1.4, .027, .346 - abs(o) * .5), (x * .09 + o * 1.42, .010, .356 - abs(o) * .5)], 6), [.006, .0055, .0048, .0038, .0024, .0006], 8) for o in (-.027, -.009, .009, .027)]); u.add('Claw' + s, v, f, char, 'Fore2.' + s, 90, .7, 'Claw', sub=0, keep=True); u.parts[-1]['drop'] = True
    L = []
    for k in range(15):
        y = .52 - .30 * (k / 15); a = k * 2.4; q = A(x * .09 + .05 * np.sin(a), y, .20 + .05 * np.cos(a)); p = onto(leg, [q])[0]; n = grad(leg, p[None])[0]; L.append((p - n * .008, nz(n * .30 + A(0, -.25, -.9)), A(0, .55, -.15), rng.uniform(.06, .12), .017, n, .3, 600 + k + 50 * (x > 0)))
    locks('LegFire' + s, L, lw(s), grp='LegFire')
# ---------------------------------------------------------------- mask
def headf(P):
    Q = P * [1, 1, 1]; X = np.abs(P[:, 0]); S = np.stack([X, P[:, 1], P[:, 2]], 1)
    d = smin(.035, ell(S, A(0, .930, .505), A(.128, .108, .125)), cone(S, (0, .900, .585), (0, .866, .800), .072, .030, (1, .86, 1)))
    d = smin(.022, d, cone(S, (.085, .890, .53), (.178, .868, .435), .048, .010, (1, 1, .8)), cone(S, (.088, .862, .53), (.150, .822, .455), .036, .008))
    d = smin(.012, d, cone(S, (.024, .938, .655), (.098, .985, .575), .010, .011)); d = smin(.012, d, cone(S, (.0, .950, .60), (0, .905, .77), .017, .013))
    d = smax(.010, d, -(cone(S, *EYE, .0155, .0090)))                                    # eye slits
    d = smax(.006, d, .0072 - np.abs(cone(S, (.0, .872, .845), (.085, .845, .60), .0, .0) - .0) * 1.) if False else d
    return smax(.007, d, .846 - P[:, 1] - .10 * sm(P[:, 2], .56, .50))                    # flat mouth line under the muzzle, full cheeks behind
EYE = ((.038, .912, .668), (.104, .948, .588)); H0 = headf
v, f = march(headf, (-.21, .73, .36), (.21, 1.06, .86), .0026); red = A(.40, .020, .012); blk = A(.02, .015, .014); wht = A(.70, .665, .585)
mir = lambda P: np.stack([np.abs(P[:, 0]), P[:, 1], P[:, 2]], 1); pr = lambda L: spl(onto(headf, spl(L, 14)), 14); tap = lambda n, w, p=.45: w * np.sin(np.pi * np.linspace(.06, .97, n) ** p) + .0006
ST = [(pr([(.030, .960, .655), (.062, 1.000, .600), (.098, 1.030, .53)]), tap(14, .0125, .8)), (pr([(.022, .985, .62), (.036, 1.02, .56), (.040, 1.04, .50)]), tap(14, .0080, .8)), (pr([(.050, .872, .70), (.095, .882, .60), (.150, .895, .49)]), tap(14, .0085)), (pr([(.070, .858, .63), (.115, .858, .56), (.155, .853, .47)]), tap(14, .0065)), (pr([(.115, .925, .575), (.133, .940, .53), (.135, .965, .48)]), tap(14, .0065)), (pr([(.0, .966, .66), (.0, 1.0, .60), (.0, 1.03, .53)]), tap(14, .0095, .9))]
eyeL = np.array(EYE); eyeS = spl(onto(headf, spl([(.026, .904, .690), (.07, .930, .635), (.118, .962, .572)], 14)), 14)
def mcol(P, N):
    S = mir(P); c = np.tile(wht, (len(P), 1)); w = .10 * noise(P, 90, 2, 3)
    for l, r in ST: k = sm(polyd(S, l, r) + w, 1.12, .92)[:, None]; c = c * (1 - k) + red * k
    k = sm(polyd(S, eyeS, tap(14, .0165, .75)) + w, 1.15, .95)[:, None]; c = c * (1 - k) + blk * k; k = sm(P[:, 1], .8545, .8515)[:, None] * (P[:, 2] > .575)[:, None]; c = c * (1 - k) + red * k
    for q in ((.020, .866, .800), (.030, .872, .775), (.024, .857, .770), (.034, .862, .748)): k = sm(np.linalg.norm(S - onto(headf, [A(*q)])[0], axis=1), .0036, .0024)[:, None]; c = c * (1 - k) + blk * k
    e = np.abs(noise(P, 21, 2, 6)); k = (sm(e, .018, .004) * sm(noise(P, 5, 2, 2), .05, .35))[:, None]; c = c * (1 - .55 * k); s_ = sm(P[:, 2], .47, .40)[:, None]; return c * (1 - s_) + (c * .25 + A(.05, .02, .01)) * s_
u.add('Mask', v, f, mask, 'Head', 2700, 2.6, sub=0, vcol=mcol, keep=True)
t = np.linspace(0, 1, 14); v, f = merge(*[tube((A(*EYE[0]) * (1 - t[:, None]) + A(*EYE[1]) * t[:, None] - A(.010, .004, .0145)) * [x, 1, 1], .0125 * np.sin(np.pi * np.linspace(.12, .88, 14)) + .001, 10) for x in (1, -1)]); u.add('Eyes', v, f, fire, 'Head', 120, 1.6, sub=1, vcol=lambda P, N: np.tile(CORE * 1.15, (len(P), 1)), keep=True)
nf = lambda P: smax(.004, smin(.006, ell(P, A(0, .872, .826), A(.0225, .0165, .0165)), ell(P, A(0, .860, .826), A(.008, .012, .012))), -np.minimum(cone(P, (.012, .868, .842), (.021, .874, .832), .0045, .003), cone(P, (-.012, .868, .842), (-.021, .874, .832), .0045, .003)))
v, f = march(nf, (-.03, .84, .80), (.03, .895, .85), .0012); u.add('Nose', v, f, char, 'Head', 150, 1.6, sub=0, keep=True)
def jawf(P): S = mir(P); d = smin(.02, cone(S, (0, .846, .50), (0, .847, .775), .070, .026), cone(S, (.045, .846, .49), (.020, .846, .72), .032, .012)); d = smax(.005, d, P[:, 1] - .8435); return smax(.006, d, -cone(S, (0, .856, .54), (0, .856, .762), .050, .018))
def jcol(P, N): c = np.tile(wht, (len(P), 1)); k = sm(P[:, 1], .8375, .8405)[:, None]; c = c * (1 - k) + red * k; k = sm(-jawi(P), -.004, 0)[:, None]; return c * (1 - k) + A(.10, .012, .008) * k
jawi = lambda P: cone(mir(P), (0, .856, .54), (0, .856, .762), .050, .018)
v, f = march(jawf, (-.10, .76, .42), (.10, .85, .82), .0025); u.add('Jaw', v, f, mask, 'Jaw', 620, 1.8, sub=0, vcol=jcol, keep=True)
T_ = []
for x in (1, -1):
    for k, (z, h_, r) in enumerate(((.752, .024, .0052), (.725, .010, .0042), (.70, .011, .0046), (.672, .012, .0050))): wx = np.interp(z, [.54, .762], [.056, .022]); T_.append(tube([(x * wx, .838, z), (x * wx * .98, .838 + h_ * .55, z), (x * wx * .95, .838 + h_, z - .003)], [r, r * .7, .0004], 7))
v, f = merge(*T_); u.add('Teeth', v, f, Mat('tooth', (.60, .52, .36), (.25, .4), dirt=(.5, (.2, .1, .04))), 'Jaw', 130, .8, sub=0, keep=True); u.parts[-1]['drop'] = True
v, f = lathe([(0, -.13), (.018, -.11), (.030, -.05), (.028, .02), (.014, .07), (0, .10)], 16, (0, .848, .64), axis=(0, 0, 1), sz=.42); u.add('MouthFire', v, f, fire, 'Head', 120, .8, sub=1, vcol=lambda P, N: ramp(.1 + .5 * sm(P[:, 2], .66, .74)), keep=True)
for s, x in (('L', 1), ('R', -1)):
    a_, b_ = A(.084, .985, .475), A(.140, 1.235, .440); fr = nz(A(.35, 0, 1)); M_ = lambda P: P * [x, 1, 1]
    def earo(P): Q = M_(P); d = b_ - a_; q = Q - a_; t = np.clip(q @ d / (d @ d), -.12, 1); o = q - t[:, None] * d; z = o @ fr; o2 = o - np.outer(z, fr); w = .056 * np.interp(t, [-.12, .0, .25, .6, .85, 1], [.80, .95, 1., .66, .32, .05]); r = np.linalg.norm(o2, axis=1); return (np.sqrt(r ** 2 + (z / .42) ** 2) - w) * .5
    def eari(P): Q = M_(P); d = b_ - a_; q = Q - a_ - fr * .020; t = np.clip(q @ d / (d @ d), .02, .93); o = q - t[:, None] * d; z = o @ fr; o2 = o - np.outer(z, fr); w = .056 * np.interp(t, [.0, .25, .6, .85, 1], [.62, .78, .50, .20, .02]); r = np.linalg.norm(o2, axis=1); return (np.sqrt(r ** 2 + (z / .50) ** 2) - w) * .5
    lo = np.sort([x * .02, x * .21]); v, f = march(lambda P: smax(.003, earo(P), -eari(P)), (lo[0], .93, .40), (lo[1], 1.26, .54), .0025)
    def ec(P, N): k = sm(eari(P), .0035, .0005)[:, None]; c = wht * (1 - k) + red * k; b = sm(P[:, 1] - .02 * noise(P, 40, 2), 1.185, 1.215)[:, None]; return c * (1 - b) + blk * b
    u.add('Ear' + s, v, f, mask, 'Ear.' + s, 330, 1.6, 'Ear', sub=0, vcol=ec, keep=True)
# ---------------------------------------------------------------- bib, cord, bells
def ring(off, n=64, y0=.765, sl=.62, zc=.275):
    a = np.arange(n) * 2 * np.pi / n; q = np.stack([.12 * np.sin(a), y0 - sl * .12 * np.cos(a), zc + .12 * np.cos(a) * .8], 1); ax = A(0, y0, zc); d = nz(q - ax); t = np.zeros(n)
    for _ in range(40): t -= (bodyf(ax + d * t[:, None]) - off) * .8
    return ax + d * t[:, None], a
R0, a = ring(.022); idx = np.arange(-17, 18); top = R0[idx % 64]; G = []
for t in np.linspace(0, 1, 26):
    w = 1 - .42 * t ** 2; q = top * [w, 1, 1] - np.outer(.215 * t * (1 - .55 * (np.abs(idx) / 17.) ** 2.6), [0, 1, 0]) + np.outer(np.full(35, .05 * t), [0, 0, 1])
    for _ in range(6): d_ = bodyf(q); k = np.maximum(.028 + .012 * t - d_, 0); q = q + grad(bodyf, q) * k[:, None]
    q = q + A(0, 0, 1) * (.0075 * np.sin(idx * .75 + 1.5 * t) * (.25 + t))[:, None]; G.append(q)
v, f = grid(np.array(G)); f = [tuple(reversed(q)) for q in f] if vnormals(v, np.array([q[:3] for q in f]))[35 * 12 + 17][2] < 0 else f
nk = lambda P: (lambda W: [W.__setitem__((slice(None), SK.i['Body']), .6), W.__setitem__((slice(None), SK.i['Neck']), .4)] and W)(np.zeros((len(P), NB)))
u.add('Bib', v, f, team, nk, 620, 1.5, sub=2, solid=.006, disp=lambda P, N: .0014 * noise(P, 30, 3, 6), keep=True)
b = np.array(G); edge = np.concatenate([b[:, 0], b[-1, 1:-1], b[::-1, -1]]) + A(0, 0, .002); v, f = tube(spl(edge[::2], 80), .0052, 8); u.add('BibHem', v, f, gold, nk, 300, .8, sub=0, keep=True); u.parts[-1]['drop'] = True
R1, a = ring(.032, 160, .772); X_ = nz(R1 - R1.mean(0)); yv = nz(np.cross(np.roll(R1, -1, 0) - R1, X_)); v, f = merge(*[tube(R1 + X_ * (.0078 * np.cos(a * 15 + p))[:, None] + yv * (.0078 * np.sin(a * 15 + p))[:, None], .0088, 7, closed=True) for p in (0, np.pi)]); p = u.add('Cord', v, f, rope, nk, 760, .8, sub=0, keep=True); a_, q = tube(R1[::3], .0150, 8, closed=True); p['LV'], p['LT'] = a_, np.asarray([t for x in q for t in ((x[0], x[1], x[2]), (x[0], x[2], x[3]))]); p['uv'] = (a_, q, q.vt, q.ft)
BL = []; SL = []; fr0 = R1[0]
for x, dy, r in ((0, -.040, .026), (.052, -.024, .019), (-.052, -.024, .019)):
    c = R1[int(round(x * 200)) % 160] + A(0, dy, .018); BL.append(lathe([(r * np.sin(q), -r * np.cos(q)) for q in np.linspace(.02, 3.12, 16)], 20, c)); BL.append(tube(c + np.stack([r * 1.03 * np.sin(np.arange(24) * np.pi / 12), 0 * np.arange(24), r * 1.03 * np.cos(np.arange(24) * np.pi / 12)], 1), .0028, 6, closed=True)); BL.append(tube([c + [0, r * .9, 0], c + [0, r * 1.5, -.006]], .004, 6)); SL.append(box(c + [0, -r * .55, r * .72], (.004, r * .9, r * .5)))
v, f = merge(*BL); u.add('Bells', v, f, gold, nk, 420, 1.1, sub=0, keep=True); v, f = merge(*SL); u.add('Slits', v, f, char, nk, 36, .3, sub=0, keep=True); u.parts[-1]['drop'] = True
# ---------------------------------------------------------------- tails
def path(n): s = (n - 2) / 2; return np.array([(s * x, .66 + z, -.30 - y) for x, y, z in ((0, 0, 0), (.10, .14, .06), (.22, .30, .20), (.32, .42, .40), (.38, .47, .60), (.40, .44, .76), (.38, .36, .86))])
for n in range(5):
    pk = path(n); c = spl(np.r_[[A(pk[0][0], .66, -.20)], pk[0:1] * [1, 1, 1], pk[1:]], 60); sL = np.r_[0, np.cumsum(np.linalg.norm(np.diff(c, axis=0), axis=1))]; sL /= sL[-1]; m1 = sL[np.argmin(np.linalg.norm(c - pk[2], axis=1))]; m2 = sL[np.argmin(np.linalg.norm(c - pk[4], axis=1))]; tr = cKDTree(c)
    al = lambda P, tr=tr, sL=sL: sL[tr.query(P)[1]]
    def tw(P, n=n, al=al, m1=m1, m2=m2): t = al(P); a = sm(t, m1 - .07, m1 + .07); b = sm(t, m2 - .07, m2 + .07); W = np.zeros((len(P), NB)); h = sm(t, .10, .02); W[:, SK.i['Hip']] = h; W[:, SK.i[f'Tail{n}_1']] = (1 - a) * (1 - h); W[:, SK.i[f'Tail{n}_2']] = a * (1 - b); W[:, SK.i[f'Tail{n}_3']] = a * b; return W
    rad = lambda t: np.interp(t, [0, .12, .35, .60, .80, .93, 1], [.026, .034, .056, .070, .056, .024, .001])
    v, f = tube(c, rad(sL), 28, cap=False); u.add(f'Tail{n}', v, f, fire, tw, 260, .75, 'Tail', sub=1, disp=lambda P, N: .005 * noise(P, 26, 3, 5), keep=True,
        vcol=lambda P, N, al=al: (lambda t, s: ramp(.86 - .85 * sm(t, .55, .97) + .38 * s) * (.55 + .45 * sm(t, .2, .8) + .1 * s)[:, None])(al(P), noise(P * [1.6, .7, 1.6], 22, 3, 3)))
    X, Y, T = frames(c); L = []; K = 38
    for k in range(K):
        t = .10 + .82 * (k + .5) / K; j = int(np.argmin(np.abs(sL - t))); a = k * 2.39996 + n; o = X[j] * np.cos(a) + Y[j] * np.sin(a); hot = sm(t, .50, .92); L.append((c[j] + o * rad(t) * .80, nz(T[j] + o * (.42 + .1 * rng.random())), A(0, .16, 0) - o * .20, rng.uniform(.12, .17) * (.75 + .45 * sm(t, .1, .5)), .024 + .010 * np.sin(np.pi * t), o, .10 + .85 * hot + .1 * rng.random(), 1000 + 60 * n + k))
    for k in range(5): a = k * 1.257; o = X[-4] * np.cos(a) + Y[-4] * np.sin(a); L.append((c[-6] + o * .012, nz(T[-4] + o * .28), -o * .2 + A(0, .1, 0), rng.uniform(.13, .19), .024, o, 1.1, 1500 + 10 * n + k))
    locks(f'TailFire{n}', L, tw, .5, grp='TailFire')
# ---------------------------------------------------------------- fox-fires
FF = []; L = []
for n in range(3):
    a = 2 * np.pi * n / 3; c = A(np.sin(a) * .55, .80, -.05 + np.cos(a) * .55); q = np.linspace(0, 1, 18); cc = c + np.stack([.012 * np.sin(q * 5 + n) * q, .19 * q, -.045 * q * q], 1); FF.append(tube(cc, .043 * np.sin(np.pi * np.clip(q * .95 + .05, 0, 1) ** .55) ** .9 + .0008, 14))
    for k in range(7): b = k * .898; o = A(np.sin(b), 0, np.cos(b)); L.append((c + o * .026 + A(0, .035, 0), nz(o * .45 + A(0, 1, -.1)), -o * .28 + A(0, 0, -.2), rng.uniform(.09, .15), .017, o, .35, 1700 + 10 * n + k))
v, f = merge(*FF); u.add('FoxFire', v, f, fire, 'Orbit', 520, .7, sub=1, disp=lambda P, N: .003 * noise(P, 30, 2, 3), vcol=lambda P, N: ramp(sm(P[:, 1], .84, .99) * .9 + .1 * noise(P, 30, 2)), keep=True); locks('FoxLicks', L, 'Orbit')
print('locks', nb, nm_, 'low', sum(len(p['LT']) for p in u.parts))
if len(sys.argv) > 2: draft(u, sys.argv[2], [('Idle', .5, 35, 1.25, 1.2), ('Idle', .5, 90, 1.15, 1.2), ('Idle', .5, 205, 1.2, 1.2), ('Idle', .5, 25, 3.2, 1.3)])
else:
    u.assemble([(None, 0), ('Idle', .5), ('Run', .3), ('Lunge', .35), ('Spirit_Bolt', .5), ('Cheer', .5)]); u.unwrap(); u.bake()
    from PIL import Image   # burning surfaces give light instead of reflecting it, so daylight does not wash the fire out
    al, em = (np.asarray(Image.open(f'{u.work}/{k}.png').convert('RGB'), float) for k in ('albedo', 'emissive')); k = np.clip(em.max(2, keepdims=True) / 60, 0, 1); Image.fromarray((al * (1 - .55 * k)).round().astype('u1')).save(f'{u.work}/albedo.png'); u.export(OUT, (8000, 2000, 400))
