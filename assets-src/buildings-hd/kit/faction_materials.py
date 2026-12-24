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
