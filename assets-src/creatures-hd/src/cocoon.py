"""The Brood's cocoon, which a regiment's creatures spin while they change form: whole, and burst open once they are out.
1 high, .62 wide, standing on the ground; the game stretches it to the creature inside.

    python cocoon.py OUT_DIR"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from prop_kit import *
pr = Props('cocoon')
R = PchipInterpolator([0, .06, .2, .42, .62, .8, .92, 1], [.13, .20, .275, .30, .235, .165, .09, .02])
def silk(c):
    P = c.P * 2.2; z = c.v; a = 2 * np.pi * c.u; n1 = noise(P, 4, 1, 4); n2 = noise(P, 24, 2, 3); inn = clamp(c.get('inner'))
    st = lambda k, m: np.abs(np.sin(a * m + z * k + 1.2 * n1)) ** 8; s = np.maximum.reduce([st(34, 3), st(-27, 4), .8 * st(48, 2), .6 * st(-60, 5)]); f = .5 + .5 * noise(np.stack([np.cos(a) * 2 + z * 9, np.sin(a) * 2 - z * 9, z * 2], -1), 3, 5, 4)
    thin = smooth(.25, .75, .5 + .6 * n1 + .25 * n2) * (1 - s); col = mix(srgb('#8d7a58'), srgb('#e9dfc6'), clamp(.35 + .55 * s + .3 * f)); col = mix(col, srgb('#5b4a24'), thin * .55); col = mix(col, srgb('#3a2c1c'), smooth(.16, .0, c.get('h', 1.0)) * .75); col = mix(col, srgb('#4a2a1c') * (.8 + .3 * n1)[..., None], inn * .85)
    return out(c, s * .010 + f * .003 + n2 * .0012, col, mix(.62, .25, inn), 0.0, .35 * s * (1 - inn) + .25 * thin * (1 - inn), emis=(.30 * thin * (1 - inn) * smooth(.1, .3, c.get('h', 1.0)))[..., None] * srgb('#c8d060'))
SK = silk; bump = lambda a, z: 1 + .05 * np.sin(3 * a + 7 * z) + .035 * np.sin(5 * a - 11 * z) + .05 * np.exp(-((z - .42) / .14) ** 2) * np.cos(2 * a + .6)
def sac(u, v): a = 2 * np.pi * u; z = clamp((v - .02) / .97); r = R(z) * clamp(v / .02) * clamp((1 - v) / .01) * bump(a, z); return np.stack([np.cos(a) * r + .025 * np.sin(4 * z), np.sin(a) * r, z - .01], -1)
H = lambda u, v: dict(h=v); G = lambda n: np.r_[0, .02, np.linspace(.02, .99, n)[1:], 1]
def guys(name, n, seed, hi=.75):
    g = np.random.default_rng(seed); L = []
    for i in range(n): a = 2 * np.pi * i / n + g.uniform(-.25, .25); z = g.uniform(.25, hi); r = float(R(z)) * .92; q = V(np.cos(a), np.sin(a), 0); L.append((spike(q * r + V(0, 0, z), q * g.uniform(.38, .50), .022, bend=(0, 0, -.10), sink=.02, tip_r=.010, n=5), 'Root'))
    horns(pr, name, L, 'Root', mat=SK, r=6, lods=(5, 3), far=(None, None), ks=1)
def feet(name): L = [blob((np.cos(q) * .19, np.sin(q) * .19, .015), (.15, .10, .045), rz(np.degrees(q))) for q in np.linspace(0, 6.28, 8)[:7]]; pr.add(name, L[0], [(10, 7), (7, 5), (4, 3), None], SK, inst=L, feat=lambda u, v: dict(h=.08), dens=.8)
pr.look(); pr.add('Sac', sac, [(28, G(18)), (16, G(10)), (9, G(6)), (7, G(5))], SK, feat=H, dens=1.6); guys('Guys', 9, 3); feet('Feet')
L = [coil((.02 * k, 0, z), (.18 * s, .10, 1), float(R(z)) * 1.0, .045, 3, .05) for k, (z, s) in enumerate(((.30, 1), (.56, -1), (.76, 1)))]
for i, f in enumerate(L): pr.add(f'Wrap{i}', f, [(20, f.kv), (12, f.kv[[0, 2, 7, -3, -1]]), None, None], SK, feat=H)
def husk(u, v, wall=.016):                                       # up the outside, over a ragged edge, down the inside to the floor
    a = 2 * np.pi * u; split = np.exp(-(wrapa(a + 1.45) / .38) ** 2); top = .66 + .07 * np.sin(3 * a + 1) + .05 * np.sin(7 * a) + .03 * np.sin(13 * a + 2) - .40 * split; o = v <= .52; q = clamp((v - .02) / .50); z = np.where(o, q * top, top - (top - .07) * clamp((v - .55) / .41)); fl = smooth(.55, 1, z / top); r = R(np.minimum(z, .62)) * bump(a, z) * (1 + .30 * fl ** 2) - wall * smooth(.50, .57, v); r = r * clamp(v / .02) * clamp((1 - v) / .04); return np.stack([np.cos(a) * r, np.sin(a) * r, z - .01], -1)
wrapa = lambda x: np.mod(x + np.pi, 2 * np.pi) - np.pi
kh = lambda a, b: np.r_[0, .02, np.linspace(.02, .52, a)[1:], .55, np.linspace(.55, .96, b)[1:], 1]
thick = lambda u, v: husk(u, v, .055)      # far away the wall has few faces, so it is thicker
pr.look('hatched'); pr.add('Husk', husk, [(40, kh(10, 8)), (22, kh(6, 5)), (14, kh(5, 5), thick), (7, kh(4, 4), thick)], SK, feat=lambda u, v: dict(h=np.where(v < .52, v * 1.3, 1), inner=smooth(.50, .60, v)), dens=1.4); guys('Guys2', 7, 8, .45); feet('Feet2')
L = [blob((x, y, .02), (r, r * .8, .025)) for x, y, r in ((.05, -.42, .20), (-.22, -.40, .10), (.27, -.50, .08))]; pr.add('Wet', L[0], [(12, 6), (8, 4), (5, 3), None], slime(.25), inst=L)
FL = lambda s, t: np.stack([-.16 + .34 * s + .03 * np.sin(5 * t), -.30 - .30 * t - .02 * np.sin(8 * s), .035 + .10 * np.sin(np.pi * s) * (1 - .5 * t) + .02 * np.sin(9 * t + 4 * s)], -1); f = cloth(FL, .014); pr.add('Flap', f, sheet_lods(4, 6), SK, dens=1.2)
if __name__ == '__main__': run(pr, 2048)
