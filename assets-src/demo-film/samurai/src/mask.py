"""Menpo (full face mask with snarling mouth) and throat guard, in head space (head centre origin, +Z forward)."""
import numpy as np
from geom import *
from atlas import uvrect

YK = np.array([-0.125, -0.115, -0.100, -0.080, -0.066, -0.050, -0.030, -0.010, 0.002])
XK = np.array([0.030, 0.042, 0.056, 0.068, 0.071, 0.077, 0.083, 0.088, 0.090])    # half width
ZK = np.array([0.060, 0.074, 0.093, 0.101, 0.103, 0.101, 0.099, 0.096, 0.092])    # front depth


def _surf(phis, ys, margin=0.0, snarl=True):
    G = np.zeros((len(phis), len(ys), 3))
    for j, y in enumerate(ys):
        X = np.interp(y, YK, XK) + margin
        Z = np.interp(y, YK, ZK) + margin
        for i, ph in enumerate(phis):
            dz = 0.0
            if snarl:
                dz += 0.030 * np.exp(-(ph / 15.0) ** 2) * np.exp(-((y + 0.022) / 0.021) ** 2)      # nose
                dz += 0.010 * (np.exp(-((abs(ph) - 36) / 14.0) ** 2) * np.exp(-((y + 0.032) / 0.018) ** 2))  # cheek bone
                dz += 0.006 * np.exp(-(ph / 40.0) ** 2) * np.exp(-((y + 0.094) / 0.016) ** 2)       # chin
            a = np.radians(ph)
            G[i, j] = (X * np.sin(a), y, (Z + dz) * np.cos(a) - 0.004 * (1 - np.cos(a)))
    return G


def menpo_parts(D, V, R_):
    n = D.n
    P = []
    lac = 'lacquer'
    na = n(26, 9)
    lim = 80.0
    phis = np.linspace(-lim, lim, na)
    hint = (0, 0, 1)

    def patch(name, y0, y1, a0=-lim, a1=lim, mat=lac, margin=0.008, th=0.006, nv=None):
        ph = np.linspace(a0, a1, max(4, int(round(na * (a1 - a0) / (2 * lim)))))
        ys = np.linspace(y0, y1, nv or n(8, 3))
        return patch_solid(name, mat, _surf(ph, ys, margin), th, R_(mat), normal_hint=hint)
    P.append(patch('menpo_up', -0.050, -0.019, nv=n(14, 5)))
    P.append(patch('menpo_chin', -0.123, -0.073, nv=n(10, 4)))
    for sx in (-1, 1):
        a0, a1 = (46, lim) if sx > 0 else (-lim, -46)
        P.append(patch('menpo_side%d' % sx, -0.075, -0.049, a0, a1, nv=n(5, 3)))
    # dark mouth cavity
    P.append(patch('mouth_in', -0.074, -0.049, -47, 47, mat='hair', margin=0.0, th=0.004, nv=n(5, 3)))
    # teeth: two rows of small bared teeth
    if D.level < 2:
        nt = 9 if D.level in (0, 3) or getattr(D, 'hero', False) else 6
        for row, (yy, sgn) in enumerate(((-0.0545, -1), (-0.0705, 1))):
            for k in range(nt):
                if getattr(D, 'hero', False) and (row, k) in ((0, 3), (1, 6)):
                    continue   # knocked-out teeth
                ph = np.radians(-36 + 72 * k / (nt - 1))
                X = np.interp(yy, YK, XK) + 0.004; Z = np.interp(yy, YK, ZK) + 0.003
                c = np.array([X * np.sin(ph), yy + sgn * 0.0035, Z * np.cos(ph) - 0.001])
                Rt = rot('y', np.degrees(ph))
                P.append(box('tooth%d_%d' % (row, k), 'brass', c, (0.0075, 0.0105 if k % 4 else 0.0140, 0.0040), Rt, R_('brass')))
    hero = getattr(D, 'hero', False)
    # moustache over the upper lip
    if D.level < 2:
        for sx in (-1, 1):
            ps = []
            for ph in (3, 15, 27, 40):
                ys_ = -0.047 - 0.0003 * ph
                g = _surf(np.array([sx * ph]), np.array([ys_]), margin=0.017 if not hero else 0.019)[0, 0]
                ps.append(g)
            sc = 0.85 if hero else 1.0
            P.append(limb('mustache%d' % sx, 'hair', np.array(ps), [(0.010 * sc, 0.0050 * sc), (0.0115 * sc, 0.0058 * sc), (0.0095 * sc, 0.0048 * sc), (0.0035, 0.0022)], n=n(8, 5), hint=(0, 1, 0), uv_rect=R_('hair'), cap_rings=1))
    if hero:
        # wrinkles in the cheeks (nasolabial folds, cheek creases) and a rolled rim on the upper edge
        for sx in (-1, 1):
            for (p0, y0, p1, y1) in ((20, -0.026, 33, -0.048), (44, -0.026, 66, -0.030), (44, -0.038, 64, -0.046), (46, -0.028, 68, -0.026)):
                ps = [_surf(np.array([sx * (p0 + (p1 - p0) * t)]), np.array([y0 + (y1 - y0) * t]), margin=0.0105)[0, 0] for t in np.linspace(0, 1, 6)]
                P.append(limb('wrinkle%d_%d' % (sx, p0 + int(abs(y1) * 1000)), 'lacquer', np.array(ps), [0.0022] * 6, n=6, hint=(0, 1, 0), uv_rect=R_('lacquer'), cap_rings=1))
        ps = [_surf(np.array([ph]), np.array([-0.019]), margin=0.0105)[0, 0] for ph in np.linspace(-78, 78, 17)]
        P.append(limb('menpo_rim', 'lame', np.array(ps), [0.0048] * len(ps), n=8, hint=(0, 1, 0), uv_rect=R_('lame'), cap_rings=1))
    # nostril flare / brow ridge accents as small ellipsoids on the mask
    if D.level < 2:
        for sx in (-1, 1):
            P.append(ellipsoid('nostril%d' % sx, 'lacquer', (sx * 0.015, -0.040, 0.124), (0.009, 0.007, 0.007), nu=n(10, 6), nv=n(6, 4), uv_rect=R_('lacquer')))
    # throat guard: three hanging curved plates round the neck front
    nplate = 4 if getattr(D, 'hero', False) else (3 if D.level < 2 else 2)
    for k in range(nplate):
        y1 = (-0.104 - k * 0.028) if getattr(D, 'hero', False) else (-0.118 - k * 0.030)
        w = 0.058 + 0.007 * k
        G = arc_grid((0, y1, -0.012), (1, 0, 0), (0, 0, 1), (0, 1, 0),
                     lambda s, k=k, w=w: (w + 0.006 * (1 - s) + 0.003 * k, w + 0.014 + 0.006 * (1 - s) + 0.004 * k),
                     22, 158, n(14, 6), -0.036, 0.0, n(3, 2))
        P.append(patch_solid('nodowa%d' % k, 'lame', G, 0.006, R_('lame'), normal_hint=(0, 0, 1)))
    return P
