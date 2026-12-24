"""Shared pieces for the Concord's war machines: beams, planks, coffin lids, real bones as timber, wheels, chains, cloth hems."""
import os, sys, numpy as np
import mats
_w = dict(grain=True, tone=.22)
mats.SPEC['wood_dark'].update(_w, base='#3d2b1d', dark='#24180f'); mats.SPEC['wood'].update(_w)
mats.SPEC['team'].update(grime=('#5a4d3a', .38), streak=.5)
mats.SPEC.update(
    lacquer=dict(base='#1a1412', dark='#0b0808', var=5, vmix=.8, crev='#040302', crevd=.9, cdist=.02, edge='#6d4a30', edged=.75, scan='Wood060', sc=2.2, slum=.9, bump=.3, rough=.30, rvar=.25, grime=('#4a3d28', .30), grain=True, tone=.18, streak=.25),
    plank=dict(base='#6b533a', dark='#3e2d1e', var=6, vmix=.8, crev='#0d0805', crevd=.95, cdist=.025, edge='#a88a62', edged=.6, scan='Wood060', sc=2.4, slum=1.5, bump=.9, rough=.78, grime=('#231a10', .55), grain=True, tone=.3, streak=.4),
    gilt=dict(base='#b5872f', dark='#6d4c17', var=14, vmix=.7, crev='#1b1207', crevd=.95, cdist=.012, edge='#f0cf7e', edged=.8, scan='Metal007', sc=3, slum=1.1, bump=.12, rough=.33, rvar=.3, metal=1, grime=('#2c2415', .4)),
    rope=dict(base='#8a7450', dark='#564428', var=20, vmix=.8, crev='#140e07', crevd=1, cdist=.02, edge='#b8a278', edged=.5, scan='Fabric045', sc=9, slum=1, bump=.8, rough=.95, grime=('#2b2113', .4)),
    tally=dict(base='#d8cba6', dark='#a3936b', var=30, vmix=.8, crev='#3b2f1c', crevd=.5, rough=.85, scan='Paper001', sc=5, bump=.2),
    shroud=dict(mats.SPEC['linen'], base='#c9bc9c', crevd=.95, cdist=.03, streak=.5))
from build import *
from geo import *
import skeleton as SK
BV = lambda w=.010, s=2: ('BEVEL', dict(width=w, segments=s, limit_method='ANGLE'))
SUB = ('SUBSURF', dict(levels=1, render_levels=1))
RNG = np.random.default_rng(5)
A3 = lambda *a: np.array(a, float)


def obox(a, b, w, h, up=(0, 1, 0), end=0.0):
    """box from a to b, w across, h along `up`"""
    a, b = A3(*a), A3(*b); d = nz(b - a); a, b = a - d * end, b + d * end; return box((a + b) / 2, (w, np.linalg.norm(b - a), h), frame(d, up))


def beam(U, name, a, b, w, h, mat='lacquer', bone='Hull', up=(0, 1, 0), end=0.0, extra=(), far=True, bev=.014, dens=1.0, **k):
    m = obox(a, b, w, h, up, end); U.add(name, [(m, mat, [BV(bev)])] + list(extra), mat, bone, low=m, g1=(name, 'mesh', m), g2=(name, 'mesh', m), g3=(name, 'mesh', m) if far else ('drop',), dens=dens, **k)


def slab(U, name, hi, m, bone='Hull', far=True, near=True, dens=1.0, **k):
    """detailed pieces hi = [(mesh, material, mods)] painted on the plain mesh m"""
    g = (name, 'mesh', m); U.add(name, hi, '', bone, low=m, g1=g, g2=g if near else ('drop',), g3=g if far else ('drop',), dens=dens, **k)


def planks(a, b, across, w, n, t, up, gap=.008, seed=0, mat='plank', nails=True, jit=.012):
    """n boards side by side: each runs a -> b, laid out along `across` over total width w; up = outward"""
    r = np.random.default_rng(abs(int(seed))); a, b = A3(*a), A3(*b); ac = nz(across); up = nz(up); ws = r.uniform(.75, 1.25, n); ws = ws / ws.sum() * w; x = -w / 2; bs, ns = [], []; d = nz(b - a)
    for q in ws:
        c = ac * (x + q / 2); x += q; e = r.uniform(-jit, jit, 2); lift = up * r.uniform(-.004, .004); bs.append(obox(a + c + lift - d * max(e[0], 0), b + c + lift - d * max(e[1], 0), q - gap, t, up))
        if nails:
            L = np.linalg.norm(b - a)
            for s in (.035, L - .035):
                for o in ((-.28, .28) if q > .12 else (0,)): ns.append(dome(a + c + d * s + ac * q * o + up * (t / 2 + .004), up, .009))
    out = [(join(*bs), mat, [BV(.007)])]
    if ns: out.append((join(*ns), 'iron'))
    return out


def dome(c, n, r, k=8): return tf(lathe([(r, -.3 * r), (r * .95, .15 * r), (r * .6, .55 * r), (0.0005, .7 * r)], k), frame(n), c)
def rivets(pts, n, r=.014): return join(*[dome(p, n, r) for p in pts])
def line(a, b, n): return [A3(*a) + (A3(*b) - A3(*a)) * t for t in np.linspace(0, 1, n)]


def tally(c, X, Y, size=.16, n=5, w=.014, t=.004, seed=0):
    """five-bar tally in the plane X (across), Y (up)"""
    r = np.random.default_rng(abs(int(seed))); X, Y = nz(X), nz(Y); Z = np.cross(X, Y); c = A3(*c); o = []; g = size * .27
    for k in range(min(n, 4)): j = r.uniform(-.06, .06, 2) * size; x = (k - 1.5) * g; o.append(obox(c + X * (x + j[0] * .4) - Y * size * .5, c + X * (x + j[1] * .4) + Y * (size * .5 + j[0]), w, t, Z))
    if n > 4: o.append(obox(c - X * g * 2.1 - Y * size * .3, c + X * g * 2.1 + Y * size * .3, w, t * 1.4, Z))
    return join(*o)


COF = lambda L, W: np.array([(-.30 * W, -L / 2), (.30 * W, -L / 2), (.5 * W, L * .22), (.33 * W, L / 2), (-.33 * W, L / 2), (-.5 * W, L * .22)])
def layers(P, prof, cap=(True, True)): return loft([[(x * k, y * (1 - (1 - k) * np.ptp(P[:, 0]) / np.ptp(P[:, 1])), z) for x, y in P] for k, z in prof], cap)


def lid(U, name, c, X, Y, L, W, t=.05, bone='Hull', marks=0, far=False, seed=0, plate=False, skull=None, g3=None, back=False, dens=1.1):
    """coffin lid lying in the plane X (across), Y (towards the head), standing out by t"""
    R = np.stack([nz(X), nz(Y), np.cross(nz(X), nz(Y))], 1); P = COF(L, W); f = lambda m: tf(m, R, c)
    hi = [(f(layers(P, [(1, -.01), (1, t * .62), (.97, t * .72), (.93, t * .72), (.905, t * .58), (.80, t * .58), (.77, t * .92), (.74, t), (.05, t * 1.02)])), 'lacquer', [BV(.004, 1)])]
    q = [[(x * k, y * (1 - (1 - k) * W / L), t * .58 + z) for x, y in P] for k, z in ((.90, 0), (.895, .008), (.815, .008), (.81, 0))]; V, F = grid(np.array(q), True); hi.append((f(fix(V, F)), 'gilt'))
    V, F = f(layers(P, [(1, 0), (1, .001)])); n = R[:, 2]; hi.append((rivets([f((np.array([[x * .95, y * .97, t * .72]]), []))[0][0] for x, y in P], n, .012), 'gilt'))
    if marks:
        r = np.random.default_rng(abs(int(seed)))
        for k in range(marks): hi.append((f(tally((r.uniform(-.03, .03), (k - (marks - 1) / 2) * L * .36 + .04, t + .002), (1, 0, 0), (0, 1, 0), W * .30, 5 if k else 3 + seed % 3, W * .026, .005, seed + k)), 'tally'))
    if plate: hi += [(f(box((0, L * .24, t + .004), (W * .36, L * .085, .008))), 'gilt', [BV(.003)]), (f(join(*[box((0, L * .24 + d, t + .0085), (W * .28 * w, .006, .002)) for d, w in ((.018, 1), (0, .7), (-.018, .9))])), 'ink')]
    cp = (back, True); lo = f(layers(P, [(1, -.01), (1, t * .66), (.80, t * .62), (.76, t)], cp)); l1 = f(layers(P, [(1, -.01), (1, t * .66), (.76, t)], cp)); l2 = f(layers(P, [(1, -.01), (.94, t * .8)], cp))
    U.add(name, hi, '', bone, low=lo, g1=(name, 'mesh', l1), g2=(name, 'mesh', l2), g3=g3 or ((name, 'mesh', l2) if far else ('drop',)), dens=dens)


_C = {}
def bones(kind):
    if kind in _C: return _C[kind]
    f = f'/tmp/cc/{kind}.npz'
    if not os.path.exists(f):
        b = SK.B()
        if kind == 'skull': V, F = join(*[b[n] for n in SK.SKULL]); V, F = solid(SK.skull_at(V), F, .0016)
        elif kind == 'jaw': R = rx(7); p = np.array([0, 1.497, .082]); V, F = b['Mandible']; V, F = outer(SK.skull_at((V - p) @ R.T + p - [0, .002, 0]), F)
        elif kind == 'teeth': R = rx(7); p = np.array([0, 1.497, .082]); a, c = SK.teeth(True), SK.teeth(False); V, F = join((SK.skull_at(a[0]), a[1]), (SK.skull_at((c[0] - p) @ R.T + p - [0, .002, 0]), c[1]))
        elif kind == 'foot': V, F = join(*[b[n] for n in b if (n.startswith('Left') and any(q in n for q in ('talus', 'calcaneus', 'cuboid', 'cuneiform', 'metatarsal'))) or ('left' in n and ('toe' in n or 'Navicular' in n))])
        elif kind == 'shin': V, F = join(b['Left tibia'], b['Left fibula'])
        elif kind == 'pelvis': V, F = join(b['Left hip bone'], b['Right hip bone'], b['Sacrum'])
        else: V, F = b[kind]
        V, F, _ = modded(V, F, []); np.savez(f, V=V, F=F)
    z = np.load(f); _C[kind] = (z['V'], z['F']); return _C[kind]


def long_bone(kind, a, b, r, roll=0):
    """a real long bone from a (knuckle end) to b, shaft radius r"""
    V, F = bones(kind); lo, hi = V[:, 1].min(), V[:, 1].max(); c = V[(V[:, 1] > lo + .4 * (hi - lo)) & (V[:, 1] < lo + .6 * (hi - lo))]; m = c.mean(0); rad = np.linalg.norm((c - m)[:, [0, 2]], axis=1).mean(); a, b = A3(*a), A3(*b); L = np.linalg.norm(b - a)
    k = r / rad; Q = (V - [m[0], hi, m[2]]) * [k, L / (hi - lo), k]; e = np.clip(np.abs(Q[:, 1] / L + .5) * 2, 0, 1) ** 4; Q[:, [0, 2]] *= (1 - .30 * e * min(1, r / .03))[:, None]; return tf((Q, F), frame(a - b) @ ry(roll), a)


def femur(U, name, a, b, r, bone='Hull', tri=150, roll=0, mat='bone', far=True, g2=4, dens=.9, kind='Left femur'):
    U.add(name, long_bone(kind, a, b, r, roll), mat, bone, tri, g1=(name, 'mesh', tube([A3(*a) + (A3(*b) - A3(*a)) * t for t in (0, .05, .14, .5, .84, .94, 1)], [r * q for q in (1.2, 2.1, 1.25, .95, 1.4, 1.9, 1.1)], 5)), g2=(name, 'mesh', tube([a, b], [r * 1.35] * 2, g2, (False, False))), g3=(name, 'mesh', tube([a, b], [r * 1.4] * 2, 3, (False, False))) if far else ('drop',), dens=dens)


def lash(U, name, c, ax, r, h, bone='Hull', mat='rope', n=None, far=False):
    """rope or iron wound round a joint"""
    n = n or max(2, int(h / .03)); fr = frame(ax); hi = join(*[ring(A3(*c) + fr[:, 1] * h * ((k + .5) / n - .5), r, h / n * .56, ax, 20, 6) for k in range(n)]); low = tf(lathe([(r + h / n * .4, -h / 2), (r + h / n * .4, h / 2)], 8), fr, c); low = tf(loft([[(np.sin(t) * (r + e), y, np.cos(t) * (r + e)) for t in np.linspace(0, 2 * np.pi, 8, endpoint=False)] for e, y in ((-.01, -h / 2), (h / n * .45, -h * .35), (h / n * .45, h * .35), (-.01, h / 2))], (False, False)), fr, c)
    U.add(name, [(hi, mat)], '', bone, low=low, g1=(name, 'mesh', tf(loft([[(np.sin(t) * (r + .01), y, np.cos(t) * (r + .01)) for t in np.linspace(0, 2 * np.pi, 6, endpoint=False)] for y in (-h / 2, h / 2)], (False, False)), fr, c)), g2=('drop',), g3=('drop',), dens=.8)


def skull(U, name, c, R, s=1.0, bone='Hull', tri=1100, eyes=True, far=True, jaw=True, mat='bone'):
    """anatomical skull, s = 1 is a man's; its centre goes to c, facing R's z"""
    o = np.array([0, 1.60, .06]); f = lambda m: tf((np.asarray(m[0]) - o, m[1]), R, c, s); g = ((name, 'skin', 150), (name, 'mesh', f(ball((0, 1.60, .05), .115, 6, 4, (.8, 1.1, .95)))) if far else ('drop',))
    U.add(name, f(bones('skull')), mat, bone, tri, g1=(name, 'skin', 440), g2=g[0], g3=g[1], dens=1.5, imp=1.4)
    if jaw: U.add(name + 'Jaw', f(bones('jaw')), mat, bone, tri // 4, g1=(name, 'skin', 440), g2=g[0], g3=g[1], dens=1.3); U.add(name + 'Teeth', f(bones('teeth')), 'teeth' if mat == 'bone' else mat, bone, tri // 4, g2=('drop',), g3=('drop',), dens=1.2)
    if eyes: b = SK.B(); e = SK.skull_at(b['Left lacrimal bone'][0]).mean(0); e = np.array([.041, e[1] - .002, e[2] - .012]); U.add(name + 'Eyes', f(join(ball(e, .017, 10, 7), ball(e * [-1, 1, 1], .017, 10, 7))), 'mint', bone, 90, g2=(name + 'E', 'mesh', f(join(box(e + [0, 0, .012], (.03, .03, .02)), box(e * [-1, 1, 1] + [0, 0, .012], (.03, .03, .02))))), g3=('drop',), dens=.8)


def ann(c, r0, r1, w, n, ph=0.0):
    """ring in the YZ plane, axis X, square section"""
    a = np.linspace(0, 2 * np.pi, n, endpoint=False) + ph; P = np.array([[(x, r * np.cos(t), r * np.sin(t)) for r, x in ((r1, w / 2), (r1, -w / 2), (r0, -w / 2), (r0, w / 2))] for t in a]); V, F = grid(np.concatenate([P, P[:1]]), True); k = n * 4; F = [tuple(i % k for i in f) for f in F]; return tf(fix(V[:k], F), None, c)


def wheel(U, name, c, R, bone, side, spokes=10, w=.10, hub=.14, wood='wood_dark', seg=16, iron='iron'):
    """spoked wheel: axis X, `side` = outward sign; iron tyre with nails, felloes, turned spokes, banded hub"""
    c = A3(*c); a = np.linspace(0, 2 * np.pi, spokes, endpoint=False) + .2; dr = [A3(0, np.cos(t), np.sin(t)) for t in a]; nf = spokes // 2; r0, r1 = R * .80, R * .95; fl = []
    for k in range(nf):
        t = np.linspace(k / nf, (k + 1) / nf, 9)[:, None] * 2 * np.pi + .2 + [[-.0]]; t = t.ravel(); t[0] += .006 / R; t[-1] -= .006 / R; fl.append(loft([[A3(x, r * np.cos(q), r * np.sin(q)) + c for r, x in ((r1, w / 2), (r1, -w / 2), (r0, -w / 2), (r0, w / 2))] for q in t]))
    tn = np.linspace(0, 2 * np.pi, nf * 3, endpoint=False) + .3
    U.add(name + 'Rim', [(join(*fl), wood, [BV(.010, 1)]), (ann(c, r1 - .002, R, w * .92, 48), iron, [BV(.004, 1)]), (join(*[dome(c + A3(side * w * .5, np.cos(q) * R * .875, np.sin(q) * R * .875), (side, 0, 0), .012) for q in tn]), iron)], '', bone, low=ann(c, r0, R, w, seg), g1=(name + 'R', 'mesh', ann(c, r0, R, w, 12)), g2=(name + 'W', 'mesh', join(ann(c, r0, R, w, 8), *[obox(c - d * R * .85, c + d * R * .85, w * .5, .05 * R / .6 + .02, np.cross(d, [1, 0, 0])) for d in (A3(0, 1, 0), A3(0, .5, .866), A3(0, -.5, .866))])), g3=(name + 'W', 'mesh', loft([[A3(x, R * np.cos(t), R * np.sin(t)) + c for t in np.linspace(0, 2 * np.pi, 10, endpoint=False)] for x in (-w / 2, w / 2)])), dens=1.0)
    g = dict(g2=(name + 'W', 'mesh', None), g3=(name + 'W', 'mesh', None)); q = hub * .30; X = A3(1, 0, 0)
    sp = lambda n, k: join(*[tube([c + d * hub * .7, c + d * R * .25, c + d * R * .5, c + d * R * .82], [q * 1.0, q * 1.1, q * .8, q * .95], n, (False, False), hint=(1, 0, 0)) if k else tube([c + d * hub * .7, c + d * R * .82], [q * 1.05, q * .95], n, (False, False), hint=(1, 0, 0)) for d in dr])
    U.add(name + 'Spokes', [(sp(10, 1), wood, [])], '', bone, low=sp(4, 0), g1=(name + 'S', 'mesh', sp(3, 0)), dens=.9, **g)
    pr = [(.02, -.75), (.62, -.75), (.72, -.6), (.86, -.5), (1, -.3), (1, .3), (.88, .55), (.74, .8), (.60, 1.05), (.42, 1.12), (.02, 1.15)]; H = lambda pr, n: tf(lathe([(r * hub, y * hub) for r, y in pr], n), np.stack([[0, 1, 0], [side, 0, 0], [0, 0, 1]], 1), c)
    bd = lambda y, r: ring(c + X * side * y * hub, r * hub, hub * .055, X, 24, 6)
    U.add(name + 'Hub', [(fix(*H(pr, 24)), wood), (join(bd(-.45, .93), bd(.38, 1.0), bd(.78, .80), fix(*H([(.45, 1.10), (.44, 1.24), (.30, 1.32), (.02, 1.34)], 14))), iron)], '', bone, low=fix(*H([(.72, -.7), (1, -.3), (1, .35), (.72, .85), (.42, 1.22), (.01, 1.32)], 8)), g1=(name + 'H', 'mesh', fix(*H([(.9, -.7), (1, .35), (.42, 1.25), (.01, 1.3)], 6))), dens=1.0, **g)


def hem(U, name, a, b, drop, n, out, bone='Hull', mat='team', point=.32, wave=.018, tri=None, seed=0, far=True, trim=True, dens=1.0):
    """hanging cloth from a to b cut into n pointed tongues; `out` = the side it faces"""
    a, b = A3(*a), A3(*b); r = np.random.default_rng(abs(int(seed))); nx, ny = n * 10 + 1, 10; o = nz(out); u = np.linspace(0, 1, nx); f = (u * n) % 1; f[-1] = 1; k = np.minimum((u * n).astype(int), n - 1); ln = r.uniform(.88, 1.06, n)[k]; pt = 1 - np.abs(2 * f - 1) ** 1.6; L = drop * (1 - point + point * pt) * ln
    P = np.array([[a + (b - a) * u[i] - A3(0, 1, 0) * L[i] * v + o * (wave * np.sin(i * .9 + k[i]) * v + wave * 1.3 * np.cos((2 * f[i] - 1) * 2.6) * v ** .7 + .01 * v) for i in range(nx)] for v in np.linspace(0, 1, ny)]); V, F = grid(P); nn = np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][2]] - V[F[0][0]]); F = F if nn @ o > 0 else [q[::-1] for q in F]
    pts = [(0, 0), (1, 0)]; lo = []; m = np.linspace(0, 1, n + 1)
    def flat(step, z=.01):
        V, F = [], []
        for i in range(0, n, step):
            j = min(n, i + step); q = len(V); x0, x1 = a + (b - a) * m[i], a + (b - a) * m[j]; dn = A3(0, -drop, 0); V += [x0 + o * z, x1 + o * z, x1 + dn * (1 - point) + o * z * 2, (x0 + x1) / 2 + dn + o * z * 2.5, x0 + dn * (1 - point) + o * z * 2]; F += [(q, q + 1, q + 2, q + 3, q + 4)]
            V += [v - o * .006 for v in V[-5:]]; F += [(q + 9, q + 8, q + 7, q + 6, q + 5)]
        V = np.array(V); e = np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][2]] - V[F[0][0]]) @ o; return V, F if e > 0 else [f[::-1] for f in F]
    U.add(name, (V, F), mat, bone, tri or n * 24, sheet=True, th=.008, g1=(name, 'mesh', flat(1)), g2=(name, 'mesh', flat(1)), g3=(name, 'mesh', flat(max(1, n // 3))) if far else ('drop',), dens=dens)


def flag(U, name, p, d, L, H, bone, seed=0, mat='team', drop=.16):
    """torn pennant from the pole at p blowing along d, H high"""
    r = np.random.default_rng(abs(int(seed))); d = nz(d); n = np.cross(d, [0, 1, 0]); u = np.linspace(0, 1, 26); q = np.linspace(.5, -.5, 13); P = np.array([[A3(*p) + d * L * x + A3(0, y * H * (1 - .35 * x) - drop * x * x, 0) + n * (.10 * L * np.sin(x * 6.5 + y * 1.2) * x ** .7) for y in q] for x in u]); cut = .16 * L * np.abs(np.sin(q * 9 + seed)); P[-1] -= d * cut[:, None]; P[-2] -= d * cut[:, None] * .6; V, F = grid(P)
    s = lambda nx: grid(np.array([[A3(*p) + d * L * x * .97 + A3(0, y * H * (1 - .35 * x) - drop * x * x, 0) + n * (.10 * L * np.sin(x * 6.5) * x ** .7) for y in (.5, -.5)] for x in np.linspace(0, 1, nx)])); two = lambda m: (np.concatenate([m[0] + n * .004, m[0] - n * .004]), list(m[1]) + [tuple(i + len(m[0]) for i in f[::-1]) for f in m[1]])
    fx = lambda m: m if np.cross(m[0][m[1][0][1]] - m[0][m[1][0][0]], m[0][m[1][0][2]] - m[0][m[1][0][0]]) @ n > 0 else (m[0], [f[::-1] for f in m[1]])
    U.add(name, fx((V, F)), mat, bone, 150, sheet=True, th=.006, g1=None, g2=(name, 'mesh', two(fx(s(4)))), g3=(name, 'mesh', two(fx(s(2)))))


def chn(U, name, pts, bone, link=.09, thick=.015, mat='iron', tri=30, far=False):
    """hanging chain; link by link near, a thin bar far away"""
    m = chain(pts, link, thick, 14, 7); lo = chain(pts, link, thick, 6, 3); P = np.asarray(pts, float); P = P if len(P) < 5 else P[np.linspace(0, len(P) - 1, 5).astype(int)]; t = tube(P, link * .24, 3, (False, False)); U.add(name, [(m, mat)], '', bone, low=lo, g1=(name, 'mesh', chain(pts, link, thick * 1.1, 4, 3)) if len(lo[1]) > 400 else (name, 'mesh', lo), g2=(name, 'mesh', t), g3=(name, 'mesh', t) if far else ('drop',), dens=.55)


def sag(a, b, d, n=9): a, b = A3(*a), A3(*b); t = np.linspace(0, 1, n)[:, None]; return a + (b - a) * t - A3(0, 1, 0) * d * 4 * t * (1 - t)


def lantern(U, name, top, bone='Hull', s=1.7, far=True):
    """mint ghost lantern hanging from `top`: bronze roof, iron cage, light"""
    c = A3(*top) - [0, .022 * s, 0]; m = []; T = lambda x: tf(x, None, c, s); g3 = (name + 'L', 'mesh', T(box((0, -.105, 0), (.075, .13, .075)))) if far else ('drop',)
    roof = lathe([(.0, .004), (.010, 0), (.018, -.014), (.050, -.034), (.060, -.040), (.060, -.046), (.0, -.046)], 18); base = lathe([(.0, -.162), (.046, -.162), (.056, -.168), (.056, -.180), (.036, -.190), (.0, -.194)], 18); cage = [tube([A3(np.sin(q) * .047, -.044, np.cos(q) * .047), A3(np.sin(q) * .047, -.166, np.cos(q) * .047)], .0045, 6) for q in np.pi / 3 * np.arange(6)]
    lo = join(lathe([(.003, .004), (.018, -.014), (.060, -.043), (.0, -.046)], 7), lathe([(.0, -.162), (.056, -.166), (.050, -.184), (.0, -.192)], 7)); U.add(name + 'Cap', [(T(fix(*roof)), 'verdigris'), (T(fix(*base)), 'verdigris'), (T(join(*cage, ring((0, .012, 0), .015, .004, (0, 0, 1), 12, 6), ring((0, -.105, 0), .048, .003, (0, 1, 0), 18, 6))), 'blackiron')], '', bone, low=T(fix(*lo)), g2=(name + 'C', 'mesh', T(join(box((0, -.03, 0), (.10, .035, .10)), box((0, -.176, 0), (.095, .03, .095))))), g3=('drop',), dens=1.3, g1=(name + 'C1', 'mesh', T(join(box((0, -.03, 0), (.10, .035, .10)), box((0, -.176, 0), (.095, .03, .095))))))
    U.add(name + 'Glow', [(T(fix(*lathe([(.0, -.05), (.040, -.05), (.042, -.105), (.040, -.162), (.0, -.162)], 14))), 'mint'), (T(join(*cage)), 'blackiron')], '', bone, low=T(box((0, -.105, 0), (.078, .118, .078))), g1=(name + 'G1', 'mesh', T(box((0, -.105, 0), (.075, .118, .075)))), g2=(name + 'L', 'mesh', T(box((0, -.105, 0), (.075, .118, .075)))), g3=g3, dens=.9)


def tag(U, name, c, R, bone, s=2.0):
    """debt note with a wax seal, larger than life so that it reads on a machine"""
    n0 = len(U.parts); props.tag(U, c, R, bone, (.075 * s, .115 * s), name, dens=1.2)
    for p in U.parts[n0:]: p['g3'] = ('drop',)
import props


def crew_leg(U, n, hip, knee, ankle, sx, up, lo, tri=(110, 120, 100), rag=True):
    """one leg of the skeleton crew under a roof"""
    hip, knee, ankle = map(lambda q: A3(*q), (hip, knee, ankle)); mir = lambda m: m if sx > 0 else tf(m, None, None, (-1, 1, 1))
    def place(kind, a, b, k):
        V, F = mir(bones(kind)); t = V[V[:, 1] > V[:, 1].max() - .02].mean(0); e = V[V[:, 1] < V[:, 1].min() + .014].mean(0); return SK.seg(t, e, a, b, wid=k)(V), F
    U.add(n + 'Fem', place('Left femur', hip, knee, 1.15), 'bone', up, tri[0], g2=(n + 'u', 'mesh', tube([hip, knee], [.03, .03], 3, (False, False))), g3=(n + 'u', 'mesh', tube([hip, knee], [.035, .035], 3, (False, False))), dens=.8)
    U.add(n + 'Shin', place('shin', knee, ankle, 1.2), 'bone', lo, tri[1], g2=(n + 'l', 'mesh', tube([knee, ankle], [.03, .025], 3, (False, False))), g3=(n + 'l', 'mesh', tube([knee, ankle], [.035, .03], 3, (False, False))), dens=.8)
    V, F = bones('foot'); c = V[V[:, 2] < V[:, 2].min() + .04].mean(0); toe = V[V[:, 2] > V[:, 2].max() - .05].mean(0); ang = np.degrees(np.arctan2(toe[0] - c[0], toe[2] - c[2])); Q = (V - [c[0], V[:, 1].min(), c[2]]) @ ry(6 - ang).T * 1.15; Q, F = mir((Q, F)); Q = Q + [ankle[0], .003, ankle[2] - .045]
    fb = box((ankle[0] + sx * .01, .035, ankle[2] + .06), (.085, .07, .25)); U.add(n + 'Foot', (Q, F), 'bone', lo, tri[2], g1=None, g2=(n + 'f', 'mesh', fb), g3=(n + 'f', 'mesh', fb), dens=.8)
    if rag:
        r = np.random.default_rng(abs(hash(n)) % 999); t = np.linspace(0, 2 * np.pi, 29); d = nz(knee - hip); fr = frame(d); L = np.linalg.norm(knee - hip); P = np.array([[hip + d * L * (.02 + v * (.80 + .22 * np.sin(q * 5 + r.uniform(0, .3)))) + (fr[:, 0] * np.cos(q) + fr[:, 2] * np.sin(q)) * (.062 + .03 * v + .010 * np.sin(q * 4 + v * 3)) for q in t] for v in np.linspace(0, 1, 9)]); V, F = grid(P); m = np.cross(V[F[0][1]] - V[F[0][0]], V[F[0][2]] - V[F[0][0]]) @ (V[F[0][0]] - hip); F = F if m > 0 else [f[::-1] for f in F]
        U.add(n + 'Rag', (V, F), 'wool_grey', up, 110, sheet=True, th=.005, g2=(n + 'u', 'mesh', None), g3=(n + 'u', 'mesh', None), dens=.7)


def ashlar(o, X, Y, w, h, rows, bw, t=.03, seed=0, skip=None):
    """courses of cut stone on the plane at corner o: X along, Y up, standing out by t"""
    r = np.random.default_rng(abs(int(seed))); o = A3(*o); X, Y = nz(X), nz(Y); Z = np.cross(X, Y); out = []; hh = h / rows
    for k in range(rows):
        x = -bw * (.5 if k % 2 else 0)
        while x < w - .01:
            a, b = max(x, 0) + .005, min(x + bw, w) - .005; x += bw
            if b - a < .03 or (skip and skip((a + b) / 2, (k + .5) * hh)): continue
            out.append(obox(o + X * a + Y * (k + .5) * hh + Z * (t / 2 + r.uniform(-.004, .003)), o + X * b + Y * (k + .5) * hh + Z * t / 2, hh - .010, t, Z))
    return join(*out)


def slates(o, X, Y, w, h, rows, cols, seed=0, t=.016, ragged=.02):
    """overlapping slates on a slope: X along the eave, Y up the slope"""
    r = np.random.default_rng(abs(int(seed))); o = A3(*o); X, Y = nz(X), nz(Y); Z = np.cross(X, Y); out = []; hh = h / rows; ww = w / cols
    for k in range(rows):
        for i in range(cols + k % 2):
            a, b = max(0, (i - .5 * (k % 2)) * ww) + .004, min(w, (i + 1 - .5 * (k % 2)) * ww) - .004; y0 = k * hh - r.uniform(0, ragged) * (k > 0)
            if b - a > .02: c = o + X * (a + b) / 2; out.append(obox(c + Y * y0 + Z * (.034 + r.uniform(0, .006)), c + Y * min(h, y0 + hh * 1.4) + Z * .010, b - a, t, Z))
    return join(*out)


def lath(prof, n, c=(0, 0, 0), R=None): return fix(*tf(lathe(prof, n), R, c))
def turned(U, name, prof, c, mat, bone='Hull', n=24, n0=10, n1=7, far=True, low=None, R=None, dens=1.0, flutes=0):
    """turned piece; `low` = the simpler outline used by the game mesh"""
    pr = [p[:2] for p in prof]; q = low or pr; hi = lath(pr, n, c, R)
    if flutes: a = np.linspace(0, 2 * np.pi, n, endpoint=False); G = np.array([[(rr * k * np.sin(t), y, rr * k * np.cos(t)) for t in a for k in [1 - (.09 * abs(np.sin(t * flutes / 2)) if f else 0)]] for rr, y, f in [(p[0], p[1], len(p) > 2) for p in prof]]); hi = fix(*tf(grid(G, True), R, c))
    m2 = lath([q[0], q[len(q) // 2], q[-1]] if len(q) > 3 else q, 5, c, R); U.add(name, [(hi, mat)], '', bone, low=lath(q, n0, c, R), g1=(name, 'mesh', lath(q, n1, c, R)), g2=(name, 'mesh', m2), g3=(name, 'mesh', m2) if far else ('drop',), dens=dens)
