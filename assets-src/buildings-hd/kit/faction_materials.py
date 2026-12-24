"""Concord dressings for shapes that several factions share (see ember/themes.py).
Same signature as kit/materials.py: (patch, u, v, position, normal) in metres -> colour, height, roughness, glow, team."""
import numpy as np
from kit import materials as M
from kit.materials import bronze, cloth, lin, mix, noise, paper_lantern, soot, step, stone_block, tint, trodden, wet, wood

ONE = np.ones(3, 'f4')


# ------------------------------------------------------------------ Carrion Concord: brick, old bone, black oak, verdigris
def coin_mark(x, y):
    """A coin with a skull on it."""
    r = np.hypot(x, y)
    rim = step(1.0, 0.96, r) * step(0.80, 0.84, r)
    head = step(0.50, 0.46, np.hypot(x, (y - .10) * 1.1)) + step(0.24, 0.21, np.abs(x)) * step(0.36, 0.33, np.abs(y + .30))
    eyes = step(0.15, 0.12, np.hypot(np.abs(x) - .19, y - .06))
    teeth = step(0.02, 0.035, np.abs(np.abs(x) - .07)) * 1.0
    return np.clip(rim + np.clip(head, 0, 1) * (1 - eyes) * np.where(y < -.30, teeth, 1), 0, 1)


def cc_deck(p, U, V, P, N):
    return trodden(p, U, V, P, N, colour=(0.34, 0.29, 0.25))


def cc_oak(p, U, V, P, N):
    return wood(p, U, V, P, N, colour=(0.15, 0.13, 0.125), wear=(0.36, 0.31, 0.27), rough=0.6)


def cc_wet_oak(p, U, V, P, N):
    return wet(cc_oak(p, U, V, P, N), P, U, V, -0.12)


def cc_bone(p, U, V, P, N):
    s = p.seed % 100
    c = tint('Plaster007', U + s, V, 0.5, (0.66, 0.59, 0.45), contrast=1.4) * (0.62 + 0.6 * noise(U, V * .4, 6, 4, s))[..., None]
    k = noise(U * 1.5, V * 0.08, 40, 2, s)
    crack = step(0.03, 0.0, np.abs(k - .5)) * step(0.5, 0.65, noise(U, V, 5, 2, s + 3))
    age = step(0.50, 0.75, noise(U, V, 9, 4, s + 7))
    c = mix(c, lin((0.36, 0.27, 0.17)) * ONE, age * 0.55)
    c = mix(c, c * 0.2, crack)
    return soot(p, P, dict(rgb=c, h=0.004 * noise(U, V * .2, 14, 3, s) - 0.003 * crack, rough=0.62))


def cc_wet_bone(p, U, V, P, N):
    return wet(cc_bone(p, U, V, P, N), P, U, V, -0.12)


def cc_brick(p, U, V, P, N):
    """Old red brick with pale mortar, bonded along the wall."""
    bw, bh = 0.155, 0.062
    j = np.floor(V / bh); x = U / bw + 0.5 * (j % 2); i = np.floor(x)
    k = M._n[(i.astype(int) * 37 + p.seed) & 255, (j.astype(int) * 91 + 7) & 255]
    fx, fy = (x - i) * bw, V - j * bh
    wob = (noise(U, V, 40, 3, 5) - .5) * .008
    g = np.minimum(np.minimum(fx, bw - fx), np.minimum(fy, bh - fy)) + wob
    b = step(0.003, 0.010, g)
    c = tint('Rock035', U + k * 5, V + k * 3, 0.5, (0.47, 0.215, 0.165), contrast=0.9, colour=.1) * (0.55 + 0.85 * k)[..., None]
    c = mix(lin((0.46, 0.42, 0.36)) * (0.6 + 0.6 * noise(U, V, 60, 2)[..., None]), c, b)
    m = step(0.56, 0.72, noise(U, V, 5, 4, 8))
    c = mix(c, tint('Moss002', U, V, 0.35, (0.20, 0.27, 0.18)), m * 0.5)
    return soot(p, P, dict(rgb=c, h=0.012 * b + 0.006 * (k - .5) * b, rough=0.88, cav=0.4 + 0.6 * b))


def cc_wet_brick(p, U, V, P, N):
    return wet(cc_brick(p, U, V, P, N), P, U, V)


def cc_block(p, U, V, P, N):
    return stone_block(p, U, V, P, N, colour=(0.63, 0.57, 0.46))


def cc_wet_block(p, U, V, P, N):
    return wet(cc_block(p, U, V, P, N), P, U, V)


def cc_verdigris(p, U, V, P, N):
    r = bronze(p, U, V, P, N)
    a = step(0.30, 0.55, noise(U + p.seed % 31, V, 12, 4, 3))
    return {**r, 'rgb': mix(r['rgb'], lin((0.22, 0.50, 0.44)) * (0.6 + 0.7 * noise(U, V, 30, 3))[..., None], a * .9), 'metal': r.get('metal', 0) * (1 - a), 'rough': mix(r['rough'], 0.7, a)}


def cc_lantern(p, U, V, P, N):
    return paper_lantern(p, U, V, P, N, mark=coin_mark, paper=(0.62, 0.86, 0.76), ink=(0.04, 0.16, 0.13), glow=(0.35, 1.0, 0.72))


def cc_cloth(p, U, V, P, N):
    return cloth(p, U, V, P, N, mark=coin_mark)


def cc_sack(p, U, V, P, N):
    """Coarse sacking for the bales: grain dues, stuffed and sewn."""
    s = p.seed % 100
    w = np.sin(U * 2 * np.pi / .006) * np.sin(V * 2 * np.pi / .006)
    n = noise(U + s, V, 9, 4, s)
    c = lin((0.55, 0.47, 0.34)) * ((0.75 + 0.25 * w) * (0.5 + 0.9 * n))[..., None]
    return dict(rgb=c, h=0.018 * n + 0.001 * w, rough=0.95)


M.MATS.update({k: v for k, v in globals().items() if k[:3] == 'cc_' and callable(v)})


# ------------------------------------------------------------------ Brood shell and resin, Choir glass, live coals (ladders, beacon)
def bd_chitin(p, U, V, P, N):
    """Dark shell plates, one lapping the next along v, amber in the joints."""
    s = p.seed % 100
    k = (V / 0.11 + 0.25 * noise(U, V, 9, 2, s)) % 1
    c = lin((0.27, 0.15, 0.11)) * ((0.45 + 0.9 * k) * (0.6 + 0.8 * noise(U + s, V * .3, 22, 4, s)))[..., None]
    j = step(0.10, 0.03, k)
    c = mix(c, lin((0.62, 0.36, 0.10)) * ONE, j * .6)
    c = mix(c, lin((0.42, 0.20, 0.32)) * ONE, step(0.60, 0.80, noise(U, V, 7, 3, s + 2)) * .45)
    return dict(rgb=c, h=0.008 * k + 0.002 * noise(U, V * .3, 40, 2, s), rough=0.30 + .25 * j, cav=1 - .4 * j)


def bd_resin(p, U, V, P, N):
    n = noise(U * 2, V, 9, 4, p.seed % 100)
    return dict(rgb=mix(lin((0.40, 0.18, 0.05)) * ONE, lin((0.86, 0.54, 0.16)) * ONE, step(.3, .75, n)), h=0.006 * n, rough=0.22)


def ch_glass(p, U, V, P, N):
    """Pale cut glass: bright edges, a clear blue body, light caught in the flaws."""
    s = p.seed % 100
    e = np.minimum(np.minimum(U, p.W - U) / max(p.W, 1e-3), .5) * 2
    f = noise(U + s, V, 7, 4, s)
    vein = step(.025, 0, np.abs(noise(U, V * .5, 10, 3, s + 4) - .5))
    c = mix(lin((0.20, 0.38, 0.50)) * ONE, lin((0.66, 0.82, 0.88)) * ONE, np.clip(f * .9 + .5 * step(.25, 0, e), 0, 1))
    c = mix(c, lin((0.88, 0.96, 1.0)) * ONE, vein * .7)
    return dict(rgb=c, h=0.001 * f, rough=0.12 + .15 * vein, emis=lin((0.35, 0.85, 1.0)) * (.10 * vein + .03 * f)[..., None])


def coals(p, U, V, P, N):
    """Burnt wood with live fire in its cracks."""
    r = M.charred(p, U, V, P, N)
    n = noise(P[..., 0] * 1.3 + P[..., 2], P[..., 1] * 1.3 + P[..., 2], 16, 3, 5)
    hot = step(.05, .0, np.abs(n - .5)) + .8 * step(.66, .85, n)
    hot = np.clip(hot, 0, 1)
    return {**r, 'rgb': mix(r['rgb'], lin((0.9, 0.30, 0.06)) * ONE, hot * .8), 'emis': lin((1.0, 0.36, 0.06)) * (hot * 1.1)[..., None]}


M.MATS.update({k: globals()[k] for k in ('bd_chitin', 'bd_resin', 'ch_glass', 'coals')})
