"""Katana samurai, built procedurally as closed solids. Y-up, metres, +Z forward,
character's left = +X. build(variant, pose, lod) -> Model."""
import numpy as np
from geom import *
from atlas import uvrect

UPV = np.array([0, 1.0, 0])
FWD = np.array([0, 0, 1.0])
LAT = np.array([1.0, 0, 0])


def R_(m):
    return uvrect(m)


# ----------------------------------------------------------------------------- poses
POSES = {
    # spear: O = butt of the shaft, s = direction. right = character's right hand (side 'R', x<0).
    'stand': dict(pelvis=(0, 0.915, 0.0), lean=0, twist=-3, pyaw=0,
                  feet=dict(L=(0.115, 0.07, 6, 0), R=(-0.115, 0.07, -6, 0)),
                  head=(4, 0), left=('swing', 0.02, 0.56), right=('grip', 1.12, (0.8, 0.0, -0.6), 0.0158), sword='sheath', spear='upright'),
    'brace': dict(pelvis=(0.0, 0.84, 0.10), lean=9, twist=6, pyaw=0,
                  feet=dict(L=(0.13, 0.40, 8, 0), R=(-0.13, -0.24, -8, 32)),
                  head=(-2, 3), left=('grip', 1.04, (-0.2, 0.9, 0.0), 0.0158), right=('grip', 0.78, (0.3, 0.9, 0.0), 0.0158), sword='sheath', spear='level'),
    'march1': dict(pelvis=(0.0, 0.885, 0.03), lean=3, twist=5, pyaw=0,
                   feet=dict(L=(0.10, 0.34, 4, 0), R=(-0.10, -0.30, -4, 38)),
                   head=(0, 0), left=('swing', -0.18, 0.51), right=('grip', 1.12, (0.8, 0.0, -0.6), 0.0158), sword='sheath', spear='upright'),
    'march2': dict(pelvis=(0.0, 0.885, 0.03), lean=3, twist=-5, pyaw=0,
                   feet=dict(L=(0.10, -0.30, 4, 38), R=(-0.10, 0.34, -4, 0)),
                   head=(0, 0), left=('swing', 0.22, 0.50), right=('grip', 1.12, (0.8, 0.0, -0.6), 0.0158), sword='sheath', spear='upright'),
}


# ----------------------------------------------------------------------------- film contact poses
_RN = (0.3, 0.9, 0.0); _LN = (-0.2, 0.9, 0.0)


def _two_hand(cz, sep=0.28):
    return dict(left=('grip', cz + sep, _LN, 0.0158), right=('grip', cz, _RN, 0.0158))


POSES.update({
    # two-handed thrust, low lunge, spear level at the waist
    'thrust1': dict(nobanner=True, pelvis=(0.0, 0.76, 0.20), lean=28, twist=16, pyaw=0, feet=dict(L=(0.14, 0.66, 8, 0), R=(-0.17, -0.46, -8, 16)), head=(-6, -14),
                    sword='sheath', spear='level', sp=dict(off=(-0.06, 0.32, 0.26), s=(0, -0.02, 1), ref=0.55), **_two_hand(0.55)),
    # higher thrust at the chest, shorter step
    'thrust2': dict(nobanner=True, pelvis=(0.0, 0.82, 0.14), lean=20, twist=12, pyaw=0, feet=dict(L=(0.14, 0.52, 6, 0), R=(-0.15, -0.34, -6, 12)), head=(-4, -11),
                    sword='sheath', spear='level', sp=dict(off=(-0.08, 0.46, 0.24), s=(0, 0.28, 1), ref=0.55), **_two_hand(0.55)),
    # running charge, spear low at the hip, tip down
    'charge': dict(nobanner=True, pelvis=(0.0, 0.82, 0.16), lean=26, twist=-10, pyaw=0, feet=dict(L=(0.11, 0.52, 3, 0), R=(-0.11, -0.46, -3, 34, 0.18)), head=(3, -12),
                   sword='sheath', spear='level', sp=dict(off=(-0.08, 0.18, 0.30), s=(0, -0.16, 1), ref=0.55), **_two_hand(0.55, 0.22)),
    # braced against the shove: weight back, spear angled up, feet skidding
    'pushed': dict(nobanner=True, pelvis=(0.0, 0.76, -0.12), lean=-14, twist=8, pyaw=0, feet=dict(L=(0.15, 0.30, 10, 0), R=(-0.15, -0.42, -10, 0)), head=(-2, -5),
                   sword='sheath', spear='level', sp=dict(off=(-0.05, 0.38, 0.16), s=(0, 0.45, 1), ref=0.5), **_two_hand(0.5)),
})

# free poses: whole-body rotation + explicit limb directions in the body frame (x = left, y = up, z = forward)
POSES['fall'] = dict(pelvis=(0.0, 0.62, -0.05), lean=-18, twist=10, pyaw=0, head=(10, -10), sword='sheath', spear='level',
                     sp=dict(abs=(-0.7, 1.0, -0.8), s=(0.25, 0.45, 0.85), world=True),
                     free=dict(pitch=-52, yaw=0, roll=8, curl=(0.4, 0.4), limbs={
                         'upperarm01.L': (0.7, 0.55, -0.35), 'lowerarm01.L': (0.8, 0.9, -0.2), 'upperarm01.R': (-0.8, 0.2, 0.5), 'lowerarm01.R': (-0.4, 0.8, 0.9),
                         'upperleg01.L': (0.15, -0.5, 0.85), 'lowerleg01.L': (0.1, -0.9, 0.4), 'foot.L': (0.1, -0.5, 0.85),
                         'upperleg01.R': (-0.25, -0.95, -0.25), 'lowerleg01.R': (-0.2, -0.95, -0.4), 'foot.R': (-0.15, -0.3, 0.9)}))
POSES['body1'] = dict(pelvis=(0.0, 0.16, 0.0), lean=0, twist=-6, pyaw=0, head=(18, 0), sword='sheath', spear='level',
                      sp=dict(abs=(0.75, 0.0158, 0.05), s=(0.06, 0, 1), world=True),
                      free=dict(pitch=-90, yaw=8, curl=(0.55, 0.45), limbs={
                          'upperarm01.L': (0.9, -0.35, 0.15), 'lowerarm01.L': (0.8, -0.5, 0.65), 'upperarm01.R': (-0.75, -0.55, -0.2), 'lowerarm01.R': (-0.5, -0.75, 0.05),
                          'upperleg01.L': (0.22, -1.0, 0.05), 'lowerleg01.L': (0.2, -1.0, -0.15), 'foot.L': (0.55, -0.35, 0.75),
                          'upperleg01.R': (-0.18, -0.85, 0.45), 'lowerleg01.R': (-0.1, -0.5, -0.85), 'foot.R': (-0.4, -0.25, 0.85)}))
POSES['body2'] = dict(pelvis=(0.0, 0.16, 0.0), lean=0, twist=8, pyaw=0, head=(-35, 0), sword='sheath', spear='level',
                      sp=dict(abs=(-0.55, 0.0158, 0.2), s=(-0.2, 0, 1), world=True),
                      free=dict(pitch=90, yaw=-12, curl=(0.6, 0.5), limbs={
                          'upperarm01.L': (0.45, 0.9, 0.35), 'lowerarm01.L': (0.3, 0.95, 0.65), 'upperarm01.R': (-0.95, -0.25, -0.2), 'lowerarm01.R': (-0.55, -0.55, 0.65),
                          'upperleg01.L': (0.2, -0.95, 0.2), 'lowerleg01.L': (0.3, -0.95, -0.2), 'foot.L': (0.6, -0.3, 0.75),
                          'upperleg01.R': (-0.45, -0.9, 0.2), 'lowerleg01.R': (-0.5, -0.8, -0.2), 'foot.R': (-0.55, -0.25, 0.8)}))
_Rside = [[0, 0, 1], [-1, 0, 0], [0, -1, 0]]
POSES['body3'] = dict(pelvis=(0.0, 0.16, 0.0), lean=14, twist=0, pyaw=0, head=(0, -18), sword='sheath', spear='level',
                      sp=dict(abs=(0.15, 0.0158, 0.8), s=(0.5, 0, 0.85), world=True),
                      free=dict(R=_Rside, curl=(0.9, 0.9), limbs={
                          'upperarm01.L': (0.0, -0.9, 0.5), 'lowerarm01.L': (0.0, 0.4, 0.95), 'upperarm01.R': (-0.1, -0.2, 0.9), 'lowerarm01.R': (0.2, 0.7, 0.8),
                          'upperleg01.L': (0.1, -0.6, 0.8), 'lowerleg01.L': (0.1, -0.9, -0.3), 'foot.L': (0.1, -0.3, 0.9),
                          'upperleg01.R': (-0.1, -0.3, 0.95), 'lowerleg01.R': (-0.1, -0.95, -0.2), 'foot.R': (-0.1, -0.3, 0.9)}))


VARIANTS = {
    1: dict(name='A', banner=True, sode=2, kote=False, jaw=1.0, nose=1.0, brow=1.0, hatR=0.235, hatH=0.112, lidy=0.0040, lidl=-0.0080),
    2: dict(name='B', banner=False, sode=0, kote=False, jaw=0.90, nose=0.88, brow=0.8, hatR=0.255, hatH=0.098, lidy=0.0034, lidl=-0.0076),
    3: dict(name='C', banner=True, bw=0.07, sode=1, kote=True, jaw=1.10, nose=1.10, brow=1.35, hatR=0.222, hatH=0.128, lidy=0.0037, lidl=-0.0078),
    4: dict(name='H', banner=False, bw=0.07, sode=3, kote=True, jaw=1.12, nose=1.05, brow=1.45, hatR=0.236, hatH=0.118, lidy=0.0035, lidl=-0.0077),
}


class LOD:
    def __init__(self, level):
        self.level = level
        self.f = {0: 1.30, 1: 0.42, 2: 0.10, 3: 4.5}[level]
        self.foldx = 1.7 if level == 3 else 1.0
        import geom
        geom.CAP[0] = {0: 3, 1: 2, 2: 1, 3: 5}[level]
        geom.RBOX_N[0] = {0: 3, 1: 2, 2: 1, 3: 5}[level]

    def n(self, a, mn=4):
        if self.level == 2: mn = max(3, int(mn * 0.7))
        return max(mn, int(round(a * self.f)))


# ----------------------------------------------------------------------------- math
def two_bone(root, target, l1, l2, pole):
    d = target - root
    L = np.linalg.norm(d)
    dn = d / L
    L = min(L, (l1 + l2) * 0.998)
    a = (l1 * l1 - l2 * l2 + L * L) / (2 * L)
    h = np.sqrt(max(l1 * l1 - a * a, 1e-8))
    p = pole - dn * np.dot(pole, dn)
    p = nz(p)
    return root + dn * a + p * h, root + dn * L


def planar(part, c, sx, sy, rect):
    """front planar uv from local x,y"""
    u = 0.5 + (part.V[:, 0] - c[0]) / sx
    v = 0.5 - (part.V[:, 1] - c[1]) / sy
    uv = np.stack([np.clip(u, 0, 1), np.clip(v, 0, 1)], 1)
    x, y, w, h = rect
    part.UV = np.stack([x + uv[:, 0] * w, y + uv[:, 1] * h], 1)
    return part


def swap_uv(part):
    x0 = part.UV
    return part


# ----------------------------------------------------------------------------- sword
def sword_parts(D, with_blade, with_saya):
    """Built in sword space: +Z kashira->kissaki, +Y = cutting edge side."""
    P = []
    n = D.n
    # tsuka (grip), octagon-ish section, slight belly
    zs = np.linspace(0.0, 0.272, n(10, 4))
    prof = lambda z: 1.0 + 0.10 * np.sin(np.pi * z / 0.272)
    rings = [ring_pts((0, 0, z), (1, 0, 0), (0, 1, 0), 0.0125 * prof(z), 0.0158 * prof(z), n(16, 8), 3.0) for z in zs]
    P.append(loft('tsuka', 'tsuka', np.array(rings), True, True, R_('tsuka')))
    # kashira cap + fuchi + tsuba + habaki
    if D.level < 2:
      P.append(ellipsoid('kashira', 'brass', (0, 0, 0.002), (0.0138, 0.0172, 0.009), nu=n(14, 6), nv=n(8, 4), uv_rect=R_('brass')))
    if D.level < 2:
      P.append(limb('fuchi', 'brass', np.array([[0, 0, 0.268], [0, 0, 0.286]]), [(0.0145, 0.0185)] * 2, n=n(16, 8), uv_rect=R_('brass'), cap_rings=1))
    rr = []
    for z, r in ((0.286, 0.0), (0.286, 0.042), (0.2915, 0.044), (0.2915, 0.0)):
        pass
    tsuba_r = [(0.0, 0.0285), (0.00, 0.0425), (0.0, 0.040)]
    ring_a = ring_pts((0, 0, 0.2875), (1, 0, 0), (0, 1, 0), 0.040, 0.042, n(28, 8), 2.4)
    ring_b = ring_pts((0, 0, 0.2875), (1, 0, 0), (0, 1, 0), 0.043, 0.045, n(28, 8), 2.4)
    rr = np.array([ring_a + [0, 0, -0.0035], ring_b + [0, 0, -0.0025], ring_b + [0, 0, 0.0025], ring_a + [0, 0, 0.0035]])
    P.append(loft('tsuba', 'metal', rr, True, True, R_('metal')))
    if D.level < 2:
      P.append(limb('habaki', 'brass', np.array([[0, 0, 0.291], [0, 0, 0.318]]), [(0.0088, 0.0165)] * 2, n=n(12, 6), uv_rect=R_('brass'), cap_rings=1))
    if with_blade:
        P.append(blade(D))
    if with_saya:
        P.extend(saya(D))
    return P


def blade(D):
    n = D.n
    ts = np.concatenate([np.linspace(0, 0.93, n(10, 4)), np.linspace(0.945, 1.0, n(4, 2))])
    L = 0.40
    z0 = 0.30
    sec = np.array([(-0.0033, -0.0150), (0.0033, -0.0150), (0.0036, -0.004), (0.0007, 0.0145), (-0.0007, 0.0145), (-0.0036, -0.004)])
    rings = []
    for t in ts:
        w = 1.0 - 0.28 * t
        tip = 1.0
        if t > 0.93:
            tip = max(0.02, 1 - (t - 0.93) / 0.07)
        cy = 0.012 * 4 * t * (1 - t) + 0.0   # edge-side bulge (sori)
        # kissaki: edge swings over to spine at the tip
        pts = np.stack([sec[:, 0] * tip, sec[:, 1] * w * tip + cy - 0.0006 * 0, np.full(len(sec), z0 + L * t)], 1)
        rings.append(pts)
    rings = np.array(rings)
    # subdivide cross-section for lod0 for smoother hamon band uv: keep 6 pts
    p = loft('blade', 'blade', rings, True, True, R_('blade'))
    # swap so that u runs along the blade (long strip tile): u<->v
    uv = p.UV.copy()
    x0, y0, du, dv = R_('blade')
    uu = (uv[:, 0] - x0) / du
    vv = (uv[:, 1] - y0) / dv
    p.UV = np.stack([x0 + vv * du, y0 + uu * dv], 1)
    return p


def saya(D):
    n = D.n
    out = []
    ts = np.concatenate([np.linspace(0, 0.97, n(10, 4)), [1.0]])
    z0, L = 0.312, 0.435
    rings = []
    for t in ts:
        w = 1.0 - 0.22 * t
        cy = 0.012 * 4 * t * (1 - t)
        end = 1.0 if t < 0.97 else 0.55
        rings.append(ring_pts((0, cy, z0 + L * t), (1, 0, 0), (0, 1, 0), 0.0135 * w * end, 0.0245 * w * end, n(16, 8), 3.2))
    out.append(loft('saya', 'saya', np.array(rings), True, True, R_('saya')))
    # koiguchi + kojiri brass, kurigata knob, sageo cord
    if D.level < 2:
      out.append(limb('koiguchi', 'brass', np.array([[0, 0, z0 - 0.002], [0, 0, z0 + 0.024]]), [(0.0150, 0.0265)] * 2, n=n(16, 8), power=3.2, uv_rect=R_('brass'), cap_rings=1))
    if D.level < 2:
      out.append(ellipsoid('kurigata', 'brass', (0.0, 0.0262, z0 + 0.13), (0.0075, 0.010, 0.016), nu=n(10, 6), nv=n(6, 4), uv_rect=R_('brass')))
    if D.level < 2:
        cord = np.array([[0.0, 0.032, z0 + 0.13], [0.012, 0.075, z0 + 0.11], [0.03, 0.08, z0 + 0.04], [0.045, 0.02, z0 - 0.05], [0.04, -0.12, z0 - 0.09],
                         [0.02, -0.26, z0 - 0.10]])
        out.append(limb('sageo', 'cord', cord, [0.0042] * 6, n=n(8, 5), uv_rect=R_('cord'), cap_rings=1))
    return out


# ----------------------------------------------------------------------------- spear
def spear_parts(D, banner=None):
    """Spear space: +Z along the shaft, butt at z=0. Total 2.34 m."""
    n = D.n
    P = []
    zs = np.linspace(0.0, 2.06, n(24, 8))
    rings = [ring_pts((0, 0, z), (1, 0, 0), (0, 1, 0), 0.0158, 0.0158, n(14, 8), 2.0) for z in zs]
    P.append(loft('shaft', 'wood', np.array(rings), True, True, R_('wood')))
    P.append(limb('butt', 'metal', np.array([[0, 0, -0.012], [0, 0, 0.070]]), [(0.0125, 0.0195)] * 2, n=n(14, 8), uv_rect=R_('metal'), cap_rings=1))
    P.append(limb('socket', 'metal', np.array([[0, 0, 2.00], [0, 0, 2.10]]), [(0.0215, 0.0185)] * 2, n=n(14, 8), uv_rect=R_('metal'), cap_rings=1))
    # yari blade: straight lozenge head, 0.26 m, flat in the X plane
    ts = np.concatenate([np.linspace(0, 0.92, n(8, 4)), np.linspace(0.94, 1.0, n(3, 2))])
    sec = np.array([(-0.0045, 0.0), (0.0, -0.0175), (0.0045, 0.0), (0.0, 0.0175)])[::-1]
    rings = []
    for t in ts:
        w = np.interp(t, [0, 0.25, 0.7, 1.0], [0.75, 1.0, 0.8, 0.03])
        th = np.interp(t, [0, 0.4, 1.0], [1.0, 1.0, 0.25])
        rings.append(np.stack([sec[:, 0] * th, sec[:, 1] * w, np.full(4, 2.095 + 0.27 * t)], 1) + np.array([0, 0, 0]))
    rings = np.array(rings)
    b = loft('blade', 'blade', rings, True, True, R_('blade'))
    uv = b.UV.copy(); x0, y0, du, dv = R_('blade'); uu = (uv[:, 0] - x0) / du; vv = (uv[:, 1] - y0) / dv
    b.UV = np.stack([x0 + vv * du, y0 + uu * dv], 1)
    P.append(b)
    return P


# ----------------------------------------------------------------------------- hand
PALM_A0, PALM_A1 = -2.0, 1.45
FING_A0, FING_A1 = 1.35, 4.35


def hand_start(C, g, n_, sign, r):
    """wrist point where the palm band starts"""
    t = sign * np.cross(g, n_)
    rr = r + 0.0065
    a = PALM_A0
    return C + rr * (np.cos(a) * n_ + np.sin(a) * t)


def build_hand(D, name, C, g, n_, sign, r, skin='skin'):
    g = nz(g); n_ = nz(n_ - g * np.dot(n_, g))
    t = sign * np.cross(g, n_)
    out = []
    n = D.n

    def at(rad, a, h):
        return C + rad * (np.cos(a) * n_ + np.sin(a) * t) + g * h

    if D.level >= 2:
        rr = r + 0.011
        angs = np.linspace(PALM_A0, FING_A1, 7)
        pts = np.array([at(rr, a, 0.0) for a in angs])
        out.append(limb(name + '_fist', skin, pts, [(0.040, 0.011)] * 7, n=6, hint=g, uv_rect=R_(skin)))
        return out
    if D.level == 1:
        rr = r + 0.0075
        angs = np.linspace(PALM_A0, FING_A1, 10)
        pts = np.array([at(rr, a, 0.0) for a in angs])
        P = limb(name + '_fist', skin, pts, [(0.040, 0.0095)] * 10, n=8, hint=g, uv_rect=R_(skin))
        out.append(P)
        out.append(limb(name + '_thumb', skin, np.array([at(r + 0.016, a, 0.04) for a in np.linspace(-1.0, 0.7, 4)]), [0.0095] * 4, n=6, hint=g, uv_rect=R_(skin)))
        return out
    # palm: curved band
    rr = r + 0.0065
    G = arc_grid(C, n_, t, g, lambda s: (rr, rr), np.degrees(PALM_A0), np.degrees(PALM_A1), n(12, 5), -0.0425, 0.0425, n(5, 3))
    out.append(patch_solid(name + '_palm', skin, G, 0.012, R_(skin), normal_hint=None))
    # fingers (index nearest blade end)
    hs = [0.0345, 0.0115, -0.0115, -0.0345]
    lens = [1.0, 1.05, 1.0, 0.88]
    for k, (h, ln) in enumerate(zip(hs, lens)):
        rad = r + 0.0092
        a1 = FING_A0 + (FING_A1 - FING_A0) * ln
        angs = np.linspace(FING_A0, a1, n(11, 5))
        pts = np.array([at(rad, a, h) for a in angs])
        rads = np.interp(np.linspace(0, 1, len(pts)), [0, 0.5, 1.0], [0.0098, 0.0088, 0.0072])
        out.append(limb(f'{name}_f{k}', skin, pts, rads, n=n(8, 5), hint=g, uv_rect=R_(skin), cap_rings=2))
    # thumb: wraps over fingers on the blade side
    tp = np.array([at(r + 0.0165, a, 0.040 - 0.004 * i) for i, a in enumerate(np.linspace(-1.6, 0.55, n(7, 4)))])
    out.append(limb(name + '_thumb', skin, tp, np.interp(np.linspace(0, 1, len(tp)), [0, 1], [0.0125, 0.0085]), n=n(8, 5), hint=g, uv_rect=R_(skin), cap_rings=2))
    # knuckle pad bridging palm and fingers
    return out


# ----------------------------------------------------------------------------- head & helmet (local head frame, +Z forward)
def head_parts(D, V, with_face=True):
    n = D.n
    P = []
    FR = R_('face')
    face_rect = (FR[0], FR[1], FR[2], FR[3])
    sk = R_('skin')

    def pl(p):
        return planar(p, (0, 0.0), 0.20, 0.27, (FR[0], FR[1], FR[2], FR[3]))
    if with_face:
        # skull + face mass
        P.append(pl(ellipsoid('skull', 'face', (0, 0.012, -0.004), (0.080, 0.100, 0.094), nu=n(28, 8), nv=n(18, 6))))
        P.append(pl(ellipsoid('jaw', 'face', (0, -0.066, 0.026), (0.060 * V['jaw'], 0.056, 0.066), nu=n(24, 8), nv=n(14, 5))))
        if D.level < 2:
          P.append(pl(ellipsoid('chin', 'face', (0, -0.100, 0.052), (0.030, 0.026, 0.030), nu=n(14, 6), nv=n(8, 4))))
        for sx in ((-1, 1) if D.level < 2 else ()):
            P.append(pl(ellipsoid('cheek%d' % sx, 'face', (sx * 0.044, -0.034, 0.048), (0.020, 0.026, 0.026), nu=n(12, 6), nv=n(8, 4))))
            P.append(pl(ellipsoid('brow%d' % sx, 'face', (sx * 0.030, 0.026, 0.074), (0.030, 0.010 * V['brow'], 0.018), nu=n(12, 6), nv=n(6, 4))))
            P.append(planar(ellipsoid('ear%d' % sx, 'skin', (sx * 0.083, -0.006, -0.008), (0.009, 0.032, 0.020), nu=n(10, 6), nv=n(8, 4)),
                            (0, 0), 0.2, 0.2, R_('skin')))
        if D.level < 2:
          P.append(pl(ellipsoid('nose', 'face', (0, -0.010, 0.088), (0.011 * V['nose'], 0.030, 0.022 * V['nose']), nu=n(12, 6), nv=n(8, 4))))
          P.append(pl(ellipsoid('nosetip', 'face', (0, -0.030, 0.100), (0.013, 0.011, 0.013), nu=n(10, 6), nv=n(6, 4))))
          P.append(pl(ellipsoid('lip', 'face', (0, -0.055, 0.080), (0.026, 0.009, 0.014), nu=n(12, 6), nv=n(6, 4))))
    # neck is outside (world)
    # --- kabuto
    lac = 'lacquer'
    # bowl: ribbed hemisphere
    nr = n(36, 12)
    ys = [0.040, 0.060, 0.085, 0.110, 0.130, 0.143, 0.1495]
    rx = [0.106, 0.104, 0.098, 0.086, 0.066, 0.040, 0.012]
    rings = []
    if D.level == 2:
        ys, rx = ys[::2], rx[::2]
    for y, r in zip(ys, rx):
        pts = ring_pts((0, y, -0.006), (1, 0, 0), (0, 0, 1), r, r * 1.08, nr)
        th = np.linspace(0, 2 * np.pi, nr, endpoint=False)
        bump = 1 + (0.018 * np.abs(np.cos(8 * th)) ** 0.5 if D.level < 2 else 0.0)
        pts[:, 0] = pts[:, 0] * bump
        pts[:, 2] = (pts[:, 2] + 0.006) * bump - 0.006
        rings.append(pts)
    P.append(loft('bowl', lac, np.array(rings), True, True, R_(lac)))
    if D.level < 2:
      P.append(ellipsoid('tehen', 'brass', (0, 0.148, -0.006), (0.020, 0.012, 0.020), nu=n(14, 6), nv=n(8, 4), uv_rect=R_('brass')))
    # rim band (kabuto-bachi lower edge), thicker
    rim_on = D.level < 2
    rr0 = np.array([ring_pts((0, 0.030, -0.006), (1, 0, 0), (0, 0, 1), 0.112, 0.120, nr),
                    ring_pts((0, 0.046, -0.006), (1, 0, 0), (0, 0, 1), 0.108, 0.116, nr)])
    rr1 = rr0 * 1.0
    rin = np.array([ring_pts((0, 0.030, -0.006), (1, 0, 0), (0, 0, 1), 0.098, 0.104, nr),
                    ring_pts((0, 0.046, -0.006), (1, 0, 0), (0, 0, 1), 0.098, 0.104, nr)])
    if rim_on:
      P.append(tube_solid('rim', 'metal', rr0, rin, R_('metal')))
    # mabizashi visor (front)
    G = arc_grid((0, 0.040, -0.006), (1, 0, 0), (0, 0, 1), (0, 1, 0), lambda s: (0.112 + 0.045 * s, 0.121 + 0.050 * s),
                 55, 125, n(12, 5), 0.0, 0.020, n(4, 2))
    # arc angle from +x toward +z: 55..125 spans the front
    P.append(patch_solid('visor', lac, G, 0.008, R_(lac), normal_hint=(0, 1, 0.3)))
    # shikoro: rear flaring lames
    nl = 5 if D.level == 0 else (4 if D.level == 1 else 2)
    for k in range(nl):
        y1 = 0.030 - k * (0.040 if D.level == 0 else 0.052)
        h = 0.044 if D.level == 0 else 0.056
        fl = 0.009 * k + 0.010
        G = arc_grid((0, y1, -0.006), (1, 0, 0), (0, 0, 1), (0, 1, 0),
                     lambda s, k=k, fl=fl: (0.104 + fl + 0.010 * (1 - s), 0.112 + fl + 0.010 * (1 - s)),
                     -140, 320, n(26, 9), -h, 0.0, n(3, 2))
        # arc: angle from +x : -140..320 would wrap; use rear coverage 20 .. 340 measured to leave front open
        G = arc_grid((0, y1, -0.006), (1, 0, 0), (0, 0, 1), (0, 1, 0),
                     lambda s, k=k, fl=fl: (0.104 + fl + 0.010 * (1 - s), 0.112 + fl + 0.010 * (1 - s)),
                     150, 390, n(26, 9), -h, 0.0, n(3, 2))
        P.append(patch_solid('shikoro%d' % k, 'lame', G, 0.007, R_('lame'), normal_hint=(0, 0, -1)))
    # fukigaeshi: turned-back wings
    for sx in ((-1, 1) if D.level < 2 else ()):
        R = rot('y', sx * 55) @ rot('z', sx * 8)
        P.append(rbox('fukigaeshi%d' % sx, lac, (sx * 0.112, 0.032, 0.058), (0.070, 0.078, 0.009), R, 0.004, R_(lac)))
    # chin cord
    if D.level < 2:
        for sx in (-1, 1):
            cp = np.array([[sx * 0.092, 0.028, 0.040], [sx * 0.098, -0.020, 0.040], [sx * 0.074, -0.080, 0.058], [sx * 0.040, -0.116, 0.078], [0, -0.123, 0.082]])
            P.append(limb('chincord%d' % sx, 'cord', cp, [0.0036] * 5, n=n(6, 5), uv_rect=R_('cord'), cap_rings=1))
    # crest
    cr = V['crest']
    if cr == 'horns':
        for sx in (-1, 1):
            hp = np.array([[sx * 0.012, 0.100, 0.100], [sx * 0.040, 0.128, 0.118], [sx * 0.100, 0.186, 0.126], [sx * 0.150, 0.262, 0.112], [sx * 0.168, 0.300, 0.100]])
            P.append(limb('horn%d' % sx, 'brass', hp, [(0.0075, 0.0030), (0.0072, 0.0028), (0.0060, 0.0025), (0.0042, 0.0020), (0.0015, 0.0012)], n=n(8, 5), hint=(0, 0, 1), uv_rect=R_('brass'), cap_rings=1))
        if D.level < 2:
          P.append(ellipsoid('maedate_plate', 'brass', (0, 0.092, 0.112), (0.024, 0.030, 0.008), nu=n(14, 6), nv=n(8, 4), uv_rect=R_('brass')))
    elif cr == 'crescent':
        c = np.array([0.0, 0.150, 0.114])
        a = np.radians(np.linspace(205, 335, n(14, 8)))
        pts = np.stack([c[0] + 0.115 * np.cos(a), c[1] + 0.115 * np.sin(a), np.full(len(a), c[2])], 1)
        w = np.sin(np.linspace(0, np.pi, len(a))) ** 0.6 * 0.018 + 0.003
        P.append(limb('crescent', 'brass', pts, np.stack([w, np.full(len(a), 0.0050)], 1), n=n(8, 6), hint=(0, 0, 1), uv_rect=R_('brass'), cap_rings=1))
        P.append(ellipsoid('maedate_base', 'brass', (0, 0.088, 0.110), (0.020, 0.020, 0.010), nu=n(12, 6), nv=n(8, 4), uv_rect=R_('brass')))
    else:
        pts = np.array([[0, 0.100, 0.108], [0, 0.160, 0.112], [0, 0.240, 0.108], [0, 0.300, 0.100]])
        P.append(limb('blade_crest', 'brass', pts, [(0.0045, 0.020), (0.0045, 0.034), (0.0040, 0.020), (0.0015, 0.004)], n=n(10, 6), hint=(1, 0, 0), uv_rect=R_('brass'), cap_rings=1))
    # menpo mask
    if V['mask']:
        P.append(planar(ellipsoid('menpo', lac, (0, -0.079, 0.050), (0.071, 0.050, 0.060), nu=n(28, 8), nv=n(14, 5)),
                        (0, 0), 0.2, 0.2, R_(lac)))
        for sx in (-1, 1):
            P.append(limb('mustache%d' % sx, 'hair', np.array([[sx * 0.010, -0.052, 0.108], [sx * 0.035, -0.058, 0.104], [sx * 0.060, -0.045, 0.082]]),
                          [(0.011, 0.005), (0.009, 0.004), (0.003, 0.002)], n=n(6, 4), hint=(0, 0, 1), uv_rect=R_('hair'), cap_rings=1))
    return P


# ----------------------------------------------------------------------------- full build
def build(vid, pose_name, lod, tune=None):
    V = VARIANTS[vid]
    D = LOD(lod)
    n = D.n
    PS = POSES[pose_name]
    M = Model()
    px, py, pz = PS['pelvis']
    pelvis = np.array([px, py, pz])
    Rp = rot('y', PS['pyaw'])
    Rt = Rp @ rot('y', PS['twist']) @ rot('x', -PS['lean'])
    S0 = pelvis + np.array([0, 0.06, 0])
    T = lambda v: S0 + Rt @ np.asarray(v)
    # ---- feet / legs
    joints = {}
    leg_info = {}
    for side, sx in (('L', 1), ('R', -1)):
        bx, bz, yaw, lift = PS['feet'][side]
        l0 = rot('y', yaw) @ np.array([1.0, 0, 0])
        f0 = rot('y', yaw) @ np.array([0, 0, 1.0])
        u0 = np.array([0, 1.0, 0])
        th = np.radians(lift)
        f = np.cos(th) * f0 - np.sin(th) * u0
        u = np.cos(th) * u0 + np.sin(th) * f0
        B = np.array([bx, 0.020, bz]) + np.array([0, 0.0, 0])
        # ball is pivot: keep ball height 0.02
        A = B - f * 0.125 + u * 0.072
        H = pelvis + Rp @ np.array([sx * 0.092, 0.0, 0])
        K, A2 = two_bone(H, A, 0.425, 0.425, np.array([sx * 0.12, 0.0, 1.0]))
        leg_info[side] = dict(H=H, K=K, A=A2, B=B, f=f, u=u, l=l0)
    # ---- torso joints
    Sh = {'L': T((0.185, 0.47, 0.0)), 'R': T((-0.185, 0.47, 0.0))}
    neck_base = T((0, 0.49, 0.0))
    head_pit, head_yaw = PS['head'][1], PS['head'][0]
    Hc = T((0, 0.665, 0.012))
    Rh = Rt @ rot('y', head_yaw) @ rot('x', -head_pit)
    # ---- sword
    pose_sword = PS['sword']
    if pose_sword == 'sheath':
        O = pelvis + Rp @ np.array([0.205, 0.215, 0.215])
        s = nz(Rp @ np.array([0.16, -0.26, -0.95]))
        # edge up
        e = nz(UPV - s * np.dot(UPV, s))
    else:  # guard
        O = pelvis + Rp @ np.array([0.0, 0.215, 0.215]) + np.array([0, 0, 0.06])
        O = T((0.0, 0.17, 0.22)) + np.array([0, 0.0, 0.0])
        s = nz(np.array([0.0, 0.20, 1.0]))
        e = nz(-UPV - s * np.dot(-UPV, s))
    ex = np.cross(e, s)
    SR = np.stack([ex, e, s], 1)  # sword space -> world
    # place sword parts
    withblade = pose_sword == 'guard'
    for p in sword_parts(D, withblade, True):
        M.add(p.transformed(SR, O))
    # guard pose: saya sits empty at the hip (separate transform)
    if pose_sword == 'guard':
        Os = pelvis + Rp @ np.array([0.205, 0.215, 0.215])
        ss = nz(Rp @ np.array([0.16, -0.26, -0.95]))
        es = nz(UPV - ss * np.dot(UPV, ss))
        SRs = np.stack([np.cross(es, ss), es, ss], 1)
        # the saya built above in guard pose is at the hands: remove it and re-add at hip
        M.parts = [p for p in M.parts if p.name not in ('saya', 'koiguchi', 'kurigata', 'sageo')]
        for p in saya(D):
            M.add(p.transformed(SRs, Os))
    # ---- hands & arms
    hand_specs = {}
    for side, sx in (('L', 1), ('R', -1)):
        mode = PS['left'] if side == 'L' else PS['right']
        sign = -1 if side == 'L' else 1
        sh = Sh[side]
        if isinstance(mode, tuple):
            _, fwd, down = mode
            W = sh + Rt @ np.array([sx * 0.045, -down, fwd])
            E, W = two_bone(sh, W, 0.30, 0.27, Rt @ np.array([sx * 0.6, -0.3, -0.7]))
            t = nz(W - E)
            n_ = nz(Rt @ np.array([sx, 0, 0]) - t * np.dot(Rt @ np.array([sx, 0, 0]), t))
            r = 0.0125
            g = nz(sign * np.cross(n_, t) * (1 if sign == 1 else 1))
            # t = sign * (g x n) -> g = sign * (n x t)
            g = nz(sign * np.cross(n_, t))
            rr = r + 0.0065
            C = W - rr * (np.cos(PALM_A0) * n_ + np.sin(PALM_A0) * t)
        else:
            if mode == 'saya':
                cz, r = 0.43, 0.0215
                nvec = nz(Rt @ np.array([0.2, 0.4, 0.5]))
            elif mode == 'tsuka':
                cz, r = 0.205, 0.0158
                nvec = nz(Rt @ np.array([-0.2, 0.5, 0.4]))
            elif mode == 'tsuka_low':
                cz, r = 0.060, 0.0158
                nvec = nz(Rt @ np.array([0.6, -0.5, 0.0]))
            else:
                cz, r = 0.205, 0.0158
                nvec = nz(Rt @ np.array([-0.6, -0.5, 0.0]))
            if mode == 'saya':
                Cs = O + s * cz
                # saya hand: axis along sword
            C = O + s * cz
            g = s.copy()
            n_ = nz(nvec - g * np.dot(nvec, g))
            W = hand_start(C, g, n_, sign, r)
            E, _ = two_bone(sh, W, 0.30, 0.27, Rt @ np.array([sx * 0.6, -0.4, -0.5]))
        hand_specs[side] = (C, g, n_, sign, r, W, E)
    # ---- build body parts
    bodyL = []
    skin, kim, hak = 'skin', 'kimono', 'hakama'
    # torso kimono
    hs = [-0.10, 0.02, 0.14, 0.26, 0.37, 0.44, 0.48, 0.505]
    rxs = [0.165, 0.150, 0.150, 0.172, 0.190, 0.178, 0.120, 0.060]
    rzs = [0.108, 0.098, 0.096, 0.110, 0.120, 0.108, 0.088, 0.060]
    rings = [ring_pts(T((0, h, 0.0)), Rt @ LAT, Rt @ FWD, rx, rz, n(28, 10)) for h, rx, rz in zip(hs, rxs, rzs)]
    M.add(loft('torso', kim, np.array(rings), True, True, R_(kim)))
    # collar (kimono V) ring
    if D.level < 2:
        M.add(limb('collar', 'kimono', np.array([T((-0.045, 0.495, 0.075)), T((0, 0.47, 0.090)), T((0.045, 0.495, 0.075))]),
                   [(0.018, 0.012)] * 3, n=n(8, 5), uv_rect=R_(kim)))
    # neck
    nk = np.array([neck_base - Rt @ np.array([0, 0.02, 0]), Hc + Rh @ np.array([0, -0.085, -0.005])])
    M.add(limb('neck', skin, nk, [0.050, 0.047], n=n(14, 6), hint=FWD, uv_rect=R_(skin)))
    # obi (belt)
    obi = [ring_pts(T((0, h, 0)), Rt @ LAT, Rt @ FWD, rx, rz, n(28, 10), 2.4) for h, rx, rz in ((0.01, 0.158, 0.108), (0.09, 0.158, 0.108))]
    # cuirass lames
    nlame = 6 if D.level < 2 else 3
    h0, h1 = 0.02, 0.44
    step = (h1 - h0) / nlame
    for k in range(nlame):
        a = h0 + step * k
        b = a + step * 1.12
        def rad(h):
            hh = np.interp(h, hs, rxs), np.interp(h, hs, rzs)
            return hh
        ra, rb = rad(a), rad(b)
        flare = 0.020
        o0 = ring_pts(T((0, a, 0)), Rt @ LAT, Rt @ FWD, ra[0] + flare + 0.012 * (1 - k / nlame), ra[1] + flare, n(32, 12), 2.5)
        o1 = ring_pts(T((0, b, 0)), Rt @ LAT, Rt @ FWD, rb[0] + flare - 0.004, rb[1] + flare - 0.004, n(32, 12), 2.5)
        i0 = ring_pts(T((0, a, 0)), Rt @ LAT, Rt @ FWD, ra[0] + flare - 0.012, ra[1] + flare - 0.012, n(32, 12), 2.5)
        i1 = ring_pts(T((0, b, 0)), Rt @ LAT, Rt @ FWD, rb[0] + flare - 0.016, rb[1] + flare - 0.016, n(32, 12), 2.5)
        M.add(tube_solid('do%d' % k, 'lame', np.array([o0, o1]), np.array([i0, i1]), R_('lame')))
    # chest plate (munaita) + straps
    M.add(rbox('munaita', 'lacquer', T((0, 0.375, 0.130)), (0.200, 0.115, 0.022), Rt, 0.008, R_('lacquer')) if D.level < 2 else box('munaita', 'lacquer', T((0, 0.375, 0.130)), (0.200, 0.115, 0.022), Rt, R_('lacquer')))
    if D.level < 2:
        M.add(rbox('munaita_rim', 'brass', T((0, 0.435, 0.134)), (0.205, 0.016, 0.024), Rt, 0.006, R_('brass')))
    for sx in ((-1, 1) if D.level < 2 else ()):
        sp = np.array([T((sx * 0.075, 0.43, 0.125)), T((sx * 0.100, 0.505, 0.075)), T((sx * 0.118, 0.525, 0.0)), T((sx * 0.110, 0.50, -0.075)), T((sx * 0.090, 0.43, -0.12))])
        M.add(limb('watagami%d' % sx, 'lacing', sp, [(0.020, 0.0075)] * 5, n=n(8, 5), hint=UPV, uv_rect=R_('lacing'), cap_rings=1))
    # kusazuri skirt
    npan = 8 if D.level < 2 else 4
    for k in range(npan):
        ang = 360 * (k + 0.5) / npan
        cx, cz = np.sin(np.radians(ang)), np.cos(np.radians(ang))
        for j in range(3 if D.level < 2 else 1):
            top = 0.020 - j * 0.105
            h = 0.118
            fl = 0.012 + j * 0.020
            G = arc_grid(T((0, top, 0)), Rt @ LAT, Rt @ FWD, -UPV * 1.0,
                         lambda s, fl=fl: (0.182 + fl + 0.010 * s, 0.138 + fl + 0.010 * s),
                         90 - ang - 360 / npan * 0.46, 90 - ang + 360 / npan * 0.46, n(5, 3), 0.0, h, n(3, 2))
            M.add(patch_solid('kusazuri%d_%d' % (k, j), 'lame', G, 0.008, R_('lame'), normal_hint=np.array([cx, 0, cz]) * 1.0))
    # sode (shoulder guards)
    ns = V['sode'] if D.level < 2 else 2
    for side, sx in (('L', 1), ('R', -1)):
        sh = Sh[side]
        for k in range(ns):
            top = 0.075 - k * 0.066
            w = 0.175 + 0.014 * k
            base = sh + Rt @ np.array([sx * 0.070, 0.010, 0])
            flare = 0.010 * k
            nz_ = n(9, 4)
            nzv = n(3, 2)
            G = np.zeros((nz_, nzv, 3))
            for i in range(nz_):
                z = (i / (nz_ - 1) - 0.5) * w
                bulge = 0.050 * (1 - (2 * z / w) ** 2)
                for j in range(nzv):
                    y = top - 0.072 * j / (nzv - 1)
                    loc = np.array([sx * (0.004 + flare + bulge * 0.5), y, z])
                    G[i, j] = base + Rt @ (rot('y', -sx * 28) @ loc)
            M.add(patch_solid('sode%s%d' % (side, k), 'lame', G, 0.009, R_('lame'), normal_hint=Rt @ rot('y', -sx * 28) @ np.array([sx, 0, 0])))
        # shoulder top plate
        if D.level < 2:
          M.add(rbox('sodetop' + side, 'lacquer', sh + Rt @ np.array([sx * 0.085, 0.085, 0]), (0.105, 0.012, 0.150), Rt @ rot('z', -sx * 14), 0.005, R_('lacquer')))
    # arms
    for side, sx in (('L', 1), ('R', -1)):
        C, g, n_, sign, r, W, E = hand_specs[side]
        sh = Sh[side]
        up = np.array([sh, (sh + E) / 2 + Rt @ np.array([0, 0, 0]), E])
        M.add(limb('uarm' + side, kim, np.array([sh, (sh + E) * 0.5, E]), [0.066, 0.060, 0.052], n=n(14, 6), hint=FWD, uv_rect=R_(kim)))
        M.add(limb('farm' + side, kim, np.array([E, (E + W) * 0.5, W - nz(W - E) * 0.015]), [0.050, 0.047, 0.040], n=n(14, 6), hint=FWD, uv_rect=R_(kim)))
        # kote forearm plates
        d = nz(W - E)
        side_v = nz(np.cross(d, nz(Rt @ FWD)))
        for pk in range(3 if D.level < 2 else 0):
            ang = np.radians(-50 + 50 * pk)
            f_ = nz(Rt @ FWD)
            ex_ = nz(f_ - d * np.dot(f_, d))
            ey_ = np.cross(d, ex_)
            dirv = np.cos(ang) * ex_ + np.sin(ang) * ey_
            a_ = E + d * 0.045 + dirv * 0.050
            b_ = E + d * 0.200 + dirv * 0.044
            Gpl = np.zeros((3, 5, 3))
            for i in range(3):
                for j in range(5):
                    s_ = j / 4
                    ang2 = ang + (i - 1) * 0.28
                    dv = np.cos(ang2) * ex_ + np.sin(ang2) * ey_
                    Gpl[i, j] = E + d * (0.045 + 0.155 * s_) + dv * (0.051 - 0.008 * s_)
            M.add(patch_solid('kote%s%d' % (side, pk), 'lacquer', Gpl, 0.005, R_('lacquer'), normal_hint=dirv))
        if D.level < 2:
          M.add(limb('cuff' + side, 'lacing', np.array([W - d * 0.065, W - d * 0.020]), [0.0430, 0.0405], n=n(14, 6), hint=FWD, uv_rect=R_('lacing'), cap_rings=1))
        if D.level < 2:
            M.add(ellipsoid('elbow' + side, 'lacquer', E, (0.036, 0.036, 0.036), nu=n(12, 6), nv=n(8, 4), uv_rect=R_('lacquer')))
        for p in build_hand(D, 'hand' + side, C, g, n_, sign, r):
            M.add(p)
    # ---- legs
    for side, sx in (('L', 1), ('R', -1)):
        li = leg_info[side]
        H, K, A = li['H'], li['K'], li['A']
        # thigh: baggy hakama
        mid = (H + K) * 0.5
        M.add(limb('thigh' + side, hak, np.array([H + (K - H) * 0.0, mid, K]), [(0.112, 0.115), (0.114, 0.116), (0.092, 0.095)], n=n(18, 7), hint=FWD, uv_rect=R_(hak)))
        if D.level < 2:
          M.add(ellipsoid('knee' + side, hak, K, (0.075, 0.078, 0.080), nu=n(14, 6), nv=n(8, 4), uv_rect=R_(hak)))
        # shin: wrapped leggings
        M.add(limb('shin' + side, 'tabi', np.array([K, (K + A) * 0.5, A]), [0.062, 0.054, 0.043], n=n(14, 6), hint=FWD, uv_rect=R_('tabi')))
        # shin guard plate
        d = nz(A - K)
        f_ = nz(FWD - d * np.dot(FWD, d))
        l_ = np.cross(d, f_)
        ng = 5 if D.level < 2 else 3
        Gs = np.zeros((ng, ng, 3))
        for i in range(ng):
            for j in range(ng):
                s_ = j / (ng - 1)
                a_ = (i / (ng - 1) - 0.5) * 1.5
                c_ = K + d * (0.06 + 0.29 * s_)
                rr_ = 0.062 - 0.016 * s_ + 0.006
                Gs[i, j] = c_ + (np.cos(a_) * f_ + np.sin(a_) * l_) * rr_
        M.add(patch_solid('suneate' + side, 'lacquer', Gs, 0.006, R_('lacquer'), normal_hint=f_))
        # kyahan cord ties
        if D.level < 2:
            for z in (0.08, 0.19, 0.30):
                M.add(limb('tie%s%.2f' % (side, z), 'cord', np.array([K + d * z, K + d * (z + 0.012)]), [0.0575 - 0.0 * z] * 2, n=n(12, 6), hint=FWD, uv_rect=R_('cord'), cap_rings=1))
        # foot
        B, f, u, lat = li['B'], li['f'], li['u'], li['l']
        pts = np.array([B - f * 0.17 + u * 0.040, B - f * 0.10 + u * 0.040, B - f * 0.03 + u * 0.032, B + f * 0.040 + u * 0.024, B + f * 0.085 + u * 0.017])
        M.add(limb('foot' + side, 'tabi', pts, [(0.034, 0.036), (0.038, 0.040), (0.046, 0.030), (0.044, 0.025), (0.030, 0.018)], n=n(14, 6), hint=u, uv_rect=R_('tabi')))
        Rf = np.stack([lat, u, f], 1)
        M.add(rbox('waraji' + side, 'straw', B - f * 0.045 - u * 0.0 + u * 0.004, (0.098, 0.016, 0.275), Rf, 0.012, R_('straw')) if D.level < 2 else box('waraji' + side, 'straw', B - f * 0.045 + u * 0.004, (0.098, 0.016, 0.275), Rf, R_('straw')))
        if D.level < 2:
            M.add(limb('thong' + side, 'cord', np.array([B + f * 0.07 + u * 0.016, B + f * 0.015 + u * 0.056, A + f * 0.01 + u * 0.002]), [0.0045] * 3, n=n(6, 5), uv_rect=R_('cord'), cap_rings=1))
    # ---- head
    for p in head_parts(D, V):
        M.add(p.transformed(Rh, Hc))
    return M


# ----------------------------------------------------------------------------- jingasa, hair, chin cord (head-local space: origin eye level, +Y up, +Z forward)
def hat_parts(D, V):
    n = D.n
    P = []
    nr = n(40, 10)
    R = V.get('hatR', 0.235); H = V.get('hatH', 0.112); y0 = 0.062
    rs = np.concatenate([[0.004], np.linspace(0.02, R, n(12, 3))])
    outer, inner = [], []
    for r in rs:
        y = y0 + H * (1 - r / R) ** 1.12 + (0.004 if r > R * 0.97 else 0.0)
        wob = 1 + 0.012 * np.cos(np.linspace(0, 2 * np.pi, nr, endpoint=False) * 5) * (r / R)
        o = ring_pts((0, y, -0.004), (1, 0, 0), (0, 0, 1), r, r * 1.03, nr)
        o[:, [0, 2]] = (o[:, [0, 2]] - np.array([0, -0.004])) * wob[:, None] + np.array([0, -0.004])
        outer.append(o)
        i_ = o.copy(); i_[:, 1] -= 0.0065
        inner.append(i_)
    P.append(tube_solid('jingasa', 'lacquer', np.array(outer), np.array(inner), R_('lacquer')))
    # hair: pulled back over the skull, shell over the upper/back skull
    nh = n(14, 3)
    hair_o, hair_i = [], []
    ctr = np.array([0, 0.0, 0.0]); rad = np.array([0.088, 0.112, 0.113])
    ang = np.linspace(0, 2 * np.pi, nr, endpoint=False)
    for k in range(nh):
        t = (k + 0.3) / (nh - 0.7)
        phi = np.radians(90 - 30 * np.cos(ang) * 0 + 0) * 0  # placeholder
        phim = np.radians(90 - 32 * np.cos(ang))      # hairline: 58deg at the front, 122deg at the back
        ph = 0.05 + (phim - 0.05) * t
        for scale, lst in ((1.07, hair_o), (0.965, hair_i)):
            pts = np.stack([ctr[0] + rad[0] * scale * np.sin(ph) * np.sin(ang), ctr[1] + rad[1] * scale * np.cos(ph) + 0.002,
                            ctr[2] + rad[2] * scale * np.sin(ph) * np.cos(ang)], 1)
            lst.append(pts)
    P.append(tube_solid('hair', 'hair', np.array(hair_o), np.array(hair_i), R_('hair')))
    # tied hair: knot at the back of the head and a short tail
    kp = np.array([[0, 0.010, -0.108], [0, 0.035, -0.140], [0, 0.060, -0.136]])
    P.append(limb('knot', 'hair', kp, [0.020, 0.024, 0.016], n=n(10, 6), hint=(1, 0, 0), uv_rect=R_('hair'), cap_rings=2))
    tp = np.array([[0, 0.020, -0.112], [0, -0.020, -0.146], [0, -0.080, -0.144], [0, -0.130, -0.132]])
    P.append(limb('tail', 'hair', tp, [0.012, 0.012, 0.010, 0.005], n=n(8, 5), hint=(1, 0, 0), uv_rect=R_('hair'), cap_rings=1))
    # headband
    if D.level < 2:
        bp = [ring_pts((0, y, -0.004), (1, 0, 0), (0, 0, 1), 0.094 + d, 0.119 + d, nr) for y, d in ((0.052, 0.0), (0.040, 0.0))]
        bi = [ring_pts((0, y, -0.004), (1, 0, 0), (0, 0, 1), 0.094 + d - 0.008, 0.119 + d - 0.008, nr) for y, d in ((0.052, 0.0), (0.040, 0.0))]
        P.append(tube_solid('headband', 'kimono', np.array(bp), np.array(bi), R_('kimono')))
    # chin cord from the hat rim down under the jaw
    if D.level < 2:
        for sx in (-1, 1):
            cp = np.array([[sx * 0.108, 0.074, 0.030], [sx * 0.098, 0.020, 0.036], [sx * 0.076, -0.074, 0.056], [sx * 0.040, -0.116, 0.080], [0, -0.123, 0.084]])
            P.append(limb('chincord%d' % sx, 'cord', cp, [0.0036] * 5, n=n(6, 5), uv_rect=R_('cord'), cap_rings=1))
    return P
