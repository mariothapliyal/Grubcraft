"""The Brood gates, 1 x 3: Maw Gate and Chitin Maw. The wall line lies along y while modelling, the outside looks to +x, the
way through runs along x. Nothing stands in |y| < 1.42 from the floor (.17) to 1.80. The door leaf is its own model
(NAME_leaf): hinge at the origin, lying along +y, two-faced; the game hangs it twice.
    gates.py OUT [size] [name ...]"""
import sys
from brood_parts import *
from halls import TEAM, PLAIN, DARK, idx
from walls import hump
from walls import bite, face, nubs
D = np.radians; LOOK = dict(S.LOOKS, L='_leaf')

def beam(T, z0, z1, y0, y1, sq=5.0, amp=.0, seed=0):
    """A closed bar lying along y with a rounded square section."""
    def f(u, v):
        u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float)); a = 2 * np.pi * u; r = squircle(a, sq); k = np.minimum(smooth(0, .03, v), smooth(0, .03, 1 - v)); y = y0 + (y1 - y0) * clamp((v - .03) / .94)
        P = np.stack([T / 2 * r * np.cos(a) * k, y, (z0 + z1) / 2 + (z1 - z0) / 2 * r * np.sin(a) * k], -1); return P + (amp * k * noise(P + seed, 3, 4, 3))[..., None] * V(1, 0, .3) if amp else P
    return f

def leaf(s, hinge):
    """The door leaf: lapping chitin slats on a resin hinge, a lime seam down the free edge. Both faces alike."""
    n = 5; z = np.linspace(.17, 1.77, n + 1); at = lambda f: move(f, t=(hinge, -1.47, 0)); F = [beam(.098 - .012 * (i % 2), max(.172, z[i] - .06), min(1.768, z[i + 1] + .015), .05, 1.44 - .025 * (i % 2), sq=2.6) for i in range(n)]
    rim = lambda m: (lambda c: _rim(m(c), c)); 
    def _rim(r, c):
        g = smooth(.80, .95, np.abs(c.P[..., 1] - .745) / .70); r['col'] = mix(r['col'], S.srgb('#c98a2c') * .8, g * .6); return r
    T = [0, 2, 4]; s.add('leafA', F[0], rim(S.shell(k=1.6)), 'L', insts=[(F[2], 'L'), (F[4], 'L')] + [(at(F[i]), '3') for i in T], dens=1.0, split=0)
    s.add('leafB', F[1], rim(S.shell(k=1.6, team=lambda c: smooth(.10, .14, c.v) * (1 - smooth(.86, .90, c.v)))), 'L', insts=[(F[3], 'L')] + [(at(F[i]), '3') for i in (1, 3)], dens=1.0, split=0)
    col = sweep(Path([(0, .05, .17), (0, .05, 1.77)], (1, 0, 0), straight=True), [(0, 0), (.004, .045), (.2, .049), (.5, .042), (.8, .049), (.996, .045), (1, 0)]); s.add('leafpin', col, S.resin_mat(.1), 'L', insts=[(at(col), '3')], dens=1.0, split=0, imp=1.5)
    sm = sweep(Path([(0, 1.445, .20), (0, 1.447, 1.74)], (1, 0, 0), straight=True), [(0, 0), (.004, .02), (.25, .024), (.5, .018), (.75, .024), (.996, .02), (1, 0)]); G = S.film_mat(tone=('#5f7a1c', '#cdea70'), light=.6, cell=.12); s.add('leafseam', sm, G, 'L', insts=[(at(sm), '3')], dens=1.0, split=0)
    bones = [sweep(Path([(x * .043, .07, zz), (x * .050, .75, zz + .02), (x * .043, 1.40, zz - .01)], (0, 0, 1)), [(0, 0), (.004, .016), (.5, .011), (.99, .006), (1, 0)], rx=.45) for x in (-1, 1) for zz in (.52, .84, 1.16, 1.48)]
    s.add('leafrib', bones[0], S.horn(k=1.4, tip_at=2), 'L', insts=[(b, 'L') for b in bones[1:]] + [(at(b), '3') for b in bones], dens=1.0, split=0, imp=.8); s.budgets['L'] = S.BUDGET['leaf']; s.extra['leaf_hinge_x'] = hinge

def base(s, up):
    f = '34D' if up else '1234D'
    s.add('sill', beam(.96, -.28, .055, -1.55, 1.55, amp=.02), S.hue(S.meat(k=3, tone=('#3a1a24', '#8a4a50'), fold=30, amp=.003, wet=.8), (.85, .8, .8), .08), f, dens=.5, imp=.4, split=0)
    roots(s, [(x, y, h) for x, y, h in ((.42, 1.665, 2), (.42, -1.665, -2), (-.42, 1.665, 178), (-.42, -1.665, 182))], f, r=.026, reach=.26)
def arch(sy, x=0.0, y=1.72, top=2.75, tip=2.32, lean=.07, end=.05):
    return Path([(x, sy * y, -.10), (x, sy * y, .9), (x, sy * y, 1.75), (x + lean * .5, sy * (y - .16), 2.25), (x + lean, sy * (y - .75), top - .16), (x + lean, sy * (y * .30 + end), tip + .16), (x + lean, sy * end, tip)], (1, 0, 0))
def far(P): return P

def maw():
    s = S.Structure('maw-gate', 'gate', far=1.0); s.names = LOOK; base(s, False); HX = -.29; J, C, T, TT = [], [], [], []
    for k, sy in enumerate((-1, 1)):
        # the mound each jaw grows from: resin and flesh, clear of the way through
        m = move(lathe([(0, .66), (.12, .64), (.24, .52), (.36, .28), (.44, .05), (.46, -.2), (0, -.25)], n=2.4, rm=lobes(3 + k, .03)), np.diag([1.0, .46, 1.0]), (0, sy * 1.69, 0)); s.add(f'mound{k}', lumpy(m, .012, 5, k, 2), S.meat(k=2.2, tone=('#45202a', '#9a5a56'), fold=36), '1234D', dens=.9)
        p = arch(sy); rr = lambda t: .200 * (1 - t) ** .72 + .012
        J.append(sweep(p, [(0, 0), (.005, .19)] + [(t, rr(t)) for t in (.1, .25, .4, .5, .6, .7, .8, .9, .97)] + [(1, 0)], xs=lambda a, t: 1 + .10 * np.maximum(0, -np.cos(a)) ** 4))
        n = 7; e = np.linspace(.12, .72, n + 1)      # armour rings up the jaw
        for i in range(n): C.append((sleeve(p, [(0, rr(e[i]) * 1.02), (.25, rr(e[i]) * 1.10), (.75, rr(e[i + 1]) * 1.12), (1, rr(e[i + 1]) * 1.24)], e[i], e[i + 1] + .008, lip=.018, depth=.04, xs=lambda A, t: 1 + .02 * np.sin(5 * A)), '34D' if i < 4 else '4D', i, sy))
        # teeth on the inner edge above the doorway, a last fang at each tip
        for t in (.60, .67, .74, .81, .88, .94): q, d = p.at(np.array(t))[0], p.at(np.array(min(1, t + .02)))[0] - p.at(np.array(t - .02))[0]; d = unit(d); dn = V(0, sy * d[2] * sy * sy, 0); nrm = unit(np.cross(d, V(1, 0, 0)) * (1 if np.cross(d, V(1, 0, 0))[2] < 0 else -1)); TT.append((q + nrm * rr(t) * .6, q + nrm * (rr(t) + .20 + .10 * (1 - abs(t - .8) * 3)), .042, (0, 0, 0), ('4' if sy < 0 else '4D') if t > .65 else '34D'))
    H = S.shell(k=1.8); s.add('jaw', J[0], S.horn(k=2.0, tip_at=.97), '4', insts=[(J[1], '4D'), (J[0], '3D', (None, jag(3, .60, .05))), (J[1], '3', (None, jag(4, .62, .05)))], keep=True, umin=5, split=2, dens=1.0, imp=1.5)
    A = [(c[0], c[1]) for c in C if c[2] % 3 != 1]; B = [(c[0], c[1]) for c in C if c[2] % 3 == 1]; A = [(f, l if not (i == 4) else l.replace('D', '')) for i, (f, l) in enumerate(A)]
    s.add('ring', A[0][0], H, A[0][1], insts=A[1:], dens=1.0, keep=True, umin=5, split=1); s.add('ringT', B[0][0], S.shell(k=1.6, team=lambda c: smooth(.26, .30, c.v) * (1 - smooth(.64, .68, c.v))), B[0][1], insts=B[1:], dens=1.0, keep=True, umin=5, split=1); nubs(s, 'tooth', TT, '4D', mat=S.horn(k=1.2))
    # shield plates round the outside of each mound, horns standing out of them
    PL = []
    for sy in (-1, 1):
        MB = body(lambda p, a, sy=sy: np.stack(np.broadcast_arrays((.52 - .20 * np.asarray(p)) * np.cos(a), sy * 1.72 + (.27 - .06 * np.asarray(p)) * np.sin(a), .80 * np.asarray(p)), -1), (0, sy * 1.72, .3)); PL += [(plate(MB, 1.0, .02, D(a - 40), D(a + 40), thick=.055, lift=.015, side=.0, curl=.03, wide=SHIELD, seed=int(a) + 5, wave=.012, keel=.03), a) for a in (0, 180)] + [(plate(MB, .72, .0, D(sy * 90 + a - 24), D(sy * 90 + a + 24), thick=.045, lift=-.035, curl=.0, wide=SHIELD, seed=int(a) + 95, wave=.012), 90) for a in (-32, 32)]
    fr = [x for x, a in PL if a != 90]; sd = [x for x, a in PL if a == 90]
    s.add('shieldT', fr[0], TEAM(.40, .70, 1.7), '34D', insts=[(x, '34D') for x in fr[1:3]] + [(fr[3], '34')], dens=1.0); s.add('shieldX', fr[3], S.crack(TEAM(.40, .70, 1.7), 3, size=.3, seep=.35), 'D', dens=.9, cut=(None, jag(4, .7, .12))); s.add('shieldP', sd[0], PLAIN, '34D', insts=[(x, '34D') for x in sd[1:]], dens=.9)
    horns(s, [(V(x * .38, sy * 1.74, .55), V(x * .72, sy * 1.80, 1.35 if x > 0 else 1.05), .075, (x * .10, 0, -.06), '34D') for sy in (-1, 1) for x in (1, -1)], '34D', 'tusk', mat=S.horn(k=1.6), split=1)
    eggs(s, [(V(x, sy * (1.64 + .10 * j), .60 - .05 * j), .062, (x, 0, .8)) for sy in (-1, 1) for j, x in enumerate((.16, -.18, .24))], '34D', 'egg')
    # growing: stage 1 a heap of eggs under resin on both mounds and pegs of root; stage 2 the jaws soft in cocoons
    eggs(s, clutch((0, -1.72, .55), .075, 5, 2, spread=.7) + clutch((0, 1.72, .55), .075, 5, 3, spread=.7), '1', 'spawn')
    CO = S.film_mat(cell=.32); co = [sweep(arch(sy), [(0, 0), (.02, .20), (.2, .25), (.45, .21), (.62, .15), (.66, .06), (.665, 0)]) for sy in (-1, 1)]; ct = [sweep(arch(sy), [(.55, 0), (.555, .10), (.64, .17), (.78, .15), (.92, .09), (.99, .04), (1, 0)]) for sy in (-1, 1)]
    s.add('cocoon', lumpy(co[0], .015, 5, 1, 2), CO, '2', insts=[(lumpy(co[1], .015, 5, 2, 2), '2')], dens=.9); s.add('tipfilm', lumpy(ct[0], .012, 5, 3, 2), CO, '3', insts=[(lumpy(ct[1], .012, 5, 4, 2), '3')], dens=.9)
    hp = [sleeve(arch(sy), [(0, .235 - .12 * (t - .15)), (1, .255 - .12 * (t - .15))], t, t + .03, lip=.02, depth=.02) for sy in (-1, 1) for t in (.14, .27, .40)]; s.add('hoop', hp[0], H, '2', insts=[(x, '2') for x in hp[1:]], dens=.8)
    leaf(s, HX)
    for k, sy in enumerate((-1, 1)): wreck(s, dome(.40, .75, .34, y0=sy * 1.62), TEAM(k=1.6), 21 + k, n=3, height=.5, name=f'wreck{k}', dens=.7, spill=k == 0)
    q = idx(s, 'jaw'); q.insts += [S.Inst(lay(J[0], 3, (.30, -.75), 7, flat=True), 'R', (jag(5, .62, .04), None)), S.Inst(lay(J[1], 5, (-.20, 1.05), 7, flat=True), 'R', (jag(6, .30, .04), jag(7, .62, .04)))]; q = idx(s, 'ring'); q.insts += [S.Inst(lay(A[i][0], i, to, 70), 'R') for i, to in ((1, (.5, 1.2)), (6, (-.45, -1.2)))]
    return s

def chitin_maw():
    s = S.Structure('chitin-maw', 'gate', far=1.1); s.names = LOOK; base(s, True); HX = -.53; FL = S.meat(k=2.4, tone=('#3f1c26', '#8a4c4a'), fold=26); DZ = 2.0
    pr = [hump(.86, 1.88, sy * 1.67 - .24, sy * 1.67 + .24, seed=k + 2, sq=6.0, amp=.02, flat=1.0) for k, sy in enumerate((-1, 1))]; s.add('pier', pr[0], FL, '34D', insts=[(pr[1], '34D')], dens=.8, keep=True, umin=5, imp=.8)
    # the throat's roof carries the way over the gate: the two halves meet in a sealed seam
    rf = [beam(.90, 1.812, DZ - .03, -1.90, .02, sq=7), beam(.90, 1.812, DZ - .03, -.02, 1.90, sq=7)]; s.add('roof', rf[0], S.meat(k=2.0, tone=('#5a2030', '#a8625e'), fold=40), '34D', insts=[(rf[1], '4D')], dens=.8, keep=True, umin=5)
    DK = body(lambda p, q: np.stack(np.broadcast_arrays(.475 * np.asarray(p, float), np.asarray(q, float), DZ - .012 + 0 * np.asarray(p, float)), -1), (0, 0, 0)); e = np.linspace(-1.90, 1.90, 9); dk = [plate(DK, 1, -1, e[i] - .012, e[i + 1] + .012, thick=.055, lift=-.02, side=.006, keel=0, wave=.006, seed=i, edge=.03) for i in range(8)]
    s.add('deck', dk[1], S.shell(k=1.8), '34D', insts=[(dk[i], '34D' if i < 4 else '4D') for i in (2, 3, 4, 6)] + [(dk[5], '4'), (dk[5], 'D', (jag(3, .30, .10), None))], dens=.9); s.add('deckT', dk[0], S.shell(k=1.6, team=lambda c: smooth(.06, .09, c.v) * (1 - smooth(.91, .94, c.v))), '34D', insts=[(dk[7], '4D')], dens=.9)
    s.add('skin', lumpy(beam(.98, 1.80, 2.06, .03, 1.86, sq=4), .012, 4, 3, 2), S.film_mat(cell=.35), '3', dens=.8)
    # armour on the piers, inside and out, lapping like the Chitin Wall
    pl = lambda x, sy, p0, p1, a, b, sd, th=.07: plate(body(lambda p, q: np.stack(np.broadcast_arrays(x * (.485 - .07 * np.asarray(p)), sy * 1.665 + np.asarray(q, float), DZ * np.asarray(p)), -1), (0, sy * 1.665, 1.0)), p0, p1, a, b, thick=th, lift=.0, side=.022, curl=.045, keel=.03, wide=lambda t: 1.0 - .30 * smooth(.6, 1, t), seed=sd, wave=.012)
    U = [pl(x, sy, .93, .40, -.232, .232, 3 + i) for i, (x, sy) in enumerate(((1, -1), (1, 1), (-1, -1), (-1, 1)))]; Lw = [pl(x, sy, .50, .0, -.232, .232, 13 + i, .06) for i, (x, sy) in enumerate(((1, -1), (1, 1), (-1, -1), (-1, 1)))]
    TM = S.shell(k=1.7, team=lambda c: smooth(.40, .43, c.v) * (1 - smooth(.66, .69, c.v))); s.add('plateU', U[0], TM, '34D', insts=[(U[1], '34'), (U[2], '34D'), (U[3], '34D')], dens=1.0); s.add('plateL', Lw[0], DARK, '34D', insts=[(x, '34D') for x in Lw[1:]], dens=.9); s.add('plateX', U[1], S.crack(TM, 3, size=.3, seep=.35), 'D', cut=(jag(6, .16, .06), jag(8, .72, .14)), dens=1.0)
    # the great jaws lie along the faces of the arch, tips meeting over the door; teeth stand between them, all above the way through
    JP = lambda x, sy: Path([(x * .56, sy * 1.69, .55), (x * .60, sy * 1.70, 1.25), (x * .60, sy * 1.725, 1.85), (x * .58, sy * 1.18, 2.13), (x * .57, sy * .60, 2.16), (x * .56, sy * .05, 1.99)], (1, 0, 0)); J = [sweep(JP(x, sy), [(0, 0), (.005, .10), (.12, .145), (.35, .135), (.55, .11), (.8, .07), (.96, .03), (1, 0)], rx=.8 if False else 1.0) for x in (1, -1) for sy in (-1, 1)]
    s.add('jaw', J[0], S.horn(k=2.0, tip_at=.97), '4D', insts=[(J[1], '4'), (J[1], 'D', (None, jag(3, .58, .05))), (J[2], '4D'), (J[3], '4D')] + [(J[i], '3', (None, jag(4 + i, .52, .05))) for i in (0, 2)], keep=True, umin=5, split=2, dens=1.0, imp=1.5)
    RG = [];
    for x in (1, -1):
        for sy in (-1, 1):
            p = JP(x, sy)
            for i, t in enumerate((.10, .24, .38, .52)): r = np.interp(t, [.0, .12, .35, .55, .8], [.12, .145, .135, .11, .07]); RG.append((sleeve(p, [(0, r * 1.0), (.3, r * 1.10), (1, r * 1.22)], t, t + .10, lip=.016, depth=.035), ('34D' if t < .4 else '4D') if not (x == 1 and sy == 1 and t > .5) else '4', i))
    a = [r[:2] for r in RG if r[2] != 1]; b = [r[:2] for r in RG if r[2] == 1]; s.add('ring', a[0][0], S.shell(k=1.7), a[0][1], insts=a[1:], dens=.9, keep=True, umin=5, split=0); s.add('ringT', b[0][0], S.shell(k=1.6, team=lambda c: smooth(.2, .25, c.v) * (1 - smooth(.62, .66, c.v))), b[0][1], insts=b[1:], dens=.9, keep=True, umin=5, split=0)
    # fangs on the faces hang to 1.82, low spines stand along both edges of the way over
    fg = [(V(x * .50, y, 2.02), V(x * .60, y * .985, 1.83), .038, (x * .03, 0, 0), '4D') for x in (1, -1) for y in np.linspace(-1.18, 1.18, 9)]; nubs(s, 'fang', fg, '4D', mat=S.horn(k=1.2))
    sp = [(V(x * .50, y, 1.93), V(x * .60, y + .03, 2.20 + .10 * (i % 2)), .038, (x * .03, 0, 0), '4D' if y > -.1 else '34D') for x in (1, -1) for i, y in enumerate(np.linspace(-1.35, 1.35, 11))]; nubs(s, 'spine', sp, '4D', mat=S.horn(k=1.3))
    horns(s, [(V(x * .50, sy * 1.70, 1.72), V(x * .78, sy * 1.76, 3.0 if x > 0 else 2.7), .10, (x * .16, 0, 0), '4D') for x in (1, -1) for sy in (-1, 1)], '4D', 'crown', mat=S.horn(k=1.8)); horns(s, [(V(.50, sy * 1.68, .62 + .0 * sy), V(.92, sy * 1.74, .92), .07, (0, 0, -.06), '34D') for sy in (-1, 1)], '34D', 'thorn', mat=S.horn(k=1.5), split=0)
    s.add('eye', lumpy(ovoid((.60, -1.665, 1.52), .085, .22), .004, 8, 1), S.film_mat(tone=('#5f7a1c', '#cdea70'), light=.8, cell=.14), '4D', insts=[(lumpy(ovoid((.60, 1.665, 1.52), .085, .22), .004, 8, 2), '4')], dens=1.2, split=0, imp=1.5)
    leaf(s, HX)
    for k, sy in enumerate((-1, 1)): wreck(s, dome(.46, .9, .40, y0=sy * 1.60), TEAM(k=1.6), 31 + k, n=4, height=.6, name=f'wreck{k}', dens=.7, spill=k == 0)
    q = idx(s, 'jaw'); q.insts += [S.Inst(lay(J[0], 3, (.35, -.70), 7, flat=True), 'R', (jag(5, .5, .04), None)), S.Inst(lay(J[1], 5, (-.15, .95), 7, flat=True), 'R', (None, jag(7, .55, .04)))]; q = idx(s, 'deck'); q.insts += [S.Inst(lay(dk[i], i, to, 14, flat=True), 'R') for i, to in ((2, (.1, -.35)), (4, (-.2, .5)))]; return s

def clear(s):
    """The way through: nothing in |y| < 1.42 between .17 and 1.80 but the leaves."""
    bad = {}; w = np.random.default_rng(0).dirichlet((1, 1, 1), 60); w = np.r_[w, np.eye(3)]
    for l in '4D':
        for lod in range(4):
            for m in s.mesh(l, lod):
                Q = np.einsum('kj,njd->nkd', w, m['P'][m['F']]).reshape(-1, 3); b = (np.abs(Q[:, 1]) < 1.42) & (Q[:, 2] > .17) & (Q[:, 2] < 1.80)
                if b.any(): bad[(l, lod, m['name'])] = (int(b.sum()), Q[b].min(0).round(2).tolist(), Q[b].max(0).round(2).tolist())
    return bad
ALL = {'maw-gate': maw, 'chitin-maw': chitin_maw}
def build(n): return ALL[n]()
if __name__ == '__main__':
    for k in sys.argv[3:] or ALL:
        s = build(k); s.build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 2048); b = clear(s); print('way through clear' if not b else f'BLOCKED {b}')
