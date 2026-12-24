"""Ember Battering Ram: a roofed shed on four plank wheels, wet hides on the ridge, war curtains, an iron-headed log on ropes."""
import numpy as np
import wm, bake as B, crew
from wm import V3, nz, rotm
from bake import C, ss, noise, mix
from parts import *
WR, WX, WY, LZ = .43, .99, 1.25, 1.02
CREW = [(.40, -.55), (-.40, -.55), (.40, .75), (-.40, .75)]
EX, EZ, RZ, RY = 1.18, 1.40, 2.36, 2.18; SL = np.arctan2(RZ - EZ, EX); SLEN = np.hypot(EX, RZ - EZ)
def rp(sx, t, y, lift=0.0): return V3(sx * EX * (1 - t) + sx * np.sin(SL) * lift, y, EZ + (RZ - EZ) * t + np.cos(SL) * lift)

def planks(n, strap=True):
    def f(x):
        col, ro, me, H, a, b = B.wood(x, C(.22, .155, .095), .6); u = x.t / x.size[1] * n; d = np.abs(u - np.round(u)) / n * x.size[1]; j = ss(.007, .002, d); col = col * (.8 + .4 * noise(np.floor(u) * 7.3, 0 * u, 5))[..., None] * (1 - .85 * j)[..., None]; H = H - j * .004
        if strap:
            q = np.abs(x.s - x.size[0] / 2); m = ss(.036, .033, q); i = B.iron(x, .5); nail = ss(.011, .008, np.hypot(q, (x.t + .04) % .09 - .045)); col = mix(col, i[0], m); ro = ro * (1 - m) + i[1] * m; me = me * (1 - m) + i[2] * m; H = H + m * .004 + nail * m * .003
        return col, ro, me, H, None, None
    return f
def shingles(x):
    col, ro, me, H, a, b = B.wood(x, C(.17, .14, .11), .85, checks=1.3); v = x.t / x.size[1] * 7; r = np.floor(v); u = x.s / x.size[0] * 6; k = noise(r * 5.1 + np.floor(u) * 9.7, r * 3.3, 7); f = v - r; dk = ss(.80, 1.0, f) * .6 + ss(.02, .0, np.abs(u - np.round(u))) * .7; return col * ((.65 + .6 * k) * (1 - dk))[..., None], ro, me, H, None, None
def gablepaint(x):
    col, ro, me, H, _, _ = B.lacquer(x); u = x.s / .165; d = np.abs(u - np.round(u)) * .165; j = ss(.006, .001, d); return col * (1 - .75 * j)[..., None] * (.85 + .3 * noise(np.floor(u) * 3.7, 0 * u, 3))[..., None], ro, me, H - j * .003, None, None
def teammon(x):
    col, ro, me, H, _, _ = B.cloth(x, dirt=.2, marks=[(.5, .5, x.size[0] * .40)]); return col, .5 + 0 * ro, me, H, B.cloth(x, dirt=.2, marks=[(.5, .5, x.size[0] * .40)])[4], None

def diskwheel(K, name, c, sx, bone):
    wheel(K, name, c, sx, WR, .165, bone, hub=.085, share='dw', disc=True, fw=.075)
    ax = V3(sx, 0, 0)
    for q in (1, -1): K.disc(name + f'pl{q}', V3(*c) + ax * q * .062, WR - .068, ax * q, 'plank', bone, n=20, paint=planks(5), uvkey=f'dwp{q}', dens=1.1)

def build(K):
    b = 'Body'; bm = lambda n, p, q, w, h, mat='timber', **kw: K.beam(n, p, q, w, h, mat, kw.pop('bone', b), **{'dens': .7, **kw})
    for s, sx in (('L', 1), ('R', -1)):
        for e, sy in (('F', -1), ('B', 1)): diskwheel(K, f'W{e}{s}', (sx * WX, sy * WY, WR), sx, f'Wheel.{e}{s}')
        bm(f'sill{s}', (sx * .78, -2.02, .45), (sx * .78, 2.02, .45), .16, .20); bm(f'eave{s}', (sx * .82, -2.10, 1.48), (sx * .82, 2.10, 1.48), .14, .14)
        for i, y in enumerate((-1.8, -.6, .6, 1.8)):
            bm(f'post{s}{i}', (sx * .80, y, .54), (sx * .80, y, 1.43), .12, .12, lods=(0, 1, 2)); K.lash(f'pl{s}{i}', (sx * .80, y, 1.36), (0, 0, 1), 0, 4, .011, b, sq=(.062, .062, (1, 0, 0)), lods=(0,))
        for y in (-WY, WY): bm(f'block{s}{y}', (sx * .83, y - .16, WR), (sx * .83, y + .16, WR), .10, .17, 'dark', lods=(0, 1))
        for i, (ya, yb) in enumerate(((-1.75, -1.2), (1.75, 1.2))): bm(f'brace{s}{i}', (sx * .79, ya, .62), (sx * .79, yb, 1.40), .08, .07, lods=(0, 1))
        for i in range(8):                                                   # rafters under the boards
            y = -1.95 + i * .557; bm(f'raf{s}{i}', rp(sx, -.03, y, -.055), rp(sx, .99, y, -.055), .06, .07, 'dark', uvkey='raf', up=(sx * np.sin(SL), 0, np.cos(SL)), lods=(0,), nseg=2)
        for r in range(7):
            t0, t1 = r / 7 - .012, (r + 1) / 7 + .06
            for q in range(6):
                j = wm.rngof(f'sh{s}{r}{q}'); w = 2 * RY / 6; y = -RY + w * (q + .5) + j.normal(0, .008); dl = j.normal(0, .006)
                K.beam(f'sh{s}{r}_{q}', rp(sx, t0 + j.normal(0, .010), y + j.normal(0, .010), .052 + dl), rp(sx, min(t1, 1.0), y, .012 + dl), w - .012 - .02 * j.random(), .032, 'board', b, up=(sx * np.sin(SL), 0, np.cos(SL)), bev=.005, nseg=2, rough=.7, lods=(0, 1), caps=(1, 0), dens=.8, uvkey=f'sh{(r * 5 + q * 3 + (sx > 0) * 7) % 22}')
        A, Bk = [rp(sx, t, RY * -sx, .058) for t in (1, 0)][::1], [rp(sx, t, RY * sx, .058) for t in (1, 0)]; P = np.stack([np.linspace(A[i], Bk[i], 7) for i in (0, 1)]); P = np.stack([P[0] + (P[1] - P[0]) * t for t in np.linspace(0, 1, 8)])
        P = P[:, ::-1]; K.grid(f'slab{s}', P, np.linspace(0, 1, 7), np.linspace(0, 1, 8), 'board', b, [np.array([0, 6])] * 4, [np.array([0, 7])] * 4, lods=(2, 3), paint=shingles, dens=.55, occ=False)
        Q = P.copy()[:, ::-1]; K.grid(f'slabu{s}', Q, np.linspace(0, 1, 7), np.linspace(0, 1, 8), 'dark', b, [np.array([0, 6])] * 4, [np.array([0, 7])] * 4, lods=(2, 3), dens=.12, occ=False)
        bm(f'rcs{s}', rp(sx, .955, -RY - .03, .075), rp(sx, .955, RY + .03, .075), .15, .035, 'black', up=(sx * np.sin(SL), 0, np.cos(SL)), bev=.006, rough=.3, capmat='black', lods=(0, 1))
        bm(f'fascia{s}F', rp(sx, -.05, -RY - .025, .02), rp(sx, .97, -RY - .025, .02), .035, .15, 'black', up=(sx * np.sin(SL), 0, np.cos(SL)), bev=.006, rough=.3, capmat='brass', lods=(0, 1, 2)); bm(f'fascia{s}B', rp(sx, -.05, RY + .025, .02), rp(sx, .97, RY + .025, .02), .035, .15, 'black', up=(sx * np.sin(SL), 0, np.cos(SL)), bev=.006, rough=.3, capmat='brass', lods=(0, 1))
        # war curtain
        P = cloth_grid((sx * .915, -1.96 * sx, 1.425), (0, 3.92 * sx, 0), (0, 0, -.53), 49, 6, fold=.026, waves=17, seed=3 + sx, sag=.012, n=(sx, 0, 0))
        K.sheet(f'maku{s}', P, 'team', b, th=.006, marks=[(.5 + q * 1.25 / 3.92, .56, .165) for q in (-1, 0, 1)], band=[(.035, .095)], cols=(None, 25, 9, 3), rows=(None, 4, 2, 2), dens=1.25)
        K.rope(f'makur{s}', [(sx * .925, -2.0 + i * .4, 1.435 - .012 * (i % 2)) for i in range(11)], .010, b, n=5, lods=(0, 1), rows=(None, 5, 2, 2))
        # lanterns
        lantern(K, f'lan{s}', (sx * 1.06, -2.08, 1.08), .30, .115, f'Lantern.{s}', (sx * 1.06, -2.08, 1.42)); bm(f'lanarm{s}', (sx * .85, -2.08, 1.44), (sx * 1.12, -2.08, 1.44), .035, .035, 'black', lods=(0, 1), rough=.3)
        nobori(K, f'nb{s}', (sx * .86, 1.98, .60), 3.30, f'Banner.{s}', (sx * .7071, .7071, 0), .34, 1.45, seed=5 + sx, mat='pole', mon=.42)
        K.lash(f'nl{s}', (sx * .86, 1.98, 1.36), (0, 0, 1), .024, 5, .010, b, lods=(0, 1))
        for r in (0, 1):                                                     # rope the log hangs on
            y = -.6 + 1.2 * r; rw = lambda p: {b: np.clip((p[:, 2] - 1.18) / .5, 0, 1), 'Log': 1 - np.clip((p[:, 2] - 1.18) / .5, 0, 1)}
            K.rope(f'hr{s}{r}', [(sx * .30, y, 1.80), (sx * .24, y, 1.62), (sx * .185, y, 1.42), (sx * .165, y, 1.18), (sx * .165, y, 1.03)], .019, rw, n=7, rows=(None, 4, 3, 2), lods=(0, 1, 2)); K.lash(f'hk{s}{r}', (sx * .30, y, 1.82), (1, 0, 0), 0, 5, .015, b, sq=(.062, .062, (0, 0, 1)), lods=(0, 1))
    for y in (-1.9, 0., 1.9): bm(f'cs{y}', (-.86, y, .45), (.86, y, .45), .16, .16, lods=(0, 1, 2))
    for y in (-1.98, -1.05, .22, 1.98): bm(f'tie{y}', (-.89, y, 1.48), (.89, y, 1.48), .14, .14, lods=(0, 1))
    for y in (-.6, .6): bm(f'col{y}', (-.62, y, 1.82), (.62, y, 1.82), .12, .12, lods=(0, 1))
    for y in (-1.93, 1.93): bm(f'kp{y}', (0, y, 1.54), (0, y, 2.30), .12, .12, lods=(0,))
    bm('ridge', (0, -2.15, 2.27), (0, 2.15, 2.27), .16, .16, lods=(0,), dens=.3); bm('cap', (0, -RY - .06, RZ + .07), (0, RY + .06, RZ + .07), .22, .10, 'black', rough=.3, capmat='brass')
    for y in (-WY, WY): K.pole(f'ax{y}', (-.98, y, WR), (.98, y, WR), .05, mat='dark', bone=b, n=8, lods=(0, 1, 2))
    for sy in (1, -1):
        B0 = V3(0, sy * (RY + .04), RZ + .08); path = [B0 + V3(0, sy * a, c) for a, c in ((-.06, -.03), (0, 0), (.10, .06), (.155, .115), (.175, .19), (.17, .27), (.13, .345), (.07, .375), (.02, .35), (.01, .30), (.035, .265))]
        K.tube(f'curl{sy}', path, [.07, .078, .074, .068, .060, .052, .044, .036, .030, .024, .016], 'brass', b, n=10, secs=(None, 6, 4, 3), rows=(None, 7, 5, 4), dens=1.2)
        y = sy * 2.045; q = [(-1.02, 1.42), (1.02, 1.42), (.06, 2.30), (-.06, 2.30)]; K.loft(f'gable{sy}', [[(x, y - sy * .02, z) for x, z in q], [(x, y + sy * .02, z) for x, z in q]], 'red', b, secs=(None, 4, 4, 4), rows=(None, 2, 2, 2), corners=[0, 1, 2, 3], capmat='red', paint=None) if 0 else None
        for t in (1, -1): K.cap(f'gable{sy}{t}', np.array([(x, y + t * sy * .02, z) for x, z in q]), 'red', b, [np.arange(4)] * 4, V3(0, t * sy, 0), 1.0, None, (0, 1, 2, 3), paint=gablepaint)
        bm(f'gsill{sy}', (-1.0, y + sy * .03, 1.43), (1.0, y + sy * .03, 1.43), .07, .07, 'black', rough=.3, lods=(0, 1, 2))
    K.disc('mon', (0, -2.072, 1.80), .205, (0, -1, 0), 'team', b, n=26, paint=teammon, dens=1.6); K.lathe('monring', [(.19, -.01), (.205, .022), (.232, .022), (.24, -.01)], (0, -2.065, 1.80), (0, -1, 0), 'brass', b, n=26, secs=(None, 14, 8, 6), dens=1.4, lods=(0, 1, 2))
    # wet hides, ragged, thrown over the ridge
    for n, (yc, w, reach) in enumerate(((-1.15, 1.10, .74), (.75, 1.22, .64))):
        r = np.random.default_rng(n + 5); nu, nv = 21, 9; u = np.linspace(-1, 1, nu); v = np.linspace(-.5, .5, nv); G = np.zeros((nv, nu, 3)); ph = r.random(8) * 6.3
        for i in range(nu):
            for j in range(nv):
                e = 1 + .07 * np.sin(v[j] * 9 + n * 2.3) + .05 * np.sin(v[j] * 23 + ph[0]) + (.13 if abs(abs(v[j]) - .34) < .09 else 0); t = 1 - abs(u[i]) * reach * e; y = yc + v[j] * w * (1 + .07 * np.sin(u[i] * 5 + n * 2.3) + .03 * np.sin(u[i] * 13 + ph[1]))
                f = .012 * np.sin(v[j] * 17 + ph[2] + 2 * u[i]) * abs(u[i]) + .008 * np.sin(u[i] * 15 + v[j] * 8 + ph[3]); p = rp(1 if u[i] >= 0 else -1, min(t, 1), y, .092 + f); p[2] += .075 * max(0, 1 - abs(u[i]) * 5.5); G[j, i] = p
        G = G[::-1] if np.cross(G[4, 11] - G[4, 10], G[5, 10] - G[4, 10])[2] < 0 else G
        K.sheet(f'hide{n}', G, 'hide', b, th=.014, cols=(None, 11, 7, 3), rows=(None, 5, 3, 2), dens=.7)
    for i, yc in enumerate((-1.45, -.85, .40, 1.10)):
        rc = [.52, .48, .56, .5][i]; pts = [rp(sx, t, yc + dy, .118) + V3(0, 0, .06 * (t > .97)) for sx, t, dy in ((1, .10, .03), (1, rc, .01), (1, .80, 0), (1, .985, 0), (-1, .985, 0), (-1, .80, 0), (-1, rc, .01), (-1, .10, -.03))]; K.rope(f'hl{i}', pts, .013, b, n=5, lods=(0, 1), rows=(None, 6, 2, 2))
    P = cloth_grid((-.76, -2.075, 1.41), (1.52, 0, 0), (0, 0, -.27), 13, 5, fold=.020, waves=4, seed=9, n=(0, -1, 0)); P[-1, :, 2] += .04 * np.sin(np.arange(13) * 2.3); K.sheet('apron', P, 'hide', b, th=.010, cols=(None, 7, 4, 2), rows=(None, 3, 2, 2))
    for i in range(12): bm(f'fl{i}', (-.70, -1.9 + i * .345, .55), (.70, -1.9 + i * .345, .55), .15, .03, 'plank', lods=()) 
    # push bars
    for n, (cx, cy) in enumerate(CREW): sx = np.sign(cx); K.pole(f'push{n}', (sx * .20, cy - .46, 1.10), (sx * .80, cy - .46, 1.10), .024, mat='pole', bone=b, n=7, lods=(0, 1), rough=.4)
    # the ram
    y = np.linspace(1.75, -2.28, 10); r = wm.rngof('log'); L = 'Log'; K.tube('log', [(r.normal(0, .005), q, LZ + r.normal(0, .005)) for q in y], .165 - .015 * np.linspace(0, 1, 10) + r.normal(0, .004, 10), 'bark', L, n=16, secs=(None, 10, 6, 5), rows=(None, 4, 2, 2), capmat='endgrain')
    for i, (q, rr) in enumerate(((1.45, .176), (.25, .170), (-.95, .165), (-2.0, .163))): K.lathe(f'lb{i}', [(rr - .02, -.045), (rr, -.045), (rr + .006, 0), (rr, .045), (rr - .02, .045)], (0, q, LZ), (0, 1, 0), 'iron', L, n=16, secs=(None, 10, 6, 4), rows=(None, 5, 3, 3), lods=(0, 1, 2), paint=tyre(8))
    for q in (-.6, .6): K.lash(f'll{q}', (0, q, LZ), (0, 1, 0), .160, 6, .016, L, n=14, lods=(0, 1, 2))
    hd = [(.150, -.03), (.168, 0), (.196, .02), (.198, .10), (.174, .12), (.180, .22), (.158, .31), (.117, .37), (.078, .395), (.052, .43), (.001, .44)]
    K.lathe('head', hd, (0, -2.26, LZ), (0, -1, 0), 'iron', L, n=18, secs=(None, 10, 6, 5), rows=(None, 8, 5, 4), dens=1.6)
    for a in range(6):
        t = 2 * np.pi * a / 6 + np.pi / 6; d = V3(np.cos(t), 0, np.sin(t)); p = V3(0, -2.53, LZ) + d * .145; K.pole(f'spk{a}', p, p + d * .085 + V3(0, -.12, 0), .034, .004, 'iron', L, n=6, nseg=2, capmat='iron', lods=(0, 1), uvkey='spk', rough=.2, dens=1.5)
    for q, rr in ((-2.375, .1995), (-2.262, .172)): K.lathe(f'heat{q}', [(rr - .01, -.017), (rr, -.015), (rr, .015), (rr - .01, .017)], (0, q, LZ), (0, 1, 0), 'coals', L, n=16, secs=(None, 10, 6, 4), dens=1.4, lods=(0, 1, 2), mud=0)

def main(emit, REF, root):
    import counts
    K = wm.Kit('battering-ram'); build(K); ref = f'{REF}/battering-ram/battering-ram.glb'
    man = crew.Man('B', 1, drop=('spear', 'banner', 'sword', 'hat', 'legsfar')); man.rects(K, 100, {'face': 200, 'kimono': 160, 'hakama': 200, 'tabi': 150, 'blade': 32, 'eye': 32})
    for n, (cx, cy) in enumerate(CREW):
        sx = np.sign(cx); g = {'L': (.16, -.46, 1.10), 'R': (-.16, -.46, 1.10)}; m = crew.worker(man, lean=26 + 3 * n, grips=g, head=-18, zs=(.08, .52, .95)); man.add(K, man.skin(m), crew.feet_map(n, 'Root'), (1350, 500, 120, 40), xf=(np.eye(3), V3(cx, cy, 0)))
    counts.show(K); emit(K, 'battering-ram', 'BatteringRam', root + '/battering-ram', ref, 'all')
