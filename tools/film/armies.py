"""Two armies meeting: interlocked at the line, pressing up behind it, banners among them, the fallen between."""
import math, numpy as np
def armies(G):
    globals().update({k: G[k] for k in ('model', 'scatter', 'height', 'line', 'tiled', 'big', 'eye', 'SHOT', 'log', 'yaw', 'film', 'FILM', 'pole')})
    r = np.random.default_rng(21); H = lambda x, z: height(x, z); men = {}; flags = {1: [], -1: []}
    def put(name, army, clip, frame, x, z, yw, tilt=(0, 0), s=1., up=0.): men.setdefault((name, army, clip, frame), []).append((x, z, yw, tilt[0], tilt[1], s, up))
    def pose(k, names):   # a pose made for this piece, if this kind of man has it yet
        b = k.replace('_skinned', ''); have = [n for n in names if f'{b}_{n}_lod0' in FILM]; return f'{b}_{r.choice(have)}' if have else None
    def kind(x, army):   # spear blocks and sword blocks alternate along the front
        q = math.sin(x / 11. + (0 if army > 0 else 2.2)) + .35 * r.standard_normal()
        return r.choice(['yari_A_skinned', 'yari_B_skinned', 'yari_C_skinned']) if q > 0 else r.choice(['samurai_v1_skinned', 'samurai_v2_skinned', 'samurai_v3_skinned'], p=[.12, .50, .38])
    # Pairs locked in a duel, scattered along the seam: blades really cross.
    room = list(SHOT.get('room', [])); duels = [tuple(q) for q in SHOT.get('duels', [])]
    if 'samurai_v2_cut_lod0' in FILM:
        for x in np.arange(-34, 74, SHOT.get('duelgap', 3.6)):
            x += r.normal(0, .8); z = float(line(x)) + r.normal(0, .35 + .25 * SHOT.get('part', 0))
            if np.hypot(x - eye[0], z - eye[2]) < SHOT.get('gap', 1.6) + .8 or any((x - a) ** 2 + (z - b) ** 2 < (c + 1) ** 2 for a, b, c in room): continue
            duels.append((x, z, int(r.choice([1, -1])), r.normal(0, .45)))
        for i_, (x, z, army, turn) in enumerate(duels):
            a = (math.pi if army > 0 else 0) + turn; q = lambda lx, lz: (x + lx * math.cos(a) + lz * math.sin(a), z - lx * math.sin(a) + lz * math.cos(a))
            A_, B_ = ('v2', 'v3'); put(f'samurai_{A_}_cut', army, None, 0, *q(0, -.51), a); put(f'samurai_{B_}_parry', -army, None, 0, *q(.10, .51), a + math.pi); room.append((x, z, 1.25))
    for army in (1, -1):
        face = math.pi if army > 0 else 0.
        for row in range(SHOT.get('rows', 15)):
            for x in np.arange(-46, 92, .92):
                if r.uniform() < (.08 if row < 3 else .18 + .028 * row) + .55 * max(0., float(tiled(big, .5, np.array(x * 2.2 + 300 * army), np.array(row * 2.5))) - .35) * (row > 3): continue
                x += r.normal(0, .22 + .012 * row); d = .62 + row * 1.12 + (row > 8) * 3.5 + r.normal(0, .18 + .03 * row) + (r.uniform(-.7, .3) if row == 0 else 0) + SHOT.get('part', 0) * (.25 + .75 * float(np.clip(.5 + .8 * tiled(big, .5, np.array(x * 1.6), np.array(77.)), 0, 1))) * (1 if row else r.uniform(.1, 1.)); z = float(line(x)) + army * d
                if (x - eye[0]) ** 2 + (z - eye[2]) ** 2 < SHOT.get('gap', 1.6) ** 2 or any((x - a) ** 2 + (z - b) ** 2 < c * c for a, b, c in room): continue
                k = kind(x, army); spear = k.startswith('yari'); y = face + r.normal(0, .32 if row < 3 else .16); s = .95 + .09 * r.uniform()
                f = pose(k, ['thrust1', 'thrust2', 'thrust1', 'pushed', 'cut', 'parry', 'stagger'] if row < 2 else ['charge', 'charge1', 'charge2', 'run1', 'run2']) if row < 13 else None
                if f and row < 2 and r.uniform() < .07: f = pose(k, ['fall', 'kneel']) or f
                if f and (row < 3 or r.uniform() < .8): put(f, army, None, 0, x, z, y, (r.normal(0, .04), r.normal(0, .04)), s)
                elif row < 2: put(k if spear else k + '_guard', army, 2, int(r.integers(0, 3)) * 30, x, z, y, (r.normal(.10, .08), r.normal(0, .07)), s)
                elif row < 4 and spear: put(k, army, 2, int(r.integers(0, 3)) * 30, x, z, y, (r.normal(.07, .06), r.normal(0, .05)), s)
                else: put(k, army, int(r.choice([1, 3])), int(r.integers(0, 3)) * 10, x, z, y, (r.normal(.13, .06), r.normal(0, .05)), s)
        for x in np.arange(-42, 90, SHOT.get('flags', 6.)):
            x += r.normal(0, 1.6)
            if np.hypot(x - eye[0], line(x) + army * 12 - eye[2]) < SHOT.get('noflag', 13): continue
            flags[army].append((x, float(line(x)) + army * r.uniform(5, 19), face + r.normal(0, .5), r.normal(.03, .07), r.normal(0, .07)))
    for _ in range(SHOT.get('fallen', 240)):   # the fallen
        army = int(r.choice([1, -1])); x = r.uniform(-44, 88); z = float(line(x)) + r.normal(0, 3.2); k = kind(x, army)
        if 'arc' in SHOT and (np.hypot(x - 27., z - 44.6) < 2.3 or np.hypot(x - 24.9, z - 43.7) < 1.9) or np.hypot(x - eye[0], z - eye[2]) < 1.9: continue
        f = pose(k, ['body1', 'body2', 'body3'])
        if f: put(f, army, None, 0, x, z, r.uniform(0, 6.283), (r.normal(0, .04), r.normal(0, .04)), 1., 0.)
        else: put(k, army, 0, int(r.integers(0, 3)) * 30, x, z, r.uniform(0, 6.283), (math.pi / 2 * r.choice([1, -1]) + r.normal(0, .08), r.normal(0, .25)), 1., .13)
    for f, army, x, z, y in SHOT.get('stars', []): put(f, army, None if f in FILM or f + '_lod0' in FILM else 2, 0, x, z, y)
    if 'burnt_farmhouse' in FILM: put('burnt_farmhouse', 0, None, 0, -46, 18, 1.43); put('burnt_farmhouse', 0, None, 0, -58, -8, 1.92)
    else: log('NO BURNT HOUSE')
    if 'keep' in SHOT and 'castle_keep' in FILM: kx, kz, ks, ky = SHOT['keep']; scatter('castle', [film('castle_keep', 0)], np.array([(kx, float(H(kx, kz)) - 6, kz)]), np.array([(0, 0, ky)]), np.array([ks]), np.zeros(1), {'seed': np.array([.5])})
    litter = [('torn_banner_pole', 9, 6, 1.), ('fallen_banner', 14, 4, 1.), ('broken_spears', 95, 4.5, .9), ('arrows_in_ground', 90, 15, 1.), ('helmets_hats', 60, 5, 1.)]; dp, dr, dw, ds = [], [], [], []
    litter = [q for q in litter if q[0] in FILM]
    for i, (_, n_, w, s) in enumerate(litter):
        for _ in range(n_):
            x = r.uniform(-30, 76); z = float(line(x)) + r.normal(0, w)
            if np.hypot(x - eye[0], z - eye[2]) < 1.8 or any((x - a) ** 2 + (z - b) ** 2 < c * c for a, b, c in SHOT.get('room', [])): continue
            dp.append((x, float(H(x, z)) - .035, z)); dr.append((0, 0, r.uniform(0, 6.283))); dw.append(i); ds.append(s)
    if dp: scatter('litter', [film(q[0], 0) for q in litter], np.array(dp), np.array(dr), np.array(ds), np.array(dw), {'seed': r.uniform(size=len(dp))})
    sets, P, R, S, W, D = [], [], [], [], [], []
    for (name, army, clip, frame), v in men.items():
        v = np.array(v); d = np.hypot(v[:, 0] - eye[0], v[:, 1] - eye[2]); lod = np.digitize(d, SHOT.get('lods', [13, 60]))
        for l in np.unique(lod):
            q = v[lod == l]; W.append(np.full(len(q), len(sets))); sets.append(film(name, 0 if l == 0 else 1, army) if clip is None else model(name, int(l), army, clip, frame)); P.append(np.stack([q[:, 0], H(q[:, 0], q[:, 1]) - .035 + q[:, 6], q[:, 1]], 1)); R.append(np.stack([q[:, 3], q[:, 4], q[:, 2]], 1)); S.append(q[:, 5])
    # Folded cloth on the backs of the spearmen whose poses come without a banner.
    import bpy; from mathutils import Euler, Vector
    hang = []
    for (name, army, clip, frame), v in men.items():
        if clip is not None or not any(q in name for q in ('thrust', 'charge', 'pushed')) or not army: continue
        me = film(name, 1, army); co = np.empty(len(me.vertices) * 3, 'f4'); me.vertices.foreach_get('co', co); co = co.reshape(-1, 3); q = co[(co[:, 2] > 1.02) & (co[:, 2] < 1.32)]; c = np.median(q, 0); q = q[abs(q[:, 0] - c[0]) < .10]; back = np.percentile(q[:, 1], 98)   # his back is towards +y
        for x, z, yw, tx, ty, s, up in v:
            if r.uniform() < .35: continue
            e = Euler((tx - r.uniform(.02, .10), ty + r.normal(0, .05), yw + r.normal(0, .06))); o = e.to_matrix() @ Vector((c[0], back + .03, 2.42)) * s; hang.append((x + o.x, float(H(x, z)) - .035 + o.z, z - o.y, e.x, e.y, e.z, s, army < 0))
    if hang: h = np.array(hang, float); sd = r.uniform(size=len(h)); scatter('cloth', [film('back_banner_cloth_indigo', 0), film('back_banner_cloth_red', 0)], h[:, :3], h[:, 3:6], h[:, 6], h[:, 7].astype(int), {'seed': sd}); scatter('poles', [pole()], h[:, :3], h[:, 3:6], h[:, 6], h[:, 7] * 0, {'seed': sd})
    p = np.concatenate(P); scatter('men', sets, p, np.concatenate(R), np.concatenate(S), np.concatenate(W), {'seed': r.uniform(size=len(p))})
    f = [(a, *q) for a, v in flags.items() for q in v]; f = np.array(f); scatter('flags', [model('nobori', 0, 1), model('nobori', 0, -1)], np.stack([f[:, 1], H(f[:, 1], f[:, 2]), f[:, 2]], 1), np.stack([f[:, 4], f[:, 5], f[:, 3]], 1), np.ones(len(f)) * 1.05, (f[:, 0] < 0).astype(int), {'seed': r.uniform(size=len(f))})
