"""Choir parts shared by the buildings: stone bases, pewter and enamel bands, crystal clusters, cores, windows, and the
Choir's scaffolding (floating guide forks and half-sung crystals)."""
from cx import *


def base(B, hw, ch, z0, z1, seed=0, per=0.5, looks='1234', team=True, hd=None, inset=0.34, inner=True, band=True):
    """One step of a base: worn dark blocks round the rim, honed paving inside, a pewter band with team enamel let into the top."""
    hd = hd or hw; o = octo(hw, ch, hd); i = octo(hw - inset, max(0.05, ch - inset * 0.42), hd - inset)
    B.add(ring_blocks(o, i, z0, z1, 'stone', seed=seed, per=per, bev=0.022, chips=1), looks, keep=3 if hw > 0.7 else 0)
    if inner:
        r = i; w = hw - inset; k = 0
        while w > 0.42:
            q = max(0.1, w - 0.42); j = octo(q, max(0.03, r[1][0] * 0 + (w - r[1][0]) * q / w), max(0.1, hd - hw + q))
            B.add(ring_blocks(r, j, z0, z1 - 0.012, 'paving', seed=seed + 50 + k, per=0.62, bev=0.010), looks); r, w, k = j, q, k + 1
        B.add(block(r, z0, z1 - 0.012, 'paving', seed=seed + 99, bev=0.01), looks)
    if band:
        m = octo(hw - 0.13, ch - 0.05, hd - 0.13)
        B.add(ring_bars(m, z1 + 0.004, 0.13, 0.04, 'pewter', seed=seed + 3), looks)
        if team: B.add(ring_bars(m, z1 + 0.018, 0.075, 0.034, 'team', seed=seed + 5, bev=0.004), looks, keep=2 if hw > 0.7 else 0)


def steps(B, w, y, z1, n=3, run=0.16, looks='1234', seed=0):
    """Front steps going down towards -Y from (0, y) at height z1."""
    for i in range(n):
        z = z1 * (n - i) / (n + 1)
        B.add(block(rect(w, run + 0.06, 0, y - run * (i + 0.5) + 0.02), 0, z, 'paving', seed=seed + i, bev=0.018, chips=2), looks)


def cluster(B, c, L, r, out=(0, 0), n=6, seed=0, looks='34', spread=0.55, mat='frost', small='smoke', tilt=0.25, cut=None, big=1, keep=0, tip=1.0, zs=1.0):
    """Quartz growing out of the ground: tall points in the middle with parallel growths fused on, small ones leaning out."""
    g = np.random.RandomState(seed); c = np.asarray(c, float); o = V(out[0], out[1], 0); o = unit(o) if np.linalg.norm(o) else o
    P = []
    for i in range(big):
        ax = unit(o * tilt + V(g.normal(0, 0.05), g.normal(0, 0.05), 1)); p = c + V(g.normal(0, r * 0.9), g.normal(0, r * 0.9), 0) * (i > 0)
        l = L * (1 - 0.22 * i); P.append(crystal(p, ax, l, r * (1 - 0.12 * i), seed + i, mat, tip=tip))
        for k in range(2):      # parallel growth
            a = g.uniform(0, TAU); q = p + align(ax) @ V(math.cos(a) * r * 0.8, math.sin(a) * r * 0.8, 0)
            P.append(crystal(q, ax + g.normal(0, 0.015, 3), l * g.uniform(0.45, 0.8), r * g.uniform(0.35, 0.55), seed + 31 + i * 5 + k, mat, chips=1, tip=tip))
    B.add(P, looks, cut=cut, keep=keep)
    S = []
    for i in range(n):
        a = (math.atan2(o[1], o[0]) if np.linalg.norm(o) else 0) + (i + g.uniform(-0.3, 0.3)) * (TAU / n if not np.linalg.norm(o) else 2.6 / n) - (1.3 if np.linalg.norm(o) else 0)
        d = V(math.cos(a), math.sin(a), 0); l = L * g.uniform(0.18, 0.45) * zs
        S.append(crystal(c + d * r * g.uniform(0.9, 1.6), d * g.uniform(0.3, 1) * spread + V(0, 0, 1), l, r * g.uniform(0.25, 0.5), seed + 60 + i, small if i % 3 else mat, chips=1, tip=tip))
    B.add(S, looks, cut=cut)
    return P


def growing(B, c, L, r, n=5, seed=0, looks='12', frac=0.45, spread=0.3):
    """Half-sung crystals: dull stubs with light at the growing face."""
    g = np.random.RandomState(seed); c = np.asarray(c, float)
    for i in range(n):
        a = TAU * i / n + g.uniform(-0.3, 0.3); d = V(math.cos(a), math.sin(a), 0); k = 0 if i == 0 else 1
        ax = unit(d * spread * k * g.uniform(0.4, 1) + V(0, 0, 1)); l = L * (1 if i == 0 else g.uniform(0.35, 0.7)); p = c + d * r * 1.3 * k
        h = l * frac * g.uniform(0.8, 1.2)
        B.add(crystal(p, ax, l, r * (1 if i == 0 else 0.6), seed + i, 'unlit', chips=1), looks, cut={s: (ax, ax @ p + h) for s in looks})


def lattice(B, r, z0, z1, n=3, looks='2', hoops=(), seed=0, ph=0.5, c=(0, 0), w=0.035, sp=0.2):
    """The Choir's scaffolding: thin tuning-fork masts floating round the work, and broken hoops of guide rod."""
    for i in range(n):
        a = ph + TAU * i / n; p, _ = fork((c[0] + r * math.cos(a), c[1] + r * math.sin(a), z0), z1 - z0, sp, w, w, 'pewter', yaw=a + math.pi / 2, stem=0.02, n=5, dens=0.6)
        B.add(p, looks, keep=2)
    for k, z in enumerate(hoops):
        for j in range(4):
            B.add(hoop((c[0], c[1], z), r, w * 0.8, w * 0.8, 'pewter_dark', n=8, arc=(j / 4 + 0.03 + k * 0.1, j / 4 + 0.2 + k * 0.1), dens=0.6), looks)


def hover(B, r, z, n=6, size=0.3, looks='2', seed=0, dz=0.3, mat='unlit', c=(0, 0), w=0.22, dens=1.0):
    g = np.random.RandomState(seed)
    for i in range(n):
        a = TAU * i / n + g.uniform(-0.25, 0.25); l = size * g.uniform(0.75, 1.25); rr = r * g.uniform(0.92, 1.08)
        B.add(shard((c[0] + rr * math.cos(a), c[1] + rr * math.sin(a), z + g.uniform(-dz, dz)), (-math.sin(a) * 0.35, math.cos(a) * 0.35, 1), l, l * w, seed + i, mat, sides=g.randint(4, 7), dens=dens), looks)


def team_tri(c, size, face, roll=0.0, th=0.05, mat='team'):
    """A floating enamel triangle in a pewter rim, point down, facing `face`."""
    f = unit(face); x = unit(np.cross((0, 0, 1), f)); y = np.cross(f, x); R = np.stack([x, y, f], 1) @ rot((0, 0, 1), roll)
    p = [(size * math.cos(math.radians(a)), size * math.sin(math.radians(a))) for a in (-90, 30, 150)]
    q = [(1.28 * a, 1.28 * b) for a, b in p]
    return [block(q, -th * 0.35, th * 0.35, 'pewter', bev=0.012, R=R, t=c, brk='break_metal', seed=1), block(p, -th / 2, th / 2, mat, bev=0.008, R=R, t=c, brk='break_metal', seed=2)]


def ingots(B, c, yaw=0.0, L=0.42, looks='123', s=0.13):
    R = rot((0, 0, 1), yaw)
    for row, cnt in enumerate((3, 2, 1)):
        for i in range(cnt):
            x = (i - (cnt - 1) / 2) * s * 1.05; z = row * s * 0.8; o = np.asarray(c) + R @ V(x, 0, z + s * 0.4)
            B.add(bar(o - R @ V(0, L / 2, 0), o + R @ V(0, L / 2, 0), s * 0.95, s * 0.76, 'pewter', seed=row * 3 + i, bev=0.02, dens=0.6), looks)


def heap(B, c, r=0.3, n=7, L=0.45, looks='123', seed=0, mat='unlit', rr=0.08):
    """Loose crystal lying in a heap."""
    g = np.random.RandomState(seed); c = np.asarray(c, float)
    for i in range(n):
        a = g.uniform(0, TAU); q = r * math.sqrt(g.uniform(0, 1)) * (0.5 if i > n * 0.6 else 1); l = L * g.uniform(0.6, 1.2); k = rr * g.uniform(0.7, 1.3); b = g.uniform(0, TAU)
        z = k * 0.75 + (k * 1.5 if i > n * 0.6 else 0); ax = unit(V(math.cos(b), math.sin(b), g.uniform(-0.15, 0.25)))
        B.add(crystal(c + V(q * math.cos(a), q * math.sin(a), z) - ax * l / 2, ax, l, k, seed + i, mat, sink=0.0, chips=1), looks)


def rubble(B, spots, seed=0, looks='d', n=6, size=0.3, mats=('frost', 'smoke', 'stone')):
    """What has fallen: broken points and blocks lying about each (x, y, spread)."""
    g = np.random.RandomState(seed)
    for k, (x, y, s) in enumerate(spots):
        for i in range(n):
            a = g.uniform(0, TAU); q = s * math.sqrt(g.uniform(0, 1)); l = size * g.uniform(0.4, 1.3); m = mats[g.randint(len(mats))]
            p = V(x + q * math.cos(a), y + q * math.sin(a), l * 0.18); ax = unit(V(g.normal(), g.normal(), g.normal() * 0.35))
            pl = []
            for j in range(8):
                nn = unit(g.normal(size=3) * [1, 1, 1]); w = l * (0.5 if abs(nn @ ax) > 0.6 else 0.26) * g.uniform(0.7, 1.1); pl.append((nn, nn @ p + w, 3))
            pl += [(ax, ax @ p + l * 0.5, 3), (-ax, -ax @ p + l * 0.5, 3)] + [(s_ * e, s_ * e @ p + l * 0.3, 3) for e in (V(1, 0, 0), V(0, 1, 0), V(0, 0, 1)) for s_ in (-1, 1)]
            B.add(Convex(pl, m, axis=ax, seed=seed + k * 40 + i, dens=0.7), looks, hard=True)


def fallen(B, a, b, r, seed=0, mat='frost', looks='d'):
    """A crystal column that has come down from a to b."""
    a, b = np.asarray(a, float), np.asarray(b, float); L = np.linalg.norm(b - a); ax = (b - a) / L; g = np.random.RandomState(seed)
    p = crystal(a, ax, L, r, seed, mat, sink=0.0, chips=2); f = g.uniform(0.35, 0.6)
    B.add(p, looks, hard=True)


# ------------------------------------------------------------------ cathedral work
def body(z_bot, z0, z1, z_top, r, seed, mat='frost', c=(0, 0), sides=6, r1=None, ph=0.0, chips=3, jit=0.05, dens=1.0):
    """A great upright crystal: point below, faceted shaft from z0 to z1 (r to r1), point above."""
    g = np.random.RandomState(seed); r1 = r1 or r; pl = []; ap = math.cos(math.pi / sides); C = V(c[0], c[1], 0)
    for i in range(sides):
        a = ph + (i + 0.5) * TAU / sides; k = 1 + g.uniform(-jit, jit) * 0.5
        n = unit(V(math.cos(a) * (z1 - z0), math.sin(a) * (z1 - z0), r * ap - r1 * ap)); p = V(math.cos(a) * r * ap * k, math.sin(a) * r * ap * k, z0) + C; pl.append((n, n @ p, 3))
        if z_top > z1 + 0.01:
            q = z_top + g.uniform(0, jit) * (z_top - z1) * 2; n = unit(V(math.cos(a) * (z_top - z1), math.sin(a) * (z_top - z1), r1 * ap)); pl.append((n, n @ (V(0, 0, q) + C), 3))
        if z_bot < z0 - 0.01:
            n = unit(V(math.cos(a) * (z0 - z_bot), math.sin(a) * (z0 - z_bot), -r * ap)); pl.append((n, n @ (V(0, 0, z_bot) + C), 3))
    if z_top <= z1 + 0.01: pl.append((V(0, 0, 1), z1, 3))
    if z_bot >= z0 - 0.01: pl.append((V(0, 0, -1), -z0, 3))
    for k in range(chips):
        a = ph + g.randint(sides) * TAU / sides; n = unit(V(math.cos(a), math.sin(a), g.uniform(-.5, .5) * min(1, 0.35 * r / max(z1 - z0, 1e-3)))); z = g.uniform(z0, z1); f = (z - z0) / max(z1 - z0, 1e-3)
        pl.append((n, n @ (V(math.cos(a) * (r + (r1 - r) * f), math.sin(a) * (r + (r1 - r) * f), z) + C) - r * g.uniform(0.03, 0.09), 0))
    return Convex(pl, mat, seed=seed, dens=dens, foot=z0 - 0.3 * (z1 - z0))


def ribs(z0, z1, r, r1=None, sides=6, ph=0.0, w=0.05, c=(0, 0), mat='pewter', skip=()):
    r1 = r1 or r; out = []
    for i in range(sides):
        if i in skip: continue
        a = ph + i * TAU / sides; d = V(math.cos(a), math.sin(a), 0); C = V(c[0], c[1], 0)
        out.append(bar(C + d * (r + 0.004) + V(0, 0, z0), C + d * (r1 + 0.004) + V(0, 0, z1), w * 1.25, w, mat, up=d, seed=i))
    return out


def girdle(z, r, sides=6, ph=0.0, w=0.07, h=0.10, c=(0, 0), mat='pewter', team=True):
    """A band round a crystal shaft, with enamel let into it."""
    R = ring_bars(ngon(r + w * 0.45, sides, ph, c), z, w, h, mat, bev=0.012)
    T = ring_bars(ngon(r + w * 0.45 + w * 0.5, sides, ph, c), z, 0.012, h * 0.42, 'team', gap=0.05, bev=0.003) if team else []
    return R, T


def arch(w, h, spring, n=8):
    """A pointed arch outline (2D, from the left foot over the top to the right foot)."""
    r = (h - spring) ** 2 / w + w / 4; pts = [(-w / 2, 0), (-w / 2, spring * 0.5)]
    a1 = math.asin(min(1, (h - spring) / r)); 
    L = [(-w / 2 + r - r * math.cos(a), spring + r * math.sin(a)) for a in np.linspace(0, a1, n)]
    return pts + L + [(-x, y) for x, y in L[::-1][1:]] + [(w / 2, spring * 0.5), (w / 2, 0)]


def lancet(B, c, face, w, h, looks='34', mat='violet', depth=0.05, frame=0.05, seed=0, bars=True, unlit='3'):
    """A pointed window of coloured glass in a pewter frame, its foot at c, looking along `face` (level or leaning)."""
    f = unit(face); x = unit(np.cross((0, 0, 1), f)); y = np.cross(f, x); R = np.stack([x, y, f], 1); c = np.asarray(c, float); o = arch(w, h, h - w * 0.95)
    k = [p for i, p in enumerate(o) if i in (0, len(o) - 1) or i % 2 == 0]
    def pane(m, lk, sd):
        mid = len(o) // 2; q = o[2:mid + 1:2]; q = q if q[-1] == o[mid] else q + [o[mid]]
        for sgn in (1, -1):
            pp = [(0, 0)] + [(sgn * abs(px), py) for px, py in ([(o[0][0], 0)] + q)]
            pp = pp if sgn < 0 else pp
            a = sum(pp[i][0] * pp[(i + 1) % len(pp)][1] - pp[(i + 1) % len(pp)][0] * pp[i][1] for i in range(len(pp)))
            B.add(block(pp if a > 0 else pp[::-1], -0.02, depth * 0.4, m, bev=0, R=R, t=c, brk='break_glass', seed=sd + sgn), lk, keep=1)
    lit = ''.join(l for l in looks if l not in unlit)
    if lit: pane(mat, lit, seed)
    if any(l in looks for l in unlit): pane('unlit', ''.join(l for l in looks if l in unlit), seed)
    B.add(sweep([c + R @ V(px, py, depth * 0.5) for px, py in o], prof(frame, depth * 1.6), 'pewter', up=f, step=(2, 4, 6), seed=seed), looks, keep=1)
    B.add(bar(c + R @ V(-w / 2 - frame, -frame * 0.3, depth * 0.6), c + R @ V(w / 2 + frame, -frame * 0.3, depth * 0.6), depth * 2.2, frame, 'pewter', up=y, seed=3), looks)
    if bars:
        B.add(bar(c + f * depth * 0.4, c + R @ V(0, h * 0.98, depth * 0.4), 0.022, 0.03, 'pewter_dark', up=f), looks)
        for q in (0.3, 0.58): B.add(bar(c + R @ V(-w / 2, h * q, depth * 0.4), c + R @ V(w / 2, h * q, depth * 0.4), 0.018, 0.028, 'pewter_dark', up=f), looks)


def rose(B, c, face, r, looks='34', seed=0, n=12):
    """A rose window: petals of violet and cyan glass between pewter spokes."""
    f = unit(face); R = align(f); c = np.asarray(c, float)
    for i in range(n):
        a0, a1 = TAU * i / n, TAU * (i + 1) / n; m = (a0 + a1) / 2; P = lambda q, a: (q * math.cos(a), q * math.sin(a))
        for lk, mt, mt2 in ((''.join(l for l in looks if l != '3'), 'violet', 'core'), ('3' if '3' in looks else '', 'unlit', 'unlit')):
            if not lk: continue
            B.add(block([P(r * 0.30, a0), P(r * 0.92, a0), P(r * 0.98, m), P(r * 0.92, a1), P(r * 0.30, a1)], -0.03, 0.03, mt, bev=0, R=R, t=c, seed=seed + i, brk='break_glass'), lk, keep=1)
        d = R @ V(math.cos(a0), math.sin(a0), 0); B.add(bar(c + d * r * 0.2, c + d * r, 0.028, 0.10, 'pewter', up=f, seed=i), looks)
        B.add(hoop(c + (R @ V(math.cos(m), math.sin(m), 0)) * r * 0.70 + f * 0.035, r * 0.13, 0.02, 0.025, 'pewter_dark', axis=f, n=10, step=(2, 3, 5), dens=0.6), looks)
    B.add(shard(c, f, 0.24, r * 0.2, seed + 40, 'core', sides=6, up=0.5), looks, keep=1)
    B.add(hoop(c, r * 1.03, 0.10, 0.15, 'pewter', axis=f, n=40, step=(2, 4, 4)), looks, keep=2)
    B.add(hoop(c, r * 0.29, 0.035, 0.12, 'pewter', axis=f, n=20, step=(2, 4, 5)), looks)


def palisade(B, a, b, z0, h, r, seed=0, looks='34', mat='frost', cap=None, jag=0.0, cut=None, tip=1.0, lean=0.0):
    """A wall grown of upright quartz columns fused side by side; `cap` cuts them level at that height."""
    a, b = np.asarray(a, float), np.asarray(b, float); L = np.linalg.norm(b - a); d = (b - a) / L; n = max(1, int(round(L / (r * 1.45)))); g = np.random.RandomState(seed); out = []
    nrm = V(d[1], -d[0])
    for i in range(n):
        p = a + d * L * (i + 0.5) / n; rr = r * g.uniform(0.9, 1.15); hh = h * (1 + g.uniform(-jag, jag)); q = V(p[0], p[1], z0) + V(*(nrm * g.uniform(-0.2, 0.25) * r), 0)
        c = crystal(q, (nrm[0] * lean + g.normal(0, .008), nrm[1] * lean + g.normal(0, .008), 1), hh if cap is None else hh + 1, rr, seed + i, mat if i % 4 else ('smoke' if mat == 'frost' else mat), sink=0.05, chips=2, taper=0.008, tip=tip)
        if cap is not None:
            pl = [((V(*p_[0])), p_[1], p_[2]) for p_ in c.planes] + [(V(0, 0, 1), z0 + cap, 3)]; c = Convex(pl, c.mat, axis=c.axis, seed=c.seed, foot=z0)
        out.append(c)
    B.add(out, looks, cut=cut); return out


def bell(B, c, r, h, looks='34', clap='core', seed=0, mat='pewter'):
    c = np.asarray(c, float); pr = [(0.16, 1.0), (0.42, 0.985), (0.55, 0.92), (0.60, 0.80), (0.63, 0.60), (0.68, 0.42), (0.77, 0.25), (0.90, 0.10), (1.0, 0.02), (1.0, 0.0), (0.93, 0.0), (0.80, 0.14), (0.66, 0.34), (0.56, 0.6), (0.5, 0.85), (0.02, 0.9)]
    B.add(lathe(c, [(q * r, z * h) for q, z in pr], mat, n=28, seed=seed, wave=r * 0.5, step=(2, 3, 4), vstep=(1, 2, 3)), looks, keep=2)
    for z, q in ((0.28, 0.775), (0.62, 0.65)): B.add(hoop(c + V(0, 0, z * h), r * q, 0.03, 0.035, 'team' if z < 0.5 else 'pewter_dark', n=28, step=(2, 4, 4)), looks)
    B.add(hoop(c + V(0, 0, h * 1.06), r * 0.16, 0.05, 0.05, 'pewter_dark', axis=(0, 1, 0), n=12), looks)
    B.add(shard(c + V(0, 0, 0.02 * h), (0, 0, 1), h * 0.75, r * 0.20, seed, clap, sides=6, up=0.7), looks, keep=1)


def dish(B, c, axis, r, depth, looks='34', seed=0, lit='core', back='pewter'):
    """A sound dish: pewter bowl, glowing rings in its lining, a crystal at the focus on three struts."""
    c = np.asarray(c, float); f = unit(axis); R = align(f)
    pr = [(0.10, 0), (0.45, 0.16), (0.75, 0.48), (0.97, 0.92), (1.02, 1.0), (0.98, 1.04), (0.93, 0.96), (0.72, 0.52), (0.42, 0.22), (0.02, 0.10)]
    B.add(lathe(c, [(q * r, z * depth) for q, z in pr], back, n=32, axis=f, seed=seed, step=(2, 3, 5), vstep=(1, 2, 4)), looks, keep=2)
    for q, z in ((0.45, 0.255), (0.72, 0.55)): B.add(hoop(c + f * z * depth, r * q, 0.025, 0.02, lit, axis=f, n=24, step=(2, 3, 4), brk='break_glass'), looks)
    B.add(hoop(c + f * depth * 1.02, r * 1.02, 0.05, 0.06, 'team', axis=f, n=32, step=(2, 4, 4)), looks, keep=1)
    B.add(shard(c + f * depth * 1.25, f, r * 0.55, r * 0.13, seed + 5, lit, sides=6), looks, keep=1)
    for i in range(3):
        a = TAU * i / 3; B.add(bar(c + R @ V(r * 0.8 * math.cos(a), r * 0.8 * math.sin(a), depth * 0.68), c + f * depth * 1.2, 0.022, 0.022, 'pewter_dark', up=(0.1, 1, 0.2)), looks)


def tray(B, x, y, z, looks='34', h=0.7, seed=0):
    """A little fork lamp with a lit gem."""
    B.add(fork((x, y, z), h, 0.15, 0.035, 0.05, 'pewter', stem=h * 0.35, n=6, step=(2, 3, 5))[0], looks); B.add(bar((x, y, z - 0.05), (x, y, z + h * 0.37), 0.05, 0.05, 'pewter', up=(0, 1, 0)), looks)
    B.add(shard((x, y, z + h * 0.78), (0, 0, 1), 0.24, 0.05, seed, 'core', sides=5), looks.replace('3', '') or '4')


def seeds(B, hw, z, n=40, seed=0, keepout=lambda x, y: False, lo=0.7, size=0.2, looks='4'):
    """Little points sprouting along the joints of the paving."""
    g = np.random.RandomState(seed)
    for i in range(n):
        x, y = g.uniform(-hw, hw, 2)
        if max(abs(x), abs(y)) < lo * hw or abs(x) + abs(y) > hw * 1.55 or keepout(x, y): continue
        B.add(crystal((x, y, z), (g.normal(0, .3), g.normal(0, .3), 1), size * g.uniform(0.4, 1.2), size * g.uniform(0.12, 0.2), seed + 300 + i, 'frost', chips=0), looks)


def site(B, hw, z, seed=0, sc=1.0):
    """Stage 1 and 2 clutter: survey forks, crystal heaps and pewter bars."""
    for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        B.add(fork((x * hw * 0.88, y * hw * 0.88, 0.0), 0.75, 0.15, 0.035, 0.035, 'pewter', yaw=math.atan2(y, x) + math.pi / 2, stem=0.12, n=5, dens=0.6)[0], '1', keep=2)
    heap(B, (-hw * 0.60, hw * 0.58, z), r=0.3 * sc, seed=seed + 40, looks='12', L=0.5 * sc, n=9); heap(B, (hw * 0.66, hw * 0.1, z), r=0.25 * sc, seed=seed + 60, looks='12', L=0.45 * sc)
    ingots(B, (hw * 0.60, hw * 0.60, z), 0.5, looks='12', L=0.5 * sc); ingots(B, (-hw * 0.66, -hw * 0.25, z), 1.4, looks='1', L=0.5 * sc)
