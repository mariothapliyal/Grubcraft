"""Ember War Kite: a rider under a big painted paper kite on a bamboo frame, with fire pots to drop."""
import numpy as np
import wm, bake as B, crew
from wm import V3, nz
from bake import C, ss, noise, mix
from parts import *
KC = V3(0, -.05, 2.45); A = np.radians(25); X = V3(1, 0, 0); F = V3(0, -np.cos(A), np.sin(A)); N = V3(0, np.sin(A), np.cos(A)); KW, KL = 2.8, 2.0; BY, BZ = -.10, 1.80; POT = V3(-.20, .02, .84)
XS, YS = (-1.38, -.7, 0., .7, 1.38), (-.98, -.33, .33, .98)
def kp(x, y, l=0.): return KC + X * x + F * y + N * (.16 * (x / 1.4) ** 2 + l)
def tail(s, t): sx = 1 if s == 'L' else -1; return kp(sx * 1.35, -1.) + V3(sx * .04 * t, .42 * t, -.25 * t - .05 * t * t)

def sail(x):
    """handmade paper: long fibres, panels pasted edge to edge; red border, brushed black flames, the crest on a team-coloured sun"""
    u, v = (x.s / x.size[0] - .5) * KW, (.5 - x.t / x.size[1]) * KL; g = lambda *a: noise(*a)
    n, n2, fib = g(u * 2.3 + 9, v * 2.3 + 9, 3), g(u * 30 + 9, v * 30 + 9, 4), g(u * 9 + 40, v * 160 + 400, 5, 2) * .5 + g(u * 160 + 400, v * 9 + 40, 6, 2) * .5
    col = C(.62, .555, .43) * (.74 + .36 * n)[..., None] * (.86 + .28 * fib)[..., None]; seam = np.minimum(np.abs(u - np.round(u / .7 + .5) * .7 + .35), np.abs(v - np.round(v / .66 + .5) * .66 + .33)); col = col * (1 - .22 * ss(.018, .010, seam))[..., None]
    for a in XS: col = col * (1 - .16 * ss(.035, .008, np.abs(u - a)))[..., None]              # the bamboo behind shows through
    for a in YS: col = col * (1 - .16 * ss(.035, .008, np.abs(v - a)))[..., None]
    dry = .55 + .9 * g(u * 6 + 20, v * 70 + 20, 8, 3); ink = 0 * u
    for sx in (1, -1):
        d = 1.27 - sx * u                                                                      # distance in from the side border
        for y0, L, w, k in ((-.72, .50, .16, 1.), (-.40, .78, .20, -1.), (.02, .66, .17, 1.), (.38, .84, .20, -1.), (.72, .52, .15, 1.)):
            q = np.clip(d / L, 0, 1); c = y0 + k * .13 * np.sin(q * 4.2) * q + .10 * q * q; hw = w * (1 - q) ** .85 * (1 + .18 * np.sin(q * 13 + y0 * 9)); ink = np.maximum(ink, ss(.012, -.012, np.abs(v - c) - hw) * (d < L) * ss(-.02, .0, d))
            q2 = np.clip((d - .16) / (L * .62), 0, 1); c2 = c - k * (.10 + .16 * q2 ** 1.5); hw2 = .060 * (1 - q2) * ss(0, .12, q2 + .06); ink = np.maximum(ink, ss(.010, -.010, np.abs(v - c2) - hw2) * (d > .16) * (d < .16 + L * .62))
    ink *= np.clip(ss(.30, .62, dry + .45 * (np.abs(u) > .8)), .12, 1); col = mix(col, C(.020, .017, .016) * (.7 + .8 * n2)[..., None], ink * .96)
    e = np.minimum(1.4 - np.abs(u), 1. - np.abs(v)); red = ss(.137, .127, e + .006 * (n2 - .5)) * np.clip(ss(.12, .34, g(u * 14 + 7, v * 14 + 7, 11)), .5, 1); col = mix(col, C(.36, .028, .015) * (.6 + .7 * n)[..., None], red); col = mix(col, C(.022, .018, .016) + 0 * col, .92 * ss(.004, 0, np.abs(e - .147) - .006))
    r = np.hypot(u, v - .02); sun = ss(.563, .555, r + .008 * (n2 - .5)); m = B.crest(u, v - .02, .40); col = mix(col, C(.70, .69, .66) * (.66 + .5 * n)[..., None] * (.85 + .3 * fib)[..., None], sun); col = mix(col, C(.66, .60, .47) * (.8 + .3 * fib)[..., None], m); team = sun * (1 - m)
    st = ss(.60, .82, g(u * 1.6 + 3, v * 1.6 + 31, 21)); col = mix(col, C(.16, .11, .06) + 0 * col, .30 * st); team = team * (1 - .25 * st)
    return col, .84 + .1 * n2, 0 * u, (fib - .5) * .0006 + .0012 * ss(.018, .010, seam) + (n - .5) * .004, team, None

def build(K):
    k = 'Kite'; b = 'bamboo'
    us, vs = np.linspace(-1.4, 1.4, 21), np.linspace(1, -1, 16)
    def bil(x, y): return .020 * np.abs(np.sin(np.pi * (x + 1.38) / .69)) * np.abs(np.sin(np.pi * (y + .98) / .655)) - .012 * ((x / 1.4) ** 2 + y * y)
    j = np.random.default_rng(2); K.sheet('sail', [[kp(x * (1 - .012 * np.cos(y * np.pi * 1.5) ** 2), y * (1 - .018 * np.sin(np.pi * (x + 1.38) / .69) ** 2), bil(x, y) + .008) for x in us] for y in vs], 'washi', k, th=.005, cols=(None, 11, 7, 5), rows=(None, 8, 4, 3), dens=1.25, paint=sail, mud=0)
    for i, y in enumerate(YS): K.tube(f'fx{i}', [kp(x, y, -.022) for x in np.linspace(-1.44, 1.44, 13)], .017, b, k, n=7, secs=(None, 4, 3, 3), rows=(None, 7, 5, 3), lods=(0, 1, 2) if i in (0, 3) else (0, 1), uvkey=f'fx{i % 2}', dens=.8, mud=0)
    for i, x in enumerate(XS): K.pole(f'fy{i}', kp(x, -1.05, -.05), kp(x, 1.05, -.05), .021 if x == 0 else .016, mat=b, bone=k, n=7, nseg=5, secs=(None, 4, 3, 3), lods=(0, 1, 2) if i in (0, 2, 4) else (0, 1), uvkey=f'fy{i % 3}', dens=.8, capmat=b, mud=0)
    for s in (1, -1): K.tube(f'fd{s}', [kp(s * x, x * .70, -.075 + .02 * (1 - abs(x) / 1.36)) for x in np.linspace(-1.36, 1.36, 9)], .012, b, k, n=6, secs=(None, 3, 3, 3), rows=(None, 5, 4, 3), lods=(0, 1), uvkey='fd', dens=.7, mud=0)
    for i, x in enumerate(XS):
        for q, y in enumerate(YS): K.lash(f'fl{i}{q}', kp(x, y, -.036), F, .030, 3, .006, k, n=7, k=5, lods=(0,), uvkey=f'fl{(i + q) % 4}', dens=1.2, mud=0)
    # control bar on its A-frame, rigging, harness line
    for s in (1, -1):
        K.pole(f'af{s}', kp(s * .22, .15, -.04), (s * .42, BY, BZ), .021, .019, b, k, n=8, nseg=5, secs=(None, 5, 3, 3), lods=(0, 1, 2, 3), uvkey='af', dens=1.1, mud=0); K.lash(f'afl{s}', kp(s * .22, .15, -.06), (s * .2, -.2, -.6), .025, 4, .007, k, lods=(0, 1), n=8, uvkey='afl', mud=0); K.lash(f'afm{s}', (s * .42, BY, BZ + .02), (0, 0, 1), .026, 4, .007, k, lods=(0, 1), n=8, uvkey='afl', mud=0)
        K.lash(f'wrap{s}', (s * .27, BY, BZ), (1, 0, 0), .023, 9, .0065, k, lods=(0,), n=8, uvkey='wrap', mud=0)
    K.pole('bar', (-.50, BY, BZ), (.50, BY, BZ), .023, .023, 'timber', k, n=9, nseg=4, secs=(None, 5, 3, 3), dens=1.2, capmat='endgrain', mud=0)
    for sx in (1, -1):
        for sy in (1, -1): K.rope(f'rg{sx}{sy}', [kp(sx * 1.36, sy * .96, -.03), (kp(sx * 1.36, sy * .96, -.03) + V3(0, BY, BZ)) / 2 - V3(0, 0, .015), V3(sx * .06, BY, BZ + .02)], .006, k, n=5, uvkey='rg', lods=(0, 1), rows=(None, 2, 2, 2), dens=.7, mud=0)
        for t in range(3):                                                 # paper tassels at the back corners
            P = cloth_grid(kp(sx * (1.33 - .55 * t), -1.0, -.01), X * .09, V3(0, .10, -.20), 3, 5, fold=.01, waves=1, seed=t + 5 * (sx > 0), n=N); K.sheet(f'ts{sx}{t}', P, 'red' if 0 else 'washi', k, th=.002, uvkey='tassel', paint=redpaper, cols=(None, 2, 2, 2), rows=(None, 3, 2, 2), lods=(0, 1), rim=False, mud=0)
    K.lathe('hring', [(.018, -.006), (.034, -.006), (.036, 0), (.034, .006), (.018, .006)], (0, .12, 1.42), (0, 0, 1), 'iron', k, n=10, secs=(None, 6), lods=(0, 1), mud=0); K.rope('hline', [kp(0, -.25, -.05), V3(0, .12, 1.43)], .008, k, n=5, uvkey='hl', lods=(0, 1, 2), rows=(None, 2, 2, 2), dens=.7, mud=0)
    # streamers bend over their three bones
    for s, sx in (('L', 1), ('R', -1)):
        ts = np.linspace(0, 3, 19)
        def w(P, s=s):
            ys = np.array([tail(s, t)[1] for t in ts]); t = np.interp(P[:, 1], ys, ts); W = {q: np.clip(np.minimum((t - q) / .3 + .5, 1.5 + (q + 1 - t) / .3 - 1.), 0, 1) for q in range(3)}; W[0] = np.where(t < .8, 1, W[0]); W[2] = np.where(t > 2.2, 1, W[2]); tot = sum(W.values()); return {f'Tail{q + 1}.{s}': v / tot for q, v in W.items()}
        P = np.array([[tail(s, t) + X * (q * (.115 - .012 * t) + .014 * np.sin(t * 5 + q)) + N * (.020 * np.sin(t * 4.1 + sx) + .008 * np.sin(q * 3 + t * 6)) for q in (-1, -.33, .33, 1)] for t in ts]); P[-1, 1:3] -= (tail(s, 3) - tail(s, 2.6))[None] * .55
        K.sheet(f'st{s}', P, 'team', w, th=.004, cols=(None, 3, 2, 2), rows=(None, 9, 6, 4), marks=[(.5, .13, .075), (.5, .42, .075)], band=((.10, .13), (.80, .83)), dens=1.4, dirt=.25, mud=0)
    # the fire pot he drops
    pot('dp', K, POT, .056, 'Pot', (0, 1, 2))

def redpaper(x): c = B.plain(x, C(.36, .028, .015), .85); return c
def pot(n, K, c, r, bone, lods):
    K.lathe(n, [(.001, 0), (r * .7, .005), (r, r * .75), (r * .92, r * 1.35), (r * .5, r * 1.72), (r * .56, r * 1.95), (r * .3, r * 1.95), (.001, r * 1.9)], c, (0, 0, 1), 'iron', bone, n=12, secs=(None, 7, 5, 4), rows=(None, 5, 4, 3), lods=lods, uvkey='pot', dens=1.6, mud=0)
    K.lash(n + 'l', c + V3(0, 0, r * 1.72), (0, 0, 1), r * .5, 2, .005, bone, n=8, lods=(0,), uvkey='potl', mud=0); K.pole(n + 'f', c + V3(0, 0, r * 1.9), c + V3(.008, 0, r * 1.9 + .035), .009, .006, 'coals', bone, n=5, nseg=2, secs=(None, 4, 3, 3), uvkey='fuse', capmat='coals', lods=(0, 1), mud=0)

def deform(j, b, clip):
    """how each bone moves its skin in a clip's first frame: name -> 4x4, work space"""
    import export; from dock import qm
    N_ = j['nodes']; par = {c: i for i, n in enumerate(N_) for c in n.get('children', [])}; an = next(a for a in j['animations'] if a['name'] == clip); o = {}
    for c in an['channels']: o[c['target']['node'], c['target']['path']] = export.acc(j, b, an['samplers'][c['sampler']]['output'])[0].astype(float)
    def world(i):
        n = N_[i]; g = lambda k, d: np.array(o.get((i, k), n.get(k, d)), float); M = np.eye(4); M[:3, :3] = qm(g('rotation', [0, 0, 0, 1])) * g('scale', [1, 1, 1]); M[:3, 3] = g('translation', [0, 0, 0]); return world(par[i]) @ M if i in par else M
    sk = j['skins'][0]; ib = export.acc(j, b, sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); G = np.eye(4); G[:3, :3] = crew.G2W; return {N_[k]['name']: G @ world(k) @ ib[q] @ np.linalg.inv(G) for q, k in enumerate(sk['joints'])}

def hold(man, maps, D, GP):
    """close both fists on the bar as it stands in the hovering clip, then carry them back to the rest pose"""
    at = lambda M, p: M[:3, :3] @ p + M[:3, 3]
    for s, sx in (('L', 1), ('R', -1)):
        c = at(D['Kite'], V3(sx * .27, BY, BZ)); ax = D['Kite'][:3, :3] @ V3(sx, 0, 0); E = at(D[f'LowerArm.{s}'], GP[f'LowerArm.{s}']); w = at(D[f'Wrist.{s}'], GP[f'Wrist.{s}'])
        # the spear hand is bent at its wrist: aim the fist itself, not its forearm, up at the bar
        b0 = man.J['hand.R']; cs, s0 = man.shaft; hv = man.P[(man.W[:, man.bi['hand.R']] > .9)]; h0 = hv.mean(0) - b0; h0 = nz(h0 - s0 * (h0 @ s0)); A0 = np.stack([h0, s0, np.cross(h0, s0)], 1); k0 = cs + s0 * ((hv.mean(0) - cs) @ s0)
        for _ in range(5): f = nz(w - E); f = nz(f - ax * (f @ ax)); R = np.stack([f, ax, np.cross(f, ax) * (1 if s == 'R' else -1)], 1) @ A0.T; w = c - R @ (k0 - b0); g = (R, b0, w)
        iw, il = np.linalg.inv(D[f'Wrist.{s}']), np.linalg.inv(D[f'LowerArm.{s}']); maps[f'hand.{s}'] = (iw[:3, :3] @ g[0], g[1], at(iw, w)); A, B_ = GP[f'LowerArm.{s}'], at(il, w); a, b = man.J[f'forearm.{s}'], man.J[f'hand.{s}']; u = nz(b - a); L = np.linalg.norm(B_ - A) / np.linalg.norm(b - a); print('forearm', s, 'stretch', L.round(3)); maps[f'forearm.{s}'] = (crew.turn(b - a, B_ - A) @ (np.eye(3) + (L - 1) * np.outer(u, u)), a, A)
    return maps

def main(emit, REF, root):
    import export, counts
    K = wm.Kit('war-kite'); B.PAINT['washi'] = sail; build(K); ref = f'{REF}/war-kite/war-kite.glb'; j, b = export.load(ref); names = export.joints(ref); ib = export.acc(j, b, j['skins'][0]['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); GP = {n: crew.G2W @ np.linalg.inv(ib[i])[:3, 3] for i, n in enumerate(names)}
    man = crew.Man('B', 1, drop=('spear', 'banner', 'sword', 'hat')); P = man.skin(hold(man, crew.farmer_pose(man, GP), deform(j, b, 'Kite_Idle'), GP)); hd = P[(man.W[:, man.bi['head']] > .9)]; top = hd[:, 2].max(); sk = np.unique(man.F[np.isin(man.rn, ['face', 'hair', 'skin'])]); H = P[sk][man.W[sk, man.bi['head']] > .9]; print('head', H.min(0).round(3), H.max(0).round(3))
    z = H[:, 2].max() - .095; ring = H[np.abs(H[:, 2] - z) < .03]; c = (ring.min(0) + ring.max(0)) / 2; rx, ry = np.ptp(ring[:, 0]) / 2 + .007, np.ptp(ring[:, 1]) / 2 + .007; a = np.linspace(0, 2 * np.pi, 25); Q = np.array([[(c[0] + (rx - s * .006) * np.sin(t), c[1] - (ry - s * .006) * np.cos(t), z + .018 - .036 * (1 - s) + .012 * np.cos(t)) for t in a] for s in (1, .5, 0)])
    K.sheet('hachi', Q, 'team', 'Head', th=.004, marks=[(.0, .5, .001)], cols=(None, 13, 7, 5), rows=(None, 2, 2, 2), rim=False, dens=2., mud=0)
    for sx in (1, -1): p = c + V3(0, ry + .004, z - c[2]); T = np.array([[p + V3(sx * (.012 + .10 * t) + q * .018, .02 + .10 * t + .012 * np.sin(5 * t), -.13 * t + sx * q * .012) for q in (-1, 1)] for t in np.linspace(0, 1, 6)]); K.sheet(f'ht{sx}', T, 'team', 'Head', th=.003, uvkey='htail', rows=(None, 3, 2, 2), cols=(None, 2, 2, 2), lods=(0, 1, 2), rim=False, dens=2., mud=0)
    K.lathe('knot', [(.001, -.018), (.018, -.008), (.018, .008), (.001, .018)], c + V3(0, ry + .008, z - c[2]), (1, 0, 0), 'team', 'Head', n=8, secs=(None, 5), lods=(0, 1), dens=2., mud=0)
    hb = P[man.W[:, man.bi['hips']] > .6]; bz = .86; rg = hb[np.abs(hb[:, 2] - bz) < .05]; wx, fy = np.ptp(rg[:, 0]) / 2, rg[:, 1].min(); print('belt', wx, fy, rg[:, 1].max())
    for i, t in enumerate((-.75, .05, .75)): e = V3(np.sin(t) * .235, -.03 - np.cos(t) * .205, bz); pot(f'bp{i}', K, e, .042, 'Hips', (0, 1))
    man.rects(K, 170, {'face': 384, 'lacquer': 256, 'kimono': 256, 'hakama': 220, 'lamep': 200, 'lame': 220, 'skin': 160, 'hair': 160, 'blade': 32, 'eye': 48, 'brass': 80, 'cord': 96, 'lacqp': 200, 'straw': 64})
    man.add(K, P, lambda n: {crew.FARMER[n]: 1.}, (9000, 4000, 1100, 220))
    counts.show(K, (0, 1, 2, 3)); emit(K, 'war-kite', 'WarKite', root + '/war-kite', ref, [a['name'] for a in j['animations'] if a['name'].startswith('Kite_')])
