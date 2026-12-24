"""Writes every look of a machine from one kit: the unit, assembly stages, the damaged unit and the collapse pieces."""
import json
import numpy as np
import bake, export, counts
from wm import nz, V3
def clip(G, U, T, p0, n):
    """keep the side n points to. returns new G, U, T and the cut's segments"""
    d = (G - p0) @ n; P, Q, F, S = list(G), list(U), [], []; mid = {}
    def cutv(a, b):
        k = (min(a, b), max(a, b))
        if k not in mid: t = d[k[0]] / (d[k[0]] - d[k[1]]); mid[k] = len(P); P.append(G[k[0]] + (G[k[1]] - G[k[0]]) * t); Q.append(U[k[0]] + (U[k[1]] - U[k[0]]) * t)
        return mid[k]
    for f in T:
        s = d[f] >= 0
        if s.all(): F.append(tuple(f)); continue
        if not s.any(): continue
        poly = []; c = []
        for i in range(3):
            a, b = f[i], f[(i + 1) % 3]
            if d[a] >= 0: poly.append(a)
            if (d[a] >= 0) != (d[b] >= 0): m = cutv(a, b); poly.append(m); c.append((m, d[a] >= 0))
        for i in range(1, len(poly) - 1): F.append((poly[0], poly[i], poly[i + 1]))
        if len(c) == 2: a, b = (c[0][0], c[1][0]) if c[0][1] else (c[1][0], c[0][0]); S.append((a, b))
    return np.array(P), np.array(Q), np.array(F, int).reshape(-1, 3), S

A = lambda a, b, c: (V3(0, 0, c), nz(V3(-a, -b, 1))); Bl = lambda a, b, c: (V3(0, 0, c), nz(V3(a, b, -1))); Rt = lambda a, b, c: (V3(c, 0, 0), nz(V3(1, -a, -b))); Lf = lambda a, b, c: (V3(c, 0, 0), nz(V3(-1, a, b)))
s = 1.65
CH = {1: [A(-.18, .05, 2.40 * s), A(.20, -.10, 2.32 * s)], 2: [A(.10, -.06, 1.22 * s), A(-.12, .08, 1.12 * s), Bl(-.05, .10, 2.46 * s), Bl(.10, -.08, 2.36 * s), Rt(.09, 0, .03 * s), Rt(-.07, 0, -.04 * s)],
      3: [A(-.10, .07, 1.20 * s), A(.13, -.09, 1.10 * s), Bl(.06, .09, 2.48 * s), Bl(-.11, -.07, 2.38 * s), Lf(.10, 0, -.03 * s), Lf(-.08, 0, .05 * s)], 4: [Bl(-.15, .08, 1.30 * s), Bl(.18, -.10, 1.18 * s)]}
SKIP = {}  # part names left out of a piece
def pieces(K, faces, planes, wheels, rng):
    out = []
    parts = {}
    for f in faces: parts.setdefault(f[1].removesuffix('_a').removesuffix('_b').removesuffix('_bk'), []).append(f)
    for base, fs in parts.items():
        if base[0] == 'W' and base[1] in 'FB':
            if wheels: out += [(k, n, G, U, T, 'Body') for k, n, G, U, T, _ in fs]
            continue
        cloth = K.charts[fs[0][0]].kw.get('sheet')
        Q = np.concatenate([f[2] for f in fs]); mid = (Q.min(0) + Q.max(0)) / 2; w, v = np.linalg.eigh(np.cov((Q - Q.mean(0)).T)); flat = w[0] < 1e-7; rod = not cloth and not flat and w[2] > 12 * max(w[1], 1e-9); ax = v[:, 2]
        for p0, n in planes:
            nf, seg = [], []
            if rod and abs(ax @ n) < .55:                                  # a pole lying along the break falls whole to one side
                if (mid - p0) @ n < 0: fs = []; break
                continue
            for k, nm, G, U, T, bn in fs:
                G2, U2, T2, S = clip(G, U, T, p0, n)
                if len(T2): nf.append((k, nm, G2, U2, T2, 'Body'))
                seg += [(G2[a], G2[b]) for a, b in S]
            if seg and not cloth and not flat and len(seg) > 2:
                P = np.array(seg); c = P.reshape(-1, 3).mean(0); size = max(np.ptp(P.reshape(-1, 3), axis=0).max(), .05); x = nz(np.cross(n, [0, 1, .2])); y = np.cross(n, x); tip = c - n * rng.uniform(.0, .7) * min(size, .25); V = np.concatenate([P.reshape(-1, 3), [tip]]); m = len(P); T = np.stack([np.arange(m) * 2 + 1, np.arange(m) * 2, np.full(m, 2 * m)], 1)
                a = np.cross(V[T[:, 1]] - V[T[:, 0]], V[T[:, 2]] - V[T[:, 0]]).sum(0) @ -n
                if a < 0: T = T[:, ::-1]
                UV = np.clip(np.stack([(V - c) @ x, (V - c) @ y], 1) / size * .9 + .5, 0, 1); nf.append(('splint', nm + '#cut', V, UV, T, 'Body'))
            fs = nf
        if flat and fs: fs = fs + [(k, nm, G - .004 * nz(np.cross(G[T[0][1]] - G[T[0][0]], G[T[0][2]] - G[T[0][0]])), U, np.asarray(T)[:, ::-1], bn) for k, nm, G, U, T, bn in fs]      # thin skins show from both sides
        if cloth and fs and np.ptp(np.concatenate([f[2] for f in fs]), axis=0)[2] < .15: continue
        out += fs
    return out

def backs(name, faces, l):
    """which parts show their backs first, seen from 24 sides"""
    import trimesh, collections
    V, T, own, o = [], [], [], 0
    for f in faces: V.append(f[2]); T.append(np.asarray(f[4]) + o); own += [f[1]] * len(f[4]); o += len(f[2])
    if not V: return
    m = trimesh.Trimesh(np.concatenate(V), np.concatenate(T), process=False); c = m.bounds.mean(0); r = np.ptp(m.bounds, axis=0).max() * .6; fn = np.cross(m.triangles[:, 1] - m.triangles[:, 0], m.triangles[:, 2] - m.triangles[:, 0]); C = collections.Counter(); tot = 0; g = np.linspace(-r, r, 70)
    for az in range(0, 360, 45):
        for el in (5, 30, 60):
            a, e = np.radians([az, el]); d = np.array([np.sin(a) * np.cos(e), -np.cos(a) * np.cos(e), np.sin(e)]); x = nz(np.cross([0, 0, 1], d)); y = np.cross(d, x); O = (c + d * 3 * r) + (g[:, None, None] * x + g[None, :, None] * y).reshape(-1, 3); h = m.ray.intersects_first(O, np.tile(-d, (len(O), 1))); h = h[h >= 0]; tot += len(h); C.update(own[i] for i in h[fn[h] @ d < 0])
    if sum(C.values()) > .006 * tot: print(f'  backs {name} lod{l}: {100 * sum(C.values()) / tot:.1f}%', C.most_common(7), flush=True)

def emit_all(K, emit, slug, title, out, ref, lost):
    F, RW = K.faces, K.raw; import os; bk = os.environ.get('BACKS'); tag = lambda f: K.tags.get(f[1], '4'); pick = lambda t: [[f for f in F[l] if t in tag(f)] for l in range(4)]; whole = pick('4'); rng = np.random.default_rng(3); facts = {}
    K.faces = whole; [backs('unit', whole[l], l) for l in range(4) if bk]; counts.show(K, (0, 1, 2, 3)); import dock; emit(K, slug, title, out, ref, 'all', 2048, patch=dock.patch)
    def look(name, faces, raw=None, rf=None, clips=None, centre=False):
        K.faces, K.raw = faces, raw or [[]] * 4; tr = {}; off = None; nm = export.joints(ref) if rf else ['Body']
        if not rf: K.faces = [[(*f[:5], 'Body') for f in l] for l in faces]
        for l in range(4):
            if bk: backs(name, K.faces[l], l)
            m = K.mesh(l, nm)
            if centre: off = (m['P'].min(0) + m['P'].max(0)) / 2 if off is None else off; m['P'] = m['P'] - off
            tr[f'lod{l}'] = export.write(f'{out}/{slug}_{name}_lod{l}.glb', f'{title}_{name}', m, rf, clips if l == 0 else None, True); bb = [m['P'].min(0), m['P'].max(0)] if l == 0 else bb
        if rf: dock.patch(f'{out}/{slug}_{name}_lod0.glb')
        facts[name] = dict(triangles=tr, size_m=(bb[1] - bb[0]).round(2).tolist(), **({'centre_in_tower_m': off.round(3).tolist()} if centre else {})); print(name, facts[name], flush=True)
    for t in '123': look(f'stage{t}', pick(t))
    dm = [[f for f in F[l] if ('4' in tag(f) and not f[1].startswith(lost)) or 'D' in tag(f)] for l in range(4)]; look('damaged', dm, RW, ref, 'all')
    for c, pl in CH.items(): look(f'piece{c}', [pieces(K, [f for f in whole[l] if not f[1].startswith(SKIP.get(c, '~'))], pl, c == 4, rng) for l in range(4)], centre=True)
    K.faces, K.raw = F, RW; p = out + '/facts.json'; f = json.load(open(p)); f['looks'] = facts; json.dump(f, open(p, 'w'), indent=1)
