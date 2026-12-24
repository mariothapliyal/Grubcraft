"""Parts every Brood building shares: flesh mounds, root-veins, clutching legs, horns, breathing stacks,
egg clutches, larvae, spiracles, cocoon. Front is -Y; angles are degrees, 0 = +X, -90 = the front."""
import numpy as np
from scipy.interpolate import PchipInterpolator
import structure_kit as S
from structure_kit import V, unit, clamp, smooth, mix, noise, Path, sweep, sleeve, slab, spike, plate, body, squircle, ovoid, lumpy, move, rot, jag

def rad(d): return np.asarray(d, float) * np.pi / 180
def polar(r, deg, z=0.0, n=3.0, c=(0, 0)):
    a = rad(deg); q = r * squircle(a, n); return np.stack(np.broadcast_arrays(c[0] + q * np.cos(a), c[1] + q * np.sin(a), z), -1)
def lathe(profile, c=(0, 0), n=3.0, rm=None, hm=None, start=-90, soft=True):
    """A turned shape, rounded square in plan. profile [(r, z)...], both ends on the axis. rm(a) and hm(a)
    (a in radians) scale the radius and the height above ground round it."""
    pr = np.array(profile, float); L = np.r_[0, np.cumsum(np.maximum(np.linalg.norm(np.diff(pr, axis=0), axis=1), 1e-4))]; kv = L / L[-1]
    fr, fz = (PchipInterpolator(kv, pr[:, i]) if soft else (lambda v, i=i: np.interp(v, kv, pr[:, i])) for i in (0, 1))
    def fn(u, v):
        a = 2 * np.pi * np.asarray(u) + np.radians(start); r = np.maximum(fr(v), 0); z = fz(v); k = smooth(0, .25, r / pr[:, 0].max())
        r = r * mix(1.0, squircle(a, n), k) * (rm(a) if rm else 1); z = z * np.where(z > 0, hm(a) if hm else 1, 1)
        return np.stack([c[0] + r * np.cos(a), c[1] + r * np.sin(a), z], -1)
    fn.kv = kv; return fn
def lobes(seed, amp=.05, n=(3, 5, 8)):
    r = np.random.default_rng(seed); ph = r.uniform(0, 6.28, len(n)); return lambda a: 1 + amp * sum(np.sin(k * a + p) / (i + 1) for i, (k, p) in enumerate(zip(n, ph)))
def adiff(a, deg): return np.abs((a - np.radians(deg) + np.pi) % (2 * np.pi) - np.pi)

def pad(s, R=1.42, top=.2, looks='1234D', c=(0, 0), seed=1, n=3.4, name='pad', dens=.6):
    """The flesh the building grows from: a swollen skirt that dives under the ground all round."""
    f = lathe([(0, top), (R * .55, top), (R * .82, top * .92), (R * .95, top * .45), (R * 1.02, .03), (R * 1.0, -.12), (R * .8, -.3), (0, -.3)], c, n, lobes(seed, .035))
    return s.add(name, lumpy(f, .035, 2.2, seed, 3), S.hue(S.meat(k=3, tone=('#3a1a24', '#8a4a50'), fold=30, amp=.003, wet=.8), (.85, .8, .8), .08), looks, dens=dens, imp=.4)

def roots(s, starts, looks='1234D', r=.055, reach=.32, seed=3, name='root', dens=.8, mat=None):
    """Root-veins crawling out of the base over the ground. starts [(x, y, heading in degrees)]."""
    g = np.random.default_rng(seed); fs = []
    for k, (x, y, h) in enumerate(starts):
        d = V(np.cos(rad(h)), np.sin(rad(h)), 0); q = V(-d[1], d[0], 0); L = reach * g.uniform(.85, 1.15); w = g.uniform(-.12, .12, 3); b = V(x, y, 0); rr = r * g.uniform(.8, 1.3)
        p = Path([b - d * .35 + V(0, 0, .16), b + V(0, 0, .085) + q * w[0], b + d * L * .45 + V(0, 0, .035) + q * w[1], b + d * L * .8 + q * w[2] + V(0, 0, .01), b + d * L * 1.05 + q * w[2] * 1.4 - V(0, 0, .07)])
        fs.append(sweep(p, [(0, 0), (.01, rr * 1.2), (.35, rr), (.7, rr * .62), (.96, rr * .28), (1, 0)], xs=lambda a, t, ph=g.uniform(0, 6): 1 + .13 * np.sin(3 * a + 9 * t + ph)))
    s.add(name, fs[0], mat or S.root_mat(), looks, insts=[(f, looks) for f in fs[1:]], dens=dens, split=0, imp=.45)

def leg(s, spots, looks='234D', size=1.0, name='leg', team=False):
    """Jointed legs clutching the ground. spots [(foot x, y, heading out in degrees)]; the hip is inwards."""
    A, B_, C = [], [], []
    for x, y, h in spots:
        d = V(np.cos(rad(h)), np.sin(rad(h)), 0) * size; f = V(x, y, 0); up = V(0, 0, 1) * size
        hip = f - d * .62 + up * .34; kn = f - d * .16 + up * .52; an = f - d * .02 + up * .12
        A.append(sweep(Path([hip, (hip + kn) / 2 + up * .05, kn]), [(-.03, 0), (-.02, .05 * size), (.12, .085 * size), (.55, .075 * size), (.86, .055 * size), (.95, .066 * size), (1.02, .05 * size), (1.04, 0)]))
        B_.append(sweep(Path([kn + up * .015, (kn + an) / 2 + d * .035, an]), [(-.05, 0), (-.04, .035 * size), (.08, .058 * size), (.4, .046 * size), (.85, .03 * size), (1.0, .036 * size), (1.05, 0)]))
        C.append(spike(an, f + d * .14 - up * .05, .036 * size, bend=unit(up) * .25, sink=.02))
    for n, L, m in (('thigh', A, S.shell(k=1.4)), ('shin', B_, S.shell(k=1.3, tone=S.K.BLACKENED)), ('claw', C, S.horn(k=1.2))): s.add(name + n, L[0], m, looks, insts=[(f, looks) for f in L[1:]], dens=.9, split=0)

def horns(s, spots, looks='4D', name='horn', mat=None, split=2, dens=.8, rings=True, keep=True, **kw):
    """spots [(base, tip, radius, bend[, looks[, cut]])]"""
    F = [(spike(b, t, r, bend=bd, sink=.12, power=.8, **kw), *(x or (looks,))) for b, t, r, bd, *x in spots]
    s.add(name, F[0][0], mat or S.horn(), F[0][1], insts=F[1:], dens=dens, cut=F[0][2] if len(F[0]) > 2 else None, split=split, keep=keep, umin=4, imp=2.0)

def ring_stack(s, pts, r0, r1, n=5, looks='4D', name='stack', team=None, glow=.8, lip=.03, dens=.7, cutlook=None):
    """A breathing stack: nested stiff collars along a curve, each flaring over the next, open and lit inside."""
    p = Path(pts, up=(0, -1, 0)); f = []; e = np.linspace(0, 1, n + 1); H = []
    for i in range(n):
        a, b = e[i] - .02, e[i + 1] + .035; ra = r0 + (r1 - r0) * e[i]; rb = r0 + (r1 - r0) * e[i + 1]
        H.append(sleeve(p, [(0, ra * .94), (.25, ra * .92), (.7, (ra + rb) / 2 * .98), (.92, rb * 1.12), (1, rb * 1.16)], a, b, lip=lip, depth=.1, xs=lambda A, t, k=i: 1 + .02 * np.sin(5 * A + k) + .012 * np.sin(11 * A + 2 * k)))
    cl = cutlook or looks
    s.add(name, H[0], S.shell(k=1.8, team=team), looks, insts=[(h, looks if i < n - 3 else cl) for i, h in enumerate(H[1:])], dens=dens, split=1, keep=True, umin=5)
    # what lies in the top collar: a dish of lit flesh a hand's breadth down
    L = p.length; E = 1.035; f = sweep(p, [(E - .098 / L, 0), (E - .095 / L, r1 * 1.05), (E - .045 / L, r1 * 1.05), (E - .05 / L, r1 * .8), (E - .075 / L, r1 * .45), (E - .08 / L, 0)])
    def m(c):
        r = S.meat(k=1.6, tone=('#4a1c28', '#a85a5c'))(c); g = smooth(.55, .8, c.v + .04 * noise(c.P, 12, 1, 2)); r['emis'] = r['emis'] + (g * glow)[..., None] * S.srgb(S.LIME); r['col'] = mix(r['col'], S.srgb('#9cc850') * .6, g * .8); return r
    s.add(name + '_throat', f, m, cl, dens=1.2, split=0, imp=.6)

SHIELD = lambda t: 1.0 - .08 * t - .62 * (1 - np.sqrt(np.maximum(0, 1 - smooth(.55, 1.0, t) ** 2 * .96)))      # a rounded shield, blunt at the far end
def eggs(s, spots, looks='4D', name='egg', glow=.10, dens=1.0, fat=.42, keep=False):
    """spots [(centre, radius, lean axis)]: eggs, each a little different in shape."""
    g = np.random.default_rng(len(spots)); F = [ovoid(c, r * g.uniform(.9, 1.06), r * g.uniform(2.3, 2.7), ax, fat) for c, r, ax in spots]
    k = max(1, min(3, len(F))); 
    for j in range(k): s.add(f'{name}{j}', F[j], S.egg_mat(glow=glow, k=spots[0][1] / .09), looks, insts=[(f, looks) for f in F[j + k::k]], dens=dens, split=0, keep=keep, imp=1.6)
def clutch(c, r, n, seed=0, spread=1.0, up=.6, rise=.6):
    """Spots for a heap of eggs about a point: bigger in the middle, leaning out at the edge."""
    g = np.random.default_rng(seed); o = []; c = np.array(c, float)
    for i in range(n):
        a = i * 2.4 + g.uniform(-.2, .2); q = spread * r * 1.35 * np.sqrt(i + .1); d = V(np.cos(a), np.sin(a), 0); k = r * g.uniform(.82, 1.1) * (1 - .012 * i); o.append((c + d * q + V(0, 0, k * rise * 1.5 - .35 * r * (i > n * .6)), k, d * up * (q / (r * 1.35 * np.sqrt(n))) + V(0, 0, 1)))
    return o

def larvae(s, spots, looks='4D', name='larva', dens=1.0):
    """spots [(centre, curl radius, body radius, turn in degrees, tilt axis)]: fat curled grubs."""
    F = []
    for c, R, r, a0, *tl in spots:
        a = np.radians(a0) + np.linspace(0, 4.1, 9); q = R * np.linspace(1.05, .8, 9); pts = np.stack([q * np.cos(a), q * np.sin(a), .02 * np.sin(a * 2)], -1)
        if tl: pts = pts @ rot(*tl[0]).T
        p = Path(pts + np.array(c)); t = np.linspace(0, 1, 60); base = np.interp(t, [0, .04, .15, .5, .8, .93, .97, 1], [0, .55, .85, 1, .9, .6, .42, 0]); seg = 1 - .13 * (1 - np.abs(np.sin(t * 9 * np.pi)) ** .5) * (t < .93)
        F.append(sweep(p, list(zip(t, r * base * seg)), ry=.9))
    s.add(name, F[0], S.grub_mat(), looks, insts=[(f, looks) for f in F[1:]], dens=dens, split=0)

def spiracles(s, spots, looks='4D', name='spir', r=.085, dens=1.2):
    """Breathing holes: a raised horn lip round a lit slit. spots [(point, outward normal[, looks])]"""
    def one(p, n):
        n = unit(np.array(n, float)); return sweep(Path([np.array(p) - n * .08, np.array(p) + n * .04], up=(0, 0, 1) if abs(n[2]) < .9 else (0, 1, 0), straight=True), [(0, 0), (.02, r * .9), (.55, r * 1.12), (.86, r), (1, r * .78), (.93, r * .55), (.72, r * .42), (.66, 0)], ry=1.35)
    def m(c):
        r_ = S.horn(k=1.1, tip_at=2)(c); g = smooth(.74, .9, c.v); r_['col'] = mix(r_['col'], S.srgb(S.LIME) * .5, g); r_['emis'] = r_['emis'] + g[..., None] * S.srgb(S.LIME) * .9; return r_
    F = [(one(p, n), *(l or (looks,))) for p, n, *l in spots]; s.add(name, F[0][0], m, F[0][1], insts=F[1:], dens=dens, split=0)

def resin_heap(s, c, r, h, looks='1', name='heap', seed=5, dens=.7):
    f = lathe([(0, h), (r * .35, h * .92), (r * .75, h * .5), (r * 1.0, .06), (r * 1.02, -.1), (0, -.12)], c, 2.2, lobes(seed, .1)); s.add(name, lumpy(f, .05, 3, seed, 3), S.resin_mat(), looks, dens=dens)

def tube(pts, r, wob=.08, up=(0, 0, 1), taper=.5):
    """A sinew or rib along points, fattest at its start."""
    return sweep(Path(pts, up), [(0, 0), (.004, r * .8), (.03, r), (.5, r * (1 + taper) / 2), (.97, r * taper), (.996, r * taper * .7), (1, 0)], xs=lambda a, t: 1 + wob * np.sin(3 * a + 8 * t))

def membrane(B, s0, s1, q0, q1, thick=.03, **kw): return plate(B, s0, s1, q0, q1, thick=thick, **{**dict(lift=0, wave=.01), **kw})


# ------------------------------------------------------------------------------------- domed buildings
def sgp(x, e): x = np.asarray(x, float); return np.sign(x) * np.abs(x) ** e
def dome(A, C, L, y0=0.0, z0=0.0, cx=0.0, k=2.6, pc=.8, ex=.86, lean=0.0, A0=0.0):
    """A beetle's back as a body surface: p 0 (front) to 1 (back), q across in radians, 0 on the ridge."""
    def B(p, q):
        p = np.asarray(p, float); q = np.asarray(q, float); c = -np.cos(np.pi * clamp(p)); f = np.maximum(1 - np.abs(c) ** k, 0) ** (1 / k); cq = np.cos(q); z = C * f ** pc * np.where(cq < 0, .07, 1) * sgp(cq, ex)
        return np.stack(np.broadcast_arrays(cx + (A * f + A0) * sgp(np.sin(q), ex), y0 + L * c + lean * z, z0 + z), -1)
    return body(B, (cx, y0 + lean * C * .5, z0 + C * .3))
def grown(B, k): c = B.centre; return body(lambda p, q: (B(p, q) - c) * np.array(k) + c, c)
def bands(B, ps, q=1.55, lift=.05, thick=.09, curl=.10, over=.35, seed=0, wave=.01, keel=0.0, wide=None):
    """Tergites: one plate a band across the back, each back edge riding over the next."""
    return [plate(B, a, b + (b - a) * over, -(q if np.isscalar(q) else q[i]), (q if np.isscalar(q) else q[i]), thick=thick, lift=lift, curl=curl, seed=seed + i, wave=wave, keel=keel, wide=wide, edge=.03) for i, (a, b) in enumerate(zip(ps, ps[1:]))]
def across(q0, q1=None, soft=.02):
    """A stripe along a band plate (by how far across), mirrored; with q1 None a stripe down the middle of its length."""
    return lambda c: smooth(q0 - soft, q0 + soft, np.abs(c.get('across') - .5) + .008 * noise(c.P, 2.4, 1, 3)) * (1 - smooth(q1 - soft, q1 + soft, np.abs(c.get('across') - .5) + .008 * noise(c.P, 2.4, 1, 3))) * (1 - c.get('inside'))
def core(s, B, looks='34D', name='core', k=(.95, .97, .95), dens=.35, mat=None):
    """The flesh under the plates, closed all round."""
    G = grown(B, k); f = lambda u, v: G(.012 + .976 * np.asarray(v), 2 * np.pi * (np.asarray(u) - .5))
    s.add(name, f, mat or S.meat(k=3.2, tone=('#3a1a24', '#8a4a50'), fold=20, amp=.004), looks, dens=dens, imp=.4)
def cage(s, B, ps, q=1.62, r=.09, looks='2', name='cage', k=1.02, dens=.6, cuts=None):
    """Horn ribs over a body: the frame of a shell still growing."""
    G = grown(B, (k, k, k)); g = np.linspace(-q, q, 15); F = [tube([G(np.array(p), np.array(x)) for x in g], r, taper=1.0, up=(0, 1, 0)) for p in ps]
    s.add(name, F[0], S.horn(k=2.2, tip_at=2), looks if np.ndim(looks) == 0 else looks[0], insts=[(f, looks if np.ndim(looks) == 0 else looks[i + 1]) for i, f in enumerate(F[1:])], dens=dens, keep=True, split=0, imp=1.2)
def cocoon(s, B, ps, q=1.55, looks='2', name='cocoon', k=.99, dens=.45):
    G = grown(B, (k, k, k)); F = [membrane(G, a, b, -q, q, thick=.04, seed=i, keel=0, edge=.02) for i, (a, b) in enumerate(zip(ps, ps[1:]))]; lk = [looks] * len(F) if isinstance(looks, str) else looks
    s.add(name, F[0], S.film_mat(cell=.7), lk[0], insts=list(zip(F[1:], lk[1:])), dens=dens, split=0, imp=1.2)
def mouth(s, y, w, h, z=0.0, depth=.9, looks='34D', name='mouth', teeth=9, tooth=.3, lip=.16, glow=.6, x=0.0, dens=.8, tilt=0.0):
    """A doorway of flesh: a fat ringed lip, teeth, a dark throat lit at the back. Its middle is at height z."""
    p = Path([(x, y + depth, z + tilt), (x, y, z)], up=(0, 0, 1), straight=True); d = depth; k = h / w
    f = sweep(p, [(-.02, 0), (.0, w * .5), (.4, w * .8), (.82, w * .95), (.93, w * .98), (1.0, w + lip * .35), (1.0 + lip * .45 / d, w + lip * .8), (1.0 + lip * .3 / d, w + lip * 1.35), (1 - lip * .6 / d, w + lip * 1.5), (.5, w + lip * 1.1), (.1, w * .9), (-.05, w * .4), (-.06, 0)], ry=k, xs=lambda a, t: 1 + .025 * np.sin(7 * a) + .015 * np.sin(13 * a + 1))
    M = S.meat(k=2.6, tone=('#5a2030', '#b86f68'), fold=40, amp=.005)
    def m(c):
        r = M(c); q = np.interp(c.v, f.kv, np.arange(len(f.kv))); dk = smooth(3.4, 1.5, q); r['col'] = mix(r['col'], S.srgb('#14060a'), dk * .85); g = smooth(1.6, .6, q); r['col'] = mix(r['col'], S.srgb(S.LIME) * .6, g); r['emis'] = r['emis'] + g[..., None] * glow * S.srgb(S.LIME) * smooth(-.5, .4, noise(c.P, 3, 1, 3) + .3)[..., None]; return r
    s.add(name, f, m, looks, dens=dens, split=1, imp=2.0)
    if teeth:
        sp = []; g = np.random.default_rng(3)
        for i in range(teeth):
            a = np.pi * (.06 + .88 * i / (teeth - 1)); b = V(x + np.cos(a) * (w + lip * .5), y - lip * .25, z + np.sin(a) * (w + lip * .5) * k); L = tooth * g.uniform(.75, 1.15) * (.75 + .25 * np.sin(a)); sp.append((b, b + V(-np.cos(a) * L * .8, -L * .35, -np.sin(a) * L * .8 * k), tooth * .2, (0, -.18, 0), looks))
        horns(s, sp, looks, name + '_tooth', split=0, dens=1.0)
def lay(fn, seed, to=None, tilt=None, sink=.10, R=1.0, face=None, flat=False):
    """A piece fallen to the ground: turned over, resting a little sunk in, near where it stood (or at to).
    flat: a plate first laid on its belly, then tilted."""
    g = np.random.default_rng(seed); P = fn(*np.meshgrid(np.linspace(0, 1, 25), np.linspace(0, 1, 25))).reshape(-1, 3); c = P.mean(0); a = g.uniform(0, 360); ax = V(np.cos(a), np.sin(a), 0); M = rot(ax, tilt if tilt is not None else g.uniform(35, 80)) @ rot('z', g.uniform(-40, 40) if face is None else face)
    if flat:
        w, E = np.linalg.eigh(np.cov((P - c).T)); n = E[:, 0] * np.sign(E[2, 0] or 1); x = np.cross(n, V(0, 0, 1)); s_ = np.linalg.norm(x); M = M @ (rot(x / s_, np.degrees(np.arctan2(s_, n[2]))) if s_ > 1e-6 else np.eye(3))
    Q = (P - c) @ M.T; t = np.array([*(to if to is not None else c[:2] * R * g.uniform(.8, 1.1)), 0.0]); t[2] = -Q[:, 2].min() - sink; return move(fn, M, t - c, c)
def wreck(s, B, mat, seed=1, looks='R', n=5, height=.33, name='wreck', dens=.45, spread=1.0, spill=True):
    """Rubble: the core sunk to a burst heap with broken plates strewn over it and Grub leaking out."""
    X = B(np.linspace(0, 1, 41)[:, None], np.linspace(-1.57, 1.57, 41)[None]).reshape(-1, 3); lo, hi = X.min(0), X.max(0); h = (hi[2] - max(lo[2], 0)) * height * .97
    f = move(lathe([(0, h), (.30, h * .97), (.58, h * .80), (.80, h * .50), (.95, h * .12), (1.0, -.12), (.97, -.30), (0, -.34)], n=2.3, rm=lobes(seed, .05)), np.diag([(hi[0] - lo[0]) / 2, (hi[1] - lo[1]) / 2, 1]), ((hi[0] + lo[0]) / 2, (hi[1] + lo[1]) / 2, 0))
    s.add(name + '_core', lumpy(f, min(.13, h * .28, .11 * min(hi[0] - lo[0], hi[1] - lo[1])), 1.6, seed + 3, 3), S.crack(S.meat(k=3.2, tone=('#2c141a', '#6e3b3e'), wet=.4), 9, size=.7, seep=.35), looks, dens=.3, imp=.7)
    g = np.random.default_rng(seed); I = []; W = np.ptp(B(np.array(.5), np.linspace(-1.5, 1.5, 9))[:, 0]); D = np.ptp(B(np.linspace(0, 1, 9), np.array(0.))[:, 1])
    for i in range(n):          # shards: a part of a plate each, its ends broken
        p0 = g.uniform(.15, .55); w = g.uniform(.24, .34); q0 = g.uniform(-1.3, .5); q = plate(B, p0, p0 + w, q0, q0 + g.uniform(.65, 1.0), thick=.10, seed=seed + i, wave=.02, keel=0)
        cut = [(None, jag(seed + i, .7, .16)), (jag(seed + i, .3, .16), None), (jag(seed + i, .2, .1), jag(seed + i + 9, .8, .12))][i % 3]; a = i * 2.4 + g.uniform(-.4, .4); r = .30 + .16 * (i % 3)
        I.append((lay(q, seed * 10 + i, to=np.array(B.centre[:2]) + spread * V(np.cos(a) * W * r, np.sin(a) * D * r), tilt=g.uniform(8, 38), sink=.10, flat=True), looks, cut))
    s.add(name + '_plate', I[0][0], S.crack(mat, 5, size=.6), looks, insts=I[2::2], cut=I[0][2], dens=dens); s.add(name + '_dark', I[1][0], S.crack(S.shell(k=2.6), 8, size=.5), looks, insts=I[3::2], cut=I[1][2], dens=dens)
    if spill:
        c = B.centre; s.add(name + '_spill', lathe([(0, .045), (.4, .045), (.62, .02), (.6, -.06), (0, -.06)], c=(c[0] + .3, B(np.array(0.), np.array(0.))[1] + .3), n=2, rm=lobes(3, .22)), S.goo_mat(.35), looks, dens=.5, split=0)
