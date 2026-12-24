"""The three Brood wall levels: Resin Ridge, Chitin Wall, Thorn Bulwark, following the game's wall kit: a run is one tile
long, the wall line lies along y while modelling (z in the game), the outside looks to +x, posts stand on a tile joint and
hide any corner. Every run of a level ends in the same section, so any two meet; the last plate laps over the joint.
    walls.py OUT [size] [name ...]"""
import sys
from brood_parts import *
from halls import TEAM, PLAIN, DARK, idx
D = np.radians
NAMES = {'A': '', 'B': '_run_b', 'C': '_run_c', 'H': '_half_run', 'P': '_post', 'E': '_end_post', 'K': '_cracked', 'T': '_tips_lost', 'G': '_partial_gap', 'X': '_breach'}
RUNS = 'ABCHKTGX'; WHOLE = 'ABCHK'

def hump(T, H, y0=-.5, y1=.5, top=None, amp=.035, seed=0, flat=.0, foot=1.12, sq=4.0):
    """The solid of a run: a section T wide and H high swept from y0 to y1, both ends closed. top(y) lowers it (a break).
    Lumps die out at the two ends, so the section there is always the same."""
    u = np.linspace(0, 1, 400); a = 2 * np.pi * u - np.pi / 2; X = np.sign(np.cos(a)) * np.abs(np.cos(a)) ** (2 / sq); Z = np.sign(np.sin(a)) * np.abs(np.sin(a)) ** (2 / sq); L = np.r_[0, np.cumsum(np.hypot(np.diff(X) * T / 2, np.diff(Z) * H / 2))]; L /= L[-1]
    def f(u_, v_):
        u_, v_ = np.broadcast_arrays(np.asarray(u_, float), np.asarray(v_, float)); x = np.interp(np.mod(u_, 1.0), L, X); z = np.interp(np.mod(u_, 1.0), L, Z)
        k = np.minimum(smooth(0, .02, v_), smooth(0, .02, 1 - v_)); y = y0 + (y1 - y0) * clamp((v_ - .02) / .96); h = top(y) if top else H; zz = (z + 1) / 2; w = T / 2 * (foot - (foot - .94) * zz)
        P = np.stack([x * w * k, y, -.35 + (h + .35) * (.5 + (zz - .5) * k)], -1); m = np.minimum(smooth(y0, y0 + .16, y), smooth(y1, y1 - .16, y)) * k; up = (1 - flat * smooth(.7, 1.0, zz))
        n = np.stack([noise(P + seed * 7.3, 3.4, 5, 3), 0 * y, .7 * noise(P + seed * 7.3, 3.4, 6, 3) * up], -1); return P + n * (amp * m)[..., None]
    return f
def bite(H, lo, a, b, seed, side=.09):
    """Height along the wall with a bite broken out from y a to b down to lo."""
    g = np.random.default_rng(seed); ph = g.uniform(0, 6, 3)
    return lambda y: lo + (H - lo) * np.maximum(1 - smooth(a - side, a + side, y), smooth(b - side, b + side, y)) + (1 - np.maximum(1 - smooth(a - side, a + side, y), smooth(b - side, b + side, y))) * .10 * (np.sin(17 * y + ph[0]) + .7 * np.sin(31 * y + ph[1])) * np.minimum(1, lo)
def face(T, H, sx=1, foot=1.12, bow=0.03):
    """The front (or back) of a run as a body to grow plates on: p up, q along the wall in metres."""
    return body(lambda p, q: np.stack(np.broadcast_arrays(sx * T / 2 * (foot - (foot - .94) * np.asarray(p, float)) - sx * .02, np.asarray(q, float) * 1.0, H * np.asarray(p, float)), -1), (0, 0, H * .5))
def deck(T, H): return body(lambda p, q: np.stack(np.broadcast_arrays(T / 2 * np.asarray(p, float), np.asarray(q, float), H + 0 * np.asarray(p, float)), -1), (0, 0, 0))
def nubs(s, name, spots, looks, mat=None, **kw): horns(s, spots, looks, name, mat=mat or S.horn(k=1.3), split=0, dens=1.1, keep=False, **kw)

def rubble(s, mats, H, T, looks, n, seed, out_, r0=.35):
    """Broken plates thrown to the outside and lying in the bite."""
    F = face(T, max(H, 1.0)); g = np.random.default_rng(seed)
    for j, m in enumerate(mats):
        I = []
        for i in range(n):
            p0 = g.uniform(.1, .5); q = plate(F, p0, p0 + g.uniform(.22, .32), -.2, g.uniform(.05, .18), thick=.07, seed=seed + i + 9 * j, wave=.02, keel=.02); cut = [(None, jag(i + seed, .75, .14)), (jag(i + seed, .28, .14), None)][i % 2]
            I.append((lay(q, seed * 7 + i + 31 * j, to=(out_ * (r0 + .30 * ((i * 2 + j) % 3)) * (1 if (i + j) % 3 else -.6), g.uniform(-.34, .34)), tilt=g.uniform(8, 34), sink=.05, flat=True), looks, cut))
        s.add(f'bits{seed}_{j}', I[0][0], m, looks, insts=I[1:], cut=I[0][2], dens=.9)

def resin_ridge():
    s = S.Structure('resin-ridge', 'wall', far=.8); s.names = NAMES; H, T = 1.0, .76; RM = S.resin_mat(.12); CR = S.crack(RM, 4, size=.32, wide=.010, seep=.25)
    s.add('ridge', hump(T, H, seed=1, sq=2.7), RM, 'A', keep=True, umin=5, insts=[(hump(T, H, seed=2, sq=2.7), 'B'), (hump(T, H, seed=3, sq=2.7), 'C'), (hump(T, H, -.25, .25, seed=4, sq=2.7), 'H')], dens=1.0)
    s.add('hurt', hump(T, H, seed=1, sq=2.7), CR, 'K', keep=True, umin=5, insts=[(hump(T, H, top=lambda y: H - .20 * np.minimum(smooth(-.5, -.38, y), smooth(.5, .38, y)) * (1 + .5 * np.sin(19 * y) + .3 * np.sin(41 * y + 1)), amp=.05, seed=2, sq=3.4), 'T'), (hump(T, H, top=bite(H, .42, -.24, .26, 3), amp=.05, seed=3, sq=2.9), 'G'), (hump(T, H, top=bite(H * .58, .10, -.34, .34, 4, .14), amp=.04, seed=5, sq=2.9), 'X')], dens=1.0)
    # poured buttresses that hide each joint, on the front and over the top; the next tile starts under it
    def runner(y, w, h, x=1.0): return sweep(Path([(x * T * .66, y, -.3), (x * T * .56, y, h * .35), (x * T * .44, y, h * .82), (x * T * .10, y, h * 1.06), (-x * T * .30, y, h * .97)], (0, 1, 0)), [(0, 0), (.01, w * 1.5), (.3, w * 1.15), (.7, w), (.93, w * .7), (1, 0)], ry=1.0, xs=lambda a, t: 1 + .10 * np.sin(3 * a + 11 * t + y * 9))
    s.add('runner', runner(.5, .105, H), RM, 'ABCKTG', insts=[(runner(.25, .10, H), 'H'), (runner(-.5, .10, H, -1), 'ABCKTG'), (runner(-.16, .075, H * .8), 'A'), (runner(.12, .08, H * .72), 'B'), (runner(.10, .07, H * .85, -1), 'BC'), (runner(-.22, .08, H * .9), 'C'), (runner(.5, .11, H * .36), 'X'), (runner(-.5, .10, H * .36, -1), 'X')], dens=.8, split=0, imp=.6)
    # what the workers threw in: plates of dead beetles, bones, thorns
    F = face(T * 1.02, H); q = lambda p0, p1, a, b, sd, B=F: plate(B, p0, p1, a, b, thick=.05, lift=.0, curl=.06, wide=SHIELD, seed=sd, wave=.015)
    s.add('scute', q(.95, .22, -.42, -.05, 1), S.shell(k=1.4, team=lambda c: smooth(.42, .45, c.v) * (1 - smooth(.72, .75, c.v))), 'AKTG', insts=[(q(.92, .26, .02, .40, 2), 'B'), (q(.96, .3, -.16, .2, 3), 'C'), (q(.94, .25, -.2, .15, 4), 'H')], dens=1.2)
    s.add('scute2', q(.62, .02, .06, .36, 5), S.shell(k=1.4), 'AK', insts=[(q(.6, .02, -.40, -.1, 6), 'BG'), (q(.62, .03, .16, .44, 7), 'C'), (q(.8, .1, -.15, .2, 8, face(T * 1.02, H, -1)), 'ACKT')], dens=1.2)
    b = lambda y, h=.3, x=.10, dy=.06, r=.045: ((x, y, H - .08), (x + .10, y + dy, H + h), r, (.05, 0, 0))
    nubs(s, 'thorn', [(*b(-.30, .30), 'AK'), (*b(.04, .22, .16, -.05), 'AKB'), (*b(.30, .33, .06, .08), 'ABCK'), (*b(-.22, .34, .12), 'BC'), (*b(.06, .28, .1), 'CH'), (*b(-.14, .2, .16), 'H'), (*b(-.36, .24, .1), 'G'), (*b(-.30, .10), 'T', (None, jag(1, .4, .05))), (*b(.30, .10, .06), 'T', (None, jag(2, .5, .05)))], 'AK')
    nubs(s, 'side', [(V(.30, y, z), V(.62, y + d, z + .16), .045, (0, 0, .05), l) for y, z, d, l in ((-.1, .42, -.05, 'AK'), (.24, .62, .05, 'AKC'), (-.26, .5, 0, 'BC'), (.34, .34, .06, 'B'), (.02, .55, 0, 'H'), (-.38, .3, 0, 'GT'))], 'AK')
    rubble(s, [S.crack(RM, 6, size=.3), DARK], H, T, 'G', 3, 3, 1); rubble(s, [S.crack(RM, 8, size=.3), PLAIN], H, T, 'X', 4, 5, 1, .16)
    # posts
    po = lathe([(0, 1.24), (.16, 1.22), (.34, 1.08), (.43, .7), (.50, .2), (.54, -.1), (.5, -.35), (0, -.36)], n=2, rm=lobes(2, .05)); s.add('post', lumpy(po, .035, 3, 3, 3), RM, 'P', keep=True, umin=5, insts=[(lumpy(move(po, np.diag([.86, .86, 1.12])), .035, 3, 4, 3), 'E')], dens=.8)
    nubs(s, 'ring', [(polar(.40, a, .85 + .1 * (i % 2), 2), polar(.62, a, 1.30 + .12 * (i % 2), 2), .055, (0, 0, .03), 'PE') for i, a in enumerate(range(0, 360, 60))], 'PE'); horns(s, [(V(0, 0, 1.1), V(.12, 0, 2.05), .14, (.05, 0, 0))], 'E', 'beak', mat=S.horn(k=1.4), dens=1.0)
    s.add('pscute', plate(body(lambda p, a: polar(.52 - .10 * np.asarray(p), np.degrees(a), 1.1 * np.asarray(p), 2), (0, 0, .5)), .9, .15, -.55, .55, thick=.05, curl=.05, wide=SHIELD, seed=9), S.shell(k=1.4, team=lambda c: smooth(.42, .45, c.v) * (1 - smooth(.72, .75, c.v))), 'E', dens=1.0); return s

def chitin(level):
    three = level == 3; s = S.Structure('thorn-bulwark' if three else 'chitin-wall', 'wall', far=1.0); s.names = NAMES; H, T = (2.02, .96) if three else (1.57, .86); Hb = H - .05
    FL = S.meat(k=2.4, tone=('#3f1c26', '#8a4c4a'), fold=26); FX = S.crack(FL, 6, size=.4, wide=.012, seep=.22)
    kw = dict(amp=.03, flat=1.0, sq=7.0); tb = lambda y: Hb - .22 * np.minimum(smooth(-.5, -.40, y), smooth(.5, .40, y)) * (1 + .4 * np.sin(23 * y) + .3 * np.sin(47 * y))
    s.add('flesh', hump(T, Hb, seed=1, **kw), FL, 'A', keep=True, umin=5, insts=[(hump(T, Hb, seed=2, **kw), 'B'), (hump(T, Hb, seed=3, **kw), 'C'), (hump(T, Hb, -.25, .25, seed=4, **kw), 'H'), (hump(T, Hb, seed=1, **kw), 'K')], dens=.75, imp=.6)
    kx = dict(amp=.06, sq=4.5); s.add('burst', hump(T, Hb, top=bite(Hb, H * .42, -.22, .24, 3), seed=3, **kx), FX, 'G', keep=True, umin=5, insts=[(hump(T, Hb, top=bite(Hb * .50, .10, -.36, .37, 4, .13), seed=5, **kx), 'X'), (hump(T, Hb, top=tb, seed=2, **kx), 'T')], dens=.75, imp=.9)
    F, Bk = face(T, H), face(T, H, -1); TM = S.shell(k=1.7, team=lambda c: smooth(.40, .43, c.v) * (1 - smooth(.66, .69, c.v))); P2 = S.shell(k=1.7); P3 = S.shell(k=1.9, tone=None) if False else DARK
    def pl(B, p0, p1, a, b, sd, th=.07, **k): return plate(B, p0, p1, a, b, thick=th, lift=.02, side=.03, seed=sd, wave=.012, **{**dict(curl=.05, keel=.03, wide=lambda x: 1.02 - .16 * smooth(.62, 1, x)), **k})
    # the front: tall plates hung from the top like roof tiles, each lapping the next; the last laps the joint
    rows = [(.98, .46), (.56, .02)] if three else [(.98, .30), (.44, .02)]
    cols = {'A': [(-.56, -.10), (-.12, .26), (.22, .57)], 'B': [(-.56, -.22), (-.24, .16), (.12, .57)], 'C': [(-.56, .02), (-.02, .57)], 'H': [(-.30, .04), (0, .32)]}
    TI, PI, LI = [], [], []; g = np.random.default_rng(level)
    for v, cs in cols.items():
        l = v + ('K' if v == 'A' else '')
        for i, (a, b) in enumerate(cs):
            ch = [1, 0, 1, 0][i + (v == 'B')] == 1 if v != 'H' else i == 0; e = g.uniform(-.03, .03); (TI if ch else PI).append((pl(F, rows[0][0], rows[0][1] + e, a, b, i + 7 * len(v) + ord(v)), v)); LI.append((pl(F, rows[1][0], rows[1][1], a, b, i + 3 + ord(v), th=.06), v))
    for (I, nm, m) in ((TI, 'plateT', TM), (PI, 'plateP', P2), (LI, 'plateL', DARK)): s.add(nm, I[0][0], m, I[0][1], insts=I[1:], dens=1.0)
    # the same plates of run A, hurt: cracked through, chipped, snapped or gone
    A = cols['A']; X = [pl(F, *rows[0], *A[i], 70 + i) for i in range(3)]; Y = [pl(F, *rows[1], *A[i], 80 + i, th=.06) for i in range(3)]
    s.add('plateX', X[0], S.crack(TM, 3, size=.34, wide=.010, seep=.22), 'K', insts=[(X[2], 'K', (None, jag(2, .62, .14))), (X[0], 'T', (jag(4, .30, .12), None)), (X[2], 'T', (jag(5, .22, .10), None)), (X[0], 'G', (jag(6, .12, .08), None)), (X[2], 'G', (jag(7, .55, .16), None))], dens=1.0)
    s.add('plateY', X[1], S.crack(P2, 5, size=.34, wide=.010, seep=.22), 'K', insts=[(X[1], 'T', (jag(8, .42, .12), None))] + [(Y[i], 'KTG') for i in (0, 2)] + [(Y[1], 'K', (jag(1, .3, .1), None)), (Y[1], 'T')] + [(Y[0], 'X', (jag(2, .62, .14), None)), (Y[2], 'X', (jag(3, .70, .12), None))], dens=1.0)
    # the inside: bone ribs over wet flesh, clear of the men behind the wall
    rib = lambda y, h=1.0, w=.055: sweep(Path([(-T * .60, y, -.3), (-T * .57, y, .3), (-T * .51, y, H * .6 * h), (-T * .44, y, (H - .10) * h)], (0, 1, 0)), [(0, 0), (.01, w * 1.3), (.5, w), (.95, w * .8), (1, 0)], ry=1.3)
    ys = (-.36, -.06, .24, .50); s.add('rib', rib(ys[0]), S.horn(k=1.5, tip_at=2), 'ABCKT', insts=[(rib(y), 'ABCKTG' if y == .5 else 'ABCKT') for y in ys[1:]] + [(rib(-.10), 'H'), (rib(.25), 'H'), (rib(-.36, .7), 'G'), (rib(.5, .3), 'X'), (rib(-.36, .28), 'X')], dens=.8, split=0, imp=.7, umin=4)
    # the deck men stand on: flat scutes at exactly the coping height, laid across, no step at the joint
    DK = body(lambda p, q: np.stack(np.broadcast_arrays((T / 2 + .035) * np.asarray(p, float), np.asarray(q, float), H - .012 + 0 * np.asarray(p, float)), -1), (0, 0, 0)); dp = lambda a, b, sd: plate(DK, 1, -1, a, b, thick=.055, lift=-.02, side=.006, keel=0, wave=.008, seed=sd, curl=0, edge=.03)
    dk = [(-.52, -.17), (-.19, .17), (.15, .52)]; s.add('deck', dp(*dk[0], 1), S.shell(k=1.8), 'ABCK', insts=[(dp(*dk[1], 2), 'ABC'), (dp(*dk[2], 3), 'ABCK'), (dp(-.27, .02, 4), 'H'), (dp(0, .27, 5), 'H'), (dp(*dk[1], 2), 'K', (jag(3, .3, .1), None)), (dp(-.52, -.30, 6), 'G'), (dp(.36, .52, 7), 'G')], dens=.85)
    # a low lip outside; level three stands thorns on it and more out of the face
    hh = .30 if three else .13; r = .042 if three else .034; sp = lambda y, k=1.0, d=0.0: (V(T / 2 + .01, y, H - .06), V(T / 2 + .06 + .05 * three, y + d, H + hh * k), r, (.03, 0, 0)); E = []
    for v, Y_ in (('AK', (-.40, -.20, .0, .20, .40)), ('B', (-.42, -.25, -.08, .12, .28, .44)), ('C', (-.38, -.14, .06, .24, .42)), ('H', (-.16, .0, .16))): E += [(*sp(y, .72 + .28 * ((i * 7 + ord(v[0])) % 5) / 4, .02 * (-1) ** i), v) for i, y in enumerate(Y_)]
    E += [(*sp(-.42, .8), 'G'), (*sp(.42, .9), 'G')]; nubs(s, 'lip', E, 'AK')
    if three:
        O = [(-.33, 1.42, .34, 'AK'), (.07, 1.30, .40, 'AK'), (.39, 1.46, .32, 'AK'), (-.12, .72, .36, 'AK'), (.27, .66, .32, 'AK'), (-.38, 1.36, .4, 'B'), (-.02, 1.45, .32, 'B'), (.32, 1.32, .38, 'B'), (.14, .7, .38, 'B'), (-.26, .74, .3, 'B'), (-.27, 1.40, .42, 'C'), (.27, 1.40, .36, 'C'), (.02, .78, .4, 'C'), (-.10, 1.40, .38, 'H'), (.12, .74, .34, 'H'), (-.36, .70, .34, 'TG'), (.36, .66, .30, 'TG'), (.05, .72, .3, 'T')]
        sf = lambda y, z, L: (V(T / 2 - .05, y, z), V(T / 2 + .06 + L, y + .05 * np.sin(9 * y), z + L * .55), .062, (0, 0, -.06)); O = [(*sf(y, z, L), l) for y, z, L, l in O] + [(*sf(.07, 1.30, .4), 'T', (None, jag(1, .35, .06)))]
        horns(s, O, 'AK', 'thorn', mat=S.horn(k=1.6), split=0, dens=1.0)
    rubble(s, [S.crack(P2, 6, size=.3), S.crack(TM, 7, size=.3)], H, T, 'G', 2, 3, 1); rubble(s, [S.crack(P2, 8, size=.3), S.crack(TM, 9, size=.3)], H, T, 'X', 4, 5, 1, .12)
    # posts: a stack of collars flush with the deck, so men walk over a joint; the end post rises above it
    R = T / 2 + .10; pb = lathe([(0, H - .006), (R * .86, H - .008), (R * .94, H - .05), (R, H * .5), (R * 1.08, .2), (R * 1.10, -.1), (R, -.35), (0, -.36)], n=2, rm=lobes(2, .015), soft=False); s.add('core', pb, S.shell(k=2.0), 'PE', keep=True, umin=5, dens=.7)
    PB = body(lambda p, a: polar(R * (1.10 - .16 * np.asarray(p)), np.degrees(a), (H - .03) * np.asarray(p), 2), (0, 0, H * .5)); I = [plate(PB, .985, .40, D(a - 34), D(a + 34), thick=.06, lift=.01, side=.02, curl=.05, wide=SHIELD, seed=int(a), wave=.01) for a in range(0, 360, 60)]
    s.add('postT', I[0], TM, 'PE', insts=[(x, 'PE') for x in I[2::2]], dens=.9); s.add('postP', I[1], P2, 'PE', insts=[(x, 'PE') for x in I[3::2]], dens=.9)
    if three: horns(s, [(polar(R * .95, a, .75, 2), polar(R + .36, a, .98, 2), .065, (0, 0, -.05), 'PE') for a in range(30, 390, 60)], 'PE', 'pthorn', mat=S.horn(k=1.6), split=0)
    h = H + (1.35 if three else .95); horns(s, [(polar(R * .72, a, H - .15, 2), polar(R * .30, a + 12, h * (1 if i % 2 else .88), 2), .11, tuple(polar(.16, a, 0, 2)), 'E') for i, a in enumerate(range(0, 360, 72 if three else 90))], 'E', 'crown', mat=S.horn(k=1.8), dens=1.0)
    s.add('lamp', lumpy(ovoid((0, 0, H + .30), .20, .52), .01, 5, 2), S.film_mat(tone=('#5f7a1c', '#cdea70'), light=.7, cell=.2), 'E', dens=1.0); return s

ALL = {'resin-ridge': resin_ridge, 'chitin-wall': lambda: chitin(2), 'thorn-bulwark': lambda: chitin(3)}
def build(n): return ALL[n]()
if __name__ == '__main__':
    for k in sys.argv[3:] or ALL: build(k).build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 2048)
