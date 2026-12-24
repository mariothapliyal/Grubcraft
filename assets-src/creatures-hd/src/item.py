"""A dropped hero item: a gilded dish on the ground, three claws holding a lit gem .45 up. .9 across.

    python item.py OUT_DIR"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from prop_kit import *
pr = Props('item'); pr.look(); GOLD = scaled(metal('#d0a04a', rust=-.1, rough=.26), .7); DK = scaled(metal('#4a3a2a', rust=.1, rough=.4), .7)
def dish(c):
    r = GOLD(c); X = c.P; q = np.hypot(X[..., 0], X[..., 1]); a = np.arctan2(X[..., 1], X[..., 0]); up = (c.N[..., 2] > .3); fl = np.abs(np.sin(a * 6 + 3 * np.sin(q * 22))); e = (smooth(.20, .23, q) * smooth(.38, .35, q)) * up; ln_ = e * smooth(.35, .15, fl); d = np.abs(np.mod(a * 24 / (2 * np.pi), 1) - .5); bead = np.exp(-((q - .40) / .010) ** 2) * smooth(.45, .25, d) * up
    r['h'] = r['h'] - .006 * ln_ + .007 * bead; r['col'] = mix(r['col'], srgb('#2a1a10'), clamp(ln_ * .85)); r['rough'] = clamp(r['rough'] + .4 * ln_); return r
f = lathe((0, 0, 0), (0, 0, .13), [(0, .37), (.10, .40), (.35, .44), (.62, .45), (.80, .435), (.66, .39), (.55, .30), (.60, .20), (.95, .15), (1, .10)], xs=lambda a, t: 1 + .02 * np.cos(12 * a)); k = f.kv; pr.add('Dish', f, [(48, k), (24, k[np.r_[0, 1, 3, 4, 5, 7, 9, 10, 11]]), (12, k[[0, 1, 4, 5, 7, 10, 11]]), (6, k[[0, 1, 4, 5, 7, 11]])], dish, dens=1.4)
L = [spike((np.cos(q) * .15, np.sin(q) * .15, .08), (np.cos(q) * .13, np.sin(q) * .13, .58), .042, bend=(.42 * np.cos(q), .42 * np.sin(q), 0), sink=.03, tip_r=.006) for q in (-1.57, .52, 2.62)]; horns(pr, 'Claw', [(x, 'Root') for x in L], 'Root', mat=GOLD)
f = crystal((0, 0, .20), (0, 0, .70), .155, 6, .36, .8); pr.add('Gem', f, crystal_lods(f), glassy(tone=('#7a3a08', '#ffd27a'), glow='#ff9a2a', lit=.55), feat=lambda u, v: dict(sides=6), dens=1.8)
f = lathe((0, 0, .12), (0, 0, .24), [(0, .10), (.4, .05), (.7, .045), (1, .075)]); pr.add('Stem', f, [(12, f.kv), (8, f.kv), (5, f.kv[[0, 1, 4, 5]]), None], DK)
L = [blob((np.cos(q) * .30, np.sin(q) * .30, .085), (.035, .035, .025)) for q in np.linspace(0, 6.28, 7)[:6] + .5]; pr.add('Studs', L[0], [(9, 6), (6, 4), None, None], lacquer('#8a1a18', .1), inst=L, dens=1.2)
if __name__ == '__main__': run(pr, 1024)
