"""Samurai on a real (MakeHuman, CC0) body. build2(vid, pose_name, lod) -> Model.
Body parts that show (head, hands, feet) are cut from the posed body; garments are
continuous lofts that follow the posed body surface (ray-cast radii) with folds; armour is
fitted to the same surface."""
import numpy as np
from geom import *
from atlas import uvrect
from mhbody import Rest, Pose
from rigpose import solve_pose, SIDES
from bodyparts import *
import samurai as S1
from samurai import POSES, LOD, two_bone, sword_parts, saya, head_parts

R_ = uvrect

BODY = {
    1: dict(age=0.70, muscle=0.52, weight=0.36, mods={'head/head-rectangular': 0.5, 'chin/chin-bones-incr': 0.5, 'nose/nose-hump-incr': 0.5,
                                                      'cheek/l-cheek-volume-decr': 0.5, 'cheek/r-cheek-volume-decr': 0.5, 'forehead/forehead-scale-vert-incr': 0.3}),
    2: dict(age=0.42, muscle=0.38, weight=0.24, mods={'head/head-oval': 0.7, 'chin/chin-width-decr': 0.4, 'nose/nose-scale-vert-decr': 0.4, 'nose/nose-point-up': 0.4,
                                                      'cheek/l-cheek-bones-incr': 0.4, 'cheek/r-cheek-bones-incr': 0.4}),
    3: dict(age=0.62, muscle=0.62, weight=0.64, mods={'head/head-square': 0.7, 'head/head-fat-incr': 0.4, 'chin/chin-prominent-incr': 0.5, 'nose/nose-scale-horiz-incr': 0.6,
                                                      'nose/nose-flaring-incr': 0.4, 'cheek/l-cheek-volume-incr': 0.5, 'cheek/r-cheek-volume-incr': 0.5}),
    # hero: weathered veteran, broad jaw, heavy brow
    4: dict(age=0.82, muscle=0.58, weight=0.44, mods={'head/head-square': 0.5, 'chin/chin-prominent-incr': 0.7, 'chin/chin-width-incr': 0.4, 'nose/nose-hump-incr': 0.6,
                                                      'cheek/l-cheek-bones-incr': 0.5, 'cheek/r-cheek-bones-incr': 0.5, 'forehead/forehead-scale-vert-decr': 0.3}),
}
_REST = {}


def get_rest(vid):
    if vid not in _REST:
        b = BODY[vid]
        mods = {}
        import os
        for k, v in b['mods'].items():
            if v and os.path.exists(f'{__import__("mhbody").MH}/targets/{k}.target'):
                mods[k] = v
        _REST[vid] = Rest(age=b['age'], muscle=b['muscle'], weight=b['weight'], mods=mods)
    return _REST[vid]


def smooth_rows(a, k=1):
    """light smoothing along both axes of a (rows, cols) array; cols are periodic"""
    from scipy import ndimage as ndi
    return ndi.gaussian_filter(a, (k, k), mode=('nearest', 'wrap'))


class Ctx:
    pass


def sword_for(pose_name, rest):
    PS = POSES[pose_name]

    def fn(pose):
        Rp = pose.R[rest.bi['root']]
        pelvis = pose.pt('root')
        # short sword (wakizashi) at the belt, left hip
        so = pelvis + Rp @ np.array([0.18, 0.20, 0.30])
        ss = nz(Rp @ np.array([0.17, -0.34, -0.92]))
        if 'sp' in PS:
            sp = PS['sp']
            s = nz(np.array(sp['s'], float)) if sp.get('world') else nz(Rp @ np.array(sp['s'], float))
            if 'abs' in sp:
                a = sp['abs']; O = np.array([pelvis[0] + a[0], a[1], pelvis[2] + a[2]])
            else:
                O = pelvis + Rp @ np.array(sp['off'], float) - s * sp.get('ref', 0.6)
        elif PS['spear'] == 'upright':
            O = np.array([-0.27 + pelvis[0], 0.0, pelvis[2] + 0.20]); s = nz(np.array([0.0, 1.0, 0.03]))
        else:
            s = nz(np.array([0.0, 0.08, 1.0]))
            O = pelvis + Rp @ np.array([-0.075, 0.20, 0.10]) - s * 0.78
        O = O + s * PS.get('sp_off', 0.0)
        return dict(O=O, s=s, saya_hand_z=0.0, sheath_O=so, sheath_s=ss, level=PS['spear'] == 'level')
    return fn


def make_ctx(vid, pose_name, D):
    c = Ctx()
    c.vid, c.pose_name, c.D = vid, pose_name, D
    c.rest = get_rest(vid)
    c.pose, c.info = solve_pose(c.rest, pose_name, None, sword_for(pose_name, c.rest))
    c.Vp = c.pose.Vp
    c.cl = class_masks(c.rest)
    c.F = tri_list(c.rest)
    c.Rt = c.pose.R[c.rest.bi['spine03']]
    c.S0 = c.pose.pt('spine05')
    c.ex, c.ez, c.ey = c.Rt @ np.array([1.0, 0, 0]), c.Rt @ np.array([0, 0, 1.0]), c.Rt @ np.array([0, 1.0, 0])
    return c


def tris_of(c, classes):
    m = np.zeros(len(c.Vp), bool)
    for k in classes:
        m |= c.cl[k]
    keep = m[c.F].all(1)
    return c.F[keep]


# ----------------------------------------------------------------------------- torso table
def torso_table(c, hs, nphi=36):
    F = tris_of(c, ['torso', 'legL', 'legR'])
    cast = Caster(c.Vp, F)
    phis = np.linspace(0, 2 * np.pi, nphi, endpoint=False)
    dirs = np.cos(phis)[:, None] * c.ex[None] + np.sin(phis)[:, None] * c.ez[None]
    tab = np.zeros((len(hs), nphi))
    for i, h in enumerate(hs):
        o = c.S0 + c.ey * h
        t = cast.hit(o, dirs, 0.5)
        t = np.where(np.isfinite(t), t, 0.14)
        tab[i] = t
    return phis, smooth_rows(tab, 1.0)


class Torso:
    def __init__(self, c):
        self.c = c
        self.hs = np.linspace(-0.12, 0.60, 37)
        self.phis, self.tab = torso_table(c, self.hs)

    def r(self, h, phi):
        hs = self.hs
        h = np.clip(h, hs[0], hs[-1])
        i = np.searchsorted(hs, h) - 1
        i = np.clip(i, 0, len(hs) - 2)
        f = (h - hs[i]) / (hs[i + 1] - hs[i])
        row = self.tab[i] * (1 - f) + self.tab[i + 1] * f
        p = np.concatenate([self.phis, [2 * np.pi]])
        rr = np.concatenate([row, row[:1]])
        return np.interp(np.mod(phi, 2 * np.pi), p, rr)

    def ring(self, h, extra, n, power=None):
        c = self.c
        phi = np.linspace(0, 2 * np.pi, n, endpoint=False)
        r = self.r(h, phi) + extra
        o = c.S0 + c.ey * h
        return o[None] + (r * np.cos(phi))[:, None] * c.ex[None] + (r * np.sin(phi))[:, None] * c.ez[None]


# ----------------------------------------------------------------------------- limb garments
def catmull(pts, n):
    pts = np.asarray(pts, float)
    P = np.vstack([2 * pts[0] - pts[1], pts, 2 * pts[-1] - pts[-2]])
    out = []
    per = max(2, n // (len(pts) - 1))
    for i in range(1, len(P) - 2):
        for k in range(per if i < len(P) - 3 else per + 1):
            t = k / per
            p0, p1, p2, p3 = P[i - 1], P[i], P[i + 1], P[i + 2]
            out.append(0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (-p0 + 3 * p1 - 3 * p2 + p3) * t ** 3))
    return np.array(out)


def fold_noise(a, b, seed):
    rng = np.random.default_rng(seed)
    ph = rng.random(6) * 6.28
    return (np.sin(a * 2.1 + ph[0]) * np.sin(b * 3.7 + ph[1]) + 0.5 * np.sin(a * 5.3 + b * 1.9 + ph[2])) / 1.5


def limb_garment(c, name, mat, path_pts, classes, nrings, nseg, k_fn, off_fn, fold=0.0, seed=0, hint=(0, 0, 1), s0=0.0, s1=1.0,
                 power=2.0, pleats=0, pleat_amp=0.0, taper_end=None, cap_ends=True):
    """Loft along the smooth path; ring radius = body surface radius (ray cast) * (1+k(s)) + off(s) + folds."""
    pts = catmull(path_pts, 40)
    seg = np.linalg.norm(np.diff(pts, axis=0), axis=1)
    cum = np.concatenate([[0], np.cumsum(seg)])
    cum /= cum[-1]
    ss = np.linspace(s0, s1, nrings)
    F = tris_of(c, classes)
    cast = Caster(c.Vp, F)
    phis = np.linspace(0, 2 * np.pi, nseg, endpoint=False)
    rings = []
    ex_prev = None
    radius_rows = []
    frames = []
    for s in ss:
        idx = np.interp(s, cum, np.arange(len(pts)))
        i0 = int(np.clip(np.floor(idx), 0, len(pts) - 2))
        f = idx - i0
        p = pts[i0] * (1 - f) + pts[i0 + 1] * f
        t = nz(pts[min(i0 + 1, len(pts) - 1)] - pts[max(i0 - 1, 0)])
        if ex_prev is None:
            ex, ey, _ = frame_from(t, hint)
        else:
            ex = nz(ex_prev - t * np.dot(ex_prev, t))
            ey = np.cross(t, ex)
        ex_prev = ex
        dirs = np.cos(phis)[:, None] * ex[None] + np.sin(phis)[:, None] * ey[None]
        tt = cast.hit(p, dirs, 0.4)
        radius_rows.append(np.where(np.isfinite(tt), tt, np.nan))
        frames.append((p, dirs))
    RR = np.array(radius_rows)
    for i in range(1, len(RR)):            # rays that miss (open ends) take the neighbouring ring's radius, not a big default
        RR[i] = np.where(np.isnan(RR[i]), RR[i - 1], RR[i])
    for i in range(len(RR) - 2, -1, -1):
        RR[i] = np.where(np.isnan(RR[i]), RR[i + 1], RR[i])
    RR = np.where(np.isnan(RR), 0.06, RR)
    rr = smooth_rows(RR, 1.2)
    out = []
    for i, s in enumerate(ss):
        p, dirs = frames[i]
        r = rr[i] * (1 + k_fn(s)) + off_fn(s)
        if fold:
            r = r * (1 + fold * np.array([fold_noise(phis[j] * 1.0 + s * 9, s * 12, seed + j % 3) for j in range(nseg)]) * min(1, 0.3 + k_fn(s)))
        if pleats:
            r = r * (1 + pleat_amp * np.sin(pleats * phis + 1.7 * s) * min(1.0, 0.2 + 1.5 * k_fn(s)))
        out.append(p[None] + r[:, None] * dirs)
    return loft(name, mat, np.array(out), cap_ends, cap_ends, R_(mat))


def solidify_ring_loft(P, thick):
    return P


# ----------------------------------------------------------------------------- body parts
SUBDIV = [0]


def body_solid(c, mask, name, mat, uvfn, target_tris=None):
    V, F, used, nloops = solid_from_mask(c.rest, c.Vp, mask, name, mat)
    if target_tris is not None and len(F) > target_tris:
        import fast_simplification as fs
        V0, F0 = V, F
        done = False
        for mult in (1.0, 1.1, 1.2, 1.3, 1.45, 1.6, 1.8, 2.0, 2.3, 2.6, 3.0, 3.5, 4.0, 5.0):
            for agg in (7, 4, 5, 2):
                V2, F2 = fs.simplify(V0.astype(np.float32), F0.astype(np.int32),
                                     target_reduction=max(0.0, 1 - target_tris * mult / len(F0)), **({'agg': agg} if agg else {}))
                t = Part(name, mat, V2.astype(float), F2.astype(int), np.zeros((len(V2), 2)))
                t.fix()
                if t.watertight()[0] and t.volume() > 0:
                    V, F = t.V, t.F
                    done = True
                    break
            if done:
                break
        if not done:
            V, F = V0, F0
    if SUBDIV[0] and name in ('handL', 'handR', 'footL', 'footR'):
        import trimesh
        V, F = trimesh.remesh.subdivide_loop(np.asarray(V, float), np.asarray(F, int), iterations=1)
    UV = uvfn(V)
    p = Part(name, mat, V, F, UV)
    return p


# ----------------------------------------------------------------------------- the build
def build2(vid, pose_name, lod):
    D = LOD(lod)
    SUBDIV[0] = 1 if lod == 3 else 0
    n = D.n
    V = S1.VARIANTS[vid]
    c = make_ctx(vid, pose_name, D)
    rest, pose, info = c.rest, c.pose, c.info
    M = Model()
    PS = POSES[pose_name]
    tor = Torso(c)
    c.tor = tor
    # ---- head frame (from posed head bone)
    Rh = pose.R[rest.bi['head']]
    eyeL, eyeR = pose.pt('eye.L'), pose.pt('eye.R')
    eye_mid = (eyeL + eyeR) / 2
    hv = c.Vp[c.cl['head']]
    # local head frame: origin at eye level, z centred on the skull
    rest_head = rest.V[c.cl['head']]
    zc = (rest_head[:, 2].min() + rest_head[:, 2].max()) / 2
    eye_r = (rest.J('eye.L') + rest.J('eye.R')) / 2
    O_rest = np.array([0, eye_r[1], zc])
    Oh = pose.allpos(O_rest, 'head')
    c.Oh, c.Rh = Oh, Rh
    # head solid, UV planar in head-local space
    def head_uv(Vw):
        L = (Vw - Oh) @ Rh      # world -> local (Rh orthonormal)
        u = 0.5 + L[:, 0] / 0.20
        v = 0.5 - (L[:, 1] + 0.010) / 0.27
        back = L[:, 2] < -0.03
        u = np.where(back, 0.02, u); v = np.where(back, 0.02, v)
        x, y, w, h = R_('face')
        return np.stack([x + np.clip(u, 0, 1) * w, y + np.clip(v, 0, 1) * h], 1)
    M.add(body_solid(c, c.cl['head'], 'head', 'face', head_uv, target_tris=([5000, 1100, 260, None][lod])))
    # eyes
    for nm, ep in (('eyeL', eyeL), ('eyeR', eyeR)):
        e = ellipsoid(nm, 'eye', (0, 0, 0), (0.0117, 0.0117, 0.0117), rot('x', 90), nu=n(14, 6), nv=n(10, 4))
        xx, yy, ww, hh = R_('eye')
        L = e.V
        e.UV = np.stack([xx + (0.5 + L[:, 0] / 0.0235) * ww, yy + (0.5 - L[:, 1] / 0.0235) * hh], 1)
        if lod < 2:
            M.add(e.transformed(Rh, ep))
            # heavy upper lid and a low lower lid so the eyes are not wide open
            for ln, off, rad in (('lidU', (0, V.get('lidy', 0.0050), 0.0012), (0.0130, 0.0090, 0.0130)), ('lidL', (0, V.get('lidl', -0.0090), 0.0006), (0.0124, 0.0040, 0.0124))):
                lid = ellipsoid(nm + ln, 'skin', off, rad, nu=n(14, 6), nv=n(8, 4))
                x0, y0, du, dv = R_('skin'); lid.UV = np.tile([x0 + du * 0.5, y0 + dv * 0.5], (len(lid.V), 1))
                M.add(lid.transformed(Rh, ep))
    # hands, feet
    def skin_uv(Vw):
        x, y, w, h = R_('skin')
        u = np.clip(0.5 + Vw[:, 0] / 1.3, 0, 1); v = np.clip(0.5 - Vw[:, 1] / 2.0, 0, 1)
        return np.stack([x + u * w, y + v * h], 1)
    def tabi_uv(Vw):
        x, y, w, h = R_('tabi')
        u = np.clip(0.5 + Vw[:, 0] / 1.3, 0, 1); v = np.clip(0.5 - Vw[:, 1] / 2.0, 0, 1)
        return np.stack([x + u * w, y + v * h], 1)
    for s in 'LR':
        if lod == 2:
            hh = c.info['hand' + s]
            fist = ellipsoid('hand' + s, 'skin', hh['C'] + hh['n'] * 0.012, (0.042, 0.050, 0.042), nu=7, nv=5)
            x0, y0, du, dv = R_('skin'); fist.UV = np.tile([x0 + du * 0.5, y0 + dv * 0.5], (len(fist.V), 1))
            M.add(fist)
        else:
            M.add(body_solid(c, c.cl['hand' + s], 'hand' + s, 'skin', skin_uv, target_tris=([2400, 450, 110, None][lod])))
        M.add(body_solid(c, c.cl['foot' + s], 'foot' + s, 'tabi', tabi_uv, target_tris=([1300, 300, 70, None][lod])))
    # ---- spear (held in the closed hand/hands) and short sword at the belt
    sw = info['sword']
    s_, O_ = sw['s'], sw['O']
    e_ = nz(np.array([0, 1.0, 0]) - s_ * np.dot([0, 1.0, 0], s_)) if PS['spear'] == 'level' else nz(np.array([1.0, 0, 0]) - s_ * np.dot([1.0, 0, 0], s_))
    SR = np.stack([np.cross(e_, s_), e_, s_], 1)
    from samurai import spear_parts
    M.group = 'spear'
    for p in spear_parts(D):
        M.add(p.transformed(SR, O_))
    M.group = 'weapon'
    ss = sw['sheath_s']; es = nz(np.array([0, 1.0, 0]) - ss * np.dot([0, 1.0, 0], ss))
    SRs = np.stack([np.cross(es, ss), es, ss], 1)
    for p in sword_parts(D, False, True):
        M.add(p.transformed(SRs, sw['sheath_O']))
    M.group = None
    add_garments(c, M, tor, V, D)
    add_armour(c, M, tor, V, D)
    M.group = 'helmet'
    add_helmet(c, M, V, D)
    M.group = 'banner'
    if V.get('banner') and not PS.get('nobanner'):
        add_banner(c, M, tor, V, D)
    M.group = None
    return M, c


# ----------------------------------------------------------------------------- garments
def add_garments(c, M, tor, V, D):
    n = D.n
    rest, pose = c.rest, c.pose
    nseg = n(24, 8)
    # kimono torso
    hs_t = [-0.10, 0.0, 0.10, 0.24, 0.36, 0.44, 0.50, 0.545]
    rings = []
    for h in hs_t:
        k = 0.03 if h < 0.5 else 0.0
        rr = tor.ring(h, 0.014, nseg)
        if h >= 0.50:   # neck opening
            cen = c.S0 + c.ey * h
            rr = cen[None] + (rr - cen[None]) * np.interp(h, [0.50, 0.545], [0.55, 0.30])
        rings.append(rr)
    M.add(loft('kimono_torso', 'kimono', np.array(rings), True, True, R_('kimono')))
    # collar
    neck = pose.pt('neck01')
    if D.level != 2:
        cp = np.array([c.S0 + c.ey * 0.53 + c.ez * 0.012 + c.ex * -0.045, c.S0 + c.ey * 0.49 + c.ez * 0.075, c.S0 + c.ey * 0.53 + c.ez * 0.012 + c.ex * 0.045])
        M.add(limb('collar', 'kimono', cp, [(0.020, 0.013)] * 3, n=n(8, 5), uv_rect=R_('kimono'), cap_rings=1))
    if D.level != 2:
        # tenugui wrapped round the neck, hides the neck-to-chest seam and the ragged lower rim of the head mesh
        nk = [c.S0 + c.ey * 0.49, c.S0 + c.ey * 0.54, pose.pt('neck01'), pose.pt('neck02'), pose.pt('neck03'), pose.pt('neck03', 'tail'), pose.pt('neck03', 'tail') + c.ey * 0.028]
        M.add(limb('neckwrap', 'kimono', np.array(nk), [0.066, 0.062, 0.060, 0.059, 0.058, 0.056, 0.050], n=n(24, 8), hint=tuple(c.ez), uv_rect=R_('kimono'), cap_rings=1))
    # sleeves
    for side, sx in SIDES:
        h = c.info['hand' + side]
        S = pose.pt('upperarm01.' + side)
        E = h['E']
        W = pose.pt('wrist.' + side) if False else h['W']
        Wp = pose.pt('lowerarm01.' + side, 'tail') if False else h['W']
        path = [S - c.ey * 0.03, S + (E - S) * 0.5, E, E + (Wp - E) * 0.55, Wp]
        arm_cls = ['arm' + side]
        M.add(limb_garment(c, 'sleeve' + side, 'kimono', path, arm_cls, n(18, 6), n(18, 8),
                           lambda s: 0.15 * np.sin(np.pi * min(1, s * 1.1)) ** 1.3 + 0.025,
                           lambda s: 0.012 - 0.008 * s, fold=0.10, seed=sx + 7, hint=tuple(c.ez), s0=0.0, s1=1.0))
    # hakama (wide trousers) and leg wraps
    for side, sx in SIDES:
        Hh = pose.pt('upperleg01.' + side)
        K = c.info['knee' + side]
        A = c.info['ankle' + side]
        path = [Hh + (Hh - pose.pt('root')) * 0.15, Hh, K, K + (A - K) * 0.5, A]
        hak_end = 0.74
        kf = lambda s: (0.30 * np.clip(s / 0.28, 0, 1) ** 0.8 + 0.18 * np.clip((s - 0.55) / 0.2, 0, 1)) if s < 0.99 else 0.0
        M.add(limb_garment(c, 'hakama' + side, 'hakama', path, ['leg' + side], n(26, 8), n(24, 8), kf, lambda s: 0.022, fold=0.07 * D.foldx, seed=sx + 3,
                           hint=tuple(c.ez), s0=0.0, s1=hak_end, pleats=n(9, 5), pleat_amp=0.05))
        M.add(limb_garment(c, 'wrap' + side, 'tabi', path, ['leg' + side], n(8, 3), n(16, 8), lambda s: 0.0, lambda s: 0.012, fold=0.04 * D.foldx, seed=sx + 9,
                           hint=tuple(c.ez), s0=0.62, s1=1.0))
    # obi
    r1 = tor.ring(0.0, 0.040, n(28, 10)); r2 = tor.ring(0.085, 0.040, n(28, 10))
    i1 = tor.ring(0.0, 0.020, n(28, 10)); i2 = tor.ring(0.085, 0.020, n(28, 10))
    M.add(tube_solid('obi', 'cord', np.array([r1, r2]), np.array([i1, i2]), R_('cord')))


# ----------------------------------------------------------------------------- armour
def uneven(G, down, amp, seed):
    """plate edge not ruler-straight: the free (last) row wanders by a few mm and its corners are rounded off."""
    G = np.array(G, float)
    na = G.shape[0]
    rng = np.random.default_rng(seed + 101)
    ph = rng.random(3) * 6.28
    for ia in range(na):
        t = ia / max(1, na - 1)
        wv = 0.5 * np.sin(7 * t + ph[0]) + 0.35 * np.sin(13 * t + ph[1]) + 0.15 * np.sin(23 * t + ph[2])
        edge = min(t, 1 - t)
        G[ia, -1] += nz(down) * (wv * amp - max(0.0, 1 - edge / 0.16) ** 2 * 0.0075)
        if G.shape[1] > 2:
            G[ia, -2] += nz(down) * (-max(0.0, 1 - edge / 0.12) ** 2 * 0.003)
    return G


def add_armour(c, M, tor, V, D):
    n = D.n
    pose, rest = c.pose, c.rest
    nlame = 5 if D.level >= 3 else (4 if D.level != 2 else 2)
    h0, h1 = 0.03, 0.43
    step = (h1 - h0) / nlame
    for k in range(nlame):
        a = h0 + step * k
        b = a + step * 1.14
        fl = 0.024
        o0 = tor.ring(a, fl + 0.006 * (1 - k / nlame), n(36, 12)); o1 = tor.ring(b, fl - 0.004, n(36, 12))
        i0 = tor.ring(a, fl - 0.010, n(36, 12)); i1 = tor.ring(b, fl - 0.014, n(36, 12))
        if D.level != 2:   # uneven lower edge of each lame
            _ph = np.random.default_rng(k + 31).random(3) * 6.28
            _t = np.linspace(0, 2 * np.pi, len(o1), endpoint=False)
            _w = (0.5 * np.sin(5 * _t + _ph[0]) + 0.35 * np.sin(11 * _t + _ph[1]) + 0.15 * np.sin(19 * _t + _ph[2])) * (0.0030 if D.level < 3 else 0.0042)
            o1 = o1 + c.ey[None] * _w[:, None]; i1 = i1 + c.ey[None] * _w[:, None]
            _w0 = np.roll(_w, 7) * 0.9
            o0 = o0 + c.ey[None] * _w0[:, None]; i0 = i0 + c.ey[None] * _w0[:, None]
        M.add(tube_solid('do%d' % k, 'lame', np.array([o0, o1]), np.array([i0, i1]), R_('lame')))
    if D.level >= 3:
        # modelled lacing: vertical cords (kebiki) over every lame, binding the stack
        ncord = 44
        hs_c = np.linspace(h0 + 0.012, h1 + 0.02, 26)
        for q in range(ncord):
            phi = 2 * np.pi * (q + 0.5) / ncord
            dirh = np.cos(phi) * c.ex + np.sin(phi) * c.ez
            pts = [c.S0 + c.ey * hh + dirh * (float(tor.r(hh, phi)) + 0.034) for hh in hs_c]
            M.add(limb('dolace%d' % q, 'lacing', np.array(pts), [0.0032] * len(pts), n=6, hint=tuple(dirh), uv_rect=R_('lacing'), cap_rings=1))
    # chest plate
    cen = c.S0 + c.ey * 0.36 + c.ez * (tor.r(0.36, np.pi / 2) + 0.034)
    if D.level != 2:
        M.add(rbox('munaita', 'lacqp', cen, (0.19, 0.11, 0.020), c.Rt, 0.007, R_('lacqp')))
    else:
        M.add(box('munaita', 'lacquer', cen, (0.19, 0.11, 0.020), c.Rt, R_('lacquer')))
    # shoulder straps
    if D.level != 2:
        for sx in (-1, 1):
            sp = np.array([c.S0 + c.ey * 0.42 + c.ez * 0.12 + c.ex * sx * 0.07, c.S0 + c.ey * 0.515 + c.ez * 0.07 + c.ex * sx * 0.10,
                           c.S0 + c.ey * 0.535 + c.ex * sx * 0.115, c.S0 + c.ey * 0.52 - c.ez * 0.07 + c.ex * sx * 0.105, c.S0 + c.ey * 0.42 - c.ez * 0.11 + c.ex * sx * 0.08])
            M.add(limb('watagami%d' % sx, 'lacing', sp, [(0.020, 0.0075)] * 5, n=n(8, 5), hint=tuple(c.ey), uv_rect=R_('lacing'), cap_rings=1))
    # kusazuri
    npan = 10 if D.level >= 3 else (8 if D.level != 2 else 4)
    legs = {}
    for side, sx in SIDES:
        Hh = pose.pt('upperleg01.' + side); K = c.info['knee' + side]
        legs[side] = nz(K - Hh)
    for k in range(npan):
        ang = 2 * np.pi * (k + 0.5) / npan          # compass: 0 = front (+z of torso)
        nu = np.cos(ang) * c.ez + np.sin(ang) * c.ex  # outward (horizontal in torso frame)
        phi_c = np.arctan2(np.cos(ang), np.sin(ang))  # angle from ex toward ez
        half = np.pi / npan * 0.92
        # swing out for thigh motion
        alpha = 0.12
        for side in 'LR':
            d = legs[side]
            th = np.arctan2(np.dot(d, nu), -np.dot(d, c.ey))
            side_w = 1.0 if (np.dot(nu, c.ex) * (1 if side == 'L' else -1) > -0.2) else 0.0
            alpha = max(alpha, th * 1.05 + 0.10) if side_w else alpha
        alpha = float(np.clip(alpha, 0.12, 1.0))
        nrow = 3 if D.level >= 3 else (2 if D.level != 2 else 1)
        for j in range(nrow):
            top = 0.015 - j * 0.100
            na, nh = n(5, 3), n(3, 2)
            G = np.zeros((na, nh, 3))
            for ia in range(na):
                phi = phi_c + (ia / (na - 1) - 0.5) * 2 * half
                r0 = float(tor.r(0.0, phi)) + 0.058
                dirh = np.cos(phi) * c.ex + np.sin(phi) * c.ez
                top_pt = c.S0 + c.ey * 0.015 + dirh * r0
                dn = np.cos(alpha) * (-c.ey) + np.sin(alpha) * dirh
                for ih in range(nh):
                    sdist = j * 0.100 + 0.112 * ih / (nh - 1)
                    G[ia, ih] = top_pt + dn * sdist + dirh * (0.010 * j)
            if D.level != 2:
                G = uneven(G, dn, 0.0035 if D.level < 3 else 0.0045, k * 7 + j)
            M.add(patch_solid('kusazuri%d_%d' % (k, j), 'lamep', G, 0.008, R_('lamep'), normal_hint=nu))
            if D.level >= 3:
                for q, fr in enumerate((0.22, 0.78)):
                    ia = int(round(fr * (na - 1)))
                    pts = [G[ia, ih] + nu * 0.011 for ih in range(nh)]
                    M.add(limb('klace%d_%d_%d' % (k, j, q), 'lacing', np.array(pts), [0.0030] * nh, n=6, hint=tuple(nu), uv_rect=R_('lacing'), cap_rings=1))
    # sode (shoulder guards) with kimono sleeve under them
    ns = V['sode'] if D.level != 2 else min(V['sode'], 2)
    for side, sx in SIDES:
        h = c.info['hand' + side]
        S = pose.pt('upperarm01.' + side)
        armd = nz(h['E'] - S)
        down = nz(0.55 * armd + 0.45 * (-c.ey))
        out = c.ex * sx
        yaw_n = nz(out * 0.8 + c.ey * 0.35 + c.ez * 0.2)
        yaw_n = nz(yaw_n - down * np.dot(yaw_n, down))
        base = S + yaw_n * 0.045 + c.ey * 0.035
        for k in range(ns):
            top = k * 0.062
            w = 0.15 + 0.012 * k
            nz_ = n(9, 4); nzv = n(3, 2)
            G = np.zeros((nz_, nzv, 3))
            wid = nz(np.cross(down, yaw_n))
            for i in range(nz_):
                z = (i / (nz_ - 1) - 0.5) * w
                bulge = 0.045 * (1 - (2 * z / w) ** 2)
                for j in range(nzv):
                    dd = top + 0.070 * j / (nzv - 1)
                    G[i, j] = base + down * dd + wid * z + yaw_n * (0.004 * k + bulge * 0.65)
            if D.level != 2:
                G = uneven(G, down, 0.0035 if D.level < 3 else 0.0045, k * 5 + (1 if side == 'L' else 2))
            M.add(patch_solid('sode%s%d' % (side, k), 'lamep', G, 0.009, R_('lamep'), normal_hint=yaw_n))
    # kote (forearm armour), suneate (shin guards)
    for side, sx in SIDES:
        h = c.info['hand' + side]
        E, W = h['E'], h['W']
        d = nz(W - E)
        f_ = nz(c.ez - d * np.dot(c.ez, d))
        l_ = np.cross(d, f_)
        if V.get('kote') and D.level != 2:
            for pk in range(3):
                ang = np.radians(-60 + 60 * pk)
                Gp = np.zeros((3, 5, 3))
                for i in range(3):
                    for j in range(5):
                        s_ = j / 4
                        a2 = ang + (i - 1) * 0.26
                        dv = np.cos(a2) * f_ + np.sin(a2) * l_
                        Gp[i, j] = E + d * (0.06 + 0.17 * s_) + dv * (0.058 - 0.014 * s_)
                M.add(patch_solid('kote%s%d' % (side, pk), 'lacqp', Gp, 0.005, R_('lacqp'), normal_hint=np.cos(ang) * f_ + np.sin(ang) * l_))
            if False: M.add(limb('cuff' + side, 'lacing', np.array([W - d * 0.075, W - d * 0.030]), [0.0485, 0.0455], n=n(14, 6), hint=tuple(f_), uv_rect=R_('lacing'), cap_rings=1))
        K = c.info['knee' + side]; A = c.info['ankle' + side]
        d = nz(A - K)
        f_ = nz(c.ez - d * np.dot(c.ez, d)); l_ = np.cross(d, f_)
        ng = 5 if D.level != 2 else 3
        Gs = np.zeros((ng, ng, 3))
        for i in range(ng):
            for j in range(ng):
                s_ = j / (ng - 1)
                a_ = (i / (ng - 1) - 0.5) * 1.5
                cc = K + d * (0.075 + 0.27 * s_)
                Gs[i, j] = cc + (np.cos(a_) * f_ + np.sin(a_) * l_) * (0.064 - 0.016 * s_ + 0.008)
        M.add(patch_solid('suneate' + side, 'lacqp', Gs, 0.006, R_('lacqp'), normal_hint=f_))
        if D.level != 2:
            for z in (0.10, 0.22, 0.33):
                M.add(limb('tie%s%.2f' % (side, z), 'cord', np.array([K + d * z, K + d * (z + 0.012)]), [0.0615 - 0.016 * z / 0.34] * 2, n=n(12, 6), hint=tuple(f_), uv_rect=R_('cord'), cap_rings=1))
        # waraji sandal
        B = c.info['ball' + side]; fv = c.info['f' + side]; uv = c.info['u' + side]
        lat = np.cross(uv, fv)
        Rf = np.stack([lat * (-1 if np.dot(lat, c.ex) < 0 else 1), uv, fv], 1)
        if np.linalg.det(Rf) < 0:
            Rf[:, 0] *= -1
        M.add(rbox('waraji' + side, 'straw', B - fv * 0.06 - uv * 0.012, (0.106, 0.024, 0.292), Rf, 0.012, R_('straw')) if D.level != 2 else
              box('waraji' + side, 'straw', B - fv * 0.06 - uv * 0.012, (0.106, 0.024, 0.292), Rf, R_('straw')))


def rot_from_axes(x, y, z):
    x, y = nz(x), nz(y)
    z = nz(np.cross(x, y))
    y = np.cross(z, x)
    return np.stack([x, y, z], 1)


# ----------------------------------------------------------------------------- helmet
def add_helmet(c, M, V, D):
    from samurai import hat_parts
    for p in hat_parts(D, V):
        M.add(p.transformed(c.Rh, c.Oh))


# ----------------------------------------------------------------------------- sashimono (back banner)
def add_banner(c, M, tor, V, D):
    n = D.n
    P0 = c.S0 + c.ey * 0.16 - c.ez * (float(tor.r(0.16, -np.pi / 2)) + 0.040)
    P1 = P0 + c.ey * 1.02 - c.ez * 0.045
    mid = (P0 + P1) / 2
    M.add(limb('spole', 'wood', np.array([P0 - c.ey * 0.02, mid, P1]), [0.011, 0.0105, 0.0095], n=n(10, 6), hint=tuple(c.ex), uv_rect=R_('wood'), cap_rings=2))
    # short cross bar at the top, flag hangs from it and from the pole edge
    cb = np.array([P1 - c.ey * 0.012 - c.ex * 0.01, P1 - c.ey * 0.012 + c.ex * 0.20])
    M.add(limb('scross', 'wood', cb, [0.0065, 0.0065], n=n(8, 5), hint=tuple(c.ey), uv_rect=R_('wood'), cap_rings=1))
    # base strap
    M.add(rbox('sbase', 'leather', P0 + c.ez * 0.015, (0.045, 0.030, 0.012), c.Rt, 0.004, R_('leather')))
    nu, nv = n(9, 5), n(14, 6)
    G = np.zeros((nu, nv, 3))
    wdt, hgt = 0.26 + V.get('bw', 0.0), 0.80
    for i in range(nu):
        u = i / (nu - 1)
        for j in range(nv):
            v = j / (nv - 1)
            rip = 0.022 * np.sin(u * 5.0 + v * 3.0) * (0.25 + u) + 0.012 * np.sin(v * 7.0 + 1.0) * u
            G[i, j] = P1 - c.ey * (0.03 + hgt * v) + c.ex * (0.022 + wdt * u) - c.ez * (0.012 + rip)
    M.add(patch_solid('sflag', 'banner', G, 0.006, R_('banner'), normal_hint=-c.ez))
