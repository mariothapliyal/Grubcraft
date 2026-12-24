"""What the hired ronin share: worn cloth body, sash, sedge hat, topknot, ragged cloak, straw cape, tired iron and leather."""
import numpy as np
import mats as M
from mats import L, over, tint, N
from core import MeshPart, Part, smooth
from human import eyes, p_skin, p_plain, rigid, SK, spline, tube, Tab, axisfn
from armour import *
from yari import wraps


def patched(c, l, a):
    """sewn-on repairs of another cloth"""
    for k in range(3):
        g = np.random.default_rng(int(c.wm * 1e4) + k); x, y = g.uniform(.2, .8) * c.wm, g.uniform(.25, .85) * c.hm; w, h = g.uniform(.03, .055), g.uniform(.03, .05); d = np.maximum(np.abs(c.X - x) / w, np.abs(c.Y - y) / h); q = M.cloth(c, a, weave='Fabric045', size=.08); q['h'] = l['h'] + .0012; l = over(l, q, smooth(1.02, 1., d)); l['a'] *= (1 - .45 * smooth(.05, .02, np.abs(d - .93)) * (np.sin((c.X + c.Y) * 900) > 0))[..., None]
    return l


def body(m, v):
    out = []; hd = (m.headw > .5) & (m.V[:, 1] < 1.80); out.append(MeshPart('head', m.submesh(hd, 0., (2100, 850, 240, 40)), m.skinw(m.headw > .3), p_skin(m, eye=True, brow=.95, beard=.8, stubble=.95, tan=(.80, .70, .60)), dens=1.6)); out += eyes(m)
    for s, sx in (('L', 1), ('R', -1)): out.append(MeshPart('hand' + s, m.submesh((m.arm > .5) & (m.V[:, 0] * sx > .535), 0., (1150, 460, 90, 16)), m.skinw((m.arm > .5) & (m.V[:, 0] * sx > .5), k=4), p_skin(m, tan=(.80, .70, .60)), dens=1.0))
    cl = p_plain(lambda c: patched(c, M.cloth(c, v['cloth'], weave='Fabric045', fade=.6), tuple(1.5 * x for x in v['cloth'])), dust=.4); tr = p_plain(lambda c: patched(c, M.cloth(c, v['trous'], size=.10, fade=.6), tuple(.6 * x for x in v['trous'])), mud=.8, y0=.36, y1=.90, dust=.4)
    sh = (m.leg < .5) & (m.headw < .75) & (np.abs(m.V[:, 0]) < .195) & (m.V[:, 1] > 1.21); out.append(MeshPart('shirt', m.submesh(sh, (.011, .009, -.012, -.022), (700, 330, 90, 20)), m.skinw(m.headw < .9), cl, dens=.6))
    hp = (m.V[:, 1] > .74) & (m.V[:, 1] < 1.02) & (m.arm < .2); out.append(MeshPart('hips', m.submesh(hp, .006, (420, 220, 60, None)), m.skinw(m.arm < .2), tr, dens=.4)); wr = p_plain(lambda c: wraps(c, v['wrap']), mud=1., y0=.02, y1=.40)
    for s in 'LR': out.append(m.sleeve(s, cl, r0=.092, r1=.050, grow=.11)); out.append(m.trousers(s, tr, r0=.112, rk=.100)); out.append(m.shin(s, wr, lods=((15, 9), (10, 5), (6, 3), (4, 3)), roll=.0035, off=.014, dens=.9))
    return out + collar(m, p_plain(lambda c: M.cloth(c, (.40, .36, .28), weave='Fabric045', size=.1), dust=.4))


def sash(m):
    return m.shell('obi', (1.045, .965), (1.9 - 2 * np.pi, 1.9), lambda u, w: .032 + .006 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: tint(M.cloth(c, (.74, .71, .65), weave='Fabric045', size=.09, team=1., fade=.5), .82 + .18 * np.sin(2 * np.pi * (c.Y / c.hm * 3 + .16 * N(c, .25, 2)))), dust=.4), [29, 17, 9, 6], [4, 3, 2, 2], back=0, wrap=True, dens=.7, blur=(5, 4))


def p_rusty(a):
    def paint(c):
        n = 5; rowh = c.hm / n; f = c.V * n % 1; l = M.iron(c, a=tuple(1.5 * x for x in a), rust=1.0); l = over(l, M.lacquer(c, a=tuple(.45 * x for x in a), wear=1., edge=smooth(.010, 0, np.minimum(f, 1 - f) * rowh)), smooth(.9, .2, N(c, .06, 5))); l['a'] *= (1 - .6 * smooth(.004, 0, np.minimum(f, 1 - f) * rowh))[..., None]
        x = np.abs((c.X / .052) % 1 - .5) * .052; d = np.hypot(x, (f - .82) * rowh); g = M.iron(c, a=(.30, .26, .22), rust=.8); g['h'] = l['h'] + .0018 * np.sqrt(np.clip(1 - (d / .0045) ** 2, 0, 1)); return M.grime(c, over(l, g, smooth(.0045, .0036, d)), dust=.45)
    return paint


def leather(a, bands=0):
    def paint(c):
        l = M.leather(c, a); d = np.minimum(np.minimum(c.X, c.wm - c.X), np.minimum(c.Y, c.hm - c.Y)); l = over(l, M.leather(c, tuple(1.9 * x for x in a), r=.8), .7 * smooth(.3, 1.6, N(c, .03, 5) + 1.2 * smooth(.012, 0, d)))
        if bands: f = c.V * bands % 1; e = np.minimum(f, 1 - f) * c.hm / bands; l['a'] *= (1 - .65 * smooth(.004, 0, e))[..., None]; st = smooth(.0016, .0008, np.abs(e - .009)) * (np.sin(c.X * 700) > -.2); l['a'] = l['a'] * (1 - st[..., None]) + np.array([.42, .36, .27]) * st[..., None]
        return M.grime(c, l, dust=.4)
    return paint


def sugegasa(m, R=.30, H=.135, y0=1.655, zc=.050, a=(.50, .39, .21)):
    """travellers' sedge hat: shallow cone of radial straw, frayed rim, tied under the chin"""
    def f(u, v): t = 2 * np.pi * u + np.pi; r = 1 - v; ed = 1 + .012 * np.sin(t * 9) * smooth(.6, 1, r); return np.stack([np.sin(t) * R * r * ed, y0 + H * (1 - r ** 1.12) + .006 * np.sin(t * 3 + 1) * r, zc + np.cos(t) * R * r * ed], 1)
    def paint(c):
        r = 1 - c.V; k = 2 * np.pi * c.U * 150 + 1.2 * N(c, .05, 3); s = np.abs(np.sin(k)); ring = smooth(.004, .002, np.abs(((r * R) / .036) % 1 - .5) * .036); n = N(c, .06, 4); q = N(c, .012, 3)
        l = tint(L(c, h=.0012 * s + .0016 * ring, a=a, r=.88), (.62 + .38 * s) * (1 - .35 * ring) + .12 * q + .10 * n); l['a'] *= (1 - .45 * smooth(.5, 1.7, N(c, .10) + .8 * smooth(.88, 1., r)))[..., None]; l['a'] *= np.array([1., 1 - .05, 1 - .12]); b = M.cloth(c, (.74, .71, .65), weave='Fabric045', size=.08, team=1., fade=.4); b['h'] += .003; l = over(l, b, smooth(.030, .029, np.abs(r - .40)))   # hatband in the hirer's colour
        return M.grime(c, l, dust=.35)
    p = Part('sugegasa', f, rigid('Head'), [41, 25, 13, 8], [[0, .03, .2, .45, .7, .9, 1], [0, .3, .65, 1], [0, .5, 1], [0, 1]], paint, wrap=True, back=.004, dens=1., size=(2 * np.pi * R * .62, np.hypot(R, H))); p.core = (0, 1.3, zc)
    ey = m.eye[0][1]; cord = ribbon_cord('chincord', [(-.098, 1.668, .058), (-.086, 1.600, .070), (-.058, ey - .108, .105), (0, ey - .126, .140), (.058, ey - .108, .105), (.086, 1.600, .070), (.098, 1.668, .058)], .0050, rigid('Head')); return [p, cord]


def topknot(m):
    """uncut hair: cap and a loose tail down the nape"""
    hair = lambda c: tint(L(c, h=.0010 * N(c, .004, 3, stretch=(9, .3)), a=(.030, .026, .024), r=.55), 1 + .35 * N(c, .004, 3, stretch=(9, .3)))
    ey = m.eye[0][1]; q = (m.headw > .5) & (m.V[:, 1] > ey + .046 - .95 * (m.V[:, 2] * -1 + .05).clip(0, .11)); out = [MeshPart('hair', m.submesh(q, .009, (460, 220, 60, None)), rigid('Head'), hair, dens=.9)]
    C = spline([(0, 1.66, -.045), (0, 1.625, -.100), (.008, 1.56, -.112), (-.006, 1.475, -.112), (.010, 1.40, -.128)], 26); w = np.interp(np.linspace(0, 1, 26), [0, .12, .5, 1], [.012, .017, .020, .003]); out.append(Part('tail', Tab(tube(C, w, w * .7, nu=18), True), blend('Chest', 'Head', 1.42, 1.58), [8, 6, 4, None], [[0, .001, .2, .4, .6, .8, .999, 1], [0, .001, .3, .65, .999, 1], [0, .5, 1], None], hair, wrap=True, dens=.7, axis=axisfn(C))); return out


def drop(y1):
    """cape weights: shoulders, then belly, then hips"""
    def w(p): W = np.zeros((len(p), len(SK.names))); t = smooth(1.12, 1.36, p[:, 1]); h = smooth(1.06, .88, p[:, 1]); W[:, SK.i['Chest']] = t; W[:, SK.i['Hips']] = h; W[:, SK.i['Abdomen']] = np.clip(1 - t - h, 0, 1); return W / W.sum(1, keepdims=True)
    return w


def cape(name, y1, paint, width=1.30, flare=.075, rag=.05, folds=.016, dens=.75, y0=1.492, us=(33, 19, 10, 6), vs=(17, 10, 6, 4), out_=0.):
    def f(u, v):
        a = (2 * u - 1) * width; t = v ** .85; s = smooth(0, .22, v); x = np.sin(a) / np.sin(min(width, 1.57)); rx = .086 + (.150 + out_) * s + flare * .7 * t; back = .060 + (.118 + out_) * s + flare * 1.2 * t; fo = folds * (np.sin(a * 6.5 + .8 * np.sin(v * 3)) + .5 * np.sin(a * 11 + 1.3)) * (.25 + .75 * t) * smooth(0, .15, v)
        y = y0 - .030 * np.abs(x) ** 2 * (1 - s) - .075 * s * np.abs(x) ** 2.2 - (y0 - y1) * t + rag * t ** 6 * (np.sin(a * 17) * .5 + .5 * np.sin(a * 29 + 2) + .4 * np.sin(a * 7))
        return np.stack([x * (rx + fo), y, .010 - np.cos(a) ** .8 * (back + fo)], 1)
    p = Part(name, f, drop(y1), list(us), list(vs), paint, back=.007, dens=dens); p.core = (0, 1.1, .25); return p


def cloak(m, a, y1=.70):
    def paint(c):
        l = patched(c, M.cloth(c, a, weave='Fabric062', size=.10, fade=.75), (.16, .13, .10)); e = c.hm - c.Y; l['a'] *= (1 - .35 * smooth(.02, 0, e))[..., None]; k = smooth(1.1, 1.5, N(c, .02, 4) + 1.5 * smooth(.10, 0, e)); l['a'] *= (1 - .45 * k)[..., None]; roll = smooth(.05, .03, c.Y); q = M.cloth(c, tuple(.6 * x for x in a), weave='Fabric062', size=.10); q['h'] = l['h'] + .004 * np.sqrt(np.clip(1 - ((c.Y - .025) / .025) ** 2, 0, 1)); l = over(l, q, roll); t = M.cloth(c, (.74, .71, .65), weave='Fabric062', size=.10, team=1., fade=.6); t['h'] = l['h'] + .001; l = over(l, t, smooth(.022, .021, np.abs(e - .115)) * smooth(-1.6, -1.3, N(c, .02, 4))); return M.grime(c, l, dust=.45, mud=.6, y0=.55, y1=1.05)
    W = rigid('Chest'); C = [(-.108, 1.475, .012), (-.100, 1.455, .100), (-.045, 1.400, .172), (0, 1.385, .182), (.045, 1.400, .172), (.100, 1.455, .100), (.108, 1.475, .012)]; return [cape('cloak', y1, paint), ribbon_cord('cloakcord', C, .0075, W, lods=((6, 14), (4, 8), (3, 5), None))]


def mino(m):
    """straw rain cape in two shaggy layers, short enough to clear the quiver"""
    def paint(c):
        s = np.abs(np.sin(2 * np.pi * c.X / .011 + 1.4 * N(c, .03, 3))); q = N(c, .006, 3, stretch=(9, .3)); row = (c.Y / .11 + .10 * N(c, .02, 3)) % 1; l = tint(L(c, h=.0022 * s + .003 * row + .001 * q, a=(.50, .385, .20), r=.92), (.55 + .35 * s) * (1 - .55 * smooth(.16, 0, row)) + .16 * q + .12 * N(c, .10)); return M.grime(c, l, dust=.3, mud=.2)
    W = rigid('Chest'); C = [(-.108, 1.475, .012), (-.100, 1.455, .100), (-.045, 1.400, .172), (0, 1.385, .182), (.045, 1.400, .172), (.100, 1.455, .100), (.108, 1.475, .012)]
    return [cape('mino0', 1.02, paint, rag=.035, folds=.007, flare=.050), cape('mino1', 1.24, paint, rag=.030, folds=.009, flare=.060, out_=.018, y0=1.500, vs=(9, 6, 4, 3)), ribbon_cord('minocord', C, .0075, W, lods=((6, 14), (4, 8), (3, 5), None))]
