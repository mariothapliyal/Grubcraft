"""Climbing Hulk with everything it is seen as besides itself: three growing stages, the whole standing tower and the four
wreck pieces. All share the walking model's texture set.    python hulk_looks.py OUT_DIR [-v] [--no-tex]"""
import json, shapely
import creature_kit as CK
from hulk import *
def tube(pts, r, xs=None, ry=1.0, end=.012): return sweep(Path([D(*p) for p in pts]), [(0, 0), (0, r[0] * .8), (end, r[0]), *[((i + 1) / (len(r) - 1) if i + 2 < len(r) else 1 - end, x) for i, x in enumerate(r[1:])], (1, r[-1] * .7), (1, 0)], xs=xs, ry=ry)
def tl4(f, a=9, b=(18, 9, 5, 3)):      # levels for a plain tube
    e = f.kv; v = lambda n: np.unique(np.r_[0, e[1], np.linspace(.012, .988, n), 1]); return ((a, v(b[0])), (max(5, a * 2 // 3), v(b[1])), (4, v(b[2])), (3, v(b[3])))
class Hulk(Giant):
    sel = None
    def mesh(s, l):
        out = []; o = n = 0
        for m in super().mesh(l):
            if s.sel(m['name']) if s.sel else m['name'][:2] not in EXTRA: m['F'] = m['F'] - o + n; n += len(m['P']); out.append(m); o += len(m['P'])
            else: o += len(m['P'])
        return out
    def mesh_part(s, p, l, fn, w):
        m = super().mesh_part(p, l, fn, w)
        if s._baking and p.name[:2] in EXTRA: _tl_.far = True
        return m
    def bake(s, ss=1, rays=48):          # faces are renumbered here because the look-only parts are left out of the ray scene
        return super().bake(ss, rays)
CAP = 9999
import giants; _tl_ = giants._tl; EXTRA = ('A.', 'B.', 'C.', 'X.', 'P.')
def extras(G):
    r = np.random.default_rng(5); lob = lambda a, p=0: 1 + .05 * np.sin(5 * a + p) + .035 * np.sin(9 * a + 2 + p)
    def pad(u, v):
        a = 2 * np.pi * u; s = np.sin(np.pi * v) ** .8; z = np.where(v < .5, .20 * np.cos(np.pi * v) ** .7 if False else .20 * np.maximum(np.cos(np.pi * v), 0) ** .7, 0) + .035 * np.sin(4 * a + 9 * v) * s * (v < .45)
        return np.stack([2.02 * s * lob(a) * np.cos(a), 2.24 * s * lob(a) * np.sin(a), np.maximum(z, -.01)], -1)
    G.add('P.Pad', pad, ((36, [0, .08, .16, .24, .32, .38, .43, .47, .5, 1]), (22, [0, .15, .3, .42, .5, 1]), (12, [0, .25, .42, .5, 1]), (8, [0, .3, .5, 1])), sc(flesh(fold=9, amp=.010), 2.4), 'Root', feat=lambda u, v: dict(len=3.0), dens=.42)
    vn = []
    for k in range(8):
        a = k * np.pi / 4 + .3; vn.append((sweep(Path([D((.9 + .26 * i) * np.cos(a + .12 * np.sin(i * 1.4 + k)) * .93, (.9 + .26 * i) * np.sin(a + .12 * np.sin(i * 1.4 + k)), .24 - .015 * i - .02 * (i > 3) * (i - 3)) for i in range(6)]), [(0, 0), (0, .06), (.03, .075), (.5, .055), (.97, .02), (1, 0)]), 'Root'))
    G.add('P.Rootvein', None, ((7, np.r_[0, .01, np.linspace(.08, .9, 9), .97, 1]), (5, 6), (3, [0, .03, .5, 1]), None), sc(sac_mat(glow=.7), 2.4), None, inst=vn, dens=.6)
    # ---- first stage: a resin mound full of eggs, held by the first six ribs
    H = 2.15
    def mound(u, v):
        a = 2 * np.pi * u; s = clamp(v / .92); rr = 1.50 * (np.sin(s * np.pi / 2) ** .75) * (1 + .05 * np.sin(5 * a + 4 * s) + .04 * np.sin(8 * a - 7 * s)) * np.where(v > .92, 1 - (v - .92) / .08, 1); z = .10 + H * np.cos(s * np.pi / 2) ** .85 + .05 * np.sin(6 * a + 9 * s) * np.sin(np.pi * s)
        return np.stack([rr * np.cos(a), rr * np.sin(a), z], -1)
    G.add('A.Mound', mound, ((30, 15), (18, 9), (10, 6), (6, [0, .4, .92, 1])), sc(resin(), 1.8), 'Root', dens=.6)
    eg = []
    for k in range(17):
        s, a = .16 + .72 * ((k * .7548 + .1) % 1), 2 * np.pi * ((k * .5698) % 1); c = mound(np.array([[(a / 2 / np.pi) % 1]]), np.array([[s * .92]]))[0, 0]; o = unit(V(c[0], c[1], .9)); q = r.uniform(.20, .30); e = unit(np.cross(o, V(.1, .2, 1))); eg.append((blob(c + o * q * .35, V(q * .82, q * .82, q * 1.2), np.stack([e, np.cross(o, e), o], 1)), 'Root'))
    G.add('A.Egg', None, ((12, 8), (8, 5), (5, 4), (4, 3)), sc(sac_mat(glow=.9, hi='#dfe99a'), 1.8), None, inst=eg, dens=.9)
    rb = []
    for sx in (1, -1):
        for y in (-1.25, 0, 1.25): rb.append((sweep(Path([D(sx * 1.70, y * 1.05, .02), D(sx * 1.86, y * 1.02, 1.0), D(sx * 1.52, y * .9, 2.15), D(sx * .72, y * .72, 2.95)]), [(0, 0), (0, .17), (.05, .185), (.35, .13), (.8, .085), (.97, .03), (1, 0)], xs=lambda a, t: ridged(3, .10)(a, t) * (1 + .05 * np.sin(t * 40))), 'Root'))
    G.add('A.Firstrib', None, ((10, np.r_[0, .001, .05, np.linspace(.12, .92, 10), 1]), (7, 8), (4, [0, .01, .4, .75, 1]), (3, [0, .01, .5, 1])), sc(KNEE, 2.4), None, inst=rb, feat=lambda u, v: dict(edge=.08, growth=np.sin(v * 60)), dens=.7)
    pg = [spike(D(1.86 * np.cos(a) * 1.0, 2.08 * np.sin(a), .10), D(1.98 * np.cos(a), 2.2 * np.sin(a), .72 + .2 * np.sin(3 * a)), .085, sink=.12, flare=.03, tip_r=.008, n=7, bend=D(-.04 * np.cos(a), -.04 * np.sin(a), 0)) for a in np.arange(10) * 2 * np.pi / 10 + .15]
    spikes(G, 'A.Peg', [(f, 'Root') for f in pg], HORN, nu=8, nv=6)
    # ---- second stage: a membrane bag in a cage of chitin, leg buds, and the first frame of the deck
    RB = V(1.62, 2.12, 1.40); CB = D(0, .05, 2.78)
    G.add('B.Bag', blob(CB, RB, xs=lambda p: 1 + .02 * np.sin(5 * p[..., 0] + 3 * p[..., 2]) - .035 * np.abs(np.cos((p[..., 1] * RB[1] - .1) / .27 * np.pi / 2)) ** 6), ((30, 26), (18, 14), (10, 8), (6, 5)), sc(membrane(cell=.10), 2.4), 'Body', feat=lambda u, v: dict(edge=.3), dens=.6)
    cg = []
    for y in (-1.65, -1.11, -.57, -.03, .51, 1.05, 1.59):
        f_ = np.sqrt(max(.05, 1 - ((y + .02) / 2.16) ** 2)); cg.append((sweep(Path([CB + V(1.68 * f_ * np.sin(a), y - .05 + .10 * np.cos(a), 1.44 * f_ * np.cos(a)) for a in np.linspace(-2.6, 2.6, 11)]), [(0, 0), (0, .03), (.03, .06), (.5, .10), (.97, .06), (1, .03), (1, 0)], xs=ridged(3, .12)), 'Body'))
    cv = lambda n: np.r_[0, .001, np.linspace(.03, .97, n), .999, 1]; G.add('B.Cage', None, ((8, cv(15)), (5, cv(9)), (4, cv(6)), (3, cv(5))), AMBER_, None, inst=cg, feat=lambda u, v: dict(edge=.06, growth=np.sin(v * 120)), dens=.7)
    G.add('B.Spine', tube([(0, -2.0, 3.25), (0, -1.0, 4.08), (0, .05, 4.22), (0, 1.2, 4.05), (0, 2.1, 3.25)], [.06, .12, .14, .12, .06], xs=ridged(3, .1)), ((9, 16), (6, 9), (4, 6), (3, 4)), SHELL(), 'Body', feat=lambda u, v: dict(edge=.08, growth=np.sin(v * 90)), dens=.7)
    bd = []
    for p, q in ((((.9, -.30, 2.5), (1.62, -.36, 2.7), (1.66, -.36, 1.3), (1.64, -.40, 0)), 1), (((.9, .92, 2.5), (1.58, .95, 2.65), (1.62, .96, 1.3), (1.60, 1.0, 0)), 1), (((.9, -1.05, 2.8), (1.45, -1.45, 3.1), (1.55, -1.85, 2.7), (1.45, -1.95, 2.2)), .72)):
        bd.append((sweep(Path([D(*k) for k in p]), [(0, 0)] + [(t, x * q) for t, x in ((0, .30), (.18, .38), (.30, .34), (.36, .39), (.52, .33), (.58, .34), (.72, .26), (.78, .27), (.93, .20), (.985, .16))] + [(1, 0)]), 'Body'))
    kv = bd[0][0].kv; G.add2('B.Bud', None, ((14, kv), (9, kv[[0, 1, 2, 4, 6, 8, 10, 11]]), (6, kv[[0, 2, 5, 8, 10, 11]]), (4, kv[[0, 2, 7, 11]])), sc(larval(), 2.4), None, inst=bd, feat=lambda u, v: dict(i=np.floor(v * 6), k=v * 6 % 1), dens=.7)
    # ---- third stage: membrane still over the rear and the forelegs, the ramp a tied bundle
    G.add('C.Cocoon', blob(D(0, 1.30, 2.74), V(1.40, 1.22, 1.26), xs=lambda p: 1 + .025 * np.sin(7 * p[..., 0] + 5 * p[..., 2]) + .03 * np.sin(9 * p[..., 2])), ((26, 16), (16, 10), (9, 6), (6, 4)), sc(membrane(cell=.09), 2.4), 'Abd', feat=lambda u, v: dict(edge=.3), dens=.55)
    sl_ = tube([(.98, -1.02, 2.95), (1.30, -1.14, 3.20), (1.66, -1.72, 4.10), (1.62, -2.0, 3.6), (1.55, -2.10, 2.95)], [.30, .34, .36, .30, .24, .10], xs=lambda a, t: 1 + .05 * np.sin(3 * a + 20 * t)); G.add2('C.Sleeve', sl_, tl4(sl_, 13), sc(membrane(cell=.08), 2.4), 'L1.femur', feat=lambda u, v: dict(edge=.3), dens=.6)
    bu = sweep(Path([D(-1.80, HY, HZ + .46), D(0, HY - .02, HZ + .44), D(1.80, HY, HZ + .46)]), [(0, 0), (0, .16), (.01, .26), (.04, .38), (.12, .41), (.165, .34), (.21, .42), (.34, .43), (.385, .35), (.43, .43), (.57, .43), (.615, .35), (.66, .43), (.79, .42), (.835, .34), (.88, .41), (.96, .38), (.99, .26), (1, .16), (1, 0)], xs=lambda a, t: 1 + .03 * np.sin(5 * a + 9 * t) + .02 * np.sin(11 * a))
    G.add('C.Bundle', bu, ((18, bu.kv), (11, bu.kv[[0, 1, 3, 5, 6, 8, 9, 11, 12, 14, 16, 18, 19]]), (7, bu.kv[[0, 1, 3, 16, 18, 19]]), (5, bu.kv[[0, 1, 3, 16, 18, 19]])), sc(membrane(cell=.09), 2.4), 'Ramp1', feat=lambda u, v: dict(edge=.3), dens=.7)
    def strap(x):
        def P(u, v): a = 2 * np.pi * u; b = 2 * np.pi * v; R_ = .375 + .035 * np.cos(b); return np.stack([x + .10 * np.sign(np.sin(b)) * np.abs(np.sin(b)) ** .5, HY - R_ * np.cos(a), HZ + .45 + R_ * np.sin(a)], -1)
        return (P, 'Ramp1')
    G.add('C.Strap', None, ((18, [0, .13, .37, .5, .63, .87, 1]), (11, [0, .2, .5, .8, 1]), (7, [0, .25, .5, .75, 1]), (5, [0, .33, .67, 1])), sc(cloth(team=lambda c: np.ones(c.u.shape)), 1.6), None, inst=[strap(x) for x in (-1.205, -.415, .415, 1.205)], dens=.8)
    # ---- the wreck: torn flesh on the cuts and splinters standing out of them
    G.add('X.Torn', lambda u, v: np.stack([(u - .5) * 4.4, 0 * u + 0.0, (v - .5) * 4.8], -1), (([0, 1], [0, 1]),) * 4, sc(flesh(fold=14, amp=.022), 2.0), 'Body', feat=lambda u, v: dict(len=3.0), dens=.30)
    f = spike(V(0, 0, 0), V(0, 0, 1), .16, sink=.1, flare=.02, tip_r=.02, n=6, xs=ridged(3, .25), bend=(.12, 0, 0)); G.add('X.Splinter', f, ((6, skn(f, [.3, .6])), (4, skn(f, [.5])), (3, skn(f, [])), None), AMBER_, 'Body', feat=lambda u, v: dict(edge=.06, growth=np.sin(v * 20)), dens=.6)
# ------------------------------------------------------------------------------------------ static meshes
def merge(ms):
    c = lambda k: np.concatenate([m[k] for m in ms]); return dict(P=c('P'), N=unit(c('N')), T=np.asarray(c('T')), uv=c('uv'), F=c('F'), J=c('J'), W=c('W'), part=np.concatenate([np.full(len(m['P']), i) for i, m in enumerate(ms)]))
def tight(m):
    u = np.unique(m['F']); rm = np.zeros(len(m['P']), int); rm[u] = np.arange(len(u)); return {k: (rm[v] if k == 'F' else v[u]) for k, v in m.items()}
def pose(G, m, clip='Idle', f=0):
    c = Clips(G.rig); sk = c.j['skins'][0]; ib = c.arr(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); W = c.pose(clip, f); M = np.stack([W[n] @ ib[i] for i, n in enumerate(sk['joints'])])
    Y = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]], float); w = m['W'] / m['W'].sum(1, keepdims=True); B = np.einsum('nk,nkij->nij', w, M[m['J']]); R = Y.T @ B[:, :3, :3] @ Y; t = B[:, :3, 3] @ Y
    return dict(m, P=np.einsum('nij,nj->ni', R, m['P']) + t, N=unit(np.einsum('nij,nj->ni', R, m['N'])), T=np.c_[unit(np.einsum('nij,nj->ni', R, m['T'][:, :3])), m['T'][:, 3]])
def cut(m, co, no, torn):
    """Keeps the side of a plane that `no` points to and closes every cut part with torn flesh."""
    co, no = np.array(co, float), np.array(no, float); d = (m['P'] - co) @ no; d = np.where(np.abs(d) < 1e-6, 1e-6, d); K_ = ('P', 'N', 'T', 'uv', 'J', 'W'); F = m['F']; s = d[F] > 0; n = s.sum(1); keep = [F[n == 3]]; new = {k: [] for k in K_}; part = []; edge = {}; seg = []; N0 = len(d)
    def mid(a, b):
        k = (min(a, b), max(a, b))
        if k not in edge:
            t = d[k[0]] / (d[k[0]] - d[k[1]]); edge[k] = N0 + len(part); part.append(m['part'][a])
            for q in K_: new[q].append(m[q][k[0]] if q in ('J', 'W') else m[q][k[0]] * (1 - t) + m[q][k[1]] * t)
            new['T'][-1][3] = m['T'][k[0], 3]
        return edge[k]
    tr = []
    for f, h in zip(F[(n == 1) | (n == 2)], s[(n == 1) | (n == 2)]):
        i = int(np.argmax(h)) if h.sum() == 1 else int(np.argmin(h)); a, b, c = f[i], f[(i + 1) % 3], f[(i + 2) % 3]; x, y = mid(a, b), mid(a, c)
        if h.sum() == 1: tr.append((a, x, y)); seg.append((x, y))
        else: tr += [(x, b, c), (x, c, y)]; seg.append((y, x))
    o = {k: np.concatenate([m[k], np.array(new[k]).reshape(-1, *m[k].shape[1:])]) if part else m[k] for k in K_}; o['part'] = np.r_[m['part'], part].astype(int); o['F'] = np.concatenate(keep + [np.array(tr, int).reshape(-1, 3)]); spots = []
    # outlines: join the cut's edges by position, since texture seams split the points
    if seg:
        P = o['P']; key = {}; idx = lambda i: key.setdefault((int(o['part'][i]), *np.round(P[i], 4)), i); nx = {}
        for a, b in seg:
            a, b = idx(a), idx(b)
            if a != b: nx.setdefault(b, []).append(a)          # the cap runs the other way round
        ax = np.eye(3)[(int(np.argmax(np.abs(no))) + 1) % 3]; e1 = unit(np.cross(no, ax)); e2 = np.cross(no, e1); cp, cf, cq, polys = [], [], [], []; base = len(P)
        while nx:
            into = {b for q in nx.values() for b in q}; s0 = next((k for k in nx if k not in into), next(iter(nx))); L = [s0]
            while L[-1] in nx:
                q = nx[L[-1]]; b = q.pop(); 
                if not q: del nx[L[-1]]
                if b == s0: break
                L.append(b)
            if len(L) < 3: continue
            Q = P[L]; q2 = np.stack([Q @ e1, Q @ e2], 1); A = .5 * np.sum(q2[:, 0] * np.roll(q2[:, 1], -1) - np.roll(q2[:, 0], -1) * q2[:, 1])
            if abs(A) < 2e-4: continue
            polys.append(shapely.make_valid(shapely.Polygon(q2))); spots.append((Q.mean(0), abs(A)))
        off_ = co @ no; U = shapely.unary_union(polys) if polys else shapely.Polygon()          # parts overlap each other: one flat face over all of them
        for g in shapely.get_parts(shapely.constrained_delaunay_triangles(U)):
            q3 = shapely.get_coordinates(g)[:3]; A = np.cross(np.r_[q3[1] - q3[0], 0], np.r_[q3[2] - q3[0], 0])[2]
            if abs(A) < 1e-7: continue
            q3 = q3 if A < 0 else q3[::-1]; cf.append(np.arange(3)[None] + base + len(cp)); cp += [no * off_ + e1 * x_ + e2 * y_ for x_, y_ in q3]; cq += [CAP] * 3
        if cp:
            Q, wi = np.unique(np.round(np.array(cp), 5), axis=0, return_inverse=True); wi = wi.reshape(-1); cf = [wi[np.concatenate(cf) - base] + base]; cq = [CAP] * len(Q); x, y, w, h = torn; c0 = Q.mean(0); a, b = np.clip((Q - c0) @ e1 / 4.4 + .5, .01, .99), np.clip((Q - c0) @ e2 / 4.8 + .5, .01, .99); k = len(Q)
            add = dict(P=Q, N=np.tile(-no, (k, 1)), T=np.tile(np.r_[e1, 1.0], (k, 1)), uv=np.stack([(x + a * w) / 2048, (y + b * h) / 2048], 1), J=np.tile(o['J'][:1], (k, 1)), W=np.tile(o['W'][:1], (k, 1)), part=np.array(cq)); o = {**{q: np.concatenate([o[q], add[q]]) for q in add}, 'F': np.concatenate([o['F']] + cf)}
    return tight(o), spots
def write_static(name, m, path, at=(0, 0, 0)):
    m = tight(m); blob, views, acc = bytearray(), [], []
    def add(a, typ, ct, tg, mm=False):
        while len(blob) % 4: blob.append(0)
        views.append(dict(buffer=0, byteOffset=len(blob), byteLength=a.nbytes, target=tg)); blob.extend(a.tobytes()); acc.append(dict(bufferView=len(views) - 1, componentType=ct, count=len(a), type=typ, **(dict(min=a.min(0).tolist(), max=a.max(0).tolist()) if mm else {}))); return len(acc) - 1
    P = m['P'] - np.array(at, float); A = dict(POSITION=add(yup(P).astype('<f4'), 'VEC3', 5126, 34962, True), NORMAL=add(yup(unit(m['N'])).astype('<f4'), 'VEC3', 5126, 34962), TANGENT=add(np.c_[yup(unit(m['T'][:, :3])), np.sign(m['T'][:, 3] + 1e-9)].astype('<f4'), 'VEC4', 5126, 34962), TEXCOORD_0=add(m['uv'].astype('<f4'), 'VEC2', 5126, 34962)); I = add(m['F'].reshape(-1).astype('<u4'), 'SCALAR', 5125, 34963)
    j = dict(asset=dict(version='2.0'), scene=0, scenes=[dict(nodes=[0])], nodes=[dict(name=name, mesh=0, translation=yup(np.array([at], float))[0].tolist())], meshes=[dict(name=name, primitives=[dict(attributes=A, indices=I, material=0)])], accessors=acc, bufferViews=views,
             images=[dict(uri=f'{t}.png') for t in ('albedo', 'normal', 'orm', 'emissive')], samplers=[{}], textures=[dict(source=i, sampler=0) for i in range(4)], materials=[dict(name='climbing-hulk', pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicRoughnessTexture=dict(index=2)), normalTexture=dict(index=1), occlusionTexture=dict(index=2), emissiveTexture=dict(index=3), emissiveFactor=[1, 1, 1])])
    while len(blob) % 4: blob.append(0)
    j['buffers'] = [dict(byteLength=len(blob))]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f: f.write(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(blob)) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(blob), 0x004E4942) + bytes(blob))
    return len(m['F'])
FRAME = ('Rim', 'Sleeper', 'Underrib', 'Hinge')
GONE3 = ('Banner', 'SideCloth', 'BackCloth', 'Rail', 'Ramp', 'TipPlank', 'TipFar', 'Tread', 'Strake', 'FarRamp', 'Wing', 'Tail', 'Orb', 'Cornerhorn', 'Hooks', 'Fist')
STAGES = {1: lambda n: n[:2] in ('P.', 'A.'), 2: lambda n: n[:2] in ('P.', 'B.') or n in FRAME, 3: lambda n: n[:2] in ('P.', 'C.') or n[:2] not in EXTRA and not (n.startswith(GONE3) and n != 'Wingcase') and not n.endswith('L1')}
PIECES = {1: [((0, 0, 3.7), (0, 0, 1))], 2: [((0, 0, 3.7), (0, 0, -1)), ((.9, 0, 0), (1, 0, 0))], 3: [((0, 0, 3.7), (0, 0, -1)), ((-.9, 0, 0), (-1, 0, 0))], 4: [((0, 0, 3.7), (0, 0, -1)), ((.9, 0, 0), (-1, 0, 0)), ((-.9, 0, 0), (1, 0, 0))]}
def looks(G, out):
    tri = {}; name = G.name; torn = next(p for p in G.parts if p.name == 'X.Torn').rect; cen = {}
    for k, sel in STAGES.items():
        G.sel = sel; tri[f'stage{k}'] = []
        for l in range(4):
            ms = G.mesh(l)
            for m in ms:
                if k == 3 and m['name'].startswith('Post'): m['P'] = m['P'].copy(); z = m['P'][:, 2]; m['P'][:, 2] = np.where(z > ZD, ZD + (z - ZD) * (.42 + .10 * np.sin(m['P'][:, 1].mean() * 9)), z)          # half grown
            tri[f'stage{k}'].append(write_static(f'{name}_stage{k}', merge(ms), f'{out}/{name}_stage{k}_lod{l}.glb'))
    G.sel = lambda n: n == 'X.Splinter'; sp = [G.mesh(l) for l in range(4)]; G.sel = None; tri['whole'] = []
    for i in PIECES: tri[f'piece{i}'] = []
    fore = lambda n: n.endswith('L1') or n in ('Hooks', 'Fist'); feel = lambda n: n in ('Whip', 'Scape', 'Socket', 'Eye', 'Palp', 'Jaw')          # kept whole: forelegs stay with the sides, the feelers with the head
    for l in range(4):
        ms = G.mesh(l); nm = [m['name'] for m in ms]; W = pose(G, merge(ms)); tri['whole'].append(write_static(f'{name}_whole', W, f'{out}/{name}_whole_lod{l}.glb'))
        pick = lambda t: tight(dict(W, F=W['F'][np.array([bool(t(n)) for n in nm])[W['part'][W['F'][:, 0]]]]))
        for i, pl in PIECES.items():
            out_ = []; spots = []
            for m, ps in ((pick(lambda n: not fore(n) and not feel(n)), pl), (pick(fore), pl[1:] if i > 1 else None), (pick(feel), [] if i == 4 else None)):
                if ps is None: continue
                for co, no in ps:
                    m, sp_ = cut(m, co, no, torn); spots.append([(c, A, no) for c, A in sorted(sp_, key=lambda x: -x[1])])
                out_.append(m)
            for grp in spots:
                k = 0
                for c, A, no in grp:
                    r = np.random.default_rng(int(abs(c[0] * 97 + c[1] * 31 + i * 7) * 10) % 9999); no = np.array(no, float); off = r.uniform(-.3, .3, 3) * min(1, np.sqrt(A)); c = c + off - no * (off @ no)
                    if k >= (5 if l < 2 else 3) or A < .02 or not sp[l] or any((c - np.array(co)) @ np.array(n2, float) < -.01 for co, n2 in pl): continue
                    k += 1; d_ = unit(-no + r.uniform(-.45, .45, 3)); e = unit(np.cross(d_, V(.3, .5, .2))); R = np.stack([e, np.cross(d_, e), d_], 1); q = r.uniform(.45, .8) * min(1, .5 + 2 * np.sqrt(A)); S = np.array([q, q, r.uniform(.30, .62)]); t = merge(sp[l])
                    out_.append(dict(t, P=(t['P'] * S) @ R.T + c, N=unit((t['N'] / S) @ R.T), T=np.c_[unit((t['T'][:, :3] * S) @ R.T), t['T'][:, 3]]))
            n = 0; al = []
            for x in out_: al.append(dict(x, F=x['F'] + n)); n += len(x['P'])
            keep = {k: np.concatenate([x[k] for x in al]) for k in ('P', 'N', 'T', 'uv', 'F', 'J', 'W', 'part')}
            if l == 0: P = keep['P'][np.unique(keep['F'])]; cen[i] = (P.min(0) + P.max(0)) / 2
            tri[f'piece{i}'].append(write_static(f'{name}_piece{i}', keep, f'{out}/{name}_piece{i}_lod{l}.glb', cen[i]))
    G.sel = None; json.dump(dict(triangles=tri, piece_centres_yup={k: np.round(yup(np.array([c]))[0], 4).tolist() for k, c in cen.items()}, note='Metres, Y up, facing +Z. The pieces have their origin at their own centre; the node translation puts each back in its place in the whole.'), open(f'{out}/facts.json', 'w'), indent=1); print(json.dumps(tri))
def make_all():
    import hulk; G = Hulk('climbing-hulk', 'siege/brood/climbing-hulk/climbing-hulk.glb'); G.ao_off = .03; body(G); limbs(G); deck(G); ramp(G); extras(G); return G
if __name__ == '__main__': g = make_all(); clips(g); g.main(); looks(g, sys.argv[1]); import fit_gate; fit_gate.main(sys.argv[1])
