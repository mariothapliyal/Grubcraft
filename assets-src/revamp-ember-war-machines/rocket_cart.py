"""Ember Rocket Cart: an ashigaru pushing a two-wheeled hwacha with thirty fire-arrows."""
import numpy as np
import wm, bake as B, crew
from wm import V3, nz, rotm
from bake import C, ss, noise, mix
from parts import *
AX = V3(0, -1.15, .46); BAR_Y, BAR_Z = -.36, 1.08; RO = V3(0, -1.25, 1.06); TL = np.radians(32)
D = V3(0, -np.cos(TL), np.sin(TL)); U = V3(0, np.sin(TL), np.cos(TL)); X = V3(1, 0, 0); RL, RW, RH = .72, .70, .46
rp = lambda x, d, u: RO + X * x + D * d + U * u
TUBES = [(-.275 + .11 * i, -.18 + .09 * j) for i in range(6) for j in range(5)]

def muzzles(back):
    def f(x):
        col, ro, me, H, _, _ = B.plain(x, C(.02, .012, .008)); col = np.array(col)
        for a, b in TUBES:
            px, py = (a if not back else -a) + RW / 2, RH / 2 - b; d = np.hypot(x.s / x.size[0] * RW - px, x.t / x.size[1] * RH - py)
            col = mix(col, C(.36, .27, .11) + 0 * col, ss(.045, .041, d)); col = mix(col, (C(.34, .035, .015) if not back else C(.03, .02, .01)) + 0 * col, ss(.034, .030, d)); 
            if not back: col = mix(col, C(.35, .34, .33) + 0 * col, ss(.013, .009, d))
        return col, ro + .1, me, H, None, None
    return f

def fin(x): n = noise(x.s * 60, x.t * 60, 3); return C(.62, .54, .38) * (.7 + .5 * n)[..., None], .85 + 0 * n, 0 * n, 0 * n, None, None
def headpaint(x):
    n = noise(x.s * 50, x.t * 50, x.r.integers(99)); w = np.abs(((x.t / .014 + x.s / x.size[0]) % 1) - .5) * 2; c = C(.36, .030, .014) * (.55 + .8 * n)[..., None]; c = mix(c, C(.30, .24, .14) + 0 * c, ss(.75, .95, w) * .6); return c, .8 + 0 * n, 0 * n, w * .0008, None, None

def build(K):
    for s, sx in (('L', 1), ('R', -1)): wheel(K, f'W{s}', (sx * .50, AX[1], AX[2]), sx, .46, .062, f'Wheel.{s}', 12, .07, share='wh')
    b = 'Cart'
    for sx in (1, -1):
        x = sx * .34; path = [(x, BAR_Y + .06, BAR_Z + .005), (x, -.50, .985), (x, -.68, .82), (x, -.88, .70), (x, -1.15, .665), (x, -1.45, .66), (x, -1.86, .655)]
        # shafts: one bent timber each side
        sec = np.array([(.030, -.022), (.030, .022), (.022, .036), (-.022, .036), (-.030, .022), (-.030, -.022), (-.022, -.036), (.022, -.036)]); p = np.array(path, float); T = nz(np.gradient(p, axis=0)); rr = wm.rngof(f'rail{sx}')
        rings = [p[i] + X * (sec[:, :1] + rr.normal(0, .0015, (8, 1))) + np.cross(T[i], X)[None] * (sec[:, 1:] + rr.normal(0, .0015, (8, 1))) for i in range(len(p))]
        K.loft(f'rail{sx}', rings, 'dark', b, secs=(None, 4, 4, 4), rows=(None, 5, 3, 3), corners=[1, 3, 5, 7], capmat='endgrain')
        K.beam(f'leg{sx}', (x, -1.70, .65), (sx * .365, -1.78, .0), .052, .045, 'dark', b, nseg=4); K.beam(f'axb{sx}', (x, AX[1] - .11, .56), (x, AX[1] + .11, .56), .085, .17, 'dark', b, nseg=2, lods=(0, 1, 2))
        for i, y in enumerate((-.98, -1.50)):
            K.lash(f'rl{sx}{i}', (x, y, .672), (0, 1, 0), 0, 5, .009, b, sq=(.033, .040, (1, 0, 0)))
        K.lash(f'barl{sx}', (x, BAR_Y, BAR_Z), (1, 0, 0), .028, 6, .008, b); K.beam(f'brace{sx}', (sx * .335, -1.05, .74), (sx * .335, -.72, .93), .035, .03, 'dark', b, lods=(0, 1))
    K.pole('bar', (-.44, BAR_Y, BAR_Z), (.44, BAR_Y, BAR_Z), .024, mat='pole', bone=b, n=10, rough=.4)
    for sx in (1, -1): K.lash(f'grip{sx}', (sx * .24, BAR_Y, BAR_Z), (1, 0, 0), .024, 9, .0065, b, lods=(0,))
    K.pole('axle', (-.50, AX[1], AX[2]), (.50, AX[1], AX[2]), .032, mat='iron', bone=b, n=8, capmat='iron', rough=.2); K.beam('legbr', (-.35, -1.745, .33), (.35, -1.745, .33), .04, .035, 'dark', b, lods=(0, 1, 2))
    for i in range(7):
        y = -.86 - i * .148; K.beam(f'plank{i}', (-.385 - .01 * (i % 3), y, .713 + .003 * (i % 2)), (.385 + .012 * (i % 2), y, .713), .138, .028, 'plank', b, bev=.004, nseg=4, lods=(0, 1) if i % 2 else (0, 1, 2, 3) if i in (0, 6) else (0, 1, 2))
        for sx in (1, -1):
            for q in (-.035, .035): ring_nail(K, f'n{i}{sx}{q}', (sx * .34, y + q, .728), (0, 0, 1), .009, b)
    for y in (-.98, -1.58): K.beam(f'tr{y}', (-.33, y, .775), (.33, y, .775), .07, .10, 'dark', b, lods=(0, 1, 2))
    for sx in (1, -1): K.beam(f'prop{sx}', (sx * .30, -1.58, .80), (sx * .30, -1.50, 1.03), .05, .05, 'dark', b, lods=(0, 1)); K.beam(f'propb{sx}', (sx * .30, -.98, .80), (sx * .30, -1.0, .90), .05, .06, 'dark', b, lods=(0, 1))
    # fire pot and its coals
    pot = V3(.45, -1.66, .43); K.lathe('pot', [(.001, 0), (.055, .004), (.085, .045), (.094, .10), (.086, .135), (.100, .142), (.100, .155), (.080, .155), (.074, .12)], pot, (0, 0, 1), 'iron', b, n=16, secs=(None, 8, 6, 4), rows=(None, 6, 4, 3), dens=1.3, lods=(0, 1, 2))
    K.disc('coals', pot + V3(0, 0, .128), .078, (0, 0, 1), 'coals', b, n=12, dens=2.5, mud=0)
    for i in range(6):
        a = i * 1.05; K.lathe(f'lump{i}', [(.001, -.012), (.017, .0), (.014, .015), (.001, .022)], pot + V3(.042 * np.cos(a), .042 * np.sin(a), .13), (.2, .1, 1), 'coals', b, n=5, secs=(None,) * 4, lods=(0,), dens=2.5, mud=0)
    for a in (0, 2.1, 4.2): K.rope(f'pc{a}', [pot + V3(.095 * np.cos(a), .095 * np.sin(a), .15), V3(.40, -1.66, .655)], .005, b, n=4, caps=(0, 0), lods=(0, 1))
    # linstock with a smouldering match, spare rope, bundle of spare rockets lying on the bed
    l0, l1 = V3(-.385, -.60, .72), V3(-.45, -.82, 1.32); K.pole('lin', l0, l1, .012, .009, 'pole', b, n=6, secs=(None, 4, 3, 3), rough=.4, lods=(0, 1, 2)); K.tube('linm', [l1 - V3(0, 0, .05), l1 + V3(-.015, -.03, .02), l1 + V3(-.03, -.06, .015), l1 + V3(-.035, -.09, -.02)], .008, 'rope', b, n=5, lods=(0, 1))
    K.lathe('line', [(.001, 0), (.011, .004), (.011, .018), (.001, .024)], l1 + V3(-.036, -.094, -.036), (0, 0, 1), 'coals', b, n=6, secs=(None, 4, 3, 3), lods=(0, 1), dens=4, mud=0)
    th = np.linspace(0, 6 * np.pi, 40); K.rope('coil', np.stack([-.355 + 0 * th - .012 * (th / 6 / np.pi), -.735 + .075 * np.cos(th), .72 + .10 * np.sin(th)], 1), .009, b, n=5, rows=(None, 20, 2, 2), lods=(0, 1))
    # ---------------------------------------------------------------- the rack
    r = 'Rack'; rot = np.stack([X, D, U], 1)
    def board(n, c, s, mat='red', **kw): K.beam(n, rp(c[0], c[1] - s[1] / 2, c[2]), rp(c[0], c[1] + s[1] / 2, c[2]), s[0], s[2], mat, r, up=U, bev=.004, rough=.25, nseg=3, capmat=mat, **kw)
    for sx in (1, -1): board(f'side{sx}', (sx * (RW / 2 + .004), 0, 0), (.026, RL, RH + .06), dens=1.15)
    for su in (1, -1): board(f'lid{su}', (0, 0, su * RH / 2), (RW + .07 * (su > 0), RL + .05 * (su > 0), .026), dens=1.15)
    for sd in (1, -1):
        d = sd * (RL / 2 - .045); K.grid(f'plate{sd}', [[rp(RW / 2, d, RH / 2), rp(-RW / 2, d, RH / 2)], [rp(RW / 2, d, -RH / 2), rp(-RW / 2, d, -RH / 2)]] if sd > 0 else [[rp(-RW / 2, d, RH / 2), rp(RW / 2, d, RH / 2)], [rp(-RW / 2, d, -RH / 2), rp(RW / 2, d, -RH / 2)]], [0, 1], [0, 1], 'red', r, [np.arange(2)] * 4, [np.arange(2)] * 4, paint=muzzles(sd < 0), mud=0)
        for sx in (1, -1): K.beam(f'post{sd}{sx}', rp(sx * .335, sd * (RL / 2 - .012), -RH / 2), rp(sx * .335, sd * (RL / 2 - .012), RH / 2), .032, .03, 'red', r, up=D, bev=.004, rough=.3, nseg=2, caps=(0, 0), lods=(0, 1))
        for q in (.0, ): K.beam(f'mid{sd}', rp(-RW / 2, sd * (RL / 2 - .004), q), rp(RW / 2, sd * (RL / 2 - .004), q), .012, .014, 'red', r, up=U, bev=.002, rough=.3, nseg=2, caps=(0, 0), lods=())
    for sx in (1, -1):                                                   # brass corner plates, straps, the crest on each side
        for sd in (1, -1):
            for su in (1, -1): K.beam(f'cor{sx}{sd}{su}', rp(sx * (RW / 2 + .008), sd * (RL / 2 - .055), su * (RH / 2 + .006)), rp(sx * (RW / 2 + .008), sd * (RL / 2 + .004), su * (RH / 2 + .006)), .034, .062, 'brass', r, up=U, bev=.004, rough=.2, nseg=2, capmat='brass', lods=(0, 1), dens=1.5, uvkey='corner')
        def crestpaint(x):
            col, ro, me, H, _, _ = B.brass(x); m = B.crest(x.s - x.size[0] / 2, x.t - x.size[1] / 2, x.size[0] / 2 * .98); c2 = B.lacquer(x)[0]; return mix(c2, col, m), .3 * (1 - m) + ro * m, me * m, H + m * .002, None, None
        K.disc(f'crest{sx}', rp(sx * (RW / 2 + .0185), 0, 0), .15, X * sx, 'brass', r, n=24, paint=crestpaint, dens=2.0, lods=(0, 1))
    for i, (x, u) in enumerate(TUBES):
        j = wm.rngof(f'tb{i}'); a0, a1 = rp(x, RL / 2 - .05, u), rp(x, RL / 2 + j.uniform(-.004, .012), u)
        K.lathe(f'tube{i}', [(.043, 0), (.043, .07 + j.uniform(0, .012)), (.040, .078), (.034, .076), (.033, .03)], a0 - D * .01, D, 'bamboo', r, n=9, secs=(None, 5), rows=(None, 3), lods=(0, 1), uvkey=f'tube{i % 10}', dens=1.3)
        K.lathe(f'tubb{i}', [(.0425, 0), (.0425, .055), (.034, .058), (.033, .02)], rp(x, -RL / 2 + .045, u), -D, 'bamboo', r, n=8, lods=(0,), uvkey=f'tubb{i % 6}')
        ln = j.uniform(-.015, .02); h0 = a0 + D * (.03 + ln); K.lathe(f'head{i}', [(.026, 0), (.028, .02), (.028, .078), (.023, .092), (.010, .098)], h0, D, 'red', r, n=7, secs=(None, 4), rows=(None, 3), lods=(0, 1), uvkey=f'head{i % 8}', dens=1.8, paint=headpaint, mud=0)
        t0 = h0 + D * .097; q = X * np.cos(j.random() * 3) + U * np.sin(j.random() * 3); q = nz(q); K.beam(f'tip{i}', t0, t0 + D * .062, .020, .007, 'iron', r, up=np.cross(D, q), bev=.002, taper=.12, nseg=2, rough=0, caps=(0, 0), lods=(0, 1), uvkey='tip', dens=2)
        s0 = rp(x, -RL / 2 + .05, u); s1 = s0 - D * (.41 + j.uniform(-.03, .03)) + X * j.normal(0, .006) + U * j.normal(0, .006); K.pole(f'stick{i}', s0, s1, .0065, .0055, 'bamboo', r, n=5, nseg=2, secs=(None, 3, 3, 3), caps=(0, 1), capmat='bamboo', lods=(0, 1) if i % 2 else (0, 1, 2), uvkey=f'stick{i % 6}', rough=.3)
        for si, sd in enumerate((nz(X + U), nz(X - U))):
            a, b_ = s1 + D * .015, s1 + D * .125; K.sheet(f'fin{i}{si}', [[b_ - sd * .010, b_ + sd * .010], [a - sd * .030, a + sd * .030]], 'red', r, th=.0015, paint=fin, lods=(0,), cols=(None, 2, 2, 2), rows=(None, 2, 2, 2), uvkey=f'fin{(i + si) % 6}', rim=False, dens=1.5)
    # salvo burst (its bone is scaled to nothing except in the firing clip)
    for i in range(6):
        for q, u in enumerate((-.12, .08)): K.lathe(f'fl{i}{q}', [(.02, 0), (.055, .06), (.066, .17), (.042, .33), (.001, .47 + .05 * np.sin(i * 2.1 + q * 4))], rp(-.275 + .11 * i, RL / 2 + .10, u), D, 'burst', 'Flash', n=7, secs=(None, 5, 4, 3), lods=(0, 1, 2) if i % 2 else (0, 1, 2, 3) if (i, q) in ((2, 0), (4, 1)) else (0, 1, 2), uvkey=f'fl{q}', ghost=True, mud=0)
    # pennant
    pen = RO - D * RL / 2 + U * RH / 2 + X * (RW / 2 + .035); K.pole('ppole', pen - V3(0, 0, .12), pen + V3(0, 0, .97), .012, .009, 'black', 'Pennant', n=6, secs=(None, 4, 3, 3), rough=.3); K.lash('pl', pen - V3(0, 0, .03), (0, 0, 1), .012, 5, .007, r, lods=(0, 1), n=8)
    P = cloth_grid(pen + V3(.012, .015, .93), (0, .46, -.03), (0, 0, -.32), 13, 7, fold=.018, waves=1.6, seed=4); P[:, :, 2] += np.linspace(0, 1, 13)[None] * np.linspace(0, 1, 7)[:, None] * .10; P[:, :, 0] += .02 * np.sin(np.linspace(0, 5, 13))
    K.sheet('penn', P, 'team', 'Pennant', th=.003, marks=[(.36, .47, .10)], cols=(None, 6, 4, 2), rows=(None, 4, 2, 2), dens=1.3)

def main(emit, REF, root):
    import export
    K = wm.Kit('rocket-cart'); build(K); ref = f'{REF}/rocket-cart/rocket-cart.glb'
    man = crew.Man('B', 1, drop=('spear', 'banner', 'sword')); j, b = export.load(ref); names = export.joints(ref); ib = export.acc(j, b, j['skins'][0]['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float)
    GP = {n: crew.G2W @ np.linalg.inv(ib[i])[:3, 3] for i, n in enumerate(names)}
    man.rects(K, 150, {'face': 340, 'lacquer': 256, 'kimono': 220, 'hakama': 200, 'lamep': 200, 'lame': 220, 'skin': 150, 'hair': 120, 'blade': 64, 'eye': 48, 'brass': 96, 'cord': 96, 'lacqp': 200})
    man.add(K, man.skin(crew.farmer_pose(man, GP)), lambda n: {crew.FARMER[n]: 1.}, (8000, 3600, 1000, 170))
    import counts; counts.show(K)
    emit(K, 'rocket-cart', 'RocketCart', root + '/rocket-cart', ref, [a['name'] for a in j['animations'] if a['name'].startswith('Cart_')])
