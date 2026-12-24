"""The Titan scar, a frontier site: the ground split over the Titan's hide, scabbed crust heaved up along both
edges, raw flesh and one lit wound-line in the cut. Same place and size as before; still.

    python titan_scar.py OUT_DIR [--size 2048] [--holes]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
RIG = os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/landmarks/marks/scar.glb')
cr = Creature('scar', RIG); rg = np.random.default_rng(29)
LN = np.array([(-1.2, -.22), (-.75, -.02), (-.4, -.16), (0, .1), (.38, -.02), (.78, .2), (1.2, .14)]); yl = PchipInterpolator(LN[:, 0], LN[:, 1]); mid = lambda x: yl(np.clip(x, -1.2, 1.2))
half = lambda x: .012 + .125 * np.maximum(1 - (x / 1.02) ** 2, 0) ** .8 * (1 + .22 * np.sin(x * 11 + 1) + .12 * np.sin(x * 23))
def ground(u, v):
    a = 2 * np.pi * u; r = np.interp(v, [0, .06, .12, 1], [0, 1.0, 1.0, 0]); e = 1 + .05 * np.sin(4 * a + 1) + .04 * np.sin(7 * a); x = 1.20 * r * np.cos(a) * e; y0 = .70 * r * np.sin(a) * e; s = r ** 2 * .0 ; y = y0 + mid(x) * (1 - r ** 3) * .9 + s
    d = np.abs(y - mid(x)); h = half(x); L = smooth(1.1, .6, np.abs(x)); z = .015 + .10 * np.exp(-(np.maximum(d - h, 0) / .20) ** 2) * L * smooth(h * .5, h * 1.15, d) + .035 * noise(np.stack([x, y, 0 * x], -1), 2.2, 1, 3) * smooth(1, .8, r) * smooth(h, h + .1, d) + .02 * smooth(1, .7, r)
    z = np.where(v < .12, np.interp(v, [0, .06, .12], [-.06, -.06, -.03]), z * smooth(.12, .2, v) - .03 * (1 - smooth(.12, .2, v))); return np.stack([x, y, z], -1)
def gf(u, v): p = ground(u, v); d = np.abs(p[..., 1] - mid(p[..., 0])); h = half(p[..., 0]); return dict(blood=1.1 * smooth(.30, .06, d - h), wound=smooth(h * 1.15, h * .75, d) * smooth(1.08, .95, np.abs(p[..., 0])), lit=smooth(.030, .010, d + .010 * np.sin(p[..., 0] * 40)) * smooth(1.0, .7, np.abs(p[..., 0])))
EG = scaled(earth(), .5)
def gm(c):
    a = EG(c); b = flesh(tone=('#2a090a', '#8c3a34'), fold=1, amp=.006)(c); w = c.get('wound'); r = {k: mix(a[k], b[k], w) for k in a}; n = noise(c.P, 14, 2, 3); r['h'] = r['h'] + w * .012 * np.abs(np.sin(c.P[..., 0] * 34 + 2 * n)); l = c.get('lit') * w; r['col'] = mix(mix(r['col'], srgb('#160505'), w * (1 - l) * .35), srgb(LIT), l); r['team'] = l; return r
cr.add('Ground', ground, [(72, np.r_[0, .06, .12, np.linspace(.16, .97, 22), 1]), (40, np.r_[0, .12, np.linspace(.2, .95, 11), 1]), (20, [0, .12, .4, .62, .82, 1]), (12, [0, .12, .6, 1])], gm, 'Root', feat=gf, dens=1.0)
SC = stone(tone=('#24100e', '#7a372f'), size=.055, moss=.0, lichen=.08)
def scab(c): r = SC(c); n = noise(c.P, 16, 2, 3); wet = smooth(.05, .5, n) * smooth(.16, .02, c.P[..., 2]); r['rough'] = mix(r['rough'], .25, wet); r['col'] = mix(r['col'], srgb('#5a1512'), wet * .6); r['col'] = mix(r['col'], srgb('#8f6a50'), smooth(.55, 1, c.v) * clamp(.3 + n) * .5); return r
pl = []
for sd in (-1, 1):
    x = -.98
    while x < 1.0:
        h = (.10 + .20 * np.sqrt(max(0, 1 - (x / 1.05) ** 2))) * rg.uniform(.75, 1.2); w = rg.uniform(.10, .17); dy = (mid(x + .05) - mid(x - .05)) / .1; al = unit(V(1, dy, 0)); o = V(-al[1], al[0], 0) * sd; b = V(x, mid(x), 0) + o * (half(np.array(x)) + .045); up = unit(V(0, 0, 1) + o * rg.uniform(.35, .85) + al * rg.uniform(-.25, .25)); out_ = unit(o - up * o.dot(up)); M = np.stack([np.cross(out_, up), out_, up], 1)
        pl.append((rock(b + up * h * .30, (w, .045 + .02 * rg.random(), h * .72), int(rg.integers(999)), M, rough=.34, facets=10), 'Root')); x += w * rg.uniform(1.25, 1.6)
for i in range(4): many(cr, f'Scabs{i}', pl[i::4], [(12, 8), (8, 5), (5, 3), (3, 2) if i < 2 else None], scab, 'Root', dens=1.2)
lo = [(rock((x, y, .03), (s, s * .8, s * .6), i + 7, rz(i * 70), rough=.3), 'Root') for i, (x, y, s) in enumerate(((-.55, .40, .12), (.15, -.45, .15), (.62, .60, .10), (-.90, -.45, .09), (.88, -.30, .11), (-.2, .52, .06), (.42, -.52, .06), (-.62, -.38, .06)))]
many(cr, 'Loose', lo, [(10, 6), (7, 4), (4, 3), None], scab, 'Root')
# torn sinew still strung across the cut, and splinters of bone
si = []
for x, r in ((-.52, .020), (-.18, .028), (.10, .018), (.30, .026), (.62, .020)):
    h = float(half(np.array(x))) + .05; si.append((sweep(Path([V(x - .03, mid(x) - h, .10), V(x, mid(x), .075), V(x + .05, mid(x + .05) + h, .11)]), [(0, 0), (0, r * 2.4), (.2, r * 1.2), (.5, r), (.8, r * 1.3), (1, r * 2.4), (1, 0)]), 'Root'))
many(cr, 'Sinew', si, [(8, 9), (5, 5), (3, 3), None], muscle(tone=('#5a1f1e', '#c08070'), amp=.002), 'Root', feat=lambda u, v: dict(fib=u * 5))
bo = [(spike(V(x, y, .0), V(x + dx, y + dy, h), r, bend=(.1, 0, 0), sink=.05, tip_r=.006, flat=.6), 'Root') for x, y, dx, dy, h, r in ((-.80, .16, -.10, .10, .22, .035), (.48, .24, .06, .14, .24, .04), (.30, -.26, .10, -.12, .18, .03), (-.36, -.40, -.05, -.1, .14, .025), (.95, .34, .08, .05, .12, .024))]
horns(cr, 'Bones', bo, 'Root', r=8, lods=(6, 3), far=((4, (.5,)), None), mat=bone(moss=.1))
if __name__ == '__main__': main(cr)
