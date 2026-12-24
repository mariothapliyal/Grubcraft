"""Pieces shared by what grows from the dead Titan: the Heart, the Titan scar, the camp creatures and the Old Mouth.
Raw muscle, old bone, stone crust, broken earth, marrow; torn vessels, ribs, rocks. Built on brood_parts.py; metres."""
from brood_parts import *
from scipy.interpolate import PchipInterpolator

LIT = '#d6d0c8'            # what the game lights in the holder's colour: neutral light grey, full team mask
def spider(P, freq, w, seed=0): return np.maximum(1 - np.abs(noise(P, freq, seed, 3)) / w, 0)
def muscle(tone=('#3a1214', '#96423a'), fat=.0, veins=None, wet=1.0, bundles=16.0, amp=.012):
    """Bare muscle in long bundles with a wet skin over it, fat in its furrows. Features: fib (bundle phase, one
    unit a bundle), fat 0..1, dirt. veins: density of a fine network the game lights in the holder's colour."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 1.6, 1, 4); n2 = noise(P, 7, 2, 3); n3 = noise(P, 38, 3, 3); f = c.get('fib', 0) if 'fib' in c.f else P[..., 2] * bundles
        f = f + .55 * n1 + .16 * n2; big = np.abs(np.sin(np.pi * f)) ** .55; fine = np.abs(np.sin(np.pi * f * 7 + 2 * n2)) ** .7
        h = amp * (big - .6) + amp * .22 * (fine - .6) + n2 * .002 + n3 * .0008 + scan(P, N, 'Leather030', .5) * .0008
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.08 + .55 * big + .2 * fine + .3 * n1 + .1 * n3)); sk = smooth(.1, .8, noise(P, 2.7, 4, 3)); col = mix(col, srgb('#b98074'), sk * .28 * big)
        ft = clamp(c.get('fat') * 1.2 + fat * smooth(.2, .9, n1) + .25 * n2 * c.get('fat')); d, i = cells(P, .06, 4); lob = 1 - smooth(0, .035, d[..., 0]); ft = smooth(.35, .6, ft)
        h = mix(h, .010 * lob + .004 * n2, ft); col = mix(col, mix(srgb('#6d3f28'), srgb('#c39a6c'), clamp(.3 + .6 * lob + .2 * n2)), ft * .7)
        bl = spider(P, 3.1, .06, 0) * smooth(-.3, .4, n2) * .7; h = h + bl * .005; col = mix(col, srgb('#3a1d3d'), bl * .7); t = 0.0
        if veins:
            q = np.maximum(spider(P, 1.7, .045, 5), spider(P, 3.6, .035, 2) * smooth(.0, .4, n1)) * smooth(.62 - veins, 1.0 - veins, noise(P, .9, 3, 2) + .5); q = smooth(.25, .6, q); h = h + q * .007; col = mix(col, srgb(LIT), q); t = q
        rough = mix(.46, .16, clamp(wet * smooth(-.5, .4, noise(P, 4, 5, 3)))) + .07 * np.abs(n3); g = clamp(c.get('dirt') * (1 + .5 * n2)); col = mix(col, srgb('#3a2a1e') * (1 + .3 * n3)[..., None], g * .85); rough = mix(rough, .85, g)
        return out(c, h, col, rough, 0.0, t * (1 - g))
    return m
def bone(tone=('#6f5f43', '#d8c9a4'), moss=.35, crack=1.0, stain=1.0, wear=1.0, team=None):
    """Old weathered bone: long fibres and drying cracks along it, pores, stains, moss low down. Features: t (0..1
    along), broke (spongy broken end), fold (creases), dirt."""
    def m(c):
        P, N = c.P, c.N; t = c.get('t', .5); n1 = noise(P, 2.2, 0, 4); n2 = noise(P, 11, 1, 3); n3 = noise(P, 60, 2, 3); L = c.get('len', 2.0)
        q = np.stack([np.cos(2 * np.pi * c.u) * .6, np.sin(2 * np.pi * c.u) * .6, t * L * .35], -1); fb = noise(q, 5, 3, 4); ck = np.maximum(1 - np.abs(noise(q, 3.4, 5, 3)) / .035, 0) * smooth(-.15, .35, n1) * crack
        d, i = cells(P, .035, 6); po = (1 - smooth(.002, .009, d[..., 0])) * smooth(.1, .7, n2 * .6 + n1); b = clamp(c.get('broke')); d2, _ = cells(P, .022, 8); sp = 1 - smooth(.002, .010, d2[..., 0])
        h = n1 * .006 + n2 * .0018 + fb * .0022 + n3 * .0004 - ck * .008 - po * .003 - b * sp * .010
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.60 + .28 * n1 + .16 * fb + .08 * n2)); col = mix(col, srgb('#7a4a2c'), smooth(.25, 1, noise(P, 3.3, 4, 3)) * .45 * stain); col = mix(col, srgb('#2e2116'), clamp(ck * .85 + po * .6 + c.get('fold') * .8))
        col = mix(col, mix(srgb('#5b2a20'), srgb('#c08a68'), clamp(.6 - .8 * sp + .2 * n2)), b * .85); rough = .58 + .08 * n2 - .10 * smooth(.3, .9, n1) * wear; te = 0.0
        if team is not None: te = smooth(.4, .6, clamp(team(c)) * (1 - .9 * smooth(.25, .7, noise(P, 14, 2, 3))) * (1 - ck)); col = mix(col, clamp(.72 + .12 * fb + .06 * n2)[..., None] * np.ones(3) * .85, te)
        ms = smooth(.25, .65, moss * (1.6 * smooth(1.6, .1, P[..., 2]) + .5 * clamp(N[..., 2])) + .45 * noise(P, 4.5, 2, 4) - .25) if moss else 0 * n1
        h = h + ms * (.004 + .003 * n3); col = mix(col, mix(srgb('#2f3a18'), srgb('#7c8440'), clamp(.45 + .4 * n3 + .2 * n2)), ms * .9); rough = mix(rough, .92, ms); g = clamp(c.get('dirt') * (1 + .4 * n2)); col = mix(col, srgb('#3d2d20'), g * .8); rough = mix(rough, .9, g)
        return out(c, h, col, rough, 0.0, te * (1 - g) * (1 - ms))
    return m
def stone(tone=('#3b3733', '#8b847a'), size=.16, moss=.3, lichen=.5):
    """Rough grey crust: split facets, grit, pale lichen, moss on top."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 2.5, 3, 4); n2 = noise(P, 12, 1, 4); n3 = noise(P, 60, 2, 3); d, i = cells(P + (n2 * .02)[..., None], size, 12); r = np.random.default_rng(5).random(i.max() + 1); e = d[..., 1] - d[..., 0]; ck = 1 - smooth(.0, .014, e)
        h = .018 * (r[i[..., 0]] - .5) + .006 * n1 + .005 * n2 + .0012 * n3 - .014 * ck; col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.42 + .3 * n1 + .22 * n2 + .3 * (r[i[..., 0]] - .5))); col = mix(col, srgb('#1c1613'), ck * .75)
        li = smooth(.45, .75, noise(P, 6, 4, 4)); col = mix(col, srgb('#a9a57e'), li * lichen); col = mix(col, srgb('#5e3126'), smooth(.4, 1, noise(P, 3, 5, 2)) * .4)
        ms = smooth(.35, .7, moss * 1.4 * clamp(N[..., 2]) + .5 * noise(P, 5, 0, 4)); h = h + ms * .004 * (1 + n3); col = mix(col, mix(srgb('#2f3a18'), srgb('#727b3a'), clamp(.5 + .5 * n3)), ms * .85); g = clamp(c.get('dirt')); col = mix(col, srgb('#3d2d20'), g * .75)
        return out(c, h, col, .82 + .08 * n2)
    return m
def earth(tone=('#241a14', '#5f4733'), vein=None, blood=.0):
    """Broken ground round a wound: clods, grit, roots, dried blood. Feature vein 0..1: lit cracks; blood 0..1."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 1.8, 0, 4); n2 = noise(P, 9, 2, 4); n3 = noise(P, 50, 1, 3); d, i = cells(P + (n2 * .015)[..., None], .11, 3); r = np.random.default_rng(2).random(i.max() + 1)[i[..., 0]]; cl = 1 - smooth(.01, .07, d[..., 0]); peb = (r > .72) * smooth(.045, .030, d[..., 0]); ck = spider(P, 2.6, .05, 4)
        h = .014 * cl * (.4 + r) + .010 * n1 + .007 * n2 + .002 * n3 + peb * .012 - ck * .012; col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.4 + .3 * n1 + .25 * n2 + .15 * n3)); col = mix(col, srgb('#6a5e50') * (.5 + .5 * r)[..., None], peb * .55); col = mix(col, srgb('#120b08'), ck * .7)
        b = smooth(.35, .75, c.get('blood') + .35 * n1 + .2 * n2 + blood); col = mix(col, srgb('#3d1210') * (1 + .4 * n2)[..., None], b * .8); rough = mix(.92, .38, b * smooth(-.2, .5, n2)); t = 0.0
        if vein: v = smooth(.35, .65, c.get('vein')); h = h - v * .015; col = mix(col, srgb(LIT), v); t = v; rough = mix(rough, .3, v)
        return out(c, h, col, rough, 0.0, t)
    return m
def lit(c): n = noise(c.P, 14, 1, 3); return out(c, .004 * n + .002 * noise(c.P, 40, 2, 2), srgb(LIT) * (.92 + .10 * n)[..., None], .28, 0.0, 1.0)
def rock(c, r, seed=0, R=None, rough=.22, facets=9):
    """A rough boulder: a ball cut by random flat faces."""
    g = np.random.default_rng(seed); D = unit(g.normal(size=(facets, 3))); k = g.uniform(1 - rough * 1.6, 1 - rough * .3, facets)
    def xs(p): q = np.max(np.einsum('...i,ji->...j', p, D) / k, -1); return 1 / np.maximum(1.0, q) * (1 + .05 * np.sin(p[..., 0] * 7 + seed) * np.sin(p[..., 1] * 6 + 2 * seed))
    return blob(c, r, R, xs)
def torn(path, r0, r1, depth=.3, wall=.16, rag=.05, seed=0, xs=None, mid=None):
    """A thick vessel torn off at its end: a ragged lip, the wall's thickness, and its inside running back. Features
    from torn_feat: inner 0..1, lip."""
    L = path.length; d = depth / L; rs = [(0, 0), (0, r0)] + [(t, r) for t, r in (mid or [(.25, r0 + (r1 - r0) * .25), (.5, (r0 + r1) / 2), (.75, r0 + (r1 - r0) * .75)])] + [(1 - .10 / L, r1), (1 - .02 / L, r1 * 1.05), (1, r1 * (1 - wall * .4)), (1 - .02 / L, r1 * (1 - wall)), (1 - d * .5, r1 * (1 - wall) * .92), (1 - d, r1 * .6), (1 - d, 0)]
    f = sweep(path, rs, xs=xs); n = len(rs); g = lambda u: rag * (np.sin(2 * np.pi * u * 3 + seed) * .6 + np.sin(2 * np.pi * u * 7 + 2 * seed) * .4); x0, x1, x2 = f.kv[n - 7], f.kv[n - 5], f.kv[n - 3]
    def fn(u, v): return f(u, v) + path.at(np.clip(f.t_of(v), 0, 1))[1] * (g(u) * smooth(x0, x1, v) * smooth(x2, x1, v))[..., None]
    fn.kv = f.kv; fn.t_of = f.t_of; fn.lip = (x0, x1, x2, f.kv[n - 2]); fn.length = L
    fn.feat = lambda u, v: dict(t=f.t_of(v), inner=smooth(x1, x2, v), lipd=np.exp(-((v - x1) / .02) ** 2), len=L); return fn
def torn_lods(f, a=16, b=10, c=6, d=4):
    kv = f.kv; m = len(kv); mid = np.arange(2, m - 7); tip = [m - 7, m - 5, m - 2, m - 1]
    return [(a, np.unique(np.r_[kv, (kv[1:m - 8] + kv[2:m - 7]) / 2])), (b, np.delete(kv, [m - 6, m - 4])), (c, kv[np.r_[0, 1, mid[1::2], tip]]), (d, kv[np.r_[0, 1, mid[len(mid) // 2], tip]])]
def many(cr, name, L, lods, mat, weight, **kw):
    """Several shapes sharing one patch of texture. L: [fn] or [(fn, weight)]."""
    L = [x if isinstance(x, tuple) else (x, weight) for x in L]; cr.add(name, L[0][0], lods, mat, weight, inst=L, **kw)

# ------------------------------------------------------------------------- limbs, skins of the camp creatures
RED = '#ff5a24'
def longbone(a, b, r, k=1.45, r1=None, twist=0.0):
    """A whole long bone from joint to joint: two-knuckled ends, a narrow shaft."""
    a, b = np.array(a, float), np.array(b, float); r1 = r1 or r; L = np.linalg.norm(b - a); e = min(.5 * r * k / L, .2); m = (r + r1) / 2; d = unit(b - a); up = V(1, 0, 0) if abs(d[0]) < .8 else V(0, 1, 0)
    kn = lambda t: np.maximum(np.exp(-(t / .13) ** 2), np.exp(-((t - 1) / .13) ** 2))
    return sweep(Path([a, b], up=tuple(up), straight=True), [(-e, 0), (-e, r * k * .55), (-e * .5, r * k * .92), (.03, r * k), (.12, r * k * .86), (.24, r), (.5, m * .84), (.76, r1), (.88, r1 * k * .86), (.97, r1 * k), (1 + e * .5, r1 * k * .92), (1 + e, r1 * k * .55), (1 + e, 0)], xs=lambda w, t: 1 + kn(t) * (.20 * np.cos(2 * (w + twist)) - .02) + .05 * np.sin(3 * w + 1) * (1 - kn(t)))
def bone_lods(f, a=12, b=8, c=5, d=3): k = f.kv; return [(a, k), (b, k[[0, 2, 3, 5, 7, 9, 10, 12]]), (c, k[[0, 2, 5, 7, 10, 12]]), None if d is None else (d, k[[0, 3, 9, 12]])]
def bone_leg(cr, n, pts, r, mat, sinew, claw=.10, toes=(-40, 0, 40, 180), ks=1.0, fat=1.0, k=1.45, lod3=True, foot=True):
    """A leg of bare bones strung on sinew, on bones n.coxa/femur/tibia/tarsus. pts: hip, coxa end, knee, ankle, foot."""
    p = [np.array(x, float) for x in pts]; bn = [f'{n}.{x}' for x in ('coxa', 'femur', 'tibia', 'tarsus')]; w = chain(bn, p, .5 * r); pa = Path(p, straight=True); K = pa.knots
    s = sweep(pa, [(0, 0), (0, r * 1.5 * fat), (K[1], r * 1.5 * fat), ((K[1] + K[2]) / 2, r * 1.05 * fat), (K[2], r * .9), ((K[2] + K[3]) / 2, r * .85 * fat), (K[3], r * .6), (.93, r * .5), (.95, 0)], xs=lambda a, t: 1 + .12 * np.cos(3 * a + 8 * t))
    cr.add('Sinew' + n, s, [(9, s.kv), (6, s.kv), (4, s.kv[[0, 1, 4, 6, 7, 8]]), None], sinew, w, feat=lambda u, v: dict(fib=u * 6 + .3 * np.sin(v * 9)), dens=.7)
    o = V(0, 0, 0); mid_ = lambda a, b, q: a + (b - a) * q
    for nm, a, b, bb, rr, r1 in (('Fem', p[1], p[2], bn[1], r * 1.05, r), ('Tib', p[2], p[3], bn[2], r * .92, r * .72), ('Tar', p[3], p[4] + V(0, 0, r * .55), bn[3], r * .72, r * .66)):
        sd = unit(np.cross(b - a, V(0, 0, 1)) + 1e-6); q = r * .30 * (1 if n[0] == 'L' else -1); f = longbone(a, b, rr, k, r1, twist=1.57); cr.add(nm + n, f, bone_lods(f, d=3 if lod3 else None), mat, bb, feat=lambda u, v, f=f, L=np.linalg.norm(b - a): dict(t=f.t_of(v), len=L), dens=1.0)
    if foot:
        cl = []; g = p[4] + V(0, 0, r * .6); tq = np.array(p[4] - p[3]); tq[2] = 0; hd = 0 if np.linalg.norm(tq) < .02 else np.degrees(np.arctan2(tq[0], -tq[1])) * .5
        for a in toes: d = rz(a + hd) @ V(0, -1, 0); l = claw * (.7 if a == 180 else 1); cl.append((spike(g, g + d * l - V(0, 0, r * .55), r * .62, bend=(0, 0, .28), sink=r * .3, tip_r=r * .05, n=6), bn[3]))
        cr.add('Claws' + n, cl[0][0], [(7, skn(cl[0][0], [.3, .65])), (5, skn(cl[0][0], [.45])), (3, skn(cl[0][0], [])), None], horn_mat('#3a2416', '#a58553', '#1a100a', rings=5), bn[3], inst=cl, feat=lambda u, v: dict(t=v))
def soft_leg(cr, n, pts, rs, mat, toe=.12, toes=(-42, -12, 20, 52), tr=.022, sides=14, far=5, web=True, nail=None):
    """A fleshy leg in one skin; rs: radius at hip, coxa end, thigh, knee, shin, ankle, foot."""
    p = [np.array(x, float) for x in pts]; bn = [f'{n}.{x}' for x in ('coxa', 'femur', 'tibia', 'tarsus')]; w = chain(bn, p, rs[3] * .8); q = p[4] + V(0, 0, rs[6] * .8); pa = Path([p[0], p[1], p[2], p[3], q], up=(0, .1, 1)); K = pa.knots
    s = sweep(pa, [(0, 0), (0, rs[0]), (K[1], rs[1]), ((K[1] * 1.2 + K[2]) / 2.2, rs[2]), (K[2] - .05, rs[3] * 1.05), (K[2], rs[3]), ((K[2] + K[3]) / 2, rs[4]), (K[3], rs[5]), (.97, rs[6]), (1, rs[6] * .7), (1.03, 0)], xs=lambda a, t: 1 + .04 * np.sin(2 * a + 7 * t)); k = s.kv
    cr.add('Leg' + n, s, [(sides, np.unique(np.r_[k, (k[1:-3] + k[2:-2]) / 2])), (max(7, sides - 5), k), (far + 1, k[[0, 1, 3, 5, 6, 7, 9, 10]]), (max(3, far - 1), k[[0, 1, 5, 7, 10]])], mat, w, feat=lambda u, v: dict(k=np.mod(s.t_of(v) * 9, 1), dirt=.7 * smooth(.8, 1, s.t_of(v)), limb=1.0), dens=.9)
    ts = []; tq = p[4] - p[3]; hd = np.degrees(np.arctan2(tq[0], -tq[1])) * .6 if np.hypot(tq[0], tq[1]) > .03 else 0
    for a in toes:
        d = rz(a + hd) @ V(0, -1, 0); b = V(p[4][0], p[4][1], tr * 1.3); L = toe; pp = Path([b, b + d * L * .5 + V(0, 0, tr * .9), b + d * L + V(0, 0, -tr * .2)]); ts.append((sweep(pp, [(0, 0), (0, tr * 1.3), (.3, tr), (.62, tr * .8), (.82, tr * 1.35), (.95, tr * 1.1), (1, 0)]), bn[3]))
    cr.add('Toes' + n, ts[0][0], [(8, ts[0][0].kv), (5, ts[0][0].kv[[0, 1, 3, 4, 6]]), (3, ts[0][0].kv[[0, 1, 4, 6]]), None], mat, bn[3], inst=ts, feat=lambda u, v: dict(dirt=.5, limb=1.0), dens=.8)
    if web:
        hw = np.radians(np.array(toes) + hd); C = V(p[4][0], p[4][1], 0)
        def wb(u, v):
            t = 1 - np.abs(2 * u - 1); up = u < .5; a = np.interp(t, np.linspace(0, 1, len(hw)), np.sort(hw)); r = toe * .82 * v * (1 - .22 * np.abs(np.sin(np.pi * t * (len(hw) - 1)))); return np.stack([C[0] + np.sin(a) * r, C[1] - np.cos(a) * r, tr * (.55 + .5 * (1 - v)) + np.where(up, .004, -.004) * np.minimum(1, np.minimum(t, 1 - t) / .02)], -1)
        wb.share = .5; cr.add('Web' + n, wb, [(24, 3), (12, 2), None, None], mat, bn[3], feat=lambda u, v: dict(dirt=.4, limb=1.0), dens=.4)
def wart(tone=('#2f2a16', '#8a7a45'), belly='#b59a78', size=.05, ooze='#e0c02c', lit=.7, team=None, ks=1.0):
    """Toad hide: fat warts of all sizes, wet folds, a pale belly; the biggest warts ooze lit bile. Feature smooth_ flattens it."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 4, 1, 4); n2 = noise(P, 18, 2, 3); n3 = noise(P, 90, 3, 2); up = smooth(-.35, .35, N[..., 2] + .25 * n1); h = .003 * n1 + .0015 * n2 + .0004 * n3; tops = 0; pus = 0
        for s, sd, am in ((size, 3, .20), (size * .42, 7, .22), (size * .18, 9, .20)):
            d, i = cells(P, s, sd); r = np.random.default_rng(sd).random(i.max() + 1)[i[..., 0]]; q = clamp(1 - (d[..., 0] / (s * (.28 + .26 * r))) ** 2) * (r > .25) * (.25 + .75 * up); h = h + q ** .7 * s * am; tops = np.maximum(tops, q * (.6 + .4 * (sd == 3)))
            if sd == 3: pus = smooth(.45, .8, q) * (r > .74) * up * (1 - c.get('limb'))
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.30 + .45 * n1 + .35 * tops + .12 * n2)); col = mix(col, srgb('#6b2f28'), smooth(.2, .9, noise(P, 6, 4, 3)) * .45); col = mix(col, mix(srgb('#6f4a3c'), srgb(belly), clamp(.5 + .4 * n2)), (1 - up) * .85)
        t = 0.0
        if team is not None: t = smooth(.4, .6, clamp(team(c)) * (1 - .8 * smooth(.3, .8, noise(P, 20, 2, 3))) * (1 - pus)); col = mix(col, clamp(.68 + .12 * n1 + .12 * tops)[..., None] * np.ones(3) * .85, t)
        col = mix(col, srgb(ooze), pus * .8); rough = mix(.42, .15, smooth(-.4, .4, noise(P, 10, 5, 2))) + .07 * np.abs(n3); g = clamp(c.get('dirt')); col = mix(col, srgb('#3d2d20'), g * .6); rough = mix(rough, .8, g * .7)
        return out(c, h, col, rough, 0.0, t, (pus ** 1.5 * lit)[..., None] * srgb(ooze))
    return m
def ember_eye(col=RED, slit=False):
    def m(c):
        v = c.v; n = noise(c.P, 60, 2, 2); k = smooth(.42, .30, v) if slit else smooth(.40, .12, v) ** 1.5; p = 0 * v if not slit else smooth(.05, .03, np.abs(c.get('sx'))) * k; c_ = mix(srgb('#17100a'), srgb(col), k * clamp(.6 + .3 * n)); c_ = mix(c_, srgb('#080403'), p); return out(c, 0 * v, c_, .07, emis=(k * (1 - p) * .8 * clamp(.7 + .3 * n))[..., None] * srgb(col))
    return m
