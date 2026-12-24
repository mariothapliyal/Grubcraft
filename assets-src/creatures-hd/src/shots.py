"""Everything that flies: arrows, bolts, fire pots, rockets, stones, the Concord's bone shot, the Brood's harpoon and acid,
the Choir's shard. Each points the way it flies (glb +Z), its middle at the origin.

    python shots.py OUT_DIR"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from prop_kit import *
pr = Props('shots'); F = V(0, -1, 0)
SM = lambda m: scaled(m, .28); IR = SM(metal('#77767a', rust=.2, rough=.34)); TH = SM(cord(('#5a1f16', '#a04a30'))); WD = SM(wood(('#6b4a2a', '#b98f5a'), knots=False)); DK = SM(wood(('#2a1d14', '#5c4430'), knots=False))
def head(name, y, L, r, w, mat, flat=.35, barb=0.0):
    f = lathe(V(0, y, 0), V(0, y - L, 0), [(0, r), (.22, r * 1.05), (.30 - barb, w * (.9 if barb else .7)), (.42, w), (.75, w * .5), (1, .001)], xs=lambda a, t: 1 + 0 * a, ry=lambda t: np.interp(t, [0, .25, .42, 1], [1, 1, flat, flat])); k = f.kv; pr.add(name, f, [(8, k), (6, k[[0, 1, 3, 4, 6, 7]]), (4, k[[0, 1, 4, 7]]), (3, k[[0, 4, 7]])], mat, dens=3.0)
def fletch(name, y0, y1, h, mat, n=3, r=.01, th=.004, sweep_=.03, far=True):
    L = []
    for i in range(n):
        a = np.pi / 2 + 2 * np.pi * i / n; o = V(np.cos(a), 0, np.sin(a))
        Q = lambda s, t, o=o: (V(0, 1, 0) * (y0 + (y1 - y0) * s)[..., None] + o * (r * .6 + h * t * np.interp(s, [0, .25, .85, 1], [.05, .8, 1, .7]))[..., None] + V(0, 1, 0) * (sweep_ * t)[..., None]); L.append(cloth(Q, th))
    pr.add(name, L[0], [([0, .25, .5, .75, 1], [0, .25, .85, 1]), ([0, .5, 1], [0, .3, 1]), ([0, .5, 1], [0, 1]), ([0, .5, 1], [0, 1]) if far else None], mat, inst=L, dens=2.6)
def shaft(name, y0, y1, r, mat, r1=None, d=3): f = rod(V(0, y0, 0), V(0, y1, 0), r, r1, wob=.03); return pr.add(name, f, rod_lods(f, 8, 5, 4, d), mat, feat=ln(abs(y1 - y0) / .28), dens=2.0)
def bind(name, y, r, w, turns=5, mat=TH, n=8): f = coil(V(0, y, 0), F, r, w, turns); pr.add(name, f, [(n, f.kv), (5, f.kv[[0, 2, -3, -1]]), None, None], mat, dens=2.0)
def acid(c): n = noise(c.P, 9, 1, 4); n2 = noise(c.P, 26, 2, 3); k = clamp(.5 + .8 * n + .2 * n2); return out(c, n * .008 + n2 * .002, mix(srgb('#1f3a08'), srgb('#8fbf2c'), k), .08, emis=(.45 * k ** 2)[..., None] * srgb('#9ad83a'))
# arrow, .70 long
pr.look(); s = shaft('Shaft', .34, -.28, .0095, WD); head('Head', -.265, .085, .0095, .017, IR); fletch('Feathers', .315, .16, .034, SM(plume()), r=.0095); bind('Bind', -.262, .0105, .022, 5); bind('Bind2', .152, .0105, .016, 4)
f = rod(V(0, .335, 0), V(0, .35, 0), .013); pr.add('Nock', f, [(6, f.kv), (5, f.kv[[0, 1, -2, -1]]), None, None], SM(lacquer('#7a1f16')), dens=2)
pr.look('fire-arrow')
for p in list(pr.parts):
    if p.name in ('Shaft', 'Feathers', 'Nock', 'Bind2', 'Head'): pr.again(p, which=range(len(p.inst)))
f = lathe(V(0, -.14, 0), V(0, -.27, 0), [(0, .011), (.12, .026), (.35, .036), (.65, .036), (.9, .024), (1, .012)], xs=lambda a, t: 1 + .10 * np.sin(3 * a + 25 * t)); pr.add('Rag', f, [(9, np.linspace(0, 1, 9)), (6, f.kv), (4, f.kv[[0, 2, 5, 7]]), (4, f.kv[[0, 3, 7]])], SM(ember()), dens=2.2)
# crossbow bolt (the Concord): short, thick, brass and bone
pr.look('crossbow-bolt'); shaft('BoltS', .22, -.15, .0125, DK, .015); head('BoltH', -.135, .10, .016, .021, IR, flat=1.0); fletch('BoltV', .205, .06, .034, SM(bone(moss=0)), n=2, r=.0125, th=.006); bind('BoltB', -.13, .017, .022, 3, SM(metal('#a8803c', rust=.1)))
# ballista bolt, 1.7 long
pr.look('ballista-bolt'); DB = scaled(wood(('#2c1e13', '#6d4d30')), .5); f = rod(V(0, .83, 0), V(0, -.62, 0), .036, .044, wob=.02, n=7); pr.add('BalS', f, rod_lods(f, 12, 8, 5, 4), DB, feat=ln(3))
f = lathe(V(0, -.50, 0), V(0, -.88, 0), [(0, .047), (.03, .056), (.08, .056), (.12, .049), (.40, .046), (.50, .080), (.62, .076), (.82, .040), (1, .002)], ry=lambda t: np.interp(t, [0, .4, .55, 1], [1, 1, .38, .5])); k = f.kv; pr.add('BalH', f, [(12, k), (8, k[[0, 1, 3, 5, 6, 7, 8, 9, 10]]), (6, k[[0, 1, 5, 6, 8, 10]]), (4, k[[0, 1, 6, 10]])], scaled(metal('#68676a', rust=.35), .5), dens=1.4)
fletch('BalV', .80, .42, .10, DB, n=3, r=.036, th=.014, sweep_=.05)
for i, y in enumerate((.38, .02, -.36)): f = rod(V(0, y + .025, 0), V(0, y - .025, 0), .046 + .002 * i); pr.add(f'BalBand{i}', f, [(12, f.kv), (8, f.kv[[0, 1, 2, -3, -2, -1]]), (5, f.kv[[0, 1, -2, -1]]), None], scaled(metal('#4d4b4a', rust=.5), .5))
# fire pot: two clay halves, corded, a burning fuse
pr.look('fire-pot'); f = blob((0, 0, 0), .20, None, lambda p: 1 + .05 * np.exp(-(p[..., 2] / .05) ** 2) + .012 * np.sin(5 * p[..., 0] + 3 * p[..., 1]))
def clay(c): n1 = noise(c.P, 8, 1, 4); n2 = noise(c.P, 40, 2, 3); rg = np.sin(c.P[..., 2] * 260 + 2 * n1); gl = smooth(.05, -.06, c.P[..., 2] + .05 * n1); return out(c, rg * .0010 + n2 * .0012, mix(mix(srgb('#5a3420'), srgb('#9a6442'), clamp(.5 + .35 * n1 + .15 * n2)), srgb('#241510'), gl * .75), mix(.78, .28, gl))
pr.add('Pot', f, [(20, [0, .08, .2, .32, .42, .47, .5, .53, .58, .68, .8, .92, 1]), (12, [0, .12, .3, .45, .5, .55, .7, .88, 1]), (8, [0, .2, .42, .5, .58, .8, 1]), (5, [0, .3, .7, 1])], clay)
L = [sweep(Path([(0.207 * np.cos(q) * np.cos(b), .207 * np.sin(q) * np.cos(b), .207 * np.sin(b)) for b in np.linspace(-1.5, 1.5, 9)], up=(np.sin(q), -np.cos(q), 0)), [(0, 0), (0, .010), (.25, .012), (.5, .017), (.75, .012), (1, .010), (1, 0)]) for q in np.radians((20, 110, 200, 290))]; k = np.linspace(0, 1, 13); pr.add('Net', L[0], [(6, k), (4, k[::2]), (3, k[::4]), None], SM(cord()), inst=L, feat=ln(2), dens=1.4)
f = lathe(V(0, 0, .185), V(0, 0, .25), [(0, .045), (.5, .040), (1, .034)]); pr.add('Neck', f, [(10, f.kv), (7, f.kv), (4, f.kv[[0, 1, 3, 4]]), None], SM(cord()), dens=1.4)
f = spike((0, 0, .24), (.03, .02, .34), .018, bend=(.15, 0, 0), sink=.02, tip_r=.008); pr.add('Fuse', f, [(7, skn(f, [.3, .6, .85])), (5, skn(f, [.5])), (4, skn(f, [])), (3, skn(f, []))], SM(ember(lit=1.4)), dens=2)
# rocket: a paper-wrapped tube on a bamboo stick
pr.look('rocket'); ST = SM(bamboo(nodes=5)); f = rod(V(0, .62, -.045), V(0, -.42, -.045), .011, .012); pr.add('Stick', f, rod_lods(f, 7, 5, 4, 3), ST, dens=1.6)
f = lathe(V(0, .06, 0), V(0, -.42, 0), [(0, .020), (0, .038), (.04, .042), (.5, .042), (.96, .042), (1, .038)]); fr = lambda u, v: dict(sx=u * .5, ty=v)
def paper(c): n = noise(c.P, 12, 1, 4); w = np.mod(c.v * 7 + c.u, 1); e = smooth(.0, .05, w) * smooth(1, .97, w); t = smooth(.60, .62, c.v) * smooth(.88, .86, c.v); return out(c, e * .0016 + n * .0008, mix(mix(srgb('#8a6b3c'), srgb('#d3b87e'), clamp(.55 + .3 * n)) * (.65 + .35 * e)[..., None], np.ones(3) * .6 * (.9 + .15 * n)[..., None], t), .8, 0, t)
k = f.kv; pr.add('Tube', f, [(12, k), (8, k[[0, 1, 2, 4, 6, 7]]), (5, k[[0, 2, 6, 7]]), (4, k[[0, 2, 7]])], paper, feat=fr, dens=1.4)
f = lathe(V(0, -.41, 0), V(0, -.56, 0), [(0, .048), (.12, .050), (.6, .026), (1, .002)]); k = f.kv; pr.add('Nose', f, [(12, k), (8, k), (5, k[[0, 2, 5]]), (4, k[[0, 2, 5]])], SM(lacquer('#7a1f16')), dens=1.4)
f = lathe(V(0, .12, 0), V(0, .05, 0), [(0, .010), (.4, .028), (1, .032)]); pr.add('Burn', f, [(8, f.kv), (6, f.kv), (4, f.kv[[0, 1, 3, 4]]), None], SM(ember(lit=1.8)), dens=1.4)
for i, y in enumerate((-.02, -.32)): f = coil(V(0, y, -.020), F, .046, .035, 3, sq=1); pr.add(f'RBind{i}', f, [(10, f.kv), (6, f.kv[[0, 2, 7, -3, -1]]), None, None], TH, dens=1.4)
# siege stone
pr.look('stone'); f = rock((0, 0, 0), (.21, .22, .19), 11, rough=.16, facets=22); pr.add('Stone', f, [(20, 12), (12, 8), (7, 5), (5, 3)], scaled(stone(size=.45, moss=0, lichen=.25), .6))
# corpse shot: a skull and long bones bound in cord
pr.look('bone-shot'); BN = scaled(bone(moss=0, stain=1.4), .45); rg = np.random.default_rng(4); L = []
for i in range(9): a = unit(rg.normal(size=3)); q = unit(np.cross(a, rg.normal(size=3))) * .085; L.append(longbone(q - a * .15, q + a * .15, .021, 1.35))
k = L[0].kv; pr.add('Bones', L[0], [(7, k[[0, 2, 3, 5, 7, 9, 10, 12]]), (4, k[[0, 2, 5, 7, 10, 12]]), (3, k[[0, 3, 9, 12]]), None], BN, inst=L, feat=lambda u, v: dict(t=v, len=.8), dens=1.3)
f = blob((.03, -.10, .06), (.085, .10, .088), None, lambda p: 1 - .22 * smooth(.3, -.7, p[..., 2]) * smooth(.4, -.2, p[..., 1]) - .30 * np.exp(-(((np.abs(p[..., 0]) - .36) / .17) ** 2 + ((p[..., 2] + .05) / .17) ** 2)) * (p[..., 1] < 0) - .2 * np.exp(-((p[..., 0] / .10) ** 2 + ((p[..., 2] + .42) / .14) ** 2)) * (p[..., 1] < 0))
def skull(c): r = BN(c); x = (c.P[..., 0] - STATION * 7 - .03) / .085; z = (c.P[..., 2] - .06) / .088; e = np.exp(-(((np.abs(x) - .36) / .16) ** 2 + ((z + .05) / .16) ** 2) ** 2) * (c.N[..., 1] < .2) + np.exp(-((x / .09) ** 2 + ((z + .42) / .13) ** 2) ** 2) * (c.N[..., 1] < .2); r['col'] = mix(r['col'], srgb('#120c08'), clamp(e * .95)); return r
pr.add('Skull', f, [(20, 16), (12, 9), (7, 5), (4, 3)], skull, dens=1.8)
for i, ax in enumerate(((1, .2, .1), (.1, .3, 1))): f = coil((0, 0, 0), ax, .118, .05, 3, .12); pr.add(f'Tie{i}', f, coil_lods(f, 14, 9, 6), SM(cord()), dens=1.0)
# harpoon: a barbed spine of the Brood with a rag of sinew
pr.look('harpoon'); H = scaled(horn_mat(rings=16), .7); f = spike((0, .62, 0), (0, -.80, 0), .045, bend=(0, 0, .03), sink=.0, tip_r=.002, power=.7, xs=lambda a, t: 1 + .10 * np.cos(3 * a)); pr.add('Spine', f, [(10, f.kv), (7, skn(f, [.25, .5, .75, .92])), (5, skn(f, [.45, .85])), (4, skn(f, [.6]))], H, feat=lambda u, v: dict(t=v))
L = [spike((0, y, 0), (np.cos(a) * h, y + h * 1.2, np.sin(a) * h), .016, bend=(0, -.1, 0), sink=.01, tip_r=.001, n=5) for y, h in ((-.62, .06), (-.48, .08), (-.32, .09)) for a in (np.pi / 2, np.pi / 2 + 2.09, np.pi / 2 + 4.19)]; pr.add('Barbs', L[0], [(6, skn(L[0], [.4, .75])), (4, skn(L[0], [.5])), (3, skn(L[0], [])), None], H, inst=L, feat=lambda u, v: dict(t=v), dens=1.4)
f = blob((0, .64, 0), (.055, .09, .055)); pr.add('Root', f, [(10, 7), (7, 5), (4, 3), None], scaled(flesh(), .7)); L = [sweep(Path([(0, .66, 0), (x, .80, z), (x * 1.6, .95, z * .4)]), [(0, 0), (0, .016), (.5, .010), (1, .002), (1, 0)]) for x, z in ((.03, .03), (-.04, .01), (.01, -.04))]; pr.add('Tails', L[0], [(6, [0, .05, .3, .55, .8, 1]), (4, [0, .05, .5, 1]), (3, [0, .05, 1]), None], scaled(flesh(), .7), inst=L)
# acid
pr.look('acid-glob'); W = lambda p: 1 + .10 * np.sin(4 * p[..., 0] + 1) * np.sin(3 * p[..., 2] + 2) + .55 * np.maximum(p[..., 1], 0) ** 3; L = [blob((0, 0, 0), .17, None, W)]; pr.add('Glob', L[0], [(18, 12), (12, 8), (7, 5), (5, 3)], acid); L = [blob(p, r, None, W) for p, r in (((.09, .26, .05), .05), ((-.07, .32, -.03), .04), ((.01, .42, .03), .028), ((-.13, .14, .08), .035))]; pr.add('Drops', L[0], [(10, 7), (7, 5), (4, 3), None], acid, inst=L)
# shard
pr.look('glass-shard'); GL = scaled(glassy(lit=.55), .4); f = crystal((0, .30, 0), (0, -.34, 0), .055, 6, .45, .35); pr.add('Shard', f, crystal_lods(f), GL, dens=1.5); L = [crystal((x, .22, z), (x * .35, -.10, z * .35), .022, 5, .5, .3) for x, z in ((.07, .02), (-.05, .05), (-.01, -.07))]; pr.add('Slivers', L[0], crystal_lods(L[0], False), GL, inst=L, dens=1.5)
if __name__ == '__main__': run(pr, 2048)
