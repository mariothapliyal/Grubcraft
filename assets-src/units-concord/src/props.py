"""Small shared Concord things: debt tag with wax seal, buckle, feather plume, lantern, ledger, padlock."""
import numpy as np
from geo import *


def tag(U, c, R, bone, size=(.075, .115), name='Tag', ribbon=True, dens=1.6):
    """a curled debt note; R columns: across, up, outwards"""
    w, h = size; c = np.asarray(c, float); a = np.linspace(-.5, .5, 9); b = np.linspace(.5, -.5, 13); P = np.array([[(x * w * (1 - .04 * abs(y)), y * h, .012 * (y - .5) ** 2 * (1 if y < 0 else .4) + .006 * np.sin(x * 5 + y * 3)) for x in a] for y in b]); V, F = grid(P); F = [f[::-1] for f in F]; V = V @ R.T + c
    n = np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][2]] - V[F[0][0]]); F = F if n @ R[:, 2] > 0 else [f[::-1] for f in F]
    U.add(name, (V, F), 'paper', bone, 60, sheet=True, dens=dens, g2=(name, 'hull', 8), g3=('drop',), th=.003)
    ink = [box((0, (.32 - .1 * k) * h, .0105 * (.32 - .1 * k - .5) ** 2 + .0035), (w * (.72 - .16 * (k % 3 == 2)), .0028, .0012)) for k in range(5)]; m = join(*ink); U.add(name + 'Ink', tf(m, R, c), 'ink', bone, 40, dens=.6, g2=('drop',), g3=('drop',))
    q = lathe([(.0, -.002), (.016, -.002), (.0175, .002), (.015, .0045), (.011, .0035), (.0, .0038)], 18); q = tf(q, rx(90)); q = tf(q, R, c + R @ [0, -h * .30, .016]); U.add(name + 'Seal', q, 'wax', bone, 40, dens=1.4, g2=('drop',), g3=('drop',))
    if ribbon:
        for s in (-1, 1): p = bez([(0, 0, .013), (s * .008, -.03, .02), (s * .014, -.065, .013), (s * .010, -.10, .016)], 9) ; P = np.array([[q_ + [d, 0, 0] for d in (-.007, .007)] for q_ in p]); V, F = grid(P); U.add(f'{name}Rib{s}', (V @ R.T + c + R @ [0, -h * .3, 0], F[::1]), 'team', bone, 16, sheet=True, dens=.8, g2=('drop',), g3=('drop',), th=.002)


def plume(U, pts, bone, mat='red', n=3, w=.045, name='Plume', seed=0, spread=.35, l3=None):
    """ostrich feathers: each a curved quill with rows of drooping barbs"""
    P0 = bez(pts, 26); rng = np.random.default_rng(seed)
    for k in range(n):
        o = (k - (n - 1) / 2); L = 1 - .12 * abs(o); T = np.gradient(P0, axis=0); s = np.linspace(0, 1, len(P0)); side = nz(np.cross(T[0] + 1e-6, [0, 1, 0]) + 1e-6); P = P0[0] + (P0 - P0[0]) * L + side * (o * spread * w * 2 * s[:, None]) + np.array([0, .012, 0]) * rng.normal() * s[:, None]; T = np.gradient(P, axis=0); rows = []
        for i, (p, t, u) in enumerate(zip(P, T, s)):
            t = nz(t); x = nz(np.cross(t, [0, 1, 0]) + side * .3); up = np.cross(x, t); ww = w * np.clip(np.sin(np.pi * min(1, u * .86 + .14)) ** .6, .1, 1); e = np.linspace(-1, 1, 11); rg = 1 + .22 * np.sin(i * 2.4 + e * 3 + k) ; rows.append(p + (e * ww * rg)[:, None] * x - (np.abs(e) ** 1.7 * ww * .75)[:, None] * up + (.12 * np.abs(e) * ww)[:, None] * t)
        V, F = grid(np.array(rows)); V = puff(V, .006, 60, seed + k); f0 = F[0]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn[1] > 0 else [f[::-1] for f in F]
        U.add(f'{name}{k}', (V, F), mat, bone, 170, mods=[('SUBSURF', dict(levels=1))], sheet=True, th=.006, dens=1.0, imp=1.3, g3=l3)


from cloth import puff  # noqa: E402


def lantern(U, c, bone, s=1.0, glow='amber', metal='blackiron', name='Lantern', dens=1.2):
    c = np.asarray(c, float); m = []
    m.append(fix(*lathe([(.0, 0), (.012, -.004), (.02, -.016), (.05, -.034), (.054, -.042), (.044, -.046), (.0, -.046)], 16))); m.append(fix(*lathe([(.0, -.165), (.046, -.165), (.054, -.170), (.054, -.180), (.042, -.190), (.0, -.192)], 16)))
    for k in range(6): a = np.pi / 3 * k; d = np.array([np.sin(a), 0, np.cos(a)]); m.append(tube([d * .045 + [0, -.044, 0], d * .049 + [0, -.105, 0], d * .046 + [0, -.167, 0]], .0034, 6))
    m.append(ring((0, -.106, 0), .049, .0028, (0, 1, 0), 18, 6)); m.append(ring((0, .018, 0), .02, .0034, (0, 0, 1), 14, 6))
    U.add(name + 'Cage', tf(join(*m), None, c, s), metal, bone, 420, dens=dens, g2=(name, 'hull', 30), g3=(name, 'hull', 12)); U.add(name + 'Glow', tf(fix(*lathe([(.0, -.05), (.030, -.05), (.036, -.10), (.030, -.162), (.0, -.162)], 12)), None, c, s), glow, bone, 60, dens=.8, imp=2)
    return c


def padlock(U, c, R, bone, s=1.0, name='Lock', mat='brass'):
    m = tf(join(box((0, 0, 0), (.046, .042, .018)), tube([(-.014, .018, 0), (-.014, .036, 0), (-.007, .046, 0), (.007, .046, 0), (.014, .036, 0), (.014, .018, 0)], .0045, 8), lathe([(0, -.0105), (.007, -.0105), (.007, -.012), (0, -.012)], 10)), None, None, s); U.add(name, tf(m, R, c), mat, bone, 110, mods=[('BEVEL', dict(width=.003 * s, segments=2, limit_method='ANGLE'))], dens=1.2, g2=(name, 'hull', 10), g3=('drop',))


def ledger(U, c, R, bone, size=(.19, .25, .055), name='Ledger', cover='leather_dark'):
    w, h, d = size; bv = [('BEVEL', dict(width=.005, segments=2, limit_method='ANGLE'))]; pc = box((.004, 0, 0), (w * .95, h * .94, d * .76)); U.add(name + 'Pages', tf(pc, R, c), 'paper', bone, 24, g2=(name, 'hull', 14), g3=(name, 'hull', 8))
    cv = join(box((0, 0, d / 2 - .004), (w, h, .008)), box((0, 0, -d / 2 + .004), (w, h, .008)), box((-w / 2, 0, 0), (.010, h, d))); U.add(name + 'Cover', tf(cv, R, c), cover, bone, 90, mods=bv, g2=(name, 'hull', 14), g3=(name, 'hull', 8))
    b = [box((sx * (w / 2 - .018), sy * (h / 2 - .018), sz * d / 2), (.038, .038, .006)) for sx in (-1, 1) for sy in (-1, 1) for sz in (-1, 1)] + [box((w / 2 + .001, sy * h * .22, 0), (.008, .026, d * 1.08)) for sy in (-1, 1)] + [lathe([(0, d / 2 + .010), (.020, d / 2 + .008), (.026, d / 2 - .002)], 12)]; b[-1] = tf(b[-1], rx(90)); U.add(name + 'Brass', tf(join(*b), R, c), 'brass', bone, 120, mods=[('BEVEL', dict(width=.0015, segments=1, limit_method='ANGLE'))], g2=('drop',), g3=('drop',))


def feathercap(*a, **k): return plume(*a, **k)
