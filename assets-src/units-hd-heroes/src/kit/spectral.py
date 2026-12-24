"""Spectral Samurai: an ancestor called back. Old armour gone grave-grey, lacing and torn hem burning with spirit light, an empty face behind the mask."""
import numpy as np
from scipy import ndimage as ndi
import mats as M
from mats import L, over, tint, N
from core import MeshPart, Part, Tab, smooth
from human import Man, eyes, p_plain, katana, rigid, spline, tube, axisfn, cached, SK
from armour import *
import samurai
from body import nz
MODEL = 'spectral-samurai'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/spectral-samurai/spectral-samurai.glb'
VAR = {'A': 1}
SP = np.array([.42, .88, 1.]); DEEP = np.array([.10, .42, .55])

def ghost(paint, col=(.62, .84, .84), dark=1., rim=.05, lace='glow', rust=.5):
    """turn a living man's material into a grave one: colour drained to verdigris, cord either glows or keeps the team colour"""
    def f(c):
        l = paint(c); g = np.clip(l['a'] @ [.35, .5, .15], 0, 1); n = N(c, .06); v = smooth(.3, 1.8, N(c, .05, 5)); a = (g[..., None] ** .85) * np.array(col) * dark
        a = a * (1 - rust * v[..., None]) + np.array([.17, .27, .25]) * rust * v[..., None] * (.6 + .4 * np.clip(g * 3, 0, 1))[..., None]; l['r'] = np.clip(l['r'] + .18 * v, 0, 1); l['m'] = l['m'] * (1 - .6 * v); t = l['t']; e = rim * DEEP * (1 + .5 * n)[..., None]
        if lace == 'glow': q = np.clip(.62 + .30 * N(c, .09), .25, 1.); e = e * (1 - t[..., None]) + (SP * q[..., None] * (.35 + .65 * np.clip(g * 1.4, 0, 1))[..., None]) * t[..., None]; a = a * (1 - t[..., None]) + np.array([.35, .72, .80]) * t[..., None]; l['t'] = 0 * t
        elif lace == 'team': a = a * (1 - t[..., None]) + l['a'] * 0 * t[..., None] + np.clip(g * 1.0, 0, 1)[..., None] * np.array([.95, 1., 1.]) * t[..., None]; e = e * (1 - t[..., None])
        # hairline cracks with light behind them
        k = smooth(.035, .010, np.abs(N(c, .10, 4))) * smooth(.5, 1.4, N(c, .16)); e = e + SP * (.55 * k * (1 - t))[..., None]; l['a'] = np.clip(a, 0, 1); l['e'] = np.clip(e, 0, 1); return l
    return f

def flame(c): f = np.clip(.75 + .22 * N(c, .05, 4, stretch=(.5, 2)), .3, 1); return {**L(c, a=(.55, .88, .95), r=.6), 'e': SP * f[..., None]}

def hak(P): t = np.clip((1. - P[:, 1]), 0, 1); hp = 1 - smooth(.02, .30, t); lo = smooth(.42, .62, t); l = smooth(-.09, .09, P[:, 0]); W = np.zeros((len(P), 62)); W[:, SK.i['Hips']] = hp; [W.__setitem__((slice(None), SK.i[f'{b}.{s}']), (1 - hp) * q * (l if s == 'L' else 1 - l)) for s in 'LR' for b, q in (('UpperLeg', 1 - lo), ('LowerLeg', lo))]; return W

def hakama(m):
    import sim; m.shell('t', (1, .9), (0, 1), lambda u, v: 0 * u, None, None, [2], [2]); out = []
    for k, a0 in enumerate((0, np.pi)):
        nu, nv = 72, 70; a = a0 + np.linspace(-1.62, 1.62, nu); t = np.linspace(0, 1, nv); r0 = ndi.gaussian_filter1d(m.trunkR(a, 0 * a + .97), 3) + .018; rng = np.random.default_rng(5 + k); tear = ndi.gaussian_filter1d(rng.normal(size=nu), 1.1); tear = tear / tear.std(); hem = .70 + .055 * np.clip(tear, -1.6, 1.6) + .02 * np.sin(a * 23)
        r = r0[:, None] + (.105 * t + .014 * np.cos(a * 11)[:, None] * smooth(0, .3, t))[...]; G = np.stack([np.sin(a)[:, None] * r, 1. - hem[:, None] * t[None], .035 + np.cos(a)[:, None] * r], 2); pin = np.zeros((nu, nv)); pin[:, :2] = 1
        G = cached(('shak', k), lambda: sim.cloth(G, m.collider(m.leg > .4, .004), pin, wrap=False, grow=.03, gravity=1., frames=34, bend=.4)); G = ndi.gaussian_filter(G, (.7, .7, 0), mode='nearest')
        def paint(c):
            l = M.cloth(c, (.085, .105, .115), size=.10, fade=.3); w = .10 * N(c, .10, 5) + .05 * N(c, .03, 4); q = smooth(.52, 1.0, c.V + w); st = N(c, .30, 5, stretch=(.18, 2.2)); q = np.clip(q * (1 + .35 * st), 0, 1); l['a'] = l['a'] * (1 - q[..., None]) + np.array([.42, .80, .88]) * q[..., None]; l['e'] = np.clip(.03 * DEEP + SP * (q ** 1.5)[..., None] * (.85 + .15 * st)[..., None], 0, 1); return l
        p = Part('hakama%d' % k, Tab(G, order=3), hak, [25, 13, 8, 5], [11, 6, 4, 3], paint, back=.004, dens=1.); p.core = (0, .7, .035); out.append(p)
    return out

def wisp(nm, pts, w, bind, dens=.6, lods=((7, 12), (5, 7), (3, 4), None)):
    C = spline(pts, 40); t = np.linspace(0, 1, 40); r = w * np.interp(t, [0, .12, .35, .7, 1], [.25, .85, 1, .5, .02]); return Part(nm, Tab(tube(C, r, r * .55, hint=(1, 0, 0), nu=32), True), bind, [x and x[0] for x in lods], [x and [0, .001] + list(np.linspace(.08, .97, x[1] - 3)) + [1] for x in lods], flame, wrap=True, dens=dens, fat=[1, 1, 1.2, 1.4], axis=axisfn(C))

def parts(vid):
    m = Man('C', samurai.skin_image('old_asian_male/old_lightskinned_male_diffuse2.png')); out = []; iron = (.10, .105, .11); plate = (.27, .29, .30); LC = (.86, .86, .86)
    hd = (m.headw > .5) & (m.V[:, 1] < 1.735)
    def void(c):
        l = L(c, a=(.012, .018, .022), r=.95); e = np.zeros(c.shape + (3,))
        for q in m.eye: d = (c.pos - q) / [.017, .0085, .03]; e += SP * np.exp(-(d ** 2).sum(2) ** 1.2)[..., None]
        l['e'] = np.clip(e, 0, 1); return l
    out.append(MeshPart('head', m.submesh(hd, (0., 0., -.007, -.012), (900, 420, 160, 36)), m.skinw(m.headw > .3), void, dens=.8))
    for p in eyes(m): p.paint = lambda c: {**L(c, a=(.6, .95, 1.), r=.4), 'e': SP * np.ones(c.shape + (1,))}; p.us = [7, 5, 4, 4]; p.vs = [6, 4, 3, 3]; f0 = p.f; e0 = m.eye[len([q for q in out if q.name.startswith('eye')])]; p.f = (lambda f0, e0: lambda u, v: e0 + (f0(u, v) - e0) * [1.25, .75, 1.25] + [0, 0, .004])(f0, e0); out.append(p)
    sk = ghost(lambda c: L(c, a=np.array([.30, .30, .29]) * (1 + .25 * N(c, .03))[..., None], r=.7, h=.0004 * N(c, .012, 4)), rim=.22)
    for s, sx in (('L', 1), ('R', -1)): out.append(MeshPart('hand' + s, m.submesh((m.arm > .5) & (m.V[:, 0] * sx > .535), 0., (1150, 460, 90, 16)), m.skinw((m.arm > .5) & (m.V[:, 0] * sx > .5), k=4), sk, dens=.9))
    cl = ghost(p_plain(lambda c: M.cloth(c, (.10, .115, .13)), dust=.2), rust=.25)
    sh = (m.leg < .5) & (m.headw < .75) & (np.abs(m.V[:, 0]) < .195) & (m.V[:, 1] > 1.21); out.append(MeshPart('shirt', m.submesh(sh, (.011, .009, -.012, -.022), (700, 330, 90, 20)), m.skinw(m.headw < .9), cl, dens=.5))
    hp = (m.V[:, 1] > .60) & (m.V[:, 1] < 1.02) & (m.arm < .2); out.append(MeshPart('hips', m.submesh(hp, .004, (420, 220, 60, None)), m.skinw(m.arm < .2), cl, dens=.3))
    for s in 'LR': out.append(m.sleeve(s, cl, r0=.090, r1=.046, grow=.09)); out.append(m.shin(s, cl, roll=.0035, dens=.7))
    lam = lambda n, lace='glow', **k: ghost(p_lames(n, plate, LC, trim=True, wear=.8, **k), lace=lace)
    bronze = lambda f, **k: ghost(f, col=(.62, .92, .80), rim=.06, **k)
    out += cuirass(m, lam(7, pair=.058)); out += straps(m, ghost(p_lac(plate, .8, ())))
    out.append(m.shell('obi', (1.040, .965), (1.9 - 2 * np.pi, 1.9), lambda u, w: .033 + .005 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: samurai.obi(c, None)), [29, 17, 9, 5], [4, 3, 2, 2], back=0, wrap=True, dens=.9, blur=(5, 4)))
    out += hakama(m); sk_ = skirt(m, lam(4, 'team', pair=.036), n=4, panels=5, length=.270, flare=23., off=.070, cover=.86); out += sk_
    out += sode(m, lam(6, 'team', pair=.040), n=6, L_=.250)
    for p in kote(m, iron, LC, trim=True) + suneate(m, iron, LC, trim=True, y=(.462, .115), knee=0): p.paint = bronze(p.paint); out.append(p)
    for p in feet(m, (.30, .32, .33)): p.paint = ghost(p.paint, rim=.12); out.append(p)
    hel = kabuto(m, iron, None, trim=True, wear=.8)
    for p in hel: p.paint = lam(5, pair=.045) if p.name == 'shikoro' else bronze(p.paint); out.append(p)
    for p in crest('horns'): p.paint = bronze(p.paint, rust=.3); q = p.paint; p.paint = (lambda q: lambda c: (lambda l: {**l, 'e': np.clip(l['e'] + SP * (.5 * smooth(.55, 1., c.V))[..., None], 0, 1)})(q(c)))(q) if p.name.startswith('horn') else q; out.append(p)
    for p in menpo(m, plate, lam(3, pair=.04), stache=(.75, .78, .78)): p.paint = p.paint if p.name == 'throat' else ghost(p.paint, rim=.08); out.append(p)
    ax = nz(np.array([.2548, .0338, .9664])); c0 = np.array([-.5837, 1.4415, .2568])
    for p in katana(c0 - ax * .307, ax, (0, 1, 0), 'Wrist.R', pre='k', dens=1.15):
        if p.name == 'kblade':
            b = p.paint
            def blade(c, b=b): l = b(c); e = 1 - np.abs(c.V - .5) * 2; k = smooth(.55, .98, e + .05 * N(c, .02)); l['a'] = l['a'] * [.80, 1., 1.05]; l['e'] = np.clip(.12 * DEEP + SP * k[..., None], 0, 1); l['a'] = np.clip(l['a'], 0, 1); return l
            p.paint = blade
        else: p.paint = bronze(p.paint)
        out.append(p)
    for p in katana((.267, .828, -.225), (.170, -.376, -.911), (0, 1, 0), 'Hips', blade=False, scab=True, length=.70, lac=(.05, .05, .055), pre='s', grip=(-.30, -.27))[2:]: p.paint = ghost(p.paint); out.append(p)
    # soul flames at the hips, breath of light off the back and shoulders
    out.append(wisp('soul0', [(.40, .90, -.06), (.405, .955, -.075), (.40, 1.02, -.115), (.425, 1.08, -.17), (.41, 1.13, -.24)], .034, rigid('Hips'))); out.append(wisp('soul1', [(-.42, 1.02, -.03), (-.425, 1.065, -.045), (-.42, 1.12, -.08), (-.445, 1.165, -.125), (-.43, 1.205, -.18)], .028, rigid('Hips')))
    for i, (x, y, z, s) in enumerate(((.125, 1.43, -.105, 1.), (-.13, 1.42, -.105, 1.1), (.0, 1.33, -.165, 1.2), (.09, 1.24, -.165, .9), (-.095, 1.22, -.165, .9))):
        pts = [np.array([x, y, z]) + s * np.array(q) * [np.sign(x + .01), 1, 1] for q in ((0, -.03, .015), (.006, .02, -.022), (-.002, .07, -.034), (.012, .125, -.060), (.004, .175, -.075))]; out.append(wisp('wisp%d' % i, pts, .024 * s, rigid('Chest'), lods=((7, 9), (5, 6), (3, 4), None), dens=.5))
    return out
