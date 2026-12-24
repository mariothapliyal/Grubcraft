"""Extra film detail for the matched duel: red v2 cut and indigo v3 parry (lod0 only).
Flat lacing bands, forearm splints, helmet back ribs/rivets/rim, eyelids."""
import numpy as np
from geom import *
from atlas import uvrect
from samurai import R_


def splints(c, M, side, E, W, d, f_, l_, D):
    """kote: 7 narrow laced splints on the outer forearm over the mail, a cloth cuff at the wrist."""
    ang0 = np.radians(np.arange(-78, 79, 26))
    na, nj = 3, 7
    L0, L1 = 0.05, 0.215
    for pk, ang in enumerate(ang0):
        Gp = np.zeros((na, nj, 3))
        for i in range(na):
            for j in range(nj):
                s_ = j / (nj - 1)
                a2 = ang + (i - 1) * 0.185
                dv = np.cos(a2) * f_ + np.sin(a2) * l_
                Gp[i, j] = E + d * (L0 + (L1 - L0) * s_) + dv * (0.063 - 0.012 * s_ + 0.0035 * np.cos(ang))
        M.add(patch_solid('splint%s%d' % (side, pk), 'lame', Gp, 0.0032, R_('lame'), normal_hint=np.cos(ang) * f_ + np.sin(ang) * l_))
    for k, s_ in enumerate((0.20, 0.62, 0.95)):    # braided lacing across the splints
        pts = []
        for ang in np.linspace(-0.95, 0.95, 17):
            dv = np.cos(ang) * f_ + np.sin(ang) * l_
            pts.append(E + d * (L0 + (L1 - L0) * s_) + dv * (0.063 - 0.012 * s_ + 0.0035 * np.cos(ang) + 0.0044))
        M.add(limb('splace%s%d' % (side, k), 'lacing', np.array(pts), [(0.0011, 0.0032)] * len(pts), n=6, hint=tuple(f_), uv_rect=R_('lacing'), cap_rings=1))
    M.add(limb('cuff' + side, 'lacing', np.array([W - d * 0.085, W - d * 0.030]), [0.0480, 0.0450], n=18, hint=tuple(f_), uv_rect=R_('lacing'), cap_rings=1))


def helmet_back(c, M, D):
    """Ribs, rivets and a rolled rim for the kabuto bowl, in head space."""
    ys = np.array([0.034, 0.040, 0.060, 0.085, 0.110, 0.130, 0.143, 0.1495])
    rx = np.array([0.108, 0.106, 0.104, 0.098, 0.086, 0.066, 0.040, 0.012])
    P = []

    def bowl(y, a, off):
        r = np.interp(y, ys, rx)
        return np.array([(r + off) * np.cos(a), y, -0.006 + 1.08 * (r + off) * np.sin(a)])
    A = np.radians(np.arange(0, 360, 15))
    for a in A:
        if abs(((np.degrees(a) - 90 + 180) % 360) - 180) < 38:
            continue
        yy = np.linspace(0.146, 0.040, 16)
        pts = np.array([bowl(y, a, 0.0042) for y in yy])
        nm = pts[8] - np.array([0, pts[8][1], -0.006]); nm = nm / np.linalg.norm(nm)
        P.append(limb('rib%d' % int(np.degrees(a)), 'metal', pts, [(0.0018, 0.0050 * min(1, 0.35 + (1.0 - (yy[i] - 0.04) / 0.11) * 0.3 + 0.55))for i in range(len(yy))], n=6, hint=tuple(nm), uv_rect=R_('metal'), cap_rings=1))
        for y in (0.052, 0.078, 0.104):
            p = bowl(y, a, 0.0062)
            P.append(ellipsoid('rv%d_%d' % (int(np.degrees(a)), int(y * 1000)), 'brass', tuple(p), (0.0034, 0.0034, 0.0034), nu=8, nv=5, uv_rect=R_('brass')))
    # rolled rim bead and rivet row round the bottom edge, open over the visor
    a_ = np.radians(np.linspace(140, 400, 70))
    pts = np.array([[(0.1155) * np.cos(a), 0.031, -0.006 + 1.08 * 0.1155 * np.sin(a)] for a in a_])
    P.append(limb('rimbead', 'metal', pts, [(0.0050, 0.0050)] * len(pts), n=8, hint=(0, 1, 0), uv_rect=R_('metal'), cap_rings=1))
    for a in np.radians(np.arange(140, 401, 9)):
        p = np.array([0.1105 * np.cos(a), 0.046, -0.006 + 1.08 * 0.1105 * np.sin(a)])
        P.append(ellipsoid('rr%d' % int(np.degrees(a)), 'brass', tuple(p), (0.0030, 0.0030, 0.0030), nu=8, nv=5, uv_rect=R_('brass')))
    for p in P:
        M.add(p.transformed(c.Rh, c.Oh))


def shikoro_lace(c, M, D, nl=7):
    """Flat braided lacing joining the neck-guard rows (head space)."""
    P = []
    for a_ in np.linspace(165, 375, 22):
        ar = np.radians(a_)
        pts = []
        for k in range(nl):
            y1 = 0.030 - k * 0.034; fl = 0.014 * k + 0.010
            rx_, ry_ = 0.104 + fl + 0.0125, 0.112 + fl + 0.0125
            pts += [[rx_ * np.cos(ar), y1 - 0.004, -0.006 + ry_ * np.sin(ar)], [rx_ * np.cos(ar), y1 - 0.030, -0.006 + ry_ * np.sin(ar)]]
        nm = np.array([np.cos(ar), 0, 1.08 * np.sin(ar)]); nm /= np.linalg.norm(nm)
        P.append(limb('shlace%d' % int(a_), 'lacing', np.array(pts), [(0.0011, 0.0030)] * len(pts), n=6, hint=tuple(nm), uv_rect=R_('lacing'), cap_rings=1))
    for p in P:
        M.add(p.transformed(c.Rh, c.Oh))


def lids(c, M, D, narrow=0.55):
    """Upper and lower lids over the eyeballs and a frowning brow: narrowed eyes."""
    for side, nm in (('L', 'eye.L'), ('R', 'eye.R')):
        ep = c.pose.pt(nm)
        pl = (ep - c.Oh) @ c.Rh
        sx = 1.0 if side == 'L' else -1.0
        P = []
        # upper lid: skin cap over the top part of the ball, tilted down towards the nose
        P.append(ellipsoid('lidU' + side, 'skin', (pl[0], pl[1] + 0.0100 - 0.006 * narrow, pl[2] + 0.0015), (0.0138, 0.0090, 0.0128), nu=16, nv=8, uv_rect=R_('skin')))
        P.append(ellipsoid('lidD' + side, 'skin', (pl[0], pl[1] - 0.0105 + 0.002 * narrow, pl[2] + 0.0010), (0.0132, 0.0058, 0.0124), nu=16, nv=8, uv_rect=R_('skin')))
        R_roll = rot('z', -sx * 16)
        P.append(ellipsoid('browF' + side, 'skin', (pl[0] - sx * 0.002, pl[1] + 0.0185, pl[2] + 0.0012), (0.0230, 0.0058, 0.0150), R_roll, nu=16, nv=8, uv_rect=R_('skin')))
        for p in P:
            M.add(p.transformed(c.Rh, c.Oh))


def crest_mount(c, M, V, D):
    """Seat the blade crest in a gilt mount on the brim: socket block rising from the visor, collar round its foot."""
    P = []
    P.append(limb('cmount', 'brass', np.array([[0, 0.044, 0.128], [0, 0.074, 0.118], [0, 0.098, 0.110]]), [(0.0130, 0.0100), (0.0120, 0.0090), (0.0100, 0.0090)], n=14, hint=(1, 0, 0), uv_rect=R_('brass'), cap_rings=1))
    P.append(ellipsoid('ccollar', 'brass', (0, 0.104, 0.108), (0.0135, 0.0120, 0.0100), nu=14, nv=8, uv_rect=R_('brass')))
    for sx in (-1, 1):
        P.append(ellipsoid('crivet%d' % sx, 'brass', (sx * 0.0128, 0.070, 0.118), (0.0035, 0.0035, 0.0035), nu=8, nv=5, uv_rect=R_('brass')))
    for p in P:
        M.add(p.transformed(c.Rh, c.Oh))


def add_detail(c, M, tor, V, D, vid, pose_name):
    if V['crest'] == 'blade':
        crest_mount(c, M, V, D)
    helmet_back(c, M, D)
    shikoro_lace(c, M, D, 7)
    lids(c, M, D)
