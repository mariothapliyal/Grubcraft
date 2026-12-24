"""Archer's kit on top of the shared soldiers: the long lopsided bow, its string and arrow, the hip quiver, the hunting hat and deerskin leg aprons."""
import numpy as np
import mats as M
from mats import L, over, tint, N
from core import Part, Tab, smooth
from body import nz
from human import tube, axisfn, spline, lodgrid
from armour import p_lac, ribbon_cord, rigid


def _line(name, P, r, bind, paint, us, vs, fat, dens=.6, flat=1., hint=(0, 1, 0), nu=16):
    r = np.broadcast_to(r, len(P)); return Part(name, Tab(tube(P, r, r * flat, hint=hint, nu=nu), True), bind, us, vs, paint, wrap=True, dens=dens, fat=fat, axis=axisfn(P))


def bamboo(c): j = smooth(.004, .001, np.abs((c.Y / .21) % 1 - .5) * .21); return tint(M.wood(c, a=(.55, .40, .20), r=.5), 1 - .45 * j)


def vane(c): b = smooth(.35, .55, np.abs((c.Y / .042) % 1 - .5) * 2 + .15 * N(c, .01, 2)); s = np.abs((c.Y / .0022 + c.U * 3) % 1 - .5) * 2; return tint(L(c, h=.0003 * s, a=np.array([.80, .77, .69]) * (1 - b)[..., None] + np.array([.17, .11, .07]) * b[..., None], r=.8), .8 + .2 * s)


def arrow(name, p, d, bind, length=.86, head=True, low=True, dens=.5):
    d = nz(np.asarray(d, float)); t = lambda s: np.asarray(p) + np.outer(s, d); out = []
    out.append(_line(name + 'shaft', t(np.linspace(0, length, 12)), .0042, bind, bamboo, [6, 4, 4, 4 if low else None], [[0, .001, .999, 1]] * 2 + [[0, 1]] * 2, [1.1, 1.4, 2.2, 3.], dens=dens * .6))
    s = np.linspace(.022, .145, 14); w = np.interp(s, [.022, .030, .12, .145], [.004, .016, .013, .002]); h0 = np.cross(d, [.3, .5, .8])
    for k in range(2): h = h0 if k == 0 else np.cross(d, h0); out.append(Part(f'{name}vane{k}', Tab(tube(t(s), w, .0009, hint=h, nu=16), True), bind, [5, 5, 5, None] if k == 0 or low else [5, 5, None, None], [[0, .12, .8, 1], [0, .12, 1], [0, 1], None], vane, wrap=True, dens=dens * 1.4))
    if head: s = np.linspace(length - .01, length + .062, 12); out.append(Part(name + 'head', Tab(tube(t(s), np.interp(s, [length - .01, length + .012, length + .028, length + .062], [.005, .0045, .0095, .0004]), .0032, hint=h0, nu=16), True), bind, [7, 5, 5, None], [[0, .3, .55, 1], [0, .55, 1], [0, 1], None], lambda c: M.iron(c, a=(.42, .41, .40), rust=.35), wrap=True, dens=dens * 1.4))
    return out


def yumi(S, d, u, hold, string, lac=(.050, .040, .038)):
    """S string middle, d toward the target, u toward the long limb; hold / string = bindings"""
    S, d, u = np.asarray(S, float), nz(np.asarray(d, float)), nz(np.asarray(u, float)); d = nz(d - u * (d @ u)); g0 = S + d * .105 - u * .03; t = np.linspace(0, 1, 72)
    limb = lambda t: .16 * np.sin(np.pi * t) - .04 * np.sin(np.pi * t) ** 6 + .035 * ((np.maximum(0, t - .92) / .08) ** 2 + (np.maximum(0, .08 - t) / .08) ** 2)
    at = lambda t, o=0.: g0 + np.outer(limb(t) - limb(1 / 3) + o, d) + np.outer(-2 / 3 + 2 * t, u); out = []
    w = np.interp(t, [0, .04, .3, .40, .96, 1], [.0065, .0095, .0140, .0140, .0095, .0060]); th = w * .72; side = np.cross(u, d)
    def pb(c):
        l = M.lacquer(c, a=lac, wear=.35, edge=.2 * (np.abs(c.V - .5) > .49), r=.26); y = c.Y
        for q in np.r_[.10, .16, .235, .43, .50, .60, .70, .80, .90, .945] * c.hm:          # rattan bindings, thicker near the grip
            b = smooth(.013, .012, np.abs(y - q)); p = np.abs((y / .0034) % 1 - .5) * 2; l = over(l, tint(L(c, h=.0010 * np.sqrt(p), a=(.62, .47, .27), r=.55), .55 + .45 * p), b)
        gs = smooth(.075, .074, np.abs(y - .335 * c.hm)); p = np.abs(((y / .013 + c.U * 2) % 1) - .5) * 2; l = over(l, tint(L(c, h=.0012 * np.sqrt(p), a=(.80, .78, .74), r=.85, t=1.), .5 + .5 * p), gs); l = over(l, M.gold(c), smooth(.007, .006, np.abs(np.abs(y - .335 * c.hm) - .080))); return M.grime(c, l, dust=.15)
    out.append(Part('bow', Tab(tube(at(t), w, th, hint=side, nu=32, power=3), True), hold, [9, 7, 5, 4], [[0, .001, .02, .06, .11, .18, .26, .34, .42, .5, .58, .66, .74, .82, .89, .94, .98, .999, 1], [0, .001, .06, .15, .27, .40, .54, .68, .81, .92, .98, 1], [0, .08, .25, .45, .65, .85, 1], [0, .15, .5, .85, 1]], pb, wrap=True, dens=1.0, fat=[1, 1.1, 1.6, 2.6], axis=axisfn(at(t))))
    a, b = at(np.array([.03]), -.010)[0], at(np.array([.97]), -.010)[0]; P = np.concatenate([np.linspace(a, S, 12)[:-1], np.linspace(S, b, 24)]); L0 = np.linalg.norm(P - S, axis=1)
    def ws(p):
        k = (np.linalg.norm(p - S, axis=1) < .045)[:, None]; return np.where(k, string(p), hold(p))
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; m = s[11] / s[-1]
    def ps(c): k = smooth(.05, .048, np.abs(c.Y - m * c.hm)); return over(L(c, a=(.80, .75, .62), r=.6), L(c, a=(.5, .10, .07), r=.8), k)
    # samples along the tube are even in index, so put one ring exactly on the nocking point
    P2 = np.concatenate([np.linspace(a, S, 21)[:-1], np.linspace(S, b, 21)]); out.append(Part('string', Tab(tube(P2, .0019, nu=12, cap=False), True), ws, [5, 4, 4, None], [[0, .5, 1]] * 3 + [None], ps, wrap=True, dens=.35, fat=[1, 1.4, 2.4, 1], axis=axisfn(P2, cap=False)))
    return out + arrow('nock', S, d, string, dens=.9)


def ebira(bind, c=(-.165, 1.0, -.110), lean=(-.10, .62, -.10), n=9, lac=(.055, .045, .042), fur=False):
    """open hip quiver: lacquered box, frame, arrows fanned above it, cord round the bundle in team colour"""
    c = np.asarray(c, float); lean = np.asarray(lean, float); ax = nz(lean); out = []; r = np.random.default_rng(4)
    y = np.linspace(-.105, .070, 20); B = c + np.outer(y, ax)
    def pbx(cc): l = p_lac(lac, .5, ('v0', 'v1'), tw=.008)(cc); q = type('C', (), {})(); q.X, q.Y, q.px = (cc.U - .5) * cc.wm, cc.Y - cc.hm * .5, cc.px; return over(l, M.gold(cc), M.mon(q, 0, 0, .028) * .9)
    out.append(Part('ebira', Tab(tube(B, .078, .040, hint=(1, 0, .55), nu=40, power=6), True), bind, [13, 9, 5, 5], [[0, .001, .25, .75, .999, 1], [0, .001, .999, 1], [0, 1], [0, 1]], pbx, wrap=True, dens=.9, axis=axisfn(B), fat=[1, 1, 1, 1.1]))
    side = nz(np.array([1, 0, .55]) - ax * (np.array([1, 0, .55]) @ ax)); bk = np.cross(side, ax)
    for i in range(n):
        q = (i - (n - 1) / 2) / ((n - 1) / 2); p0 = c + side * .058 * q + bk * .014 * (-1) ** i - ax * .03; tip = p0 + lean * (.97 + .05 * r.uniform()) + side * .085 * q + bk * r.uniform(-.015, .015)
        out += arrow(f'q{i}', tip, p0 - tip, bind, length=np.linalg.norm(p0 - tip), head=False, low=i % 2 == 0, dens=.45)
    C = c + lean * .42; th = np.linspace(0, 2 * np.pi, 33); R = C + np.cos(th)[:, None] * side * .070 + np.sin(th)[:, None] * bk * .022; out.append(ribbon_cord('ebiracord', R, .0055, bind, lods=((6, 15), (4, 9), None, None)))
    return out


def ayaigasa(man, col=(.055, .045, .043), R=.325, y0=1.655, zc=.046):
    """rider-archer's wide hat, turned down at the brim, with the raised topknot boss"""
    pr = np.array([(1, -.060), (.985, -.050), (.90, -.018), (.72, .030), (.52, .066), (.36, .086), (.265, .096), (.245, .116), (.235, .150), (.200, .176), (.12, .190), (0, .194)]); s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(pr * [R, 1], axis=0), axis=1))]; s /= s[-1]
    def f(u, v): a = 2 * np.pi * u + np.pi; r, h = np.interp(v, s, pr[:, 0]) * R, np.interp(v, s, pr[:, 1]); return np.stack([np.sin(a) * r, y0 + h + .05 * r * np.cos(a) + .018 * np.cos(2 * a) * (r / R) ** 3, zc + np.cos(a) * r], 1)
    tot = np.linalg.norm(np.diff(pr * [R, 1], axis=0), axis=1).sum()
    def paint(c):
        r = np.interp(c.V, s, pr[:, 0]) * R; th = 2 * np.pi * c.U; k = np.maximum(8, 1); wv = np.sin(th * 60 + r * 260) * np.sin(th * 60 - r * 260); l = M.lacquer(c, a=col, wear=.45, edge=.5 * smooth(.012, 0, c.Y), r=.30); l['h'] += .0008 * wv; l['a'] *= (.88 + .12 * wv)[..., None]
        g = M.gold(c); g['h'] += .0010; l = over(l, g, smooth(.008, .0072, c.Y)); vb = np.abs(c.V - s[6]) * tot; l = over(l, L(c, h=.002 * np.abs(np.sin(th * 70)), a=np.array([.82, .80, .76]) * (.6 + .4 * np.abs(np.sin(th * 70)))[..., None], r=.8, t=1.), smooth(.011, .010, vb)); return M.grime(c, l, dust=.32)
    p = Part('ayaigasa', f, rigid('Head'), [41, 25, 13, 8], [list(s), list(s[[0, 2, 4, 6, 7, 9, 11]]), list(s[[0, 4, 6, 9, 11]]), list(s[[0, 5, 9, 11]])], paint, wrap=True, back=.004, dens=1.0, size=(2 * np.pi * R * .62, tot)); p.core = (0, 1.3, zc); return [p]


def mukabaki(man, col=(.60, .40, .22)):
    """deerskin aprons hanging from the belt over the front and outside of each leg"""
    out = []
    def fur(c):
        s = np.abs((c.U * c.wm / .0028 + 2 * N(c, .02, 3) + .3 * N(c, .004, 2)) % 1 - .5) * 2; l = tint(L(c, h=.0009 * s, a=col, r=.92), (.72 + .28 * s) * (1 + .10 * N(c, .06, 3)))
        sp = smooth(1.45, 1.75, N(c, .016, 2)); l['a'] = l['a'] * (1 - .8 * sp[..., None]) + np.array([.80, .72, .58]) * .8 * sp[..., None]; d = np.minimum(np.minimum(c.X, c.wm - c.X), np.minimum(c.Y, c.hm - c.Y)); l = over(l, M.leather(c, a=(.13, .075, .045)), smooth(.011, .010, d)); return M.grime(c, l, mud=.45, dust=.3, y0=.35, y1=.8)
    for s, sx in (('L', 1), ('R', -1)):
        def f(u, v, sx=sx):
            a = sx * .55 + (2 * u - 1) * (1.12 + .20 * np.sin(np.pi * np.clip(v, 0, 1)) - .25 * v ** 4); y = .985 - .585 * v; cx = np.interp(y, [.4, .53, .95], [.123, .123, .100]) * sx; cz = np.interp(y, [.4, .53, .95], [.045, .052, .038]); r = np.interp(y, [.40, .60, .80, .985], [.118, .134, .148, .140]) + .006 * np.sin(5 * a + 3 * v) * v; x = cx + np.sin(a) * r
            return np.stack([x, y, cz + np.cos(a) * r], 1)
        p = Part('mukabaki' + s, f, man.legw(sx), [13, 8, 5, 4], [[0, .08, .2, .35, .5, .65, .75, .85, .95, 1], [0, .2, .45, .65, .8, 1], [0, .45, .75, 1], [0, .55, 1]], fur, back=.007, dens=.85); p.core = (sx * .118, .7, .04); out.append(p)
    return out
