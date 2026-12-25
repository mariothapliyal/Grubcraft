"""A whole MakeHuman (CC0) person fitted to the hamlet people's 12 bones, and cloth hung on it with Blender's cloth solver.
Two poses: F, arms out a little (clothes are made here), and B, the skeleton's rest pose (what the glb holds)."""
import os
import numpy as np
from PIL import Image
from scipy.spatial import cKDTree
from kit import nz, simp, rot, vol
import mhbody
from mhbody import axis_angle, rot_between

SKIN = os.environ.get('SKIN_DIR', '/tmp/sys/skins')
CACHE = os.environ.get('DRAPE_CACHE', '/tmp/folk/drape')
BONES = ['Root', 'Leg.L.U', 'Leg.L.L', 'Leg.R.U', 'Leg.R.L', 'Spine', 'Arm.L.U', 'Arm.L.L', 'Arm.R.U', 'Arm.R.L', 'Neck', 'Head']
BI = {n: i for i, n in enumerate(BONES)}


def bone_of(n):
    s = n[-1] if n[-2:] in ('.L', '.R') else ''
    if n.startswith(('upperarm',)): return f'Arm.{s}.U'
    if n.startswith(('lowerarm', 'wrist', 'finger', 'metacarpal')): return f'Arm.{s}.L'
    if n.startswith('upperleg'): return f'Leg.{s}.U'
    if n.startswith(('lowerleg', 'foot', 'toe')): return f'Leg.{s}.L'
    if n.startswith('neck'): return 'Neck'
    if n.startswith(('root', 'pelvis', 'spine05', 'spine04')): return 'Root'
    if n.startswith(('spine', 'clavicle', 'shoulder', 'breast')): return 'Spine'
    return 'Head'


def tris(F): return np.array([t for f in F for t in (((f[0], f[1], f[2]), (f[0], f[2], f[3])) if len(f) == 4 else (tuple(f),))])


def subdivide(V, Q, W=None, n=1):
    """Catmull-Clark-like split of quads (n, 4); borders stay"""
    for _ in range(n):
        e = np.sort(np.concatenate([Q[:, [0, 1]], Q[:, [1, 2]], Q[:, [2, 3]], Q[:, [3, 0]]]), 1); u, inv, cnt = np.unique(e, axis=0, return_inverse=True, return_counts=True); inv = inv.reshape(-1); nq = len(Q)
        nv, ne = len(V), len(u); A = [V] + ([W] if W is not None else []); O = []
        for X in A:
            fc = X[Q].mean(1); mid = X[u].mean(1)
            if X is V:
                s = np.zeros((ne, 3)); np.add.at(s, inv, np.tile(fc, (4, 1))); inn = cnt == 2; ep = mid.copy(); ep[inn] = (mid[inn] * 2 + s[inn]) / 4
                val = np.bincount(u.ravel(), minlength=nv); bd = np.zeros(nv, bool); bd[u[~inn].ravel()] = True; R = np.zeros((nv, 3)); np.add.at(R, u[:, 0], mid); np.add.at(R, u[:, 1], mid); R /= np.maximum(val, 1)[:, None]
                fq = np.zeros((nv, 3)); fn = np.zeros(nv); np.add.at(fq, Q.ravel(), np.repeat(fc, 4, 0)); np.add.at(fn, Q.ravel(), 1); fq /= np.maximum(fn, 1)[:, None]; k = np.maximum(val, 3)[:, None]; vp = (fq + 2 * R + (k - 3) * V) / k
                bs = np.zeros((nv, 3)); bn = np.zeros(nv); b = u[~inn]; np.add.at(bs, b[:, 0], mid[~inn]); np.add.at(bs, b[:, 1], mid[~inn]); np.add.at(bn, b.ravel(), 1); q = bd & (bn == 2); vp[bd] = V[bd]; vp[q] = V[q] * .5 + bs[q] / 4
                O.append(np.concatenate([vp, ep, fc]))
            else: O.append(np.concatenate([X, mid, fc]))
        i = np.arange(nq); E = [inv[i + k * nq] + nv for k in range(4)]; c = i + nv + ne
        Q = np.concatenate([np.stack([Q[:, k], E[k], c, E[k - 1]], 1) for k in range(4)]); V = O[0]; W = O[1] if W is not None else None
    return (V, Q, W) if W is not None else (V, Q)


def compact(V, Q, *X):
    u, i = np.unique(Q, return_inverse=True); return (V[u], i.reshape(Q.shape)) + tuple(x[u] for x in X)


def vnormals(V, F):
    if F.shape[1] == 4: F = np.concatenate([F[:, :3], F[:, [0, 2, 3]]])
    n = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]); N = np.zeros_like(V)
    for k in range(3): np.add.at(N, F[:, k], n)
    return nz(N)


def adjacency(n, F):
    from scipy.sparse import coo_matrix
    k = F.shape[1]; a = np.concatenate([F[:, i] for i in range(k)]); b = np.concatenate([F[:, (i + 1) % k] for i in range(k)]); m = coo_matrix((np.ones(2 * len(a)), (np.concatenate([a, b]), np.concatenate([b, a]))), (n, n)).tocsr(); m.data[:] = 1
    return m


def smooth(X, A, n=5, k=.5, fix=None):
    d = np.maximum(np.asarray(A.sum(1)), 1); Y = X.copy()
    for _ in range(n):
        Z = Y + k * (A @ Y / d - Y)
        if fix is not None: Z[fix] = Y[fix]
        Y = Z
    return Y


def border(F):
    """edges used once"""
    k = F.shape[1]; e = np.concatenate([F[:, [i, (i + 1) % k]] for i in range(k)]); s = np.sort(e, 1); u, i, c = np.unique(s, axis=0, return_index=True, return_counts=True); return e[i[c == 1]]


class Person:
    def __init__(s, sp):
        s.sp = sp; r = s.r = mhbody.Rest(mods=sp.get('mods'), **sp['rest']); V, VT, F, FT, grp = mhbody.load_obj(mhbody.MH + '/3dobjs/base.obj'); s.F, s.FT, s.VT = F, FT, VT; s.grp = np.array(grp)
        import json
        w = json.load(open(f'{mhbody.MH}/rigs/default_weights.mhw'))['weights']; W = np.zeros((len(V), 12)); WF = {}
        for b, l in w.items():
            if b not in r.bi: continue
            q = np.array([x for x in l if x[0] < len(V)], float)
            if len(q): W[q[:, 0].astype(int), BI[bone_of(b)]] += q[:, 1]
        W[W.sum(1) == 0, BI['Root']] = 1; s.W = W / W.sum(1, keepdims=True); hd = s.W[:, BI['Head']]
        P = r.Vall.copy(); P[:len(r.V)] = r.V; J = {b: r.J(b).copy() for b in r.names}; s.eye = {x: None for x in 'LR'}
        # ---- fingers: relaxed, or shut round a shaft
        p = mhbody.Pose(r)
        for sd in 'LR':
            g = sd in sp.get('grip', '')
            for f in range(1, 6):
                for j in range(1, 4):
                    n = f'finger{f}-{j}.{sd}'; d = r.dir(n); pal = nz(np.cross(r.J(f'finger5-1.{sd}') - r.J(f'finger2-1.{sd}'), r.dir(f'finger3-1.{sd}'))) * (1 if sd == 'L' else -1); a = ((74, 82, 50)[j - 1] if f > 1 else (30, 30, 34)[j - 1]) if g else ((26, 36, 22)[j - 1] + (f - 2) * 4 if f > 1 else 14)
                    p.local[n] = axis_angle(nz(np.cross(d, -pal)), np.radians(a if sp.get('curl', 1) > 0 or f == 1 else -a if g else -((9, 13, 9)[j - 1] + (f - 2) * 3)))      # -1 folds the fingers to the palm; the first four people were made with 1, which bends them back
        p.fk(); Vp = p.skin(); d = Vp - r.V; P[:len(Vp)] += d; s.fing = {(f, j, sd): p.pt(f'finger{f}-{j}.{sd}', w_) for f in range(1, 6) for j in range(1, 4) for sd in 'LR' for w_ in ('head',)}; s.tip = {(f, sd): p.pt(f'finger{f}-3.{sd}', 'tail') for f in range(1, 6) for sd in 'LR'}
        # ---- fit: joints of the hamlet rig
        k = sp['scale']; s.k = k; J2 = dict(sp['joints']); s.J = J2; sh, hip = J['upperarm01.L'], J['upperleg01.L']; V3 = lambda *a: np.array(a, float); s.M = {}
        zc = (sh[2] + hip[2]) / 2; ky = (J2['sh'][1] - J2['hip'][1]) / (sh[1] - hip[1])
        body = lambda X: np.stack([X[:, 0] * k * sp.get('wide', 1), J2['hip'][1] + (X[:, 1] - hip[1]) * ky, (X[:, 2] - zc) * k * sp.get('deep', 1)], 1)
        nk = J['neck01']; nk2 = body(nk[None])[0]; hs = sp.get('head', 1.) * k; head = lambda X: (X - nk) * hs + nk2 + V3(0, sp.get('neckup', 0), 0)
        def seg(a, b, A, B, ex=1.):
            """maps segment a-b onto A-B: turned, stretched along, scaled by k across"""
            a, b, A, B = map(np.asarray, (a, b, A, B)); u, U = nz(b - a), nz(B - A); R = rot_between(u, U); f = np.linalg.norm(B - A) / np.linalg.norm(b - a)
            def g(X): d = X - a; t = d @ u; return A + (R @ ((d - t[:, None] * u) * k * ex + t[:, None] * u * f).T).T
            return g
        maps = {'Root': body, 'Spine': body, 'Neck': lambda X: head(X), 'Head': head}
        for sd, x in (('L', 1), ('R', -1)):
            m = V3(x, 1, 1); S, E, Wr, H, K, A = (J[n + sd] for n in ('upperarm01.', 'lowerarm01.', 'wrist.', 'upperleg01.', 'lowerleg01.', 'foot.')); du, dl = nz(E - S), nz(Wr - E); S2 = J2['sh'] * m; E2 = S2 + du * J2['up']; W2 = E2 + dl * J2['fore']; am = sp.get('arm', 1.)
            maps[f'Arm.{sd}.U'] = seg(S, E, S2, E2, am); fa = seg(E, Wr, E2, W2, am); hd_ = J2.get('hand', 1.) * k; m3 = nz(p.pt(f'finger3-1.{sd}') - Wr); ax_ = np.cross(m3, dl); Rh = axis_angle(ax_, np.arcsin(np.clip(np.linalg.norm(ax_), 0, 1)) * .8)          # hands in line with the forearm
            def fore(X, fa=fa, Wr=Wr, W2=W2, dl=dl, hd_=hd_, Rh=Rh): t = np.clip(((X - Wr) @ dl) / .05 + .5, 0, 1)[:, None]; t = t * t * (3 - 2 * t); return fa(X) * (1 - t) + (W2 + (X - Wr) @ Rh.T * hd_) * t
            maps[f'Arm.{sd}.L'] = fore; H2, K2, A2 = J2['hip'] * m, J2['knee'] * m, J2['ankle'] * m; maps[f'Leg.{sd}.U'] = seg(H, K, H2, K2); sh_ = seg(K, A, K2, A2)
            def shank(X, sh_=sh_, A=A, A2=A2): t = np.clip((A[1] + .06 - X[:, 1]) / .06, 0, 1)[:, None]; return sh_(X) * (1 - t) + (A2 + (X - A) * k * sp.get('foot', 1.)) * t
            maps[f'Leg.{sd}.L'] = shank; s.M[sd] = (S2, E2, W2, du, dl)
        s.maps = maps; s.fit = lambda X, w: sum(w[:, i:i + 1] * maps[b](X) for i, b in enumerate(BONES)); s.Vall = s.fit(P, s.W); s.low = s.Vall[s.sel('body')][:, 1].min(); s.Vall[:, 1] -= s.low
        for sd in 'LR':
            i = np.unique([v for f, g in zip(F, grp) if g == f'helper-{sd.lower()}-eye' for v in f]); e = s.Vall[i]; s.eye[sd] = ((e.min(0) + e.max(0)) / 2, np.ptp(e[:, 1]) / 2)
        # ---- F -> B: arms down
        s.R = {b: np.eye(3) for b in BONES}; s.H = {b: np.zeros(3) for b in BONES}; s.o = {b: np.zeros(3) for b in BONES}; s.wr, s.el = {}, {}
        for sd, x in (('L', 1), ('R', -1)):
            S2, E2, W2, du, dl = s.M[sd]; U, L = nz(J2['dirU'] * V3(x, 1, 1)), nz(J2['dirL'] * V3(x, 1, 1)); Ru = rot_between(du, U); th = nz(s.Vall[r_i(s, f'finger2', sd)] - s.Vall[r_i(s, 'finger5', sd)]); a = nz(th - dl * (th @ dl)); b = nz(V3(-.35 * x, 0, 1)); b = nz(b - L * (b @ L)); Rl = np.stack([L, b, np.cross(L, b)], 1) @ np.stack([dl, a, np.cross(dl, a)], 1).T
            s.R[f'Arm.{sd}.U'], s.R[f'Arm.{sd}.L'] = Ru, Rl; s.o[f'Arm.{sd}.U'], s.H[f'Arm.{sd}.U'] = S2, S2; s.o[f'Arm.{sd}.L'] = E2; s.H[f'Arm.{sd}.L'] = S2 + U * J2['up']; s.el[sd] = s.H[f'Arm.{sd}.L']; s.wr[sd] = s.el[sd] + L * J2['fore']
        s.skin_img = np.asarray(Image.open(f"{SKIN}/{sp['skin']}").convert('RGB'), float) / 255

    def sel(s, g): return np.unique([v for f, q in zip(s.F, s.grp) if q == g for v in f])

    def bind(s, X, W):
        """F -> B"""
        Y = 0 * X
        for i, b in enumerate(BONES): Y += W[:, i:i + 1] * ((X - s.o[b]) @ s.R[b].T + s.H[b])
        return Y

    def region(s, group, keep, sub=0):
        """quads of a group whose corners all pass keep(V, W): V, Q, W compact"""
        Q = np.array([f for f, g in zip(s.F, s.grp) if g == group and len(f) == 4]); m = keep(s.Vall, s.W); Q = Q[m[Q].all(1)]; V, Q, W = compact(s.Vall, Q, s.W)
        return subdivide(V, Q, W, sub) if sub else (V, Q, W)

    def nearW(s, X, n=6):
        """weights for points near the body, in F"""
        if not hasattr(s, 'nt'): b = np.concatenate([s.sel('body'), s.sel('helper-tights')]); s.nt = (cKDTree(s.Vall[b]), s.W[b])
        d, i = s.nt[0].query(X, k=n); q = 1 / (d + .004); q /= q.sum(1, keepdims=True); return (s.nt[1][i] * q[..., None]).sum(1)

    def body_tris(s): return tris([f for f, g in zip(s.F, s.grp) if g == 'body'])


def r_i(s, f, sd):
    """a vertex on the knuckle of a finger"""
    j = s.r.J(f'{f}-1.{sd}'); n = s.r.nbody; return int(np.argmin(np.linalg.norm(s.r.V[:n] - j, axis=1)))


# ------------------------------------------------------------------ Blender's cloth
def drape(V, Q, pin, body, frames=45, mass=.25, stiff=12, bend=.4, air=1., grav=1., shrink=0., gap=.004, extra=(), quality=5, selfc=True, damp=5):
    """V, Q cloth (tiles; solved at 1.75 times that, about life size); pin 0..1; body = (V, triangles) or a list of them"""
    import bpy, hashlib, pickle
    key = hashlib.sha1(pickle.dumps([np.round(V, 6), Q, np.round(np.asarray(pin, float), 4), [np.round(a, 5) for b in ([body] if isinstance(body, tuple) else body) for a in b], frames, mass, stiff, bend, air, grav, shrink, gap, quality, selfc, damp])).hexdigest(); hit = f'{CACHE}/{key}.npy'
    if os.path.exists(hit): return np.load(hit)
    K = 1.75; bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; sc.frame_start, sc.frame_end = 1, frames; sw = lambda X: np.stack([X[:, 0], -X[:, 2], X[:, 1]], 1) * K
    def ob(n, v, f): m = bpy.data.meshes.new(n); m.from_pydata(sw(v).tolist(), [], np.asarray(f).tolist()); m.update(); o = bpy.data.objects.new(n, m); sc.collection.objects.link(o); return o
    for i, (v, f) in enumerate([body] if isinstance(body, tuple) else body): c = ob(f'body{i}', v, f); c.modifiers.new('c', 'COLLISION'); c.collision.thickness_outer = gap * K; c.collision.cloth_friction = 12
    o = ob('cloth', V, Q); g = o.vertex_groups.new(name='pin')
    for i, w in enumerate(np.asarray(pin, float)):
        if w > 0: g.add([i], float(w), 'REPLACE')
    m = o.modifiers.new('cloth', 'CLOTH'); s = m.settings; s.quality = quality; s.mass = mass; s.air_damping = air; s.tension_stiffness = s.compression_stiffness = stiff; s.shear_stiffness = stiff * .5; s.bending_stiffness = bend; s.tension_damping = s.compression_damping = damp; s.shear_damping = damp; s.vertex_group_mass = 'pin'; s.pin_stiffness = 1; s.shrink_min = shrink; s.effector_weights.gravity = grav
    q = m.collision_settings; q.collision_quality = 2; q.distance_min = gap * K; q.use_self_collision = selfc; q.self_distance_min = .003 * K; m.point_cache.frame_start, m.point_cache.frame_end = 1, frames
    for f in range(1, frames + 1): sc.frame_set(f)
    e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); X = np.empty(len(V) * 3); e.vertices.foreach_get('co', X); X = X.reshape(-1, 3) / K; X = np.stack([X[:, 0], X[:, 2], -X[:, 1]], 1); os.makedirs(CACHE, exist_ok=True); np.save(hit, X); return X
