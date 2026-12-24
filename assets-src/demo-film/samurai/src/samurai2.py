"""Samurai on a real (MakeHuman, CC0) body. build2(vid, pose_name, lod) -> Model.
Body parts that show (head, hands, feet) are cut from the posed body; garments are
continuous lofts that follow the posed body surface (ray-cast radii) with folds; armour is
fitted to the same surface."""
import os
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
    1: dict(age=0.70, muscle=0.60, weight=0.42, mods={'head/head-rectangular': 0.5, 'chin/chin-bones-incr': 0.5, 'nose/nose-hump-incr': 0.5,
                                                      'cheek/l-cheek-volume-decr': 0.5, 'cheek/r-cheek-volume-decr': 0.5, 'forehead/forehead-scale-vert-incr': 0.3}),
    2: dict(age=0.42, muscle=0.42, weight=0.22, mods={'head/head-oval': 0.7, 'chin/chin-width-decr': 0.4, 'nose/nose-scale-vert-decr': 0.4, 'nose/nose-point-up': 0.4,
                                                      'cheek/l-cheek-bones-incr': 0.4, 'cheek/r-cheek-bones-incr': 0.4}),
    3: dict(age=0.58, muscle=0.82, weight=0.78, mods={'head/head-square': 0.7, 'head/head-fat-incr': 0.4, 'chin/chin-prominent-incr': 0.5, 'nose/nose-scale-horiz-incr': 0.6,
                                                      'nose/nose-flaring-incr': 0.4, 'cheek/l-cheek-volume-incr': 0.5, 'cheek/r-cheek-volume-incr': 0.5}),
}
BODY[4] = dict(BODY[3], age=0.62, weight=0.62, muscle=0.78)
BODY[5] = dict(BODY[1], age=0.60, weight=0.40, muscle=0.7)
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
        Rp = rot('y', PS['pyaw']) @ rot('x', PS.get('pitch', 0.0)) @ rot('z', PS.get('rroll', 0.0))
        pelvis = pose.pt('root')
        if PS['sword'] == 'sheath':
            O = pelvis + Rp @ np.array([0.18, 0.20, 0.33])
            s = nz(Rp @ np.array([0.17, -0.30, -0.94]))
        elif PS['sword'] == 'world':
            O = np.array(PS['sO']); s = nz(np.array(PS['sD'])); e = nz(np.array(PS.get('sE', (0, 1.0, 0))))
            return dict(O=O, s=s, e=nz(e - s * np.dot(e, s)), saya_hand_z=0.36)
        elif PS['sword'] == 'free':
            Rt = pose.R[rest.bi['spine03']]
            S0 = pose.pt('spine05')
            O = S0 + Rt @ np.array(PS['sO'])
            s = nz(Rt @ np.array(PS['sD']))
            e = nz(Rt @ np.array(PS.get('sE', (0, -1.0, 0))))
            return dict(O=O, s=s, e=nz(e - s * np.dot(e, s)), saya_hand_z=0.36)
        else:
            Rt = pose.R[rest.bi['spine03']]
            S0 = pose.pt('spine05')
            O = S0 + Rt @ np.array([0.0, 0.17, 0.22])
            wb = PS.get('wob', (0.0, 0.0))
            s = nz(np.array([0.08 + wb[0], 0.30 + wb[1], 1.0]))
        return dict(O=O, s=s, saya_hand_z=0.36)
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
                 power=2.0, pleats=0, pleat_amp=0.0, taper_end=None, cap_ends=True, spiral=None, rclamp=None, diamond=None):
    """Loft along the smooth path; ring radius = body surface radius (ray cast) * (1+k(s)) + off(s) + folds."""
    pts = catmull(path_pts, 40)
    seg = np.linalg.norm(np.diff(pts, axis=0), axis=1)
    cum = np.concatenate([[0], np.cumsum(seg)])
    Ltot = cum[-1]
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
        tt = np.where(np.isfinite(tt), tt, 0.08)
        if rclamp:
            tt = np.clip(tt, rclamp[0], rclamp[1])
        radius_rows.append(tt)
        frames.append((p, dirs))
    rr = smooth_rows(np.array(radius_rows), 2.2 if rclamp else 1.2)
    out = []
    for i, s in enumerate(ss):
        p, dirs = frames[i]
        r = rr[i] * (1 + k_fn(s)) + off_fn(s)
        if fold:
            r = r * (1 + fold * np.array([fold_noise(phis[j] * 1.0 + s * 9, s * 12, seed + j % 3) for j in range(nseg)]) * min(1, 0.3 + k_fn(s)))
        if pleats:
            r = r * (1 + pleat_amp * np.sin(pleats * phis + 1.7 * s) * min(1.0, 0.2 + 1.5 * k_fn(s)))
        if spiral:
            r = r * (1 + spiral[1] * np.sin(2 * np.pi * (spiral[0] * s * 1.0 + phis / (2 * np.pi))))
        if diamond:    # chain mail: diamond relief, one cell per `pitch` metres along the path, nseg/4 cells round
            ps_ = (s - s0) * Ltot / diamond[0]
            kp_ = nseg // 4
            r = r + diamond[1] * np.sin(2 * np.pi * (ps_ + kp_ * phis / (2 * np.pi))) * np.sin(2 * np.pi * (ps_ - kp_ * phis / (2 * np.pi)))
        out.append(p[None] + r[:, None] * dirs)
    return loft(name, mat, np.array(out), cap_ends, cap_ends, R_(mat))


def solidify_ring_loft(P, thick):
    return P


# ----------------------------------------------------------------------------- body parts
def body_solid(c, mask, name, mat, uvfn, target_tris=None):
    V, F, used, nloops = solid_from_mask(c.rest, c.Vp, mask, name, mat)
    if target_tris is not None and len(F) > target_tris:
        import fast_simplification as fs
        key = np.round(V * 1e6).astype(np.int64)
        _, first, inv = np.unique(key, axis=0, return_index=True, return_inverse=True)
        inv = inv.reshape(-1)
        V0, F0 = V[first], inv[F]
        F0 = F0[(F0[:, 0] != F0[:, 1]) & (F0[:, 1] != F0[:, 2]) & (F0[:, 0] != F0[:, 2])]
        done = False
        for mult in (1.0, 1.04, 1.08, 1.12, 1.17, 1.23, 1.3, 1.4, 1.5, 1.7, 2.0, 2.5, 3.0, 4.5):
            for agg in (7, 3, 5, 2):
                V2, F2 = fs.simplify(V0.astype(np.float32), F0.astype(np.int32),
                                     target_reduction=max(0.0, 1 - target_tris * mult / len(F0)), agg=agg)
                t = Part(name, mat, V2.astype(float), F2.astype(int), np.zeros((len(V2), 2)))
                t.fix()
                if len(F2) <= target_tris * mult * 1.25 and t.watertight()[0] and t.volume() > 0:
                    V, F = t.V, t.F
                    done = True
                    break
            if done:
                break
        if not done:
            V, F = V0, F0
            print('warning: could not simplify', name, 'to', target_tris, 'keeping', len(F0), flush=True)
    UV = uvfn(V)
    p = Part(name, mat, V, F, UV)
    return p


# ----------------------------------------------------------------------------- the build
def build2(vid, pose_name, lod):
    D = LOD(lod)
    D.nobanner = (vid, pose_name) in ((2, 'cut'), (3, 'parry'))
    D.detail = D.nobanner and lod == 0 and not os.environ.get('NODETAIL')
    if D.detail:
        import geom
        D.f = 2.2
        geom.CAP[0] = 4; geom.RBOX_N[0] = 4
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
    M.add(body_solid(c, c.cl['head'], 'head', 'face', head_uv, target_tris=[6000, 1100, 300, 40000][lod]))
    # eyes
    for nm, ep in (('eyeL', eyeL), ('eyeR', eyeR)):
        e = ellipsoid(nm, 'eye', (0, 0, 0), (0.0117, 0.0117, 0.0117), rot('x', 90), nu=n(14, 6), nv=n(10, 4))
        xx, yy, ww, hh = R_('eye')
        L = e.V
        e.UV = np.stack([xx + (0.5 + L[:, 0] / 0.0235) * ww, yy + (0.5 - L[:, 1] / 0.0235) * hh], 1)
        if lod < 2:
            M.add(e.transformed(Rh, ep))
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
        hp_ = body_solid(c, c.cl['hand' + s], 'hand' + s, 'skin', skin_uv, target_tris=[3000, 450, 130, 15000][lod])
        wr_ = pose.pt('wrist.' + s)
        hp_.V = wr_ + (hp_.V - wr_) * 0.91
        M.add(hp_)
        M.add(body_solid(c, c.cl['foot' + s], 'foot' + s, 'tabi', tabi_uv, target_tris=[700, 300, 90, 8000][lod]))
    # ---- sword
    sw = info['sword']
    s_, O_ = sw['s'], sw['O']
    guard = PS['sword'] in ('guard', 'free', 'world')
    e_ = sw['e'] if 'e' in sw else nz(np.array([0, -1.0, 0]) - s_ * np.dot([0, -1.0, 0], s_)) if guard else nz(np.array([0, 1.0, 0]) - s_ * np.dot([0, 1.0, 0], s_))
    SR = np.stack([np.cross(e_, s_), e_, s_], 1)
    M.group = 'weapon'
    for p in sword_parts(D, guard, not guard):
        M.add(p.transformed(SR, O_))
    if guard:
        Rp = rot('y', PS['pyaw']) @ rot('x', PS.get('pitch', 0.0)) @ rot('z', PS.get('rroll', 0.0))
        pelvis = pose.pt('root')
        Os = pelvis + Rp @ np.array([0.18, 0.20, 0.33])
        ss = nz(Rp @ np.array([0.17, -0.30, -0.94]))
        es = nz(np.array([0, 1.0, 0]) - ss * np.dot([0, 1.0, 0], ss))
        SRs = np.stack([np.cross(es, ss), es, ss], 1)
        for p in saya(D):
            M.add(p.transformed(SRs, Os))
    M.group = None
    add_garments(c, M, tor, V, D)
    add_armour(c, M, tor, V, D)
    M.group = 'helmet'
    add_helmet(c, M, V, D)
    if D.detail:
        import detail
        detail.add_detail(c, M, tor, V, D, vid, pose_name)
    M.group = 'banner'
    if not D.nobanner:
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
    if D.level < 2:
        cp = np.array([c.S0 + c.ey * 0.53 + c.ez * 0.012 + c.ex * -0.045, c.S0 + c.ey * 0.49 + c.ez * 0.075, c.S0 + c.ey * 0.53 + c.ez * 0.012 + c.ex * 0.045])
        M.add(limb('collar', 'kimono', cp, [(0.020, 0.013)] * 3, n=n(8, 5), uv_rect=R_('kimono'), cap_rings=1))
    # neck: from inside the collar up into the head solid (skin), so the head never ends in a ragged cut
    nk0 = c.S0 + c.ey * 0.50
    nk1 = pose.pt('head') + (pose.pt('head') - pose.pt('neck01')) * 0.25
    M.add(limb('neck', 'skin', np.array([nk0, (nk0 + nk1) / 2, nk1]), [(0.0585, 0.0560), (0.0540, 0.0520), (0.0530, 0.0510)], n=n(18, 8), hint=tuple(c.ez), uv_rect=R_('skin'), cap_rings=1))
    # stand-up collar (eri) closing the join between the neck and the kimono so no ragged skin edge shows
    if D.level < 2 and not getattr(D, 'hero', False):
        cb = c.S0 + c.ey * 0.488
        ct = c.S0 + c.ey * 0.575
        M.add(limb('collar', 'kimono', np.array([cb, (cb + ct) / 2, ct]), [(0.0700, 0.0660), (0.0655, 0.0625), (0.0620, 0.0600)], n=n(20, 8), hint=tuple(c.ez), uv_rect=R_('kimono'), cap_rings=1))
    # sleeves
    for side, sx in SIDES:
        h = c.info['hand' + side]
        S = pose.pt('upperarm01.' + side)
        E = h['E']
        Wp = h['W']
        arm_cls = ['arm' + side]
        det = getattr(D, 'detail', False)
        kfun = lambda s: (0.12 * np.sin(np.pi * min(1, s * 1.15)) ** 1.3 + 0.035 + 0.07 * np.exp(-((s - 0.46) / 0.12) ** 2)) * (0.72 if getattr(D, 'hero', False) else 1.0)
        if not det:
            M.add(ellipsoid('shoulder' + side, 'kimono', S - c.ey * 0.015, (0.066, 0.066, 0.066), nu=n(16, 8), nv=n(10, 5), uv_rect=R_('kimono')))
            path = [S - c.ey * 0.03, S + (E - S) * 0.5, E, E + (Wp - E) * 0.55, Wp]
            M.add(limb_garment(c, 'sleeve' + side, 'kimono', path, arm_cls, n(18, 6), n(18, 8), kfun,
                               lambda s: 0.012 - 0.008 * s, fold=0.10, seed=sx + 7, hint=tuple(c.ez), s0=0.0, s1=1.0, pleats=n(5, 3), pleat_amp=0.07, rclamp=(0.035, 0.085)))
            continue
        # one piece of cloth from the collar over the shoulder to the wrist, folds pulling towards the raised arm
        collar = c.S0 + c.ey * 0.50 + c.ex * sx * 0.045
        Pc = S + (collar - S) * 0.75
        path = [Pc, S - c.ey * 0.02, S + (E - S) * 0.5, E, E + (Wp - E) * 0.55, Wp]
        seg = [np.linalg.norm(path[i + 1] - path[i]) for i in range(len(path) - 1)]
        tot = sum(seg)
        s_sh = seg[0] / tot
        s_el = sum(seg[:3]) / tot
        L_old = np.linalg.norm(S - E) + np.linalg.norm(E - Wp) + 0.03
        s_e = (tot - 0.07 * L_old) / tot
        def kd(s, kfun=kfun):
            u = s * tot / L_old                     # old parameter scale for the arm part
            u0 = (s - s_sh) * tot / L_old
            base = 0.55 * kfun(float(np.clip(u0 + 0.03, 0, 1))) * (1 - 0.8 * float(np.clip((u0 - 0.86) / 0.14, 0, 1)))
            return (1 + base) * (0.58 + 0.42 * float(np.clip(s / max(s_sh * 1.6, 1e-3), 0, 1)) ** 0.8) - 1
        M.add(limb_garment(c, 'sleeve' + side, 'kimono', path, arm_cls, 44, 36, kd, lambda s: 0.012 - 0.008 * s, fold=0.11, seed=sx + 7,
                           hint=tuple(c.ez), s0=0.0, s1=1.0, pleats=6, pleat_amp=0.16, rclamp=(0.035, 0.075)))
        M.add(limb_garment(c, 'mail' + side, 'metal', path, arm_cls, 112, 132, lambda s: max(0.30, kd(s) + 0.12), lambda s: 0.012, fold=0.0, seed=sx, hint=tuple(c.ez),
                           s0=s_el + 0.015, s1=s_e, rclamp=(0.035, 0.085), diamond=(0.0085, 0.0016)))
    # hakama (wide trousers) and leg wraps
    for side, sx in SIDES:
        Hh = pose.pt('upperleg01.' + side)
        K = c.info['knee' + side]
        A = c.info['ankle' + side]
        path = [Hh + (Hh - pose.pt('root')) * 0.15, Hh, K, K + (A - K) * 0.5, A]
        hak_end = 0.57
        kf = lambda s: (0.30 * np.clip(s / 0.28, 0, 1) ** 0.8 + 0.18 * np.clip((s - 0.55) / 0.2, 0, 1)) if s < 0.99 else 0.0
        M.add(limb_garment(c, 'hakama' + side, 'hakama', path, ['leg' + side], n(26, 8), n(24, 8), kf, lambda s: 0.022, fold=0.07, seed=sx + 3,
                           hint=tuple(c.ez), s0=0.0, s1=hak_end, pleats=n(9, 5), pleat_amp=0.05))
        M.add(limb_garment(c, 'wrap' + side, 'kimono', path, ['leg' + side], n(26, 8), n(20, 8),
                           lambda s: 0.05 * np.exp(-((s - 0.66) / 0.10) ** 2) - 0.10 * np.clip((s - 0.86) / 0.14, 0, 1) ** 1.5, lambda s: 0.010, fold=0.03, seed=sx + 9,
                           hint=tuple(c.ez), s0=0.47, s1=1.0, spiral=(8.0, 0.16), rclamp=(0.03, 0.075)))
    # obi
    r1 = tor.ring(0.0, 0.040, n(28, 10)); r2 = tor.ring(0.085, 0.040, n(28, 10))
    i1 = tor.ring(0.0, 0.020, n(28, 10)); i2 = tor.ring(0.085, 0.020, n(28, 10))
    M.add(tube_solid('obi', 'cord', np.array([r1, r2]), np.array([i1, i2]), R_('cord')))


# ----------------------------------------------------------------------------- armour
def add_armour(c, M, tor, V, D):
    n = D.n
    pose, rest = c.pose, c.rest
    nlame = 6 if D.level < 2 else 3
    h0, h1 = 0.03, 0.43
    if getattr(D, 'detail', False):
        nlame, h1 = 7, 0.49
    step = (h1 - h0) / nlame
    for k in range(nlame):
        a = h0 + step * k
        b = a + step * 1.14
        fl = 0.024
        o0 = tor.ring(a, fl + 0.006 * (1 - k / nlame), n(36, 12)); o1 = tor.ring(b, fl - 0.004, n(36, 12))
        i0 = tor.ring(a, fl - 0.010, n(36, 12)); i1 = tor.ring(b, fl - 0.014, n(36, 12))
        M.add(tube_solid('do%d' % k, 'lame', np.array([o0, o1]), np.array([i0, i1]), R_('lame')))
    if getattr(D, 'detail', False):
        # flat braided lacing bands (about 6 mm wide) lying on each lame boundary, in pairs that pass through holes in the plate edge
        NN = 120
        for k in range(1, nlame + 1):
            hb = h0 + step * k
            hs = np.linspace(hb - 0.024, hb + 0.030, 5)
            rings_c = []
            for hh in hs:
                kk = (hh - h0) / step
                off = 0.024 + 0.006 * (1 - min(kk, nlame) / nlame) + 0.0024
                rings_c.append(tor.ring(float(min(hh, h1 + 0.02)), float(off), NN))
            for ia in range(0, NN, 2):
                pts = np.array([rg[ia] for rg in rings_c])
                cen = np.array([c.S0 + c.ey * hh for hh in hs])
                nrm = nz(pts[2] - cen[2])
                M.add(limb('lace%d_%d' % (k, ia), 'lacing', pts, [(0.0011, 0.0031)] * len(pts), n=6, hint=tuple(nrm), uv_rect=R_('lacing'), cap_rings=1))
    elif getattr(D, 'hero', False):
        # individual lacing cords, short bands over each lame boundary so the plates still read between them
        NN = 96
        for k in range(1, nlame + 1):
            hb = h0 + step * k
            hs = np.linspace(hb - 0.020, hb + 0.026, 4)
            rings_c = []
            for hh in hs:
                kk = (hh - h0) / step
                off = 0.024 + 0.006 * (1 - min(kk, nlame) / nlame) + 0.0034
                rings_c.append(tor.ring(float(min(hh, h1 + 0.02)), float(off), NN))
            for ia in range(0, NN, 2 if k % 2 else 1):
                pts = np.array([rg[ia] for rg in rings_c])
                M.add(limb('lace%d_%d' % (k, ia), 'lacing', pts, [0.0034] * len(pts), n=5, hint=tuple(c.ez), uv_rect=R_('lacing'), cap_rings=1))
    # chest plate
    cen = c.S0 + c.ey * 0.36 + c.ez * (tor.r(0.36, np.pi / 2) + 0.034)
    if D.level < 2:
        M.add(rbox('munaita', 'lacquer', cen, (0.19, 0.11, 0.020), c.Rt, 0.007, R_('lacquer')))
    else:
        M.add(box('munaita', 'lacquer', cen, (0.19, 0.11, 0.020), c.Rt, R_('lacquer')))
    # shoulder straps
    if D.level < 2:
        for sx in (-1, 1):
            sp = np.array([c.S0 + c.ey * 0.42 + c.ez * 0.12 + c.ex * sx * 0.07, c.S0 + c.ey * 0.515 + c.ez * 0.07 + c.ex * sx * 0.10,
                           c.S0 + c.ey * 0.535 + c.ex * sx * 0.115, c.S0 + c.ey * 0.52 - c.ez * 0.07 + c.ex * sx * 0.105, c.S0 + c.ey * 0.42 - c.ez * 0.11 + c.ex * sx * 0.08])
            M.add(limb('watagami%d' % sx, 'lacing', sp, [(0.020, 0.0075)] * 5, n=n(8, 5), hint=tuple(c.ey), uv_rect=R_('lacing'), cap_rings=1))
    # kusazuri
    npan = 8 if D.level < 2 else 4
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
        alpha0 = alpha
        nrow = 3 if D.level < 2 else 1
        Grows = []
        for j in range(nrow):
            alpha = float(np.clip(alpha0 + 0.05 * np.sin(k * 2.1 + j * 1.3) + 0.03 * j, 0.1, 1.1))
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
                    sdist = (j * 0.100 + 0.112 * ih / (nh - 1)) * (1 + 0.07 * np.sin(k * 1.7 + j * 2.3))
                    G[ia, ih] = top_pt + dn * sdist + dirh * (0.010 * j)
            M.add(patch_solid('kusazuri%d_%d' % (k, j), 'lame', G, 0.008, R_('lame'), normal_hint=nu))
            Grows.append(G)
        if getattr(D, 'hero', False):
            for ia in (na // 3, na - 1 - na // 3):
                pts = []
                for G_ in Grows:
                    pts += [G_[ia, 0] + nu * 0.007, G_[ia, -1] + nu * 0.007]
                M.add(limb('klace%d_%d' % (k, ia), 'lacing', np.array(pts), [0.0028] * len(pts), n=5, hint=tuple(nu), uv_rect=R_('lacing'), cap_rings=1))
    # sode (shoulder guards) with kimono sleeve under them
    ns = V['sode'] if D.level < 2 else 2
    for side, sx in SIDES:
        h = c.info['hand' + side]
        S = pose.pt('upperarm01.' + side)
        armd = nz(h['E'] - S)
        down0 = nz(0.55 * armd + 0.45 * (-c.ey))
        out = c.ex * sx
        # raised arms: the plates stay hanging from the shoulder point and slide back and outward, never across throat or chest
        up_t = float(np.clip((np.dot(armd, c.ey) + 0.15) / 0.8, 0, 1))
        down_up = nz(-c.ey * 0.90 + out * 0.30 - c.ez * 0.35)
        down = nz((1 - up_t) * down0 + up_t * down_up)
        yaw_n = nz(out * 0.8 + c.ey * 0.35 + c.ez * 0.2)
        yaw_n = nz(yaw_n - down * np.dot(yaw_n, down))
        base = S + yaw_n * 0.060 + c.ey * 0.035
        Gs_ = []
        for k in range(-1 if getattr(D, 'detail', False) else 0, ns):
            top = k * 0.062 if k >= 0 else -0.030
            w = 0.19 + 0.012 * max(k, 0) - (0.016 if k < 0 else 0)
            nz_ = n(9, 4); nzv = n(3, 2)
            G = np.zeros((nz_, nzv, 3))
            wid = nz(np.cross(down, yaw_n))
            for i in range(nz_):
                z = (i / (nz_ - 1) - 0.5) * w
                bulge = 0.062 * (1 - (2 * z / w) ** 2)
                for j in range(nzv):
                    dd = top + 0.070 * j / (nzv - 1)
                    G[i, j] = base + down * dd + wid * z + yaw_n * (0.004 * k + bulge * 0.65)
            M.add(patch_solid('sode%s%d' % (side, k), 'lame', G, 0.009, R_('lame'), normal_hint=yaw_n))
            Gs_.append(G)
        if getattr(D, 'detail', False):
            ns_ = n(9, 4)
            for ia in range(1, nz_ - 1):
                pts = []
                for G_ in Gs_:
                    pts += [G_[ia, 0] + yaw_n * 0.0055, G_[ia, -1] + yaw_n * 0.0055]
                M.add(limb('slace%s%d' % (side, ia), 'lacing', np.array(pts), [(0.0011, 0.0031)] * len(pts), n=6, hint=tuple(yaw_n), uv_rect=R_('lacing'), cap_rings=1))
        elif getattr(D, 'hero', False):
            for ia in range(1, nz_ - 1, 2):
                pts = []
                for G_ in Gs_:
                    pts += [G_[ia, 0] + yaw_n * 0.008, G_[ia, -1] + yaw_n * 0.008]
                M.add(limb('slace%s%d' % (side, ia), 'lacing', np.array(pts), [0.0028] * len(pts), n=5, hint=tuple(yaw_n), uv_rect=R_('lacing'), cap_rings=1))
    # kote (forearm armour), suneate (shin guards)
    for side, sx in SIDES:
        h = c.info['hand' + side]
        E, W = h['E'], h['W']
        d = nz(W - E)
        f_ = nz(c.ez - d * np.dot(c.ez, d))
        l_ = np.cross(d, f_)
        if getattr(D, 'detail', False):
            import detail
            detail.splints(c, M, side, E, W, d, f_, l_, D)
        elif D.level < 2:
            for pk in range(3):
                ang = np.radians(-60 + 60 * pk)
                Gp = np.zeros((3, 5, 3))
                for i in range(3):
                    for j in range(5):
                        s_ = j / 4
                        a2 = ang + (i - 1) * 0.26
                        dv = np.cos(a2) * f_ + np.sin(a2) * l_
                        Gp[i, j] = E + d * (0.06 + 0.17 * s_) + dv * (0.058 - 0.014 * s_)
                M.add(patch_solid('kote%s%d' % (side, pk), 'lacquer', Gp, 0.005, R_('lacquer'), normal_hint=np.cos(ang) * f_ + np.sin(ang) * l_))
            M.add(limb('cuff' + side, 'lacing', np.array([W - d * 0.075, W - d * 0.030]), [0.0485, 0.0455], n=n(14, 6), hint=tuple(f_), uv_rect=R_('lacing'), cap_rings=1))
        K = c.info['knee' + side]; A = c.info['ankle' + side]
        d = nz(A - K)
        f_ = nz(c.ez - d * np.dot(c.ez, d)); l_ = np.cross(d, f_)
        npl = 3 if D.level < 2 else 1
        ng = 7 if D.level < 2 else 3
        for pj in range(npl):
            s0_, s1_ = pj / npl + 0.01, (pj + 1) / npl - 0.015 * (npl > 1)
            Gs = np.zeros((ng, 4 if npl > 1 else ng, 3))
            nvv = Gs.shape[1]
            for i in range(ng):
                for j in range(nvv):
                    s_ = s0_ + (s1_ - s0_) * j / (nvv - 1)
                    half = 1.30 - 0.30 * s_
                    a_ = (i / (ng - 1) - 0.5) * 2 * half
                    cc = K + d * (0.075 + 0.27 * s_)
                    rad = 0.070 - 0.020 * s_ + 0.012 * np.cos(a_) ** 2 + 0.006 * pj / max(1, npl)
                    Gs[i, j] = cc + (np.cos(a_) * f_ + np.sin(a_) * l_) * rad
            M.add(patch_solid('suneate%s%d' % (side, pj), 'lacquer', Gs, 0.006, R_('lacquer'), normal_hint=f_))
        if D.level < 2:
            for z in (0.10, 0.22, 0.33):
                M.add(limb('tie%s%.2f' % (side, z), 'cord', np.array([K + d * z, K + d * (z + 0.012)]), [0.0615 - 0.016 * z / 0.34] * 2, n=n(12, 6), hint=tuple(f_), uv_rect=R_('cord'), cap_rings=1))
        # waraji sandal
        B = c.info['ball' + side]; fv = c.info['f' + side]; uv = c.info['u' + side]
        lat = np.cross(uv, fv)
        Rf = np.stack([lat * (-1 if np.dot(lat, c.ex) < 0 else 1), uv, fv], 1)
        if np.linalg.det(Rf) < 0:
            Rf[:, 0] *= -1
        M.add(rbox('waraji' + side, 'straw', B - fv * 0.06 - uv * 0.012, (0.098, 0.016, 0.285), Rf, 0.012, R_('straw')) if D.level < 2 else
              box('waraji' + side, 'straw', B - fv * 0.06 - uv * 0.012, (0.098, 0.016, 0.285), Rf, R_('straw')))


def rot_from_axes(x, y, z):
    x, y = nz(x), nz(y)
    z = nz(np.cross(x, y))
    y = np.cross(z, x)
    return np.stack([x, y, z], 1)


# ----------------------------------------------------------------------------- helmet
def add_helmet(c, M, V, D):
    for p in head_parts(D, V, with_face=False):
        M.add(p.transformed(c.Rh, c.Oh))


# ----------------------------------------------------------------------------- back banner
def add_banner(c, M, tor, V, D):
    """sashimono (V['banner']='sashimono') or taller nobori-style (V['banner']='nobori')."""
    kind = V.get('banner')
    if not kind:
        return
    n = D.n
    tall = kind == 'nobori'
    top_h, bot_h = (1.30, 0.10) if tall else (0.98, 0.26)
    wid_c = 0.24 if tall else 0.31
    rback = float(tor.r(0.30, -np.pi / 2))
    B = c.S0 + c.ey * 0.30 - c.ez * (rback + 0.040)
    base = c.S0 + c.ey * 0.0 - c.ez * (float(tor.r(0.0, -np.pi / 2)) + 0.02)
    px = -c.ex * (wid_c * 0.5)
    M.add(limb('pole', 'wood', np.array([base + px * 0.0 + c.ez * -0.0, B - c.ey * 0.30 + c.ey * (top_h + 0.02)]) + px,
               [0.0115, 0.0115], n=n(8, 5), uv_rect=R_('wood'), cap_rings=1))
    # crossbar at the top
    ztop = c.S0 + c.ey * (top_h) - c.ez * (rback + 0.040)
    M.add(limb('crossbar', 'wood', np.array([ztop - c.ex * (wid_c * 0.5 + 0.02), ztop + c.ex * (wid_c * 0.5 + 0.02)]),
               [0.008, 0.008], n=n(8, 5), uv_rect=R_('wood'), cap_rings=1))
    nh = n(16, 5); nw = n(6, 3)
    G = np.zeros((nh, nw, 3))
    for i in range(nh):
        t = i / (nh - 1)
        hh = top_h - 0.02 - t * (top_h - bot_h)
        for j in range(nw):
            s_ = j / (nw - 1)
            wave = 0.022 * np.sin(t * 7.0 + s_ * 2.2) * (0.3 + 0.7 * s_) + 0.03 * t * s_
            G[i, j] = (c.S0 + c.ey * hh - c.ez * (rback + 0.052 + wave * 0.9) + c.ex * (wid_c * (s_ - 0.5)))
    M.add(patch_solid('banner', 'nobori' if tall else 'banner', G, 0.004, R_('nobori' if tall else 'banner'), normal_hint=-c.ez))
