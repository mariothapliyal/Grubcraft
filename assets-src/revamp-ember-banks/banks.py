"""The Clans' Earth Bank and Moat, in the Ember building kit's style.

    BUILDINGS_HD=<repo>/assets-src/buildings-hd SCANS=<scans> python banks.py OUT [earth-bank moat]

Layout, sizes and look names: /mnt/project-files/plans/bank-and-channel-layout.md. While building, Z is up and the game's +z is -y.
A piece is a set of charts: strips that run along the middle line (u) and out across the section (v). All charts share one
section, so any two pieces meet exactly at an open side; bumps die away there, and the paint is mirrored about that side."""
import json, os, sys, time
import numpy as np
KIT = os.environ.get('BUILDINGS_HD') or os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'buildings-hd')
sys.path[:0] = [KIT, KIT + '/ember']
from scipy.spatial import cKDTree
import kit.materials as M
from kit.bake import bake
from kit.core import Atlas, plane, unit, write_glb
from kit.materials import _n, lin, mix, noise, rock, step, tint
from kit.parts import Z, rng
from works import W, V3, bundle, lash, peg

SEC = {'earth-bank': [(0, .5), (.09, .5), (.18, .5), (.24, .43), (.31, .335), (.38, .25), (.45, .16), (.52, .07), (.58, 0), (.58, -.15)],
       'moat': [(0, -.5), (.12, -.5), (.24, -.5), (.29, -.375), (.34, -.25), (.39, -.125), (.44, 0), (.48, .03), (.52, .05), (.56, .03), (.60, 0), (.60, -.6)]}
SEC['flat'] = [(0, -.5), (.12, -.5), (.24, -.5), (.37, -.5), (.5, -.5), (.5, -.6)]
KEEP = {'earth-bank': (0, 2, 8, 9), 'moat': (0, 2, 6, 8, 10, 11), 'flat': (0, 4, 5)}      # rows kept far away
BASE = {'earth-bank': -.15, 'moat': -.6}
WATER = -.12
NS, EE, WW, NN, SS = None, V3(1, 0, 0), V3(-1, 0, 0), V3(0, 1, 0), V3(0, -1, 0)      # SS is the game's +z


# ------------------------------------------------------------------------------------------ shape
class Chart:
    """xy(a, d): a along, d out from the middle line. rng(d): the ends of a at distance d."""
    def __init__(s, name, xy, ends, W, dmax=9, arc=False):
        s.name, s.xy, s.ends, s.W, s.dmax, s.arc = name, xy, ends, W, dmax, arc


def leg(name, o, lo, hi, dmax=9):
    A = V3(o[1], -o[0], 0)
    a0 = min(lo(0), hi(0)) if lo(0) < hi(0) else lo(0)
    return Chart(name, lambda a, d: (a + a0)[..., None] * A + d[..., None] * o, lambda d: (lo(d) - a0, hi(d) - a0), hi(0) - a0, dmax)


def arc(name, c, R, sg, th0, th1, ref, dmax=9):
    """radius R + sg*d about c, from angle th0 to th1."""
    L = abs(th1 - th0) * ref; k = np.sign(th1 - th0) / ref
    def xy(a, d):
        t, r = th0 + a * k, R + sg * d
        return np.stack([c[0] + r * np.cos(t), c[1] + r * np.sin(t), 0 * r], -1)
    return Chart(name, xy, lambda d: (0, L), L, dmax, True)


half = lambda d: .5
def quadrant(e1, e2):
    """The inner corner between two open arms: two strips that meet on the diagonal."""
    out = []
    for i, (e, o) in enumerate(((e1, e2), (e2, e1))):
        A = V3(o[1], -o[0], 0)
        nm = f'q{int(e[0])}{int(e[1])}{int(o[0])}{int(o[1])}'
        out.append(leg(nm, o, lambda d: d, half, .5) if A @ e > 0 else leg(nm, o, lambda d: -.5, lambda d: -d, .5))
    return out


full = lambda nm, o: leg(nm, o, lambda d: -.5, half)
pi = np.pi
SHAPES = {
    '': ([full('e', EE), full('w', WW)], [NN, SS]),
    'end': ([leg('e', EE, lambda d: -.5, lambda d: 0.), leg('w', WW, lambda d: 0., half), arc('r', (0, 0), 0, 1, 0, -pi, .35)], [NN]),
    'lone': ([arc('r', (0, 0), 0, 1, 0, -2 * pi, .35)], []),
    'corner': ([arc('o', (.5, -.5), .5, 1, pi, pi / 2, .84), arc('i', (.5, -.5), .5, -1, pi / 2, pi, .22, .5)], [SS, EE]),
    'tee': ([full('w', WW)] + quadrant(NN, EE) + quadrant(EE, SS), [NN, SS, EE]),
    'cross': (quadrant(NN, EE) + quadrant(EE, SS) + quadrant(SS, WW) + quadrant(WW, NN), [NN, SS, EE, WW])}
SHAPES['end'][0][0] = leg('e', EE, lambda d: -.5, lambda d: 0.)


def rim(P, opens):
    """distance to the nearest open side, and the distance from the middle line there"""
    e, s = np.full(P.shape[:-1], 9.), np.zeros(P.shape[:-1])
    for o in opens:
        q = .5 - P @ o
        t = np.abs(P @ V3(o[1], -o[0], 0))
        s = np.where(q < e, t, s); e = np.minimum(q, e)
    return np.maximum(e, 0), s


class Section:
    def __init__(s, sec, dmax=9, scale=1.0):
        q = np.array([p for p in SEC[sec] if p[0] <= dmax + 1e-9])
        if dmax < 9 and q[-1, 0] < dmax:
            a = np.array(SEC[sec]); q = np.r_[q, [[dmax, np.interp(dmax, a[:-1, 0], a[:-1, 1])]]]
        s.d, s.z = q.T
        s.v = np.r_[0, np.cumsum(np.hypot(np.diff(s.d), np.diff(s.z)))]
        s.keep = sorted({i for i in KEEP[sec] if i < len(q)} | {len(q) - 1})
        s.sec = sec

    def at(s, v):
        lo = v < 0
        d, z = np.interp(v, s.v, s.d), np.interp(v, s.v, s.z)
        return np.where(lo, v, d), z


def round_frame(p, c, U, V):
    """Where a curved strip shrinks to a point, take the normal and tangent a little way out."""
    if not c.arc:
        return {}
    _, N, T_ = p.frame(U.ravel(), np.clip(V, .02, p.H - .02).ravel())
    if p.mat != 'moat_water':
        _, N1, _ = p.frame(U.ravel(), V.ravel())
        ok = np.linalg.norm(N1, axis=1) > .5
        N = np.where(ok[:, None], N1, N)
    return dict(normal=N, tangent=unit(T_ - N * (T_ * N).sum(-1, keepdims=True)))


class T(W):
    def __init__(s, *a):
        super().__init__(*a)

    def ground(s, kit, shape='', key=None, charts=None, opens=None, look=None, hf=None, secs=None, mat=None, caps=True, node=None):
        """The dug or heaped earth. look: more paint choices. hf(P, d, z, e) -> new z (washed out, half built)."""
        ch, op = SHAPES[shape]
        ch, op = charts or ch, op if opens is None else opens
        key = key or f'{kit}/{shape or "s"}'
        amp = .016 if kit == 'earth-bank' else .02
        hf = hf or (lambda P, d, z, e: z)
        def lift(c, sec, v, P):
            d, z = sec.at(v)
            e, _ = rim(P, op)
            f = step(0, .16, e) * step(0, .10, np.abs(sec.v[sec.d <= .581][-1] - v) if kit == 'earth-bank' else np.maximum(.60 - d, 0))
            n = noise(P[..., 0] + 9, P[..., 1] + 7, 5, 3, 4) - .55
            # nothing may stand proud of the way over it
            n = np.minimum(n, .03) if kit == 'earth-bank' else n * np.where((d > .22) & (d < .46), .15, 1)
            z1 = hf(P, d, z, e)
            return np.where((d >= SEC[kit][-1][0] - 1e-6) & (z < -.001), z, z1 + 2 * amp * n * f)
        def mk(c, sec):
            def f(u, v):
                d, z = sec.at(v)
                P = c.xy(u, d)
                P[..., 2] = lift(c, sec, v, P)
                return P
            return f
        for c in ch:
            sn = (secs or {}).get(c.name, kit)
            sec = Section(sn, c.dmax)
            p = s.patch(f'{key}/{c.name}', c.W, sec.v[-1], mk(c, sec), mat or ('bank_skin' if kit == 'earth-bank' else 'moat_skin'), 1.0, opens=op, sec=sec, look=look or {}, lift=.02)
            rows = {0: None, 1: range(len(sec.v)), 2: sec.keep, 3: sec.keep}[s.lod]
            if rows is None:
                v = np.unique(np.r_[sec.v, (sec.v[1:] + sec.v[:-1]) / 2]) if sn == 'moat' else sec.v
            else:
                v = sec.v[list(rows)]
            if hf and s.lod > 1 and look and look.get('rough'):
                v = sec.v[::2] if sec.v[-1] in sec.v[::2] else np.r_[sec.v[::2], sec.v[-1]]
            st = ((.05, .11, .4, .55) if not c.arc else (.055, .12, .28, .4))[s.lod]
            if look and look.get('rough'):
                st = (.05, .10, .34, .5)[s.lod]
            n = max(1, int(np.ceil(c.W / st - .01)))
            d, _ = sec.at(v)
            U = np.stack([np.linspace(*c.ends(x if not c.arc else 0), n + 1) for x in np.minimum(d, .5)])
            Vv = np.repeat(v[:, None], n + 1, 1)
            i = np.arange(U.size).reshape(U.shape)
            q = np.concatenate([np.stack([i[:-1, :-1], i[:-1, 1:], i[1:, 1:]], -1).reshape(-1, 3), np.stack([i[:-1, :-1], i[1:, 1:], i[1:, :-1]], -1).reshape(-1, 3)])
            disp = None
            if s.lod == 0 and sn == 'moat' and not (look or {}).get('bare'):
                h = stones(p, U, Vv, sec)[0]
                P = p.P(U, Vv); e, _ = rim(P, op); dd = sec.at(Vv)[0]
                disp = (h - .02) * .8 * step(0, .07, e) * step(.24, .27, dd) * step(.45, .42, dd) * step(0, .10, np.minimum(U - U[:, :1], U[:, -1:] - U))
                disp = disp.ravel()
            s.mesh.add(s.node, p, U, Vv, q, disp=disp, **round_frame(p, c, U, Vv))
        if caps:        # the cut face at an open side: hidden by a neighbour, solid without one
            for o in op:
                A = V3(-o[1], o[0], 0)          # A x Z = o
                rows = []
                for c in ch:
                    sn = (secs or {}).get(c.name, kit); sec = Section(sn, c.dmax)
                    k = np.arange(len(sec.d)) if s.lod < 2 else np.array(sec.keep)
                    k = k[sec.d[k] >= 0]
                    for a in c.ends(0):
                        P0 = c.xy(np.full(len(k), a), sec.d[k])
                        if np.allclose(P0 @ o, .5, atol=1e-6):
                            rows.append((P0 @ A, sec.z[k]))
                if not rows:
                    continue
                t = np.concatenate([r[0] for r in rows]); z = np.concatenate([r[1] for r in rows])
                bs = BASE[kit]
                m = z > bs + 1e-4
                t, ix = np.unique(np.round(t[m], 6), return_index=True); z = z[m][ix]
                P0 = t[:, None] * A + .5 * o
                z = hf(P0, np.abs(t), z, 0 * t)
                wd = 1.2; ht = .55 - bs
                p = s.patch(f'{key.split("/")[0]}/cap', wd, ht, plane(o * .5 - A * wd / 2 + Z * bs, A, Z), 'cut_earth', .4)
                n = len(t); i = np.arange(n - 1)
                s.mesh.add(s.node, p, np.r_[t, t] + wd / 2, np.r_[0 * t, z - bs], np.r_[np.stack([i, i + 1, i + n + 1], -1), np.stack([i, i + n + 1, i + n], -1)])

    def water(s, shape='', charts=None, secs=None):
        ch, op = SHAPES[shape]
        for c in charts or ch:
            flat = (secs or {}).get(c.name) == 'flat'
            dm = .5 if flat else .42
            def f(u, v, c=c):
                P = c.xy(u, v); P[..., 2] = WATER; return P
            p = s.patch(f'water/{shape}/{c.name}', c.W, dm, f, 'moat_water', .5)
            n = max(1, int(np.ceil(c.W / (.2, .3, .35, .5)[s.lod]))) if c.arc else 1
            U = np.stack([np.linspace(*c.ends(d if not c.arc else 0), n + 1) for d in (0, dm)])
            i = np.arange(n)
            s.mesh.add(s.node, p, U, [[0] * (n + 1), [dm] * (n + 1)], np.r_[np.stack([i, i + 1, i + n + 2], -1), np.stack([i, i + n + 2, i + n + 1], -1)], **round_frame(p, c, U, np.repeat([[0.], [dm]], n + 1, 1)))


# ------------------------------------------------------------------------------------------ paint
def tri(p, P, N, f):
    """f(a, b) painted from three sides, mirrored about the open sides so that any two pieces match there."""
    op = p.par.get('opens', [])
    e, s = rim(P, op)
    n = np.abs(N) + 1e-3
    def three(x, y, z, nx, ny):
        w = np.stack([n[..., 2] ** 4, nx ** 4, ny ** 4], -1); w /= w.sum(-1, keepdims=True)
        o = {}
        for k, (a, b) in enumerate(((x, y), (y, z), (x, z))):
            r = f(a.astype('f4') + 3, b.astype('f4') + 5)
            for q, v in r.items():
                ww = w[..., k]; o[q] = o.get(q, 0) + v * (ww[..., None] if np.ndim(v) == 3 else ww)
        return o
    A = three(P[..., 0], P[..., 1], P[..., 2], n[..., 0], n[..., 1])
    if not op:
        return A, e
    # across the line the slope faces along s
    B = three(s, e, P[..., 2], np.hypot(n[..., 0], n[..., 1]), 0 * n[..., 0])
    w = step(.20, .05, e + (noise(P[..., 0], P[..., 1] + P[..., 2], 9, 3, 5) - .5) * .12)
    return {k: mix(A[k], B[k], w) for k in A}, e


def dirt2(a, b, c=(.40, .31, .215), straw=.6):
    big = noise(a, b, 3.1, 5, 2)
    r = tint('Ground054', a, b, .8, c, contrast=1.6) * (.6 + .8 * big)[..., None]
    st = step(.05, 0, np.abs(noise(a + b * .4, b * .12 - a * .05, 46, 2, 4) - .5)) * step(.5, .62, noise(a, b, 6, 3, 1))
    r = mix(r, lin((.62, .52, .31)) * np.ones(3, 'f4'), st * straw)
    peb = step(.74, .84, noise(a, b, 50, 1, 2)) * step(.45, .6, noise(a, b, 5, 3, 6))
    r = mix(r, lin((.47, .44, .39)) * np.ones(3, 'f4'), peb * .55)
    foot = step(.52, .8, noise(a, b, 8, 2, 8))
    return dict(rgb=r * (1 - .25 * foot)[..., None], h=.018 * big + .005 * peb + .005 * straw * st - .01 * foot, rough=.93 - .1 * foot)


def turf2(a, b):
    """Short, half-dry grass."""
    bl = noise(a * 1.0 + .3 * noise(a, b, 12, 2), b * .5, 120, 2, 3) * .6 + noise(a, b, 60, 3, 9) * .4
    g = mix(lin((.31, .32, .165)) * np.ones(3, 'f4'), lin((.52, .47, .24)) * np.ones(3, 'f4'), step(.35, .7, noise(a, b, 4, 4, 7)))
    m = tint('Moss002', a, b, .4, (.36, .35, .20), contrast=1.3, colour=.5)
    return dict(rgb=mix(m, g, .55) * (.35 + 1.25 * bl)[..., None], h=.010 * bl + .008 * noise(a, b, 9, 3), rough=.95 + 0 * a)


def bank_skin(p, U, V, P, N):
    sec, L = p.par['sec'], p.par.get('look', {})
    d, z = sec.at(V)
    E, e = tri(p, P, N, dirt2); G, _ = tri(p, P, N, turf2)
    q, _ = tri(p, P, N, lambda a, b: dict(k=noise(a, b, 6, 4, 11)))
    k = q['k']
    g = step(.10, .20, d + (k - .5) * .20) * step(.30, .44, k + .12 * step(.2, .3, d)) * step(.60, .54, d + (k - .5) * .08)
    if L.get('bare'):
        g = g * 0
    if L.get('wash') is not None:
        g = g * step(.18, .36, np.abs(P[..., 1] + .02) + (k - .5) * .25)
    c = mix(E['rgb'], G['rgb'], g)
    c = c * mix(1, .62, step(.09, 0, P[..., 2]) * (1 - .4 * g))[..., None]           # damp foot
    c = mix(c, c * 1.25, step(.14, .03, d + (k - .5) * .1) * (1 - g) * .8)             # a pale trodden crest
    return dict(rgb=c, h=mix(E['h'], G['h'] + .01, g), rough=mix(E['rough'], G['rough'], g), cav=1 - .25 * g)


def stones(p, U, V, sec):
    """Courses of fitted stone on the moat's sides. The stones at each end of a chart are laid the same way every time."""
    key = ('bk', p.key)
    v0, v1 = np.interp(.24, sec.d, sec.v), np.interp(.44, sec.d, sec.v)
    if key not in M._cache:
        r = rng(p.key); nr = 4; sy = (v1 - v0) / nr; pts = []; c = []
        for j in range(-1, nr + 1):
            y = v0 + (j + .5) * sy
            first = 0 if j % 2 else .10
            for end in (0, 1):
                for x in (first, -first if first else -.2, first + .2):
                    pts.append((x if not end else p.W - x, y)); c.append((M._n[j & 255, 7], M._n[j & 255, 60]) if x != first + .2 else r.rand(2))
            x = first + .39
            while x < p.W - first - .33:
                pts.append((x, y + (r.rand() - .5) * .05)); c.append(r.rand(2)); x += .13 + .15 * r.rand()
        M._cache[key] = cKDTree(np.array(pts)), np.array(c, 'f4')
    t, col = M._cache[key]
    ee = step(0, .10, np.minimum(U, p.W - U))
    x = U + (noise(U, V, 9, 3, 3) - .5) * .05 * ee
    y = V + (noise(np.minimum(U, p.W - U), V, 9, 3, 8) - .5) * .035
    dd, i = t.query(np.stack([x, y], -1).reshape(-1, 2), k=2)
    a, b = t.data[i[:, 0]], t.data[i[:, 1]]
    g = ((dd[:, 1] ** 2 - dd[:, 0] ** 2) / (2 * np.maximum(np.linalg.norm(a - b, axis=1), 1e-6))).reshape(U.shape)
    r1, r2 = (col[i[:, 0], k].reshape(U.shape) for k in (0, 1))
    return .042 * (1 - np.exp(-np.maximum(g, 0) / .016)) + (r1 - .5) * .016, g, r1, r2


def moat_skin(p, U, V, P, N):
    sec, L = p.par['sec'], p.par.get('look', {})
    d, z = sec.at(V)
    E, e = tri(p, P, N, lambda a, b: dirt2(a, b, (.36, .295, .22), .12)); G, _ = tri(p, P, N, turf2)
    k = tri(p, P, N, lambda a, b: dict(k=noise(a, b, 6, 4, 11)))[0]['k']
    mud = E['rgb'] * lin((.80, .76, .68))
    c, h, rough, cav = E['rgb'], E['h'], E['rough'], 1.0
    g = step(.45, .49, d + (k - .5) * .06) * step(.32, .44, k + .06)                   # grass on the lip
    if L.get('bare') or sec.sec == 'flat':
        g = g * 0
    c, h, rough = mix(c, G['rgb'], g), mix(h, G['h'], g), mix(rough, G['rough'], g)
    if sec.sec == 'moat' and not L.get('bare'):
        sh, sg, r1, r2 = stones(p, U, V, sec)
        S = tri(p, P, N, lambda a, b: dict(zip(('rgb', 'h'), rock(a, b, (.47, .455, .425)))))[0]
        sc = S['rgb'] * (.55 + .8 * r2)[..., None]
        sc = mix(sc, sc * lin((1, .9, .76)) * 1.15, step(.5, .9, r1))
        j = step(.013, .002, sg)
        sc = mix(sc, lin((.13, .115, .09)) * np.ones(3, 'f4'), j * .9)
        mo = step(.50, .68, k + .15 * j + .10 * step(-.2, -.45, z))
        sc = mix(sc, tint('Moss002', U, V, .35, (.27, .29, .13), contrast=1.2), mo * .6)
        w = step(.235, .262, d + (k - .5) * .03) * step(.455, .435, d + (k - .5) * .03)
        if L.get('slump'):
            w = w * p.par['look']['slump'](P)
        c, h, rough, cav = mix(c, sc, w), mix(h, sh + S['h'] * .012, w), mix(rough, .84, w), 1 - .7 * j * w
    # damp and slimy below the water line, a pale scum line on it
    t = P[..., 2] + (k - .5) * .05
    a = step(WATER + .03, WATER - .07, t) * (.25 if L.get('bare') else 1)
    pud = step(-.485, -.50, t + (k - .5) * .03) * a
    c = c * mix(1.0, .50, a)[..., None]
    c = mix(c, lin((.20, .23, .10)) * (.5 + k)[..., None], a * step(.5, .7, k) * .45)
    c = mix(c, lin((.52, .50, .42)) * np.ones(3, 'f4'), step(.022, 0, np.abs(t - WATER - .02)) * .30 * (a.max() > .5))
    return dict(rgb=c, h=h * (1 - .4 * pud), rough=mix(rough, .42, a * .8 + .2 * pud), cav=cav)


def cut_earth(p, U, V, P, N):
    r = dirt2(U, V, (.36, .28, .195))
    return {**r, 'rgb': r['rgb'] * (.75 + .5 * noise(U * .3, V, 14, 3))[..., None]}


def moat_water(p, U, V, P, N):
    n = mix(noise(P[..., 0], P[..., 1], 3, 4, 2), .5, step(.18, .02, .5 - np.maximum(np.abs(P[..., 0]), np.abs(P[..., 1]))))      # tiles meet unseen
    c = mix(lin((.115, .145, .115)) * np.ones(3, 'f4'), lin((.19, .20, .125)) * np.ones(3, 'f4'), step(.4, .75, n))
    return dict(rgb=c, h=.0012 * noise(P[..., 0], P[..., 1] * .6, 22, 3, 5), rough=.07 + .05 * n)


for f in (bank_skin, moat_skin, cut_earth, moat_water):
    M.MATS[f.__name__] = f


# ------------------------------------------------------------------------------------------ dressing
def zat(kit, d):
    a = np.array(SEC[kit])[:-1]
    return np.interp(d, a[:, 0], a[:, 1])


def rails(B, charts, d, kind='log', hz=None, r=.036, skip=()):
    """Logs or bundles laid along the slope at distance d, one straight length after another, short of the joints."""
    for c in charts:
        if d > c.dmax - .06 or (c.arc and c.dmax < 1):
            continue
        a0, a1 = c.ends(d if not c.arc else 0)
        Rr = np.linalg.norm(c.xy(np.array(0.), np.array(d)) - c.xy(np.array(.01), np.array(d))) * 100
        L = (a1 - a0) * Rr
        if L < .16:
            continue
        n = max(1, int(round(L / (.47 if not c.arc else .30))))
        for i in range(n):
            t0, t1 = a0 + (a1 - a0) * i / n + .02 / Rr, a0 + (a1 - a0) * (i + 1) / n - .02 / Rr
            nm = f'{kind}{d}/{c.name}{i}'
            if nm in skip:
                continue
            q = rng(nm)
            P, Q = c.xy(np.array(t0), np.array(d)), c.xy(np.array(t1), np.array(d))
            z = zat('earth-bank', d) if hz is None else hz(d)
            P[2] = Q[2] = z - (1.6 * r - .032)          # sunk in, so that feet go over it
            P[2] -= .006 * q.rand()
            B.part(f'{kind}_{d}_{c.name}{i}')
            if kind == 'log':
                B.pole(nm, P, Q, r, r * .93, 'bark', segs=(9, 6, 4, 3), far=1.0, cap=False)
                l = unit(Q - P)
                for e, sg in ((P, -1), (Q, 1)):
                    B.disc(f'{nm}/e{sg}', e + l * sg * .0005, l * sg, r * (.93 if sg > 0 else 1), 'raw_wood', (9, 6, 4, 3), dens=.8)
            else:
                l = unit(Q - P)
                B.pole(nm, P, Q, r, r * .96, 'fascine', segs=(9, 6, 4, 3), far=1.0, cap=False)
                for e, sg in ((P, -1), (Q, 1)):
                    B.disc(f'{nm}/e{sg}', e + l * sg * .0005, l * sg, r * (.96 if sg > 0 else 1), 'stick_ends', (9, 6, 4, 3))
            # pegs on the downhill side hold it
            out = unit(c.xy(np.array(t0), np.array(d + .02)) - c.xy(np.array(t0), np.array(d)))
            for j, t in enumerate((.2, .8)):
                g = P + (Q - P) * t + out * (r + .012)
                if B.lod < 3:
                    B.pole(f'{nm}/p{j}', V3(g[0], g[1], z - .20), V3(g[0], g[1], z - 1.25 * r - .002) + out * .004, .015, .013, 'raw_wood', segs=(6, 4, 3, 3), far=1.1, cap=True, maxlod=2)
            if kind == 'log' and i == 0 and B.lod < 2:
                m = P + (Q - P) * .5
                B.lathe(f'{nm}/team', [(r + .004, 0), (r + .007, .012), (r + .007, .048), (r + .004, .06)], m, 'cloth', (9, 6, 4, 3), axis=Q - P, cap=False, dens=1.1)


def toe_stones(B, charts, n=5, d=.555):
    if B.lod > 2:
        return
    B.part('stones')
    for c in charts:
        if c.dmax < 1:
            continue
        a0, a1 = c.ends(0)
        for i in range(max(2, int(n * (a1 - a0)))):
            q = rng(f'toe{c.name}{i}')
            a = a0 + (a1 - a0) * (i + .3 + .4 * q.rand()) / max(2, int(n * (a1 - a0)))
            if min(a - a0, a1 - a) < .09 or (B.lod == 2 and i % 2):
                continue
            boulder(B, f'toe/{c.name}{i}', c.xy(np.array(a), np.array(d + .02 * q.rand())) - Z * .004, .026 + .014 * q.rand())


def boulder(B, key, c, r, mat='stone_block'):
    q = rng(key)
    k = .62 + .2 * q.rand()
    B.lathe(key, [(r * .75, -r * .6), (r, -r * .1), (r * .82, r * k * .5), (r * .30, r * k * .82), (.002, r * k * .88)], c, mat, (7, 5, 4, 3), axis=unit((.25 * (q.rand() - .5), .25 * (q.rand() - .5), 1)), cap=False, keep=(0, 1, 4), squash=.75 + .4 * q.rand(), dens=.8)


# ========================================================================================== Earth Bank
KITS = {'earth-bank': {}, 'moat': {}}
SIZE = {'earth-bank': 4096, 'moat': 4096}


def piece(kit, name, **kw):
    def deco(f):
        KITS[kit][name] = (f, kw); return f
    return deco


def bank(shape, B, **k):
    B.part('bank')
    B.ground('earth-bank', shape, **k)
    ch = SHAPES[shape][0]
    rails(B, ch, .30, 'log')
    rails(B, ch, .47, 'fascine', r=.044)
    toe_stones(B, ch)


for _s in SHAPES:
    piece('earth-bank', _s)(lambda B, s=_s: bank(s, B))


@piece('earth-bank', 'b')
def bank_b(B):
    """Split-log steps up both sides instead of the logs along it."""
    B.part('bank'); B.ground('earth-bank', '', key='earth-bank/b')
    ch = SHAPES[''][0]
    rails(B, ch, .47, 'fascine', r=.044, skip=('fascine0.47/e0', 'fascine0.47/w1'))
    for s, y in ((1, .25), (-1, .25)):
        for i, d in enumerate((.225, .31, .395, .48)):
            z = zat('earth-bank', d) - .026
            B.part(f'step{s}{i}')
            B.beam(f'step{s}{i}', (s * (d + .01), y - .17, z - .035), (s * (d + .01), y + .17, z - .035), .075, .07, 'trodden', capmat='raw_wood', faces='+-u')
    toe_stones(B, ch, 4)


def washed(P, d, z, e):
    n = (noise(P[..., 0], P[..., 1], 6, 3, 21) - .5)
    k = step(.34, .08, np.abs(P[..., 1] + .02 + n * .22 + P[..., 0] * .18)) * step(0, .14, e)
    low = .09 + .05 * n + .10 * np.abs(P[..., 0])
    # what was washed out lies fanned over the foot
    return np.where(z > low, mix(z, np.minimum(z, low), k), z)


def broken_bank(B):
    B.part('static_bank')
    B.ground('earth-bank', '', key='earth-bank/dmg', hf=washed, look=dict(rough=1, wash=1))
    ch = SHAPES[''][0]
    rails(B, ch, .30, 'log', skip=('log0.3/e0', 'log0.3/w1'))
    rails(B, ch, .47, 'fascine', r=.044, skip=('fascine0.47/e1', 'fascine0.47/w0'))
    for i, (a, b) in enumerate((((.20, -.30, .20), (.50, .02, .045)), ((-.62, .20, .035), (-.30, -.10, .15)))):
        B.part(f'fallen{i}')
        B.pole(f'fallen{i}', a, b, .036, .033, 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
    B.part('burst'); bundle(B, 'burst', (.60, -.25, .035), (.42, .16, .06), .042)
    if B.lod < 3:
        for i, (x, y, r) in enumerate(((.1, .02, .05), (-.18, -.07, .06), (.32, .09, .045), (-.42, .03, .05), (.05, -.12, .04))):
            B.part(f'rock{i}'); boulder(B, f'dr{i}', (x, y, .10 if abs(x) < .3 else .07), r)


piece('earth-bank', 'damaged')(broken_bank)
piece('earth-bank', 'pieces', cut=True)(broken_bank)


def tool_basket(B, key, x, y, z, full=True):
    B.part(key)
    B.lathe(key, [(.055, 0), (.075, .05), (.085, .095)], (x, y, z), 'wattle', (10, 6, 4, 3), cap=False, dens=1.0)
    B.lathe(key + '/in', [(.080, .088), (.05, .11), (.012, .125)], (x, y, z), 'packed_earth', (10, 6, 4, 3), cap=True, dens=.7)


def stakes_line(B, xs, z, h=.22):
    if B.lod == 3:
        return
    for x in xs:
        for y in (-.40, 0., .40):
            B.part('peg'); B.pole(f'mark{x}{y}', (x, y, z - .15), (x, y, z + h), .014, .011, 'raw_wood', segs=(6, 4, 3, 3), cap=True)
        if B.lod < 2:
            B.part('line'); B.pole(f'line{x}', (x, -.41, z + h - .03), (x, .41, z + h - .03), .005, .005, 'rope', segs=(4, 3, 3, 3), cap=False)


@piece('earth-bank', 'stage1')
def bank_1(B):
    B.part('bank')
    B.ground('earth-bank', '', key='earth-bank/st1', hf=lambda P, d, z, e: z * (.20 + .08 * noise(P[..., 0], P[..., 1], 5, 3, 8)), look=dict(bare=1))
    rails(B, SHAPES[''][0], .47, 'fascine', r=.044, hz=lambda d: .06)
    stakes_line(B, (-.62, .62), 0)
    tool_basket(B, 'basket', .12, -.18, .10)


@piece('earth-bank', 'stage2')
def bank_2(B):
    B.part('bank')
    k = lambda P: .62 + .12 * noise(P[..., 0], P[..., 1], 4, 3, 8)
    B.ground('earth-bank', '', key='earth-bank/st2', hf=lambda P, d, z, e: z * k(P), look=dict(bare=1))
    ch = SHAPES[''][0]
    rails(B, ch, .47, 'fascine', r=.044, hz=lambda d: .09)
    rails(B, ch, .30, 'log', hz=lambda d: .245)
    tool_basket(B, 'basket', .06, .20, .33)
    tool_basket(B, 'basket2', -.05, -.24, .33)
    B.part('rammer'); B.pole('rammer', (.0, -.02, .33), (.04, .0, .72), .016, .014, 'wood', segs=(6, 4, 3, 3)); B.pole('rammer/h', (.0, -.02, .31), (.008, -.016, .42), .045, .04, 'wood', segs=(9, 6, 4, 3), cap='both')


# ========================================================================================== Moat
def litter(B, key, op_y=True, n=4):
    """Stones and a branch on the bed."""
    if B.lod > 1:
        return
    B.part('litter')
    q = rng('lit' + key)
    for i in range(n):
        x, y = (q.rand() - .5) * .34, (q.rand() - .5) * .7
        boulder(B, f'lit/{key}{i}', (x, y, -.497), .022 + .02 * q.rand(), 'wet_block')


def moat(shape, B, wet=False, **k):
    B.part('moat'); B.ground('moat', shape, **k)
    litter(B, shape)
    if wet:
        B.part('water'); B.water(shape)


for _s in SHAPES:
    piece('moat', _s)(lambda B, s=_s: moat(s, B))
for _s in SHAPES:
    piece('moat', (_s + '-full').lstrip('-'))(lambda B, s=_s: moat(s, B, True))

_E, _W = (leg(n, o, lambda d: -.5, half, .5) for n, o in (('e', EE), ('w', WW)))
lo, zero = (lambda d: -.5), (lambda d: 0.)
_fe, _fw = leg('fe', EE, lo, zero, .5), leg('fw', WW, zero, half, .5)          # flat bed, on the open side of the end wall
WIDE = {'side': ([_E, SHAPES[''][0][1]], dict(e='flat'), [NN, SS, EE]), 'middle': ([_E, _W], dict(e='flat', w='flat'), [NN, SS, EE, WW]),
        'side-end': ([leg('w', WW, zero, half), arc('r', (0, 0), 0, 1, -pi / 2, -pi, .35), leg('s', SS, lo, zero), _fe], dict(fe='flat'), [NN, EE]),
        'side-end-b': ([leg('e', EE, lo, zero), arc('r', (0, 0), 0, 1, 0, -pi / 2, .35), leg('s', SS, zero, half), _fw], dict(fw='flat'), [NN, WW]),
        'middle-end': ([leg('s', SS, lo, half), _fe, _fw], dict(fe='flat', fw='flat'), [NN, EE, WW])}


def wide(name, B, wet=False):
    ch, sc, op = WIDE[name]
    B.part('moat'); B.ground('moat', '', key='moat/' + name, charts=ch, opens=op, secs=sc)
    litter(B, name)
    if wet:
        B.part('water')
        B.water(name, ch, sc)


for _s in WIDE:
    SHAPES[_s] = (WIDE[_s][0], WIDE[_s][2])
    piece('moat', _s)(lambda B, s=_s: wide(s, B))
    piece('moat', _s + '-full')(lambda B, s=_s: wide(s, B, True))


def causeway(B, x1=.62, tag=''):
    """An earth bridge between log edges: a stone-faced plug with a culvert through it, trodden earth on top."""
    TOP, x0, cx, ct = .03, -.62, .17, -.05
    K = 'cw' + tag
    B.part('deck')
    n = ((14, 11), (7, 6), (1, 1), (1, 1))[B.lod]
    p = B.patch(K + '/top', x1 - x0, 1, plane((x0, -.5, TOP), V3(1, 0, 0), V3(0, 1, 0)), 'causeway_top', 1.0, opens=[NN, SS])
    dip = lambda u, v: -.012 * noise(u, v, 6, 3, 5) * step(0, .1, np.minimum(np.minimum(u, x1 - x0 - u), np.minimum(v, 1 - v)))
    B.sheet(p, np.linspace(0, x1 - x0, n[0] + 1), np.linspace(0, 1, n[1] + 1), dip if B.lod < 2 else None)
    for s, x in ((1, x1), (-1, x0)):
        B.quad(f'{K}/x{s}', (x, -s * .5, -.6), V3(0, s, 0), Z, 1, .6 + TOP, 'cut_earth', dens=.5)
    for s in (1, -1):       # end walls, stone, with the culvert's mouth left open
        o, A = V3(0, s * .5, 0), V3(-s, 0, 0)
        lo, hi = (min(-s * x0, -s * x1), max(-s * x0, -s * x1))
        def cell(k, a, b, c, d, mat='stone_wall', nu=1, nv=1):
            q = B.patch(f'{K}/f{s}{k}', b - a, d - c, plane(o + A * a + Z * c, A, Z), mat, 1.0 if mat == 'stone_wall' else .8, sx=.24, sy=.15)
            B.mesh.add(B.node, q, [0, b - a, b - a, 0], [0, 0, d - c, d - c], [(0, 1, 2), (0, 2, 3)])
        cell('l', lo, -cx, -.6, TOP - .11); cell('r', cx, hi, -.6, TOP - .11)
        cell('m', -cx, cx, -.6, -.5, 'wet_block')
        cell('t', -cx, cx, ct - .03, TOP - .11) if ct - .03 < TOP - .11 - .001 else None
        cell('b', lo, hi, TOP - .11, TOP, 'wood_along')
    # the culvert
    B.part('culvert')
    zt = TOP - .11
    for s in (1, -1):
        B.quad(f'{K}/cs{s}', (s * cx, s * .5, -.5), V3(0, -s, 0), Z, 1, zt + .5, 'wet_stone', dens=.6, sx=.24, sy=.15)
    B.quad(K + '/cb', (-cx, -.5, -.5), V3(1, 0, 0), V3(0, 1, 0), 2 * cx, 1, 'cut_earth', dens=.4)
    B.quad(K + '/ct', (cx, -.5, zt), V3(-1, 0, 0), V3(0, 1, 0), 2 * cx, 1, 'wood', dens=.4)


def causeway_top(p, U, V, P, N):
    E, e = tri(p, P, N, dirt2)
    k = noise(P[..., 0], P[..., 1], 6, 4, 11)
    c = E['rgb'] * (.95 + .5 * step(.5, .15, np.abs(P[..., 1])))[..., None]
    w = step(.060, .056, .5 - np.abs(P[..., 1])) if p.W > 0 else 0       # the edge logs, flush with the earth
    q = M.wood(p, .5 - np.abs(P[..., 1]), P[..., 0], P, N, bevel=.0, ends=False, worn=0)
    c = mix(c, q['rgb'] * 1.15, w)
    c = mix(c, c * .3, step(.006, 0, np.abs(.5 - np.abs(P[..., 1]) - .058)))
    return dict(rgb=c, h=mix(E['h'], q['h'] + .012, w), rough=mix(E['rough'], .8, w))


def wood_along(p, U, V, P, N):
    return M.wood(p, V, U, P, N, bevel=.0, ends=False, worn=.2)


M.MATS['causeway_top'], M.MATS['wood_along'] = causeway_top, wood_along
piece('moat', 'causeway')(causeway)
piece('moat', 'causeway-side')(lambda B: causeway(B, .5, 's'))


def slumped(P, d, z, e):
    n = noise(P[..., 0], P[..., 1], 6, 3, 21) - .5
    k = step(.42, .10, np.abs(P[..., 1] - .03 + n * .2)) * step(0, .14, e)
    x = P[..., 0]
    fill = -.30 + .24 * step(-.25, .5, x) + .10 * n
    top = np.interp(x, [-.6, .2, .44, .6], [.05, .05, -.10, 0])      # the +x bank has slid in
    return mix(z, np.where(z < fill, fill, np.minimum(z, np.maximum(top, fill))), k)


def broken_moat(B, wet=False):
    B.part('static_moat')
    keep = lambda P: 1 - step(.40, .22, np.abs(P[..., 1] - .03) + (noise(P[..., 0], P[..., 1] + P[..., 2], 7, 3, 4) - .5) * .2) * step(-.42, -.34, P[..., 0])
    B.ground('moat', '', key='moat/dmg', hf=slumped, look=dict(rough=1, slump=keep))
    if B.lod < 3:
        for i, (x, y, z, r) in enumerate(((.10, .1, -.17, .075), (.24, -.08, -.10, .085), (-.08, -.10, -.23, .065), (.02, .22, -.23, .06), (.33, .15, -.07, .07), (-.16, .06, -.26, .055), (.16, -.24, -.20, .06), (.28, .28, -.12, .05))):
            B.part(f'stone{i}'); boulder(B, f'ms{i}', (x, y, z), r)
    B.part('log'); B.pole('ml', (.46, -.22, .02), (-.12, .06, -.13), .034, .03, 'bark', segs=(9, 6, 4, 3), far=1.0, cap='both')
    if wet:
        B.part('water'); B.water('')


piece('moat', 'damaged')(broken_moat)
piece('moat', 'damaged-full')(lambda B: broken_moat(B, True))
piece('moat', 'pieces', cut=True)(broken_moat)


@piece('moat', 'stage1')
def moat_1(B):
    B.part('moat')
    B.ground('moat', '', key='moat/st1', hf=lambda P, d, z, e: np.where((z < 0) & (z > -.55), z * (.26 + .12 * noise(P[..., 0], P[..., 1], 5, 3, 8)), z), look=dict(bare=1))
    stakes_line(B, (-.52, .52), .04, .18)
    tool_basket(B, 'basket', .08, .16, -.17)


@piece('moat', 'stage2')
def moat_2(B):
    B.part('moat')
    B.ground('moat', '', key='moat/st2', hf=lambda P, d, z, e: np.where((z < 0) & (z > -.55), z * (.74 + .12 * noise(P[..., 0], P[..., 1], 5, 3, 8)), z), look=dict(bare=1))
    tool_basket(B, 'basket', -.08, -.22, -.40); tool_basket(B, 'basket2', .10, .28, -.40)
    for s in (-1, 1):
        B.part('ladder'); B.pole(f'lad{s}', (.10, .02 + s * .085, -.44), (.46, .02 + s * .085, .12), .014, .012, 'raw_wood', segs=(6, 4, 3, 3), cap=True)
    if B.lod < 3:
        for i in range(5):
            t = .14 + .17 * i; c = V3(.10 + .36 * t, .02, -.44 + .56 * t)
            B.pole(f'rung{i}', c - V3(0, .1, 0), c + V3(0, .1, 0), .010, .010, 'raw_wood', segs=(5, 3, 3, 3), cap=True)
    for i in range(3):
        B.lod < 3 and boulder(B, f'st2{i}', (-.30 + .05 * i, .2 - .09 * i, -.33 + .02 * i), .05)


# ------------------------------------------------------------------------------------------ build
def make(kit, out, paint=True):
    t0 = time.time(); at, Ms = Atlas(SIZE[kit]), {}
    for lod in range(4):
        for nm, (f, kw) in KITS[kit].items():
            B = T(at, nm, lod, 'model'); B.cut = kw.get('cut', False)
            f(B); Ms[nm, lod] = B.mesh
    dens = at.pack(); out = f'{out}/{kit}'; os.makedirs(out, exist_ok=True)
    tris = {}
    for nm in KITS[kit]:
        nice = kit + ('_' + nm if nm else '')
        for k, lod in enumerate((1, 2, 3, 3) if nm == 'pieces' else range(4)):
            m = Ms[nm, lod]; tris.setdefault(nice, []).append(m.triangles())
            write_glb(f'{out}/{nice}_lod{k}.glb', m, at, {q: f'{q}.png' for q in ('albedo', 'normal', 'orm', 'emissive')}, nice, pivots=nm == 'pieces')
    json.dump(tris, open(f'{out}/triangles.json', 'w'), indent=1)
    print(kit, len(at.patches), 'patches', round(dens), 'texels/m')
    for k, v in tris.items():
        print('  %-28s' % k, v)
    if paint:
        used = {p.state for p in at.patches.values()}
        bake(at, {nm: Ms[nm, 0] for nm in KITS[kit] if nm in used}, out, ground=-60 if kit == 'moat' else -.002)
        for q in ('albedo', 'normal', 'orm', 'team', 'emissive'):
            os.remove(f'{out}/{q}_2k.png')
    print('  ', round(time.time() - t0, 1), 's')


if __name__ == '__main__':
    a = [x for x in sys.argv[1:] if not x.startswith('--')]
    for k in a[1:] or KITS:
        make(k, a[0], '--nobake' not in sys.argv)
