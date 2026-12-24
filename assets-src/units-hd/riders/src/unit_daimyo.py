"""The Daimyo: mounted lord in red and gold lacquer, sun crest, great team-silk horo behind him, war fan in the left fist, on a white horse with a gilt face mask."""
from unit_mounted import *
from unit_mounted import body_parts
import tack as K
MODEL = 'daimyo'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/daimyo/daimyo.glb'; COAT = 'white'; HORSE_SHARE = 1024; TACK = dict(lac=(.40, .040, .028), flap=(.050, .040, .040)); FIX = ['rear:Ride_Rear:Ride_Idle']; HORSE_TRIS = (10 ** 9, 3600, 1100, 420)
RED = (.44, .042, .030)
CFG = dict(plate=RED, helm=(.050, .044, .044), cloth=(.055, .050, .058), trous=(.060, .055, .062), wrap=(.050, .046, .054), sock=(.80, .77, .70))
HC_ = np.array([0, 1.185, -.335])


def horo(m):
    """silk balloon blown out over a hidden bamboo cage, gathered at top and foot, gilt crest on the back"""
    W = rigid('Chest'); n = 10; HX, HY, HZ = .355, .435, .235; out = []
    def f(u, v):
        a = 2 * np.pi * u; ph = np.pi * (.045 + .91 * v); s = np.sin(ph) ** .80; rib = np.abs((u * n) % 1 - .5) * 2; bil = 1 - .055 * rib ** 3 * s ** .3                       # a = 0 faces the rider's back
        fold = .016 * np.sin(u * 2 * np.pi * 31 + 3 * np.sin(u * 2 * np.pi * 3)) * (np.exp(-v / .10) + np.exp(-(1 - v) / .10)); z = np.cos(a) * HZ * s * (bil + fold); z = np.where(z > 0, z * .40, z); sag = -.035 * np.sin(np.pi * v) ** 2 * (z < 0)
        return np.stack([np.sin(a) * HX * s * (bil + fold), np.cos(ph) * HY + sag * .4, z], 1) + HC_
    def paint(c):
        l = M.cloth(c, (.80, .78, .73), weave='Fabric062', size=.10, team=1., fade=.05); r = np.abs((c.U * n) % 1 - .5) * 2; seam = smooth(.955, .985, r); l['h'] += .0012 * seam; l['a'] *= (1 - .30 * smooth(.90, .99, r) * (1 - seam))[..., None]; w = N(c, .05, 4); l['h'] += .0022 * w * (np.exp(-c.V / .22) + np.exp(-(1 - c.V) / .22) + .25)
        q = type('C', (), {})(); q.X, q.Y, q.px = (c.pos[..., 0] - HC_[0]) * np.where(c.pos[..., 2] < HC_[2], 1, 9), (HC_[1] + .06 - c.pos[..., 1]), c.px; k = M.mon(q, 0, 0, .135); g = M.gold(c); g['r'] = g['r'] * 0 + .45; g['h'] = l['h'] + .0006; l = over(l, g, k)
        for y in (.055, .945): l = over(l, tint(M.gold(c), .85), smooth(.012, .011, np.abs(c.V - y) * c.hm))
        return M.grime(c, l, dust=.08)
    p = Part('horo', f, W, [41, 25, 13, 8], [22, 13, 8, 5], paint, wrap=True, dens=.62); p.core = tuple(HC_); out.append(p)
    for s, sx in (('L', 1), ('R', -1)): out.append(ribbon_cord('horocord' + s, [(sx * .030, 1.615, -.335), (sx * .085, 1.590, -.250), (sx * .110, 1.530, -.120), (sx * .105, 1.485, -.055)], .0062, W, lambda c: tint(M.gold(c), .75 + .25 * (np.abs(((c.Y / .009 + c.U) % 1) - .5) * 2)), lods=((6, 12), (4, 7), (3, 4), None)))
    return out


def sun(y=1.775, z=.196):
    """gilt sun disc with sixteen rays, and low flanking horns"""
    W = rigid('Head'); R = .088
    def f(u, v): a = 2 * np.pi * u; r = R * (1 - v); return np.stack([np.sin(a) * r, y + np.cos(a) * r * .995, z + .010 * (1 - (r / R) ** 2) + 0 * a + .010 * np.cos(a) * r / R], 1)
    def paint(c): r = 1 - c.V; ray = np.cos(c.U * 2 * np.pi * 16); k = smooth(-.2, .2, ray) * smooth(.36, .40, r) * smooth(.93, .90, r); g = M.gold(c); g['h'] += .0016 * k + .0016 * smooth(.93, .95, r) + .0016 * smooth(.34, .32, r); g['a'] *= (.62 + .38 * np.maximum(np.maximum(k, smooth(.93, .95, r)), smooth(.34, .32, r)))[..., None]; return over(g, M.lacquer(c, a=RED, wear=.3), smooth(.24, .22, r))
    p = Part('sun', f, W, [33, 21, 13, 9], [[0, .1, .5, 1], [0, .5, 1], [0, 1], [0, 1]], paint, wrap=True, back=.004, dens=1.4, size=(2 * np.pi * R * .62, R)); p.core = (0, y, z - .3); out = [p]
    for s, sx in (('L', 1), ('R', -1)):
        C = spline([(sx * .030, 1.690, .182), (sx * .085, 1.705, .200), (sx * .125, 1.765, .205), (sx * .140, 1.850, .195)], 30); w = np.interp(np.linspace(0, 1, 30), [0, .3, .85, 1], [.008, .013, .009, .001]); n_ = np.cross(np.gradient(C, axis=0), [0, 0, 1.]); n_ /= np.linalg.norm(n_, axis=1, keepdims=True)
        out.append(Part('kuwagata' + s, Tab(tube(C, w, .0022, hint=n_, power=1.6), True), W, [7, 5, 4, 4], [[0, .001, .2, .4, .6, .8, 1], [0, .3, .6, 1], [0, .5, 1], [0, .5, 1]], lambda c: M.gold(c), wrap=True, dens=1., fat=[1, 1, 1.5, 2.], axis=axisfn(C)))
    return out


def gunbai():
    W = rigid('Wrist.L'); ax = np.array([-.30, .03, .953]); ax /= np.linalg.norm(ax); o = np.array([.666, 1.434, .030]); at = lambda s: o + np.outer(s, ax); up = (0, 1, 0); out = []; s = np.linspace(-.135, .30, 24)
    def rod(c): p = np.abs(((c.Y / .008 + c.U * 2) % 1) - .5) * 2; k = smooth(.095, .094, np.abs(c.Y - .125)); return over(p_lac((.05, .04, .04), .4)(c), tint(L(c, h=.0012 * np.sqrt(p), a=(.80, .78, .74), r=.85, t=1.), .5 + .5 * p), k)
    out.append(Part('fanrod', Tab(tube(at(s), .0115, nu=20), True), W, [9, 6, 4, 4], [[0, .001, .5, .999, 1], [0, .001, .999, 1], [0, 1], [0, 1]], rod, wrap=True, dens=1., fat=[1, 1, 1.4, 2.], axis=axisfn(at(s))))
    t = np.linspace(0, 1, 49); q = .105 + .375 * t; w = .152 * np.clip(np.sin(np.pi * (t * .94 + .03)) ** .40, 0, 1) * (1 - .10 * np.exp(-((t - .5) / .13) ** 2)) + .001
    wd = np.array(up) - ax * ax[1]; wd /= np.linalg.norm(wd); th = np.cross(ax, wd); us_ = np.array([0, .04, .25, .46, .5, .54, .75, .96, 1.]); xs = np.array([1, .975, 0, -.975, -1, -.975, 0, .975, 1.]); zs = np.array([0, 1, 1, 1, 0, -1, -1, -1, 0.]); uf = np.linspace(0, 1, 101)      # flat faces, evenly spread, so the painted sun stays round
    G = at(q)[None] + wd * (np.interp(uf, us_, xs)[:, None] * w)[..., None] + th * (np.interp(uf, us_, zs)[:, None] * np.minimum(.0052, w))[..., None]
    def fan(c):
        x = (c.pos - o) @ wd; y = (c.pos - o) @ ax; l = p_lac((.040, .035, .037), .35)(c); ed = np.interp(y, q, w) - np.abs(x); r = np.hypot(x, y - .300); l = over(l, M.lacquer(c, a=RED, wear=.35), smooth(.0745, .073, r)); l = over(l, M.gold(c), smooth(.0035, .0025, np.abs(r - .078))); l = over(l, M.gold(c), smooth(.0115, .010, ed) + smooth(.0085, .0075, np.abs(x)) * (r > .08)); return M.grime(c, l, dust=.2)
    out.append(Part('fan', Tab(G, True), W, [us_, us_, [0, .04, .46, .54, .96, 1], [0, .04, .46, .54, .96, 1]], [19, 11, 6, 4], fan, wrap=True, dens=1.25, fat=[1, 1, 1, 1.05], axis=axisfn(at(q))))
    p0 = at([-.135])[0]; out.append(K.fusa('fantassel', p0 + [0, .012, 0], W, length=.13, r=.018, lods=((8, 6), (5, 4), None, None))); return out


def parts():
    v = CFG; m = Man('A', skin_image(VAR['A']['skin'])); out = body_parts(m, v); lam = lambda n, **k: p_lames(n, v['plate'], LACE, trim=True, **k)
    out += cuirass(m, lam(7, pair=.058)); out += straps(m, p_lac(v['plate'], .5, ()))
    out.append(m.shell('obi', (1.040, .972), (1.9 - 2 * np.pi, 1.9), lambda u, w: .031 + .004 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: obi(c, v)), [29, 17, 9, None], [4, 3, 2, None], back=0, wrap=True, dens=.8, blur=(5, 4)))
    out += skirt_rider(m, lam(5, mud=.1)); out += haidate(m, lam(3)); out += sode(m, lam(7), n=7, L_=.275, wid=.27); out += kote(m, v['plate'], LACE, trim=True); out += suneate(m, v['plate'], LACE, trim=True, y=(.462, .115), knee=0, mud=.3); out += feet(m, v['sock'])
    out += kabuto(m, v['helm'], lam(5, pair=.045), trim=True); out += crest('none') + sun(); out += menpo(m, (.075, .060, .058), lam(3, pair=.04), stache=(.78, .76, .72))
    y = 1.655; out.append(ribbon_cord('chincord', [(-.108, y, .062), (-.094, 1.595, .072), (-.064, 1.538, .112), (0, 1.520, .150), (.064, 1.538, .112), (.094, 1.595, .072), (.108, y, .062)], .0042, rigid('Head')))
    k = katana((-.669, 1.434, -.064), (.259, -.006, .966), (0, 1, 0), 'Wrist.R', length=.76, wid=.037, pre='k', dens=1.15)
    for p in k:
        if p.name == 'kblade':
            def pb(c, f=p.paint): l = f(c); e = 1 - np.abs(c.V - .5) * 2; g = smooth(.52, 1., e) * (.75 + .25 * N(c, .02, 3)).clip(.3, 1.2); l['e'] = np.clip(g[..., None] * np.array([1., .46, .13]) * .9, 0, 1); return l     # ember-lit cutting edge, as the old model had
            p.paint = pb
    return out + k + katana((.267, .855, -.150), (.32, -.25, -.91), (0, 1, 0), 'Hips', blade=False, scab=True, length=.74, lac=(.34, .035, .025), pre='s', grip=(-.30, -.27))[2:] + horo(m) + gunbai()


def gear(H):
    """gilt-edged face mask for the horse"""
    poll, muz = np.array([0, 1.055, 1.470]), np.array([0, .800, 1.880]); ax = (muz - poll) / np.linalg.norm(muz - poll); up = np.cross(ax, [1., 0, 0]); up *= np.sign(up[1]); nu, nv = 25, 41; u, v = np.meshgrid(np.linspace(-1, 1, nu), np.linspace(0, 1, nv), indexing='ij'); t = .17 + .60 * v; w = np.interp(v, [0, .10, .22, .36, .52, .80, 1], [.036, .050, .046, .046, .052, .044, .016])
    P = poll + (muz - poll) * t[..., None] + np.array([1., 0, 0]) * (u * w)[..., None]; q = H.hit((P + up * .5).reshape(-1, 3), np.tile(-up, (nu * nv, 1)), .012).reshape(nu, nv, 3); from scipy import ndimage as ndi; q = ndi.gaussian_filter(q, (1.2, 1.5, 0), mode='nearest')
    def paint(c):
        d = np.minimum(np.minimum(c.X, c.wm - c.X), np.minimum(c.Y, c.hm - c.Y)); l = p_lac(RED, .4)(c); s = np.abs(np.sin(c.Y * 60 + 8 * np.abs(c.U - .5))); l = over(l, M.gold(c), smooth(.16, .10, s) * .8); k = M.mon(c, c.wm * .5, c.hm * .20, .024); l = over(l, M.gold(c), k); return K.gilt(c, l, d, .006)
    p = Part('bamen', Tab(q), H.rigid('H_Head'), [9, 7, 5, 3], [13, 8, 5, 4], paint, back=.005, dens=1.3); p.core = (0, .85, 1.55); return [p]
