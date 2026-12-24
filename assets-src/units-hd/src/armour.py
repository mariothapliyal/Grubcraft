"""Japanese armour pieces shared by the samurai and the ashigaru, all fitted to a human.Man"""
import numpy as np
from mathutils import Vector
from scipy import ndimage as ndi
from body import nz
from core import Part, MeshPart, Tab, smooth
import mats as M
from mats import L, over, tint, N
from human import tube, axisfn, rigid, lame_vs, lame_prof, spline, lodgrid, p_plain, SK

BLK = (.055, .048, .046)


def blend(j0, j1, y0, y1):
    def w(p):
        W = np.zeros((len(p), 62)); t = smooth(y0, y1, p[:, 1]); W[:, SK.i[j0]] = 1 - t; W[:, SK.i[j1]] = t; return W
    return w


def p_lames(n, col, lace, trim=True, wear=.5, pair=.052, dust=.22, mud=0., dense=False, team=1., plate=.0125):
    def paint(c):
        l = M.lames(c, n, lambda c, e: M.lacquer(c, a=col, wear=wear, edge=e), lace=lace, trim=M.gold if trim else None, pair=pair, dense=dense, team=team, plate=plate)
        return M.grime(c, l, mud=mud, dust=dust, y0=.2, y1=.9)
    return paint


def p_lac(col, wear=.5, trim=(), tw=.004, dust=.2, extra=None, mud=0., r=.28):
    """lacquered plate with worn edges and an optional gilt rim on the named chart sides"""
    def paint(c):
        d = np.minimum(np.minimum(c.X, c.wm - c.X), np.minimum(c.Y, c.hm - c.Y)); l = M.lacquer(c, a=col, wear=wear, edge=smooth(.007, 0, d), r=r); S = dict(u0=c.X, u1=c.wm - c.X, v0=c.Y, v1=c.hm - c.Y)
        if extra: l = extra(c, l)
        for s in trim: k = smooth(tw + c.px, tw, S[s]); g = M.gold(c); g['h'] += .0008; l = over(l, g, k)
        return M.grime(c, l, dust=dust, mud=mud)
    return paint


def rivets(c, l, pts, r=.0035, mat=M.gold):
    for x, y in pts:
        d = np.hypot(c.X - x, c.Y - y); g = mat(c); g['h'] = .0016 * np.sqrt(np.clip(1 - (d / r) ** 2, 0, 1)); l['a'] *= (1 - .4 * smooth(r * 1.6, r, d))[..., None]; l = over(l, g, smooth(r, r - c.px, d))
    return l


def cuirass(man, paint, n=7, y=(1.385, .985), off=.020, step=.006, dens=1.1, us=(41, 25, 11, 7)):
    top = lambda a: y[0] - .105 * smooth(.62, 1.25, np.abs(a)) * smooth(2.5, 2.0, np.abs(a)) + .012 * smooth(2.0, 2.6, np.abs(a))
    p = man.shell('do', y, (-np.pi, np.pi), lambda u, v: off + lame_prof(v, n, step) + .020 * smooth(.45, 0, v) * smooth(.45, .9, np.abs(2 * u - 1) * np.pi) * smooth(2.7, 2.2, np.abs(2 * u - 1) * np.pi), blend('Abdomen', 'Torso', .99, 1.17), paint, us, [lame_vs(n), lame_vs(n), [0, .5, 1], [0, 1]], back=.006, dens=dens, wrap=True, top=top, blur=(5, 4)); return [p]


def straps(man, paint, dens=.9, x=.088):
    out = []
    for s, sx in (('L', 1), ('R', -1)):
        t = man.tree('trunk', (man.arm < .35) & (man.headw < .5)); c0 = Vector((sx * x, 1.37, .03)); th = np.linspace(-.02, np.pi + .02, 40); R = []
        for a in th:
            d = Vector((0, np.sin(a), np.cos(a))); h = t.ray_cast(c0 + d * .4, -d, .4); R.append(.4 - h[3] if h[3] else .12)
        R = ndi.gaussian_filter1d(ndi.maximum_filter1d(R, 5), 2) + .026; C = np.stack([sx * (x + .012 * np.sin(th)), c0.y + np.sin(th) * R, c0.z + np.cos(th) * R], 1)
        out.append(Part('watagami' + s, Tab(tube(C, .0045, .024, hint=nz(C - [sx * .07, 1.40, .03]), power=3), True), man.skinw((man.arm < .5) & (man.headw < .5)), [9, 7, 4, None], [13, 8, 5, None], paint, wrap=True, dens=dens))
    return out


def skirt(man, paint, n=5, panels=8, y0=.992, length=.335, flare=19., off=.052, step=.0065, cover=.93, us=(7, 4, 3, 2), dens=1., vs3=(0, 1)):
    man.shell('t', (1, .9), (0, 1), lambda u, v: 0 * u, None, None, [2], [2]); out = []; fl = np.radians(flare)
    for k in range(panels):
        a0 = 2 * np.pi * (k + .5) / panels; h = np.pi / panels * cover; a0 = (a0 + np.pi) % (2 * np.pi) - np.pi; jit = .02 * np.sin(k * 2.7)
        def f(u, v, a0=a0, h=h, jit=jit):
            a = a0 + (2 * u - 1) * h * (1 + .05 * v); s = v * length * (1 + jit); r = man.trunkR(a, 0 * a + .965) * .5 + .5 * man.trunkR(a0 + 0 * a, 0 * a + .965) + off + s * np.sin(fl) + lame_prof(v, n, step) - .012 * (2 * u - 1) ** 2
            return np.stack([np.sin(a) * r, y0 - s * np.cos(fl) + 0 * a, .035 + np.cos(a) * r], 1)
        p = Part('kusazuri%d' % k, f, rigid('UpperLeg.' + ('L' if np.sin(a0) > 0 else 'R')), us, [lame_vs(n), lame_vs(n)[::2] + [1.0], [0, 1], list(vs3)], paint, back=.005, dens=dens); p.core = (0, .9, .035); out.append(p)
    return out


def sode(man, paint, n=6, L_=.245, wid=.255, us=(8, 5, 3, 2), lift=.090, x0=.150, step=.0055, curve=.045, dens=1., joint='UpperArm.'):
    out = []
    for s, sx in (('L', 1), ('R', -1)):
        def f(u, v, sx=sx):
            t = 2 * u - 1; w = wid * (1 + .06 * v); return np.stack([sx * (x0 + L_ * v), 1.432 + lift - .020 * np.sin(np.pi * np.clip(v * .9, 0, 1)) * 0 - curve * t ** 2 - .012 * smooth(.25, 0, v) + lame_prof(v, n, step), .052 + t * w / 2 * (1 - .06 * t ** 2)], 1)
        p = Part('sode' + s, f, rigid(joint + s), us, [lame_vs(n), lame_vs(n)[::2] + [1.0], [0, .5, 1], [0, 1]], paint, back=.005, dens=dens); p.core = (sx * .28, 1.2, .05); out.append(p)
    return out


def kohire(man, paint, n=2, x0=.112, L_=.128, wid=.185, lift=.074, dens=.9):
    """small cap over the shoulder joint: rides on the collar bone, so the shoulder stays covered when the arm swings and
    takes the big guard with it"""
    out = []
    for s, sx in (('L', 1), ('R', -1)):
        def f(u, v, sx=sx): t = 2 * u - 1; return np.stack([sx * (x0 + L_ * v), 1.432 + lift - .046 * t ** 2 - .030 * v ** 2.2 + lame_prof(v, n, .004), .046 + t * wid / 2 * (1 - .10 * t ** 2) * (1 - .12 * v)], 1)
        p = Part('kohire' + s, f, rigid('Shoulder.' + s), [8, 5, 3, 2], [lame_vs(n), [0, .5, 1], [0, 1], [0, 1]], paint, back=.004, dens=dens); p.core = (sx * .17, 1.2, .05); out.append(p)
    return out


def kote(man, col, lace, dens=1., wear=.5, trim=True):
    """splinted forearm plate and back-of-hand plate"""
    out = []
    def splints(c, l):
        g = np.abs((c.U * 5) % 1 - .5) * 2; k = smooth(.86, .93, g); ml = M.iron(c, a=(.20, .19, .185), rust=.6); q = .0028; ring = np.sin(2 * np.pi * (c.X + c.Y) / q / 1.7) * np.sin(2 * np.pi * (c.X - c.Y) / q / 1.7); ml['h'] = .0009 * ring - .0015; ml['a'] *= (.75 + .35 * ring)[..., None]
        l['h'] += .0022 * np.sqrt(np.clip(1 - g ** 4, 0, 1)); l = over(l, ml, k); y = c.Y
        for yy in (.030, c.hm * .52, c.hm - .026): q_, m = M.cord(c, y - yy, c.X, .010, a=lace); q_['h'] += .0022; l = over(l, q_, m)
        return l
    def tek(c, l): return rivets(c, l, [(c.wm * a, c.hm * b) for a, b in ((.22, .2), (.78, .2), (.5, .82))])
    for s, sx in (('L', 1), ('R', -1)):
        def f(u, v, sx=sx):
            x = .352 + .208 * v; a = (2 * u - 1) * 2.05; r = .0625 - .0165 * v + .003 * np.cos(np.pi * 2 * v); z = np.interp(x, [.15, .334, .618], [.050, .054, .084]); return np.stack([sx * x, 1.433 + np.cos(a) * r, z + np.sin(a) * r], 1)
        p = Part('kote' + s, f, rigid('LowerArm.' + s), [11, 7, 5, None], [5, 3, 2, None], p_lac(col, wear, ('v0', 'v1') if trim else (), extra=splints), back=.004, dens=dens); p.core = (sx * .45, 1.433, .065); out.append(p)
        def g(u, v, sx=sx):
            x = .578 + .130 * v; t = 2 * u - 1; w = (.040 + .006 * np.sin(np.pi * v)) * np.where(v > .75, np.sqrt(np.clip(1 - ((v - .75) / .25) ** 2 * .75, 0, 1)), 1); return np.stack([sx * x, 1.4645 - .004 * v - .020 * t ** 2 + .003 * np.sin(np.pi * v), .088 - .004 * v + t * w], 1)
        p = Part('tekko' + s, g, rigid('Wrist.' + s), [6, 4, None, None], [5, 3, None, None], p_lac(col, wear, ('v1',) if trim else (), extra=tek), back=.003, dens=dens); p.core = (sx * .64, 1.3, .085); out.append(p)
    return out


def suneate(man, col, lace, dens=1., wear=.6, y=(.525, .115), knee=.02, mud=.75, trim=False, n=7, span=1.95):
    out = []
    def spl(c, l):
        g = np.abs((c.U * n) % 1 - .5) * 2; l['h'] += .0022 * np.sqrt(np.clip(1 - g ** 6, 0, 1)); l['a'] *= (1 - .75 * smooth(.90, .97, g))[..., None]; ln = M.leather(c, a=(.10, .07, .055)); l = over(l, ln, smooth(.93, .97, g))
        for yy in (.085, c.hm - .05): q, m = M.cord(c, c.Y - yy - .006 * np.sin(np.pi * c.U), c.X, .013, a=lace); q['h'] += .002; l = over(l, q, m)
        return l
    for s, sx in (('L', 1), ('R', -1)):
        th, yy, R, cx, cz = man.shinR[s]
        def f(u, v, sx=sx, th=th, yy=yy, R=R, cx=cx, cz=cz):
            a = (2 * u - 1) * span; h = y[0] + (y[1] - y[0]) * v + knee * np.cos(a).clip(0) * (1 - v) ** 4; ii = np.interp(a, th - np.pi * 1.0 - 0 * th, np.arange(len(th))) if False else (((a - th[0]) % (2 * np.pi)) / (2 * np.pi) * len(th)); jj = np.interp(-h, -yy, np.arange(len(yy)))
            r = ndi.map_coordinates(np.concatenate([R, R[:1]]), [ii, jj], order=1, mode='nearest') + .010 + .014 * (1 - v) ** 5; hh = np.clip(h, .08, .53); return np.stack([np.interp(hh, [.08, .53], [.121, .123]) * sx + np.sin(a) * r, h, np.interp(hh, [.08, .53], [.026, .045]) + np.cos(a) * r], 1)
        p = Part('suneate' + s, f, rigid('LowerLeg.' + s), [13, 8, 5, 4], [6, 4, 2, 2], p_lac(col, wear, ('v0',) if trim else (), extra=spl, mud=mud), back=.004, dens=dens); p.core = (sx * .121, .3, .035); out.append(p)
    return out


def haidate(man, paint, dens=.9, y=(.75, .565), n=3):
    out = []
    for s, sx in (('L', 1), ('R', -1)):
        def f(u, v, sx=sx): a = (2 * u - 1) * 1.15 + sx * .12; r = .134 + lame_prof(v, n, .005) + .006 * v; return np.stack([sx * .118 + np.sin(a) * r, y[0] + (y[1] - y[0]) * v, .042 + np.cos(a) * r], 1)
        p = Part('haidate' + s, f, rigid('UpperLeg.' + s), [8, 5, 3, None], [lame_vs(n), [0, .33, .66, 1], [0, 1], None], paint, back=.004, dens=dens); p.core = (sx * .118, .65, .04); out.append(p)
    return out


def feet(man, sock=(.80, .77, .70), dens=.9, tris=(520, 260, 90, 14)):
    out = []
    def paint(c):
        l = M.cloth(c, sock, weave='Fabric045', size=.10, fade=.1); z = c.pos[..., 2]; y = c.pos[..., 1]; x = np.abs(c.pos[..., 0])
        for d, w in ((z - .075 - .9 * (y - .06), .016), (z - .035 - .2 * (y - .06), .014), (z - .150 + .5 * np.abs(x - .13), .012)):
            k = smooth(w / 2, w / 2 - .002, np.abs(d)) * (y > .016); r = M.straw(c, pitch=.006); r['h'] = .003 * np.sqrt(np.clip(1 - (2 * d / w) ** 2, 0, 1)); l['a'] *= (1 - .4 * smooth(w * .9, w * .4, np.abs(d)) * (1 - k))[..., None]; l = over(l, r, k)
        return M.grime(c, l, mud=.95, dust=.3, y0=.0, y1=.16)
    for s, sx in (('L', 1), ('R', -1)):
        fw = man.W[:, SK.i['Foot.' + s]]; m = (fw > .02) & (man.V[:, 1] < .135) & (man.V[:, 0] * sx > 0); lift = lambda V: V * [1, 1, 1] + [0, .006, 0]
        out.append(MeshPart('tabi' + s, man.submesh(m, .004, tris, extra=lift), man.skinw(man.leg > .3), paint, dens=dens))
        q = man.V[(fw > .5) & (man.V[:, 1] < .03) & (man.V[:, 0] * sx > 0)]; c0 = (q.max(0) + q.min(0)) / 2; th = np.linspace(0, 2 * np.pi, 48, endpoint=False); d = np.stack([np.sin(th), np.cos(th)], 1); p2 = q[:, [0, 2]] - c0[[0, 2]]
        zz = np.linspace(p2[:, 1].min(), p2[:, 1].max(), 15); hi = np.array([p2[np.abs(p2[:, 1] - z) < .02, 0].max() for z in zz]); lo = np.array([p2[np.abs(p2[:, 1] - z) < .02, 0].min() for z in zz]); hz = zz[-1] + .008
        oz = np.cos(th) * hz; ox = np.where(np.sin(th) >= 0, np.interp(oz, zz, hi) + .006, np.interp(oz, zz, lo) - .006) * np.minimum(1, np.abs(np.sin(th)) ** .45 * 1.02); O = np.stack([c0[0] + ox, 0 * ox, c0[2] + oz], 1); C = np.array([c0[0], 0, c0[2]])
        G = np.stack([C + [0, .0, 0] + 0 * O, C + (O - C) * .96, O + [0, .005, 0], O + [0, .011, 0], C + (O - C) * .95 + [0, .014, 0], C + 0 * O + [0, .013, 0]], 1)
        def sole(c): return M.grime(c, M.straw(c, pitch=.009), mud=.7, y0=0, y1=.05)
        out.append(Part('waraji' + s, Tab(G, True), rigid('Foot.' + s), [15, 9, 5, None], [[0, .2, .6, .8], [0, .2, .8], [.2, .8], None], sole, wrap=True, dens=.55))
    return out


# ------------------------------------------------------------------ head
HC = (0, 0, .046)


def kabuto(man, col=BLK, lame_paint=None, y0=1.668, H=.150, rx=.114, rz=.127, n=5, flare=(.088, .092), drop=.150, wear=.4, ribs=32, trim=True, wing=None, us=(33, 19, 9, 6)):
    out = []; W = rigid('Head'); z0 = HC[2]
    def bowl(u, v):
        a = 2 * np.pi * u - np.pi; t = v * np.pi / 2; r = np.cos(t) ** .82; return np.stack([np.sin(a) * rx * r, y0 + H * np.sin(t) ** 1.05, z0 + np.cos(a) * rz * r - .004 * np.sin(t)], 1)
    def pb(c):
        g = np.abs((c.U * ribs) % 1 - .5) * 2; rr = np.cos(c.V * np.pi / 2) ** .82; e = .5 * smooth(.8, 1, g); l = M.lacquer(c, a=col, wear=wear, edge=e, r=.24); w = g; l['h'] += .0016 * smooth(.80, .95, g) * smooth(.95, .85, c.V)
        rv = [(k + .5) / ribs * c.wm for k in range(ribs)]; dx = (np.abs((c.U * ribs) % 1 - .5)) * c.wm / ribs
        for vv in (.12, .28, .45, .62): dy = np.abs(c.V - vv) * c.hm; d = np.hypot(dx * np.cos(vv * np.pi / 2) ** .82, dy); g_ = M.iron(c, a=(.30, .28, .26)); g_['h'] = .0018 * np.sqrt(np.clip(1 - (d / .0030) ** 2, 0, 1)); l = over(l, g_, smooth(.0030, .0024, d))
        k = smooth(.86, .87, c.V); l = over(l, M.gold(c), k) if trim else l; l = over(l, M.gold(c), smooth(.007, .006, c.Y)) if trim else l
        return M.grime(c, l, dust=.25)
    p = Part('bowl', bowl, W, us, [[0, .05, .22, .42, .62, .82, 1], [0, .25, .5, .8, 1], [0, .45, 1], [0, .5, 1]], pb, wrap=True, dens=1.15); out.append(p)
    a = np.linspace(-np.pi, np.pi, 65)[:-1]; ring = np.stack([np.sin(a) * (rx + .003), 0 * a + y0 + .003, z0 + np.cos(a) * (rz + .003)], 1); th = np.linspace(0, 2 * np.pi, 13); rad = nz(ring - [0, y0 + .003, z0]); G = ring[:, None] + rad[:, None] * (np.cos(th) * .0065)[None, :, None] + np.array([0, 1, 0]) * (np.sin(th) * .0075)[None, :, None]
    p = Part('rim', Tab(G, True), W, [25, 13, None, None], [5, 4, None, None], (lambda c: M.gold(c)) if trim else p_lac(col), wrap=True, dens=.7); p.core = 'v'; out.append(p)
    def vis(u, v): t = (2 * u - 1); a = t * 1.12; r = v * .052 * (1 - .35 * t ** 4); return np.stack([np.sin(a) * (rx + r), y0 + .006 - .012 * v - .012 * t ** 2 * (1 + v), z0 + np.cos(a) * (rz + r * 1.05)], 1)
    p = Part('visor', vis, W, [11, 7, 5, None], [3, 2, 2, None], p_lac(col, .5, ('v1',) if trim else ()), back=.004, dens=1.1); p.core = (0, 1.5, .15); out.append(p)
    g0 = 1.12
    def shi(u, v):
        a = g0 + (2 * np.pi - 2 * g0) * u; e = lame_prof(v, n, .0055); s = v ** .92; back = .5 - .5 * np.cos(a); return np.stack([np.sin(a) * (rx + .004 + flare[0] * s + e), y0 - drop * v * (.86 + .14 * back) - .003, z0 + np.cos(a) * (rz + .004 + flare[1] * s * (.75 + .25 * back) + e)], 1)
    vs = [lame_vs(n), lame_vs(n)[::2] + [1.0], [0, 1], [0, 1]]; p = Part('shikoro', shi, W, [23, 13, 7, 5], vs, lame_paint, back=.005, dens=1.05); p.core = (0, 1.4, .046); out.append(p)
    for s, sx in (('L', 1), ('R', -1)):
        def fk(u, v, sx=sx): t = 2 * v - 1; o = np.array([sx * .165, 1.606, .128]); return o + (u - .5)[:, None] * .070 * nz([sx * .80, -.12, .52]) + t[:, None] * .050 * nz([sx * .16, -.97, -.12]) + (.010 * (1 - (2 * u - 1) ** 2))[:, None] * nz([-sx * .5, 0, .85])
        def pf(c, sx=sx): return p_lac(col, .5, ('u0', 'u1', 'v0', 'v1') if trim else (), extra=lambda c, l: over(l, M.gold(c), M.mon(c, c.wm / 2, c.hm / 2, .021)))(c)
        p = Part('fukigaeshi' + s, fk, W, [4, 3, 2, None], [4, 3, 2, None], pf, back=.004, dens=1.2); p.core = (0, 1.6, -.1); out.append(p)
    return out


def crest(kind, y=1.690, z=.176):
    W = rigid('Head'); out = []; g = lambda c: tint(M.gold(c), .92 + .08 * np.cos(c.U * 4 * np.pi))
    base = Tab(tube(np.array([[0, y, z - .012], [0, y, z + .006], [0, y, z + .010]]), [.017, .017, .010], hint=(0, 1, 0)), True); out.append(Part('maedate', base, W, [11, 7, None, None], [[0, .01, .5, .75, 1], [0, .01, .75, 1], None, None], lambda c: M.gold(c), wrap=True, dens=1.2))
    if kind == 'horns':
        for s, sx in (('L', 1), ('R', -1)):
            C = spline([(sx * .004, y - .010, z + .003), (sx * .040, y + .008, z + .016), (sx * .075, y + .070, z + .028), (sx * .102, y + .155, z + .040), (sx * .116, y + .238, z + .050)], 40); t = np.linspace(0, 1, 40); w = np.interp(t, [0, .2, .85, 1], [.010, .0155, .012, .001]); d = nz(np.gradient(C, axis=0)); n_ = np.cross(d, [0, 0, 1.]); 
            out.append(Part('horn' + s, Tab(tube(C, w, .0022, hint=nz(n_), power=1.6), True), W, [7, 5, 4, 4], [[0, .001, .15, .3, .45, .6, .78, .92, 1], [0, .25, .5, .75, 1], [0, .4, 1], [0, .5, 1]], g, wrap=True, dens=1., fat=[1, 1, 1.5, 2.0], axis=axisfn(C)))
    elif kind == 'crescent':
        a = np.linspace(-2.35, 2.35, 60); R = .092; C = np.stack([R * np.sin(a), y + .082 - R * np.cos(a) , z + .016 + .012 * np.abs(a) / 2.3], 1); w = .017 * np.sqrt(np.clip(1 - (a / 2.36) ** 2, 0, 1)) + .0006; n_ = nz(C - [0, y + .082, z + .016])
        out.append(Part('crescent', Tab(tube(C, w, .0022, hint=n_, power=1.6), True), W, [7, 5, 4, 4], [15, 9, 5, 4], g, wrap=True, dens=1., fat=[1, 1, 1.4, 1.9], axis=axisfn(C)))
    elif kind == 'blade':
        t = np.linspace(0, 1, 30); C = np.stack([0 * t, y - .005 + .185 * t, z + .012 + .012 * t], 1); w = np.interp(t, [0, .15, .75, .9, 1], [.010, .013, .019, .015, .001]); out.append(Part('fin', Tab(tube(C, w, .003, hint=(1, 0, 0), power=1.6), True), W, [7, 5, 4, 4], [9, 6, 4, 3], g, wrap=True, dens=1., fat=[1, 1, 1.4, 1.9], axis=axisfn(C)))
    return out


def menpo(man, col, lace_paint=None, stache=(.75, .72, .66), dens=1.5, n=3):
    """half mask fitted over the face by ray casting, with hanging throat plates"""
    t = man.tree('head', man.headw > .5); ey = man.eye[0][1]; th = np.linspace(-1.75, 1.75, 71); yy = np.linspace(ey - .125, ey + .01, 50); R = np.zeros((71, 50)); cz = .05
    for i, a in enumerate(th):
        d = Vector((np.sin(a), 0, np.cos(a)))
        for j, h in enumerate(yy): r = t.ray_cast(Vector((0, h, cz)) + d * .3, -d, .3); R[i, j] = .3 - r[3] if r[3] else np.nan
    for i in range(71):
        b = np.isnan(R[i]); R[i, b] = np.interp(yy[b], yy[~b], R[i, ~b]) if (~b).any() else .07
    R = np.maximum(R, ndi.gaussian_filter(R, (2.2, 3))) ; R = ndi.gaussian_filter(R, (1.1, 1.2), mode='nearest')
    top = lambda a: ey - .010 - .024 * smooth(.10, .30, np.abs(a)) + .012 * smooth(.9, 1.6, np.abs(a)); bot = lambda a: ey - .112 + .035 * smooth(.7, 1.6, np.abs(a))
    def f(u, v):
        a = (2 * u - 1) * 1.62; y = top(a) + (bot(a) - top(a)) * v; r = ndi.map_coordinates(R, [np.interp(a, th, np.arange(71)), np.interp(y, yy, np.arange(50))], order=1) + .0065 + .004 * smooth(.6, 1, v) * np.cos(a).clip(0); return np.stack([np.sin(a) * r, y, cz + np.cos(a) * r], 1)
    def paint(c):
        X, Y = np.abs(c.pos[..., 0]), c.pos[..., 1] - ey; hh = np.clip(.5 + .5 * N(c, .003, 3, stretch=(1, 3)), 0, 1); d = np.minimum(np.minimum(c.Y, c.hm - c.Y), np.minimum(c.X, c.wm - c.X)); l = M.lacquer(c, a=col, wear=.45, edge=smooth(.005, 0, d), r=.24)
        for k_, (y0, s_) in enumerate(((-.040, .9), (-.050, .7), (-.060, .5))): cv = Y - y0 - .012 * np.cos((X - .045) / .02) ; l['h'] += .0016 * np.exp(-(cv / .0026) ** 2) * smooth(.018, .028, X) * smooth(.068, .05, X)
        l['h'] += .0014 * np.exp(-((Y + .098) / .008) ** 2) * smooth(.03, .015, X); my = -.0745 - .006 * (X / .024) ** 2; m = smooth(.0070, .0055, np.abs(Y - my)) * smooth(.027, .024, X); l['h'] += .0018 * np.exp(-((np.abs(Y - my) - .0095) / .0032) ** 2) * smooth(.034, .026, X)
        l = over(l, L(c, h=-.003, a=(.02, .012, .01), r=.9), m); tt = np.abs((X / .0052) % 1 - .5) * 2; te = m * smooth(.95, .8, tt) * smooth(.0012, .0020, np.abs(Y - my)); q = M.gold(c, a=(.74, .60, .34)); q['h'] = -.0008 + .001 * (1 - tt); l = over(l, q, te)
        if stache is not None: k = smooth(.0075, .002, np.abs(Y + .0615 + .20 * (X - .010).clip(0) * (1 + 6 * X))) * smooth(.040, .028, X) * smooth(.001, .004, X); l = over(l, L(c, h=.0018 * hh, a=np.array(stache) * (.55 + .5 * hh)[..., None], r=.85), np.clip(k * (.45 + 1.1 * hh), 0, 1))
        l = over(l, M.gold(c), smooth(.0032, .0026, np.minimum(c.Y, c.hm - c.Y))); return M.grime(c, l, dust=.18)
    p = Part('menpo', f, rigid('Head'), [21, 13, 7, 5], [11, 6, 3, 2], paint, back=.003, dens=dens); p.core = (0, ey - .06, .03); out = [p]
    def yo(u, v): a = (2 * u - 1) * 1.25; r = .088 + .052 * v + lame_prof(v, n, .005) + .012 * np.cos(a); return np.stack([np.sin(a) * r * 1.02, ey - .103 - .088 * v + .025 * (1 - np.cos(a)) * (1 - .5 * v), .046 + np.cos(a) * r], 1)
    if lace_paint: p = Part('throat', yo, blend('Neck', 'Head', 1.40, 1.44), [11, 7, 5, None], [lame_vs(n), [0, .33, .66, 1], [0, 1], None], lace_paint, back=.004, dens=1.); p.core = (0, 1.45, .0); out.append(p)
    return out


def ribbon_cord(name, pts, r, bind, paint=None, lods=((6, 14), (4, 8), (3, 5), None), flat=1.0, dens=.8, hint=(0, 0, 1)):
    C = spline(pts, 40)
    def rope(c): p = np.abs(((c.Y / .008 + c.U * 1) % 1) - .5) * 2; return tint(L(c, h=.0009 * np.sqrt(np.clip(p, 0, 1)), a=(.84, .82, .78), r=.85, t=1.), .55 + .45 * smooth(.02, .5, p))
    return Part(name, Tab(tube(C, r, r * flat, hint=hint), True), bind, *lodgrid(lods), paint or rope, wrap=True, dens=dens, fat=[1, 1, 1.3, 1.6], axis=axisfn(C))


def collar(man, paint, dens=.9):
    out = []; W = man.skinw((man.arm < .5) & (man.headw < .9))
    for s, sx in (('R', -1), ('L', 1)):
        C = spline([(-sx * .050, 1.315, .165 if sx > 0 else .160), (sx * .010, 1.385, .153), (sx * .055, 1.445, .118), (sx * .076, 1.488, .055), (sx * .056, 1.514, -.004), (0, 1.522, -.026)], 40); n_ = nz(C - np.array([0, 1.40, .035]) * [0, 1, 1]); w = np.full(40, .022)
        out.append(Part('eri' + s, Tab(tube(C, .0055, w, hint=n_, power=3), True), W, [7, 5, 4, None], [13, 8, 5, None], paint, wrap=True, dens=dens))
    return out


def jingasa(man, col=BLK, R=.292, y0=1.660, H=.125, zc=.050, us=(41, 25, 13, 8), crest_col=M.gold, wear=.5, pointy=1.25, tilt=.0):
    """wide lacquered war hat with a gilt rim, spine ribs, a crest in front, and its head pad and cords"""
    W = rigid('Head'); out = []
    def f(u, v):
        a = 2 * np.pi * u + np.pi; r = 1 - v; h = H * (1 - r ** pointy) * (1 - .10 * np.exp(-(r / .18) ** 2)); return np.stack([np.sin(a) * R * r, y0 + h + tilt * np.cos(a) * r, zc + np.cos(a) * R * r], 1)
    def paint(c):
        th = (c.U - .5) * 0 + c.U; r = 1 - c.V; g = np.abs((c.U * 12) % 1 - .5) * 2; d = (1 - g) * .5 / 12 * 2 * np.pi * r * R; rib = smooth(.0045, .0015, d) * (r > .08)
        l = M.lacquer(c, a=col, wear=wear, edge=.7 * smooth(.012, 0, c.Y) + .5 * rib, r=.27); l['h'] += .0014 * rib
        x, z = -np.sin(2 * np.pi * c.U) * r * R, -np.cos(2 * np.pi * c.U) * r * R; q = type('C', (), {})(); q.X, q.Y, q.px = x, .165 - z, c.px; k = M.mon(q, 0, 0, .046) * (z > 0); l = over(l, crest_col(c), k * .95)
        gd = M.gold(c); gd['h'] += .0012; l = over(l, gd, smooth(.0085, .0078, c.Y)); l = over(l, gd, smooth(.050, .049, r)); return M.grime(c, l, dust=.32)
    p = Part('jingasa', f, W, us, [[0, .03, .2, .45, .7, .9, 1], [0, .3, .65, 1], [0, .5, 1], [0, 1]], paint, wrap=True, back=.004, dens=1.0, size=(2 * np.pi * R * .62, np.hypot(R, H))); p.core = (0, 1.3, zc); out.append(p)
    return out


def headcloth(man, paint, y=1.655, off=.007, tris=(420, 200, None, None)):
    """cloth cap and forehead band under the hat"""
    ey = man.eye[0][1]; m = (man.headw > .5) & (man.V[:, 1] > ey + .036 - .55 * (man.V[:, 2] * -1 + .02).clip(0, .11)); return [MeshPart('zukin', man.submesh(m, off, tris), rigid('Head'), paint, dens=1.)]


def spear(o, a, bind, s0=-2.68, s1=1.40, r=.0155, head=.36, dens=.55, kind='su', lac=(.20, .075, .05)):
    """long lacquered yari: steel butt, team cord collar, socket and triangular blade on the line o + s*a"""
    from human import frame
    F = frame(o, a, (0, 1, 0)); W = rigid(bind); q = lambda s, h=0, w=0: F(np.stack(np.broadcast_arrays(np.asarray(s, float), h, w), 1)); out = []; up = (F(np.array([[0, 1., 0]])) - F(np.zeros((1, 3))))[0]
    s = np.linspace(s0, s1, 40); C = q(s)
    def shaft(c):
        l = M.lacquer(c, a=lac, wear=.45, edge=.25 * smooth(.35, 0, np.abs(c.Y - (0 - s0))), r=.3); L_ = c.hm
        w = smooth(.30, .22, np.abs(c.Y + s0 + .05)); l['r'] += .15 * w; l['a'] *= (1 - .18 * w)[..., None]
        for y in np.r_[L_ - .06 - .075 * np.arange(6), L_ * .33, L_ * .52]: b = smooth(.0125, .0115, np.abs(c.Y - y)); p = np.abs((c.Y / .0035) % 1 - .5) * 2; l = over(l, L(c, h=.0009 * np.sqrt(p), a=np.array([.055, .05, .05]) * (.6 + .5 * p)[..., None], r=.6), b)
        k = smooth(.085, .084, c.Y); l = over(l, M.iron(c, a=(.24, .23, .22), rust=.7), k); return M.grime(c, l, dust=.15)
    out.append(Part('yarishaft', Tab(tube(C, np.interp(s, [s0, s1], [r * 1.05, r * .95]), nu=32), True), W, [9, 6, 4, 4], [[0, .0001, .33, .66, .9999, 1], [0, .0001, .5, .9999, 1], [0, .5, 1], [0, 1]], shaft, wrap=True, dens=dens, fat=[1, 1.05, 1.5, 2.2], axis=axisfn(C)))
    t = np.linspace(s1 - .035, s1 + .035, 9); C2 = q(t); rr = r * (1.25 + .75 * np.sin(np.pi * np.linspace(0, 1, 9)))
    def knot(c): p = np.abs(((c.Y / .007 + c.U) % 1) - .5) * 2; return tint(L(c, h=.002 * np.sqrt(p), a=(.84, .82, .78), r=.85, t=1.), .5 + .5 * p)
    out.append(Part('yaricollar', Tab(tube(C2, rr, nu=32), True), W, [11, 7, 5, 4], [[0, .1, .3, .5, .7, .9, 1], [0, .15, .5, .85, 1], [0, .5, 1], [0, .5, 1]], knot, wrap=True, dens=1.2, fat=[1, 1, 1.2, 1.6], axis=axisfn(C2)))
    t = np.linspace(s1 + .02, s1 + .11, 8); C3 = q(t); out.append(Part('yarisocket', Tab(tube(C3, np.interp(np.linspace(0, 1, 8), [0, .1, .85, 1], [r * 1.25, r * 1.1, r * .8, r * .9]), nu=32), True), W, [9, 6, None, None], [[0, .1, .5, .9, 1], [0, .1, .9, 1], None, None], lambda c: M.iron(c, a=(.46, .45, .43), rust=.5), wrap=True, dens=1.))
    from human import p_blade
    b0 = s1 + .10; b1 = s1 + .08 + head; t = np.linspace(0, 1, 40); s = b0 + (b1 - b0) * t; w = np.interp(t, [0, .10, .16, .80, 1], [.007, .0085, .0145, .0125, .0006]); th = np.interp(t, [0, .8, 1], [.0075, .0055, .0004]); G = []
    for hh, tt in ((1, 0), (0, 1), (-1, 0), (0, -1)): G.append(q(s, w * hh, th * tt))
    G = np.stack(G + G[:1], 1)
    def steel(c):
        e = np.abs((c.V * 2) % 1 - .5) * 2; ed = smooth(.45, .9, e); l = L(c, a=np.array([.44, .46, .48]) * (1 - .0 * ed)[..., None] + np.array([.24, .24, .24]) * ed[..., None], r=.24 + .1 * ed + .05 * N(c, .02), m=1.); return over(l, L(c, a=(.24, .19, .16), r=.65, m=.5), .5 * smooth(1.1, 2.4, N(c, .025)))
    p = Part('yariblade', Tab(G), W, [[0, .1, .16, .5, .8, .92, 1], [0, .16, .8, 1], [0, .16, 1], [0, .2, 1]], [5, 5, 5, [0, .5, 1]], steel, dens=1.3, fat=[1, 1.05, 1.5, 2.2], axis=axisfn(q(s), False, 'u')); p.core = 'v'; out.append(p)
    if kind == 'jumonji':
        for k in (-1, 1):
            t = np.linspace(0, 1, 16); C4 = q(b0 + .055 + .045 * t ** 2, k * .105 * t); out.append(Part('yariarm%d' % k, Tab(tube(C4, np.interp(t, [0, .3, 1], [.012, .011, .0008]), .0045, hint=F(np.array([[1., 0, 0]]))[0] - F(np.zeros((1, 3)))[0], nu=32, power=1.4), True), W, [7, 5, 4, 4], [[0, .001, .5, 1], [0, .001, 1], [0, .5, 1], [0, 1]], steel, wrap=True, dens=1.1, fat=[1, 1.05, 1.5, 2.2], axis=axisfn(C4)))
    return out
