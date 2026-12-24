"""A Bloodseep: a wound in the ground where Titan blood wells up. Sealed under a bound stone with amber wards, and open.
2.4 out from the middle at most, low enough to fight round.

    python bloodseep.py OUT_DIR"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from prop_kit import *
pr = Props('bloodseep'); ST = stone(tone=('#34302d', '#7d756a'), size=.34, moss=.15, lichen=.4); FL = muscle(tone=('#30090c', '#8e2f2a'), veins=.4, wet=1.0, amp=.012); AMB = '#ffab38'
def mound(r0, r1, h, pool):         # ground swelling, a lip, and down to the pool
    pf = PchipInterpolator([0, .22, .45, .62, .72, .82, 1], [0, .3, .75, 1.0, .9, .35, pool])
    def fn(u, v): a = -2 * np.pi * u; r = r1 + (r0 - r1) * np.minimum(v, .97) / .97; w = 1 + .10 * np.sin(3 * a + 1) + .06 * np.sin(5 * a) + .035 * np.sin(9 * a + 2); rr = np.where(v > .97, r * (1 - v) / .03, r) * w; z = pf(np.minimum(v, .97)) * h - .04 * (v < .001) + .05 * h * np.sin(11 * a + 7 * v) * np.sin(np.pi * v); return np.stack([np.cos(a) * rr, np.sin(a) * rr, z], -1)
    return fn
def ground(lit):
    E_ = earth(); 
    def m(c):
        e = E_(c); f = FL(c); q = clamp(c.v + .10 * noise(c.P, 3, 4, 3)); w = smooth(.48, .60, q); a = -2 * np.pi * c.u; n = noise(c.P, 1.6, 7, 4); ck = smooth(.07, .015, np.abs(np.sin(a * 4.5 + 3.2 * n)) * (.3 + 1.2 * (1 - q))) * smooth(.12, .4, q) * (1 - w); r = {k: mix(e[k], f[k], w) for k in e}; r['h'] = r['h'] - ck * .03; r['col'] = mix(r['col'], srgb('#4a0808'), clamp(ck)); r['emis'] = r['emis'] + (lit * ck)[..., None] * srgb('#d0200c'); return r
    return m
def blood(c): n = noise(c.P, 3, 1, 4); n2 = noise(c.P, 9, 2, 3); k = smooth(.15, .6, n + .4 * n2); return out(c, .008 * n + .003 * n2, mix(srgb('#3a0204'), srgb('#a3100c'), clamp(.4 + .5 * n)), .06, emis=(.9 * k + .12)[..., None] * srgb('#ff2a12'))
kv = lambda n: np.unique(np.r_[np.linspace(0, .97, n), 1])
def ground_part(nm, lit, h, pool): f = mound(.62, 2.35, h, pool); pr.add(nm, f, [(56, kv(16)), (30, kv(9)), (14, kv(6)), (8, kv(4))], ground(lit), feat=lambda u, v: dict(fib=u * 60), dens=.55)
def ring(nm, n, r, sz, seed, lods=True): g = np.random.default_rng(seed); L = [rock((np.cos(q) * r * g.uniform(.93, 1.1), np.sin(q) * r * g.uniform(.93, 1.1), .06), np.array([g.uniform(.7, 1.2), g.uniform(.6, 1), g.uniform(.6, 1.3)]) * sz, seed + i, rz(g.uniform(0, 360)), rough=.3) for i, q in enumerate(np.linspace(0, 2 * np.pi, n + 1)[:n] + g.uniform(-.1, .1, n))]; pr.add(nm, L[0], [(12, 8), (8, 6), (5, 3), (4, 2)], ST, inst=L, dens=.7)
def ribs(nm, n, r, h, seed, lean):
    g = np.random.default_rng(seed); L = []
    for q in np.linspace(0, 2 * np.pi, n + 1)[:n] + g.uniform(-.15, .15, n): d = V(np.cos(q), np.sin(q), 0); L.append((spike(d * r - V(0, 0, .1), d * (r - lean) + V(0, 0, h * g.uniform(.7, 1.15)), .13, bend=tuple(d * .22), sink=.05, tip_r=.012), 'Root'))
    horns(pr, nm, L, 'Root', mat=bone(moss=.2, stain=1.3))
# ---- sealed: a carved slab chained over the wound
pr.look(); ground_part('Ground', .25, .34, .55); ring('Rocks', 11, 1.95, .22, 3); ribs('Ribs', 7, 1.62, .75, 5, .10)
def slabm(c):
    r = ST(c); X = c.P; q = np.hypot(X[..., 0], X[..., 1]); a = np.arctan2(X[..., 1], X[..., 0]); up = smooth(.6, .8, c.N[..., 2]); tri = np.abs(q * np.cos(np.mod(a + np.pi / 2, 2 * np.pi / 3) - np.pi / 3) - .27); g = np.maximum.reduce([smooth(.028, .014, np.abs(q - .72)), smooth(.026, .012, tri) * (q < .70), smooth(.022, .010, np.abs(np.sin(a * 6)) * q) * (q > .74) * (q < .90), smooth(.024, .012, np.abs(q - .13))]) * up
    r['h'] = r['h'] - .025 * g; r['col'] = mix(r['col'], srgb('#5a3208'), g); r['emis'] = r['emis'] + (1.3 * g * clamp(.7 + .5 * noise(X, 4, 3, 2)))[..., None] * srgb(AMB); return r
f = lathe((0, 0, .18), (0, 0, .52), [(0, .92), (.15, 1.0), (.70, 1.0), (.92, .95), (1, .86), (1, .45)], xs=lambda a, t: 1 + .035 * np.cos(8 * a) + .02 * np.sin(3 * a)); pr.add('Slab', f, [(40, f.kv), (22, f.kv), (12, f.kv[[0, 2, 3, 5, 7]]), (7, f.kv[[0, 2, 3, 5, 7]])], slabm, dens=1.0)
IRN = metal('#4c4946', rust=.5); CH, PO, WA = [], [], []
def link(c, d, up, r=.075, w=.020): s = np.cross(d, up); return sweep(Path([c + d * (r * 1.35 * np.cos(q)) + s * (r * .8 * np.sin(q)) for q in np.linspace(0, 2 * np.pi, 13)], up=tuple(up)), [(0, w), (.25, w), (.5, w), (.75, w), (1, w)])
for i in range(3):
    q = 2 * np.pi * i / 3 + .5; d = V(np.cos(q), np.sin(q), 0); p = d * 1.45; PO.append(beam(p - V(0, 0, .2), p + V(0, 0, .95), .24, .24, up=tuple(d), n=3, taper=.72)); WA.append(crystal(p + V(0, 0, .90), p + V(0, 0, 1.32), .11, 6, .5, .5)); A, B = p - d * .10 + V(0, 0, .55), d * .30 + V(0, 0, .54); n = 9
    for k in range(n): t = (k + .5) / n; c = A + (B - A) * t - V(0, 0, 0) + V(0, 0, .02); CH.append(link(c, -d, V(0, 0, 1) if k % 2 else np.cross(d, V(0, 0, 1))))
pr.add('Posts', PO[0], beam_lods(PO[0]), ST, inst=PO); pr.add('Wards', WA[0], crystal_lods(WA[0]), glassy(tone=('#7a3a08', '#ffd27a'), glow=AMB, lit=1.5), inst=WA, feat=lambda u, v: dict(sides=6))
pr.add('Chain', CH[0], [(5, np.linspace(0, 1, 11)), (4, np.linspace(0, 1, 7)), (3, np.linspace(0, 1, 5)), None], IRN, inst=CH, dens=1.2)
f = lathe((0, 0, .50), (0, 0, .64), [(0, .14), (.5, .16), (1, .10)]); pr.add('Boss', f, [(14, f.kv), (9, f.kv), (5, f.kv[[0, 1, 3, 4]]), None], IRN)
# ---- open: the slab broken and thrown aside, the blood up
pr.look('open'); ground_part('Ground2', 1.4, .46, .30); f = blob((0, 0, .20), (.98, .95, .10), None, lambda p: 1 + .05 * np.sin(3 * np.arctan2(p[..., 1], p[..., 0]) + 1)); pr.add('Pool', f, [(28, [0, .2, .38, .5, .7, 1]), (16, [0, .25, .5, 1]), (9, [0, .3, .5, 1]), (6, [0, .5, 1])], blood, dens=.8)
ring('Rocks2', 11, 2.0, .24, 13); ribs('Ribs2', 9, 1.42, 1.15, 15, .42)
g = np.random.default_rng(8); L = [blob((x, y, .26), (r, r, r * .7)) for x, y, r in ((.2, -.2, .16), (-.35, .15, .11), (.05, .42, .09), (-.15, -.5, .08), (.48, .22, .07))]; pr.add('Bubbles', L[0], [(12, 8), (8, 5), (5, 3), None], blood, inst=L, dens=1.0)
L = [beam(V(np.cos(q), np.sin(q), 0) * 1.55 + V(0, 0, z) - 0.42 * V(-np.sin(q), np.cos(q), .25 * s), V(np.cos(q), np.sin(q), 0) * 1.55 + V(0, 0, z) + .42 * V(-np.sin(q), np.cos(q), .25 * s), .62, .20, up=(np.cos(q) * .5, np.sin(q) * .5, .85), n=3, wob=.10, seed=k, taper=.8) for k, (q, z, s) in enumerate(((.5, .42, 1), (2.7, .36, -1), (4.3, .38, 1)))]; pr.add('Shards', L[0], beam_lods(L[0]), ST, inst=L)
L = []
for i in range(8):
    q = 2 * np.pi * i / 8 + .3; pts = [V(np.cos(q + .12 * np.sin(k * 2.1 + i)) * r, np.sin(q + .12 * np.sin(k * 2.1 + i)) * r, z) for k, (r, z) in enumerate(((.85, .26), (1.08, .46), (1.4, .36), (1.75, .17), (2.1, .03)))]; L.append(sweep(Path(pts, up=(0, 0, 1)), [(0, 0), (0, .05), (.3, .065), (.7, .045), (1, .012), (1, 0)]))
pr.add('Veins', L[0], [(8, 12), (6, 8), (4, 5), None], muscle(tone=('#2a0a12', '#7a2030'), veins=.2, amp=.005), inst=L, feat=lambda u, v: dict(fib=u * 6), dens=.8)
if __name__ == '__main__': run(pr, 2048)
