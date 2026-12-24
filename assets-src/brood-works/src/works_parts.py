"""Parts the Brood's bridges, dam, ramp and field works share: beams that meet end to end, walking plates, spines, legs."""
import sys
from brood_parts import *
from brood_parts import ovoid
D = np.radians
TEAM = lambda a=.40, b=.68, k=1.6: S.shell(k=k, team=S.band(a, b, .03)); PLAIN = S.shell(k=1.7); DARK = S.shell(k=1.7, tone=('#2a1210', '#5e2c1a')); FLOOR = S.hue(S.shell(k=1.8, mud=.9), (.86, .84, .82), .12)
FLESH = S.meat(k=2.0, tone=('#3f1c26', '#8a4c4a'), fold=26); RESIN = S.resin_mat(.10); HORN = S.horn(k=1.3); BONE = S.horn(k=1.5, tip_at=2)
CHAR = lambda m: S.hue(S.crack(m, 5, size=.22, wide=.010, seep=.0, soot=.9), (.16, .15, .16), .22)

def beam(x0, x1, z0, z1, y0=-.5, y1=.5, sq=6.0, amp=0.0, seed=0, freq=4.0, top=None, shape=None):
    """A solid swept along y with flat closed ends. Lumps die out at both ends, so any two of the same section meet.
    top(x, y): height taken off the upper side; shape(y, z in 0..1): extra x."""
    u = np.linspace(0, 1, 400); a = 2 * np.pi * u - np.pi / 2; X = np.sign(np.cos(a)) * np.abs(np.cos(a)) ** (2 / sq); Z = np.sign(np.sin(a)) * np.abs(np.sin(a)) ** (2 / sq); w, h = (x1 - x0) / 2, (z1 - z0) / 2
    L = np.r_[0, np.cumsum(np.hypot(np.diff(X) * w, np.diff(Z) * h))]; L /= L[-1]; cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    def f(u_, v_):
        u_, v_ = np.broadcast_arrays(np.asarray(u_, float), np.asarray(v_, float)); q = np.mod(u_, 1.0); x = np.interp(q, L, X); z = np.interp(q, L, Z); k = np.minimum(smooth(0, .02, v_), smooth(0, .02, 1 - v_)); y = y0 + (y1 - y0) * clamp((v_ - .02) / .96)
        P = np.stack([cx + x * w * k, y, cz + z * h * k], -1); m = np.minimum(smooth(y0, y0 + .14, y), smooth(y1, y1 - .14, y)) * k
        if amp: P = P + np.stack([x * m * amp * noise(P + seed * 7.3, freq, 5, 3), 0 * y, z * m * amp * noise(P + seed * 7.3, freq, 6, 3)], -1) * 1.6
        if top: P[..., 2] = P[..., 2] - top(P[..., 0], y) * smooth(.0, .6, z) * k
        if shape: P[..., 0] = P[..., 0] + shape(y, (z + 1) / 2) * k
        return P
    f.kv = np.array([0, .02, .98, 1]); f.must = (.02, .98); return f
def flat(z): return body(lambda p, q: np.stack(np.broadcast_arrays(np.asarray(p, float), np.asarray(q, float), z + 0 * np.asarray(p, float)), -1), (0, 0, -50))
def floor_plate(x0, x1, y0, y1, top, th=.05, seed=0, wave=.008, side=.0, crown=0.0, warp=None, wide=None):
    """A walking plate: flat, its upper face at `top`, its long way across the lane."""
    w = warp or (lambda x, y: 0.0)
    B = body(lambda p, q: np.stack(np.broadcast_arrays(np.asarray(p, float), np.asarray(q, float) + w(np.asarray(p, float), np.asarray(q, float)), top - th / 2 - side - crown + crown * np.cos(np.pi * clamp((np.asarray(p, float) - (x0 + x1) / 2) / (x1 - x0), -.5, .5))), -1), (0, 0, -50))
    return plate(B, x0, x1, y0, y1, thick=th, lift=0, side=side, keel=0, wave=wave, seed=seed, edge=.035, wide=wide)
def scallop(amp, n=1, half=.5, ph=0.0):
    """Bows the joints between walking plates, straight again at the edges of the tile so any two tiles meet."""
    return lambda x, y: amp * np.abs(np.sin(np.pi * n * (x + half + ph) / (2 * half))) ** .8 * smooth(half, half * .8, np.abs(x)) * (1 - smooth(.30, .5, np.abs(y)))
def cord(pts, r, taper=1.0): return tube(pts, r, taper=taper)
def strand(x, z, r, sag=0.0, y0=-.5, y1=.5, tw=.10):
    """A rope of sinew along y whose two ends always sit at (x, z)."""
    y = np.linspace(y0, y1, 9); t = (y - y0) / (y1 - y0); p = Path([(x + .012 * np.sin(6.28 * a), b, z - sag * 4 * a * (1 - a)) for a, b in zip(t, y)], (1, 0, 0))
    return sweep(p, [(0, 0), (.001, r), (.25, r * .88), (.5, r * .82), (.75, r * .88), (.999, r), (1, 0)], xs=lambda a, t: 1 + tw * np.sin(3 * a + 26 * t))
def tendril(s, spots, looks, r=.018, L=.16, name='tendril', seed=3, **kw):
    """Thin roots feeling out over the soil. spots [(x, y, heading in degrees)]"""
    g = np.random.default_rng(seed); F = []
    for x, y, h in spots:
        d = V(np.cos(D(h)), np.sin(D(h)), 0); q = V(-d[1], d[0], 0); b = V(x, y, 0); w = g.uniform(-.03, .03, 3); l = L * g.uniform(.8, 1.2)
        F.append(tube([b - d * .07 + V(0, 0, .055), b + V(0, 0, .040), b + d * l * .4 + q * w[0] + V(0, 0, .014), b + d * l * .75 + q * w[1] + V(0, 0, .006), b + d * l + q * w[2] - V(0, 0, .02)], r, taper=.4))
    s.add(name, F[0], S.root_mat(.15), looks, insts=[(f, looks) for f in F[1:]], split=0, **{**dict(dens=.9, imp=.7), **kw})
def limb(pts, r0, r1, knee=.0):
    """One length of an insect leg: a stiff tube, swollen at its upper joint."""
    return sweep(Path(pts, (1, 0, 0)), [(0, 0), (.01, r0 * .8), (.10, r0 * 1.12), (.25, r0), (.8, r1), (.93, r1 * 1.18), (.99, r1), (1, 0)], xs=lambda a, t: 1 + .05 * np.sin(2 * a + 1))
def spine(b, t, r, bend=(0, 0, .04), **kw): return spike(V(*b), V(*t), r, bend=bend, sink=.06, power=.8, **kw)
def go(ALL):
    out, size, names = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 2048, [a for a in sys.argv[3:] if a[0] != '-']
    for k in names or ALL:
        s = ALL[k](); s.build(out, size=size, textures='--no-tex' not in sys.argv)
        if '--holes' in sys.argv: print({(l, d): h for l in s.names for d in (0, 1, 2, 3) if s.shown(l) for h in [{a: b for a, b in s.holes(l, d, 40000).items() if b > .0005}] if h})
