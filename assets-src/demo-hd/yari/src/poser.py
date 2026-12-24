"""Pose the MakeHuman body: pelvis/spine/neck FK, analytic 2-bone IK for legs and arms, closed-fist hands on the shaft."""
import numpy as np
from hdlib import unit, rot_axis, rot_x, rot_y, rot_z
from body import rot_between
from yari import ik2

def lr(s): return '.L' if s > 0 else '.R'

class Posed:  pass

def hand_frame0(rig, s):
    sd = lr(s); W0 = rig.head('wrist' + sd)
    idx = rig.head('finger2-1' + sd); pk = rig.head('finger5-1' + sd); mid = rig.head('finger3-1' + sd)
    across = unit(idx - pk); df = unit(mid - W0); df = unit(df - np.dot(df, across) * across)
    return W0, across, df

def solve(rig, P, spear):
    """P: pose dict. spear: dict(O, d, grips={side:s}). Returns Posed."""
    spec = {}
    pr = P['pelvis_rot']
    Rroot = rot_y(pr[0]) @ rot_x(pr[1]) @ rot_z(pr[2])
    spec['root'] = ('T', np.array(P['pelvis_T'], float), Rroot)
    sp = P['spine']; n = 5
    Lsp = rot_x(sp[0] / n) @ rot_y(sp[1] / n) @ rot_z(sp[2] / n)
    for b in ['spine05', 'spine04', 'spine03', 'spine02', 'spine01']: spec[b] = ('L', Lsp)
    nk = P['neck']; Ln = rot_x(nk[0] / 3) @ rot_y(nk[1] / 3)
    for b in ['neck01', 'neck02', 'neck03']: spec[b] = ('L', Ln)
    hd = P.get('head', (0, 0)); spec['head'] = ('L', rot_x(hd[0]) @ rot_y(hd[1]))
    R1, H1 = rig.pose(spec)
    # ---- legs
    legs = {}
    for s in (1, -1):
        sd = lr(s); f = P['feet'][s]
        hip = H1['upperleg01' + sd]; hip0 = rig.head('upperleg01' + sd); knee0 = rig.head('lowerleg01' + sd); ank0 = rig.head('foot' + sd)
        a, b = np.linalg.norm(knee0 - hip0), np.linalg.norm(ank0 - knee0)
        A = np.array(f['a'], float)
        pole = np.array(P.get('knee_pole', (0, 0, 1.0))) + np.array([s * .15, 0, 0])
        K, A2 = ik2(hip, A, a, b, pole)
        Rp = R1['pelvis' + sd]
        Ru = rot_between(Rp @ (knee0 - hip0), K - hip) @ Rp
        spec['upperleg01' + sd] = ('abs', Ru)
        # lowerleg: chain rotation relative; solve after thigh known
        legs[s] = dict(hip=hip, K=K, A=A2, yaw=f['yaw'], pitch=f.get('pitch', 0), toe=f.get('toe', 0))
    R2, H2 = rig.pose(spec)
    for s in (1, -1):
        sd = lr(s); L = legs[s]
        knee0 = rig.head('lowerleg01' + sd); ank0 = rig.head('foot' + sd)
        Rp = R2['upperleg02' + sd]
        spec['lowerleg01' + sd] = ('abs', rot_between(Rp @ (ank0 - knee0), L['A'] - L['K']) @ Rp)
        spec['foot' + sd] = ('abs', rot_y(L['yaw']) @ rot_x(L['pitch']))
        for tb in [b for b in rig.order if b.startswith('toe') and b.endswith(sd) and b.split('-')[1].split('.')[0] == '1']:
            spec[tb] = ('L', rot_x(L['toe']))
    R3, H3 = rig.pose(spec)
    # ---- arms
    arms = {}
    for s in (1, -1):
        sd = lr(s); a_ = P['arms'][s]
        sh = H3['upperarm01' + sd]; sh0 = rig.head('upperarm01' + sd); el0 = rig.head('lowerarm01' + sd); wr0 = rig.head('wrist' + sd)
        l1, l2 = np.linalg.norm(el0 - sh0), np.linalg.norm(wr0 - el0)
        pole = np.array(a_['pole'], float)
        if a_['mode'] == 'free':
            Wt = np.array(a_['wrist'], float); E, Wr = ik2(sh, Wt, l1, l2, pole)
            fd = unit(Wr - E)
            frame = None
        else:
            F = spear['O'] + spear['d'] * a_['s']; ax = spear['d']
            frame = grip_frame(rig, s, sh, F, ax, l1, l2, pole, a_)
            E, Wr = frame['E'], frame['W']
        Rp = R3['shoulder01' + sd] if 'shoulder01' + sd in R3 else np.eye(3)
        Ru = rot_between(Rp @ (el0 - sh0), E - sh) @ Rp
        spec['upperarm01' + sd] = ('abs', Ru)
        arms[s] = dict(sh=sh, E=E, W=Wr, frame=frame, a=a_)
    R4, H4 = rig.pose(spec)
    for s in (1, -1):
        sd = lr(s); A = arms[s]
        el0 = rig.head('lowerarm01' + sd); wr0 = rig.head('wrist' + sd)
        Rp = R4['upperarm02' + sd]
        spec['lowerarm01' + sd] = ('abs', rot_between(Rp @ (wr0 - el0), A['W'] - A['E']) @ Rp)
    R5, H5 = rig.pose(spec)
    for s in (1, -1):
        sd = lr(s); A = arms[s]
        W0, across0, df0 = hand_frame0(rig, s)
        n0 = HS[s] * unit(np.cross(across0, df0))
        M0 = np.stack([across0, n0, df0], 1)
        if A['frame'] is not None:
            fr = A['frame']; Mt = np.stack([fr['across'], fr['n'], fr['d']], 1)
            spec['wrist' + sd] = ('abs', Mt @ M0.T)
            curl = a_c = 1.0
        else:
            # relaxed hand: follow the forearm, palm toward the thigh, fingers half curled
            fd = unit(A['W'] - A['E']); sidev = np.array([s, 0, 0.0])
            t_n = unit(-sidev + 0.0 * fd); t_n = unit(t_n - np.dot(t_n, fd) * fd)
            t_a = HS[s] * unit(np.cross(fd, t_n))
            Mt = np.stack([t_a, t_n, fd], 1)
            spec['wrist' + sd] = ('abs', Mt @ M0.T)
            curl = .55
        # finger curls about the rest 'across' axis toward the palm
        ang = np.radians(np.array(P.get('curl', (80, 105, 65)))) * curl
        for k in (2, 3, 4, 5):
            for j in (1, 2, 3):
                spec[f'finger{k}-{j}{sd}'] = ('L', rot_axis(across0, FLEX[s] * ang[j - 1]))
        # thumb
        tb = [f'finger1-{j}{sd}' for j in (1, 2, 3)]
        for j, b in enumerate(tb):
            ax = unit(np.cross(rig.dir0(b), n0)) if True else across0
            spec[b] = ('L', rot_axis(ax, THUMB[s] * np.radians(THUMB_ANG[j]) * curl))
    R6, H6 = rig.pose(spec)
    out = Posed(); out.R, out.H = R6, H6; out.V = rig.skin(R6, H6); out.legs = legs; out.arms = arms
    out.spec = spec
    return out

HS = {1: 1.0, -1: -1.0}      # palm-normal sign per side (tuned by render)
FLEX = {1: 1.0, -1: -1.0}
THUMB = {1: 1.0, -1: -1.0}
THUMB_ANG = [20, 40, 30]

def grip_frame(rig, s, sh, F, ax, l1, l2, pole, a_):
    """Hand frame for a closed fist round the shaft at F with axis ax."""
    W0, across0, df0 = hand_frame0(rig, s)
    n0 = HS[s] * unit(np.cross(across0, df0)); hand0 = np.linalg.det(np.stack([across0, n0, df0], 1))
    rs = .0155; dpm, npm = a_.get('dpm', .055), a_.get('npm', .035)
    best = None
    for sigma in (1, -1):
        Wr = F - (unit(F - sh)) * .09
        for _ in range(6):
            E, Wr2 = ik2(sh, Wr, l1, l2, pole)
            e = unit(Wr2 - E)
            d_t = unit(e - np.dot(e, ax) * ax); at = sigma * ax
            n_t = HS[s] * unit(np.cross(at, d_t))
            Wr = F - d_t * dpm - n_t * npm
        E, Wr2 = ik2(sh, Wr, l1, l2, pole)
        side_pref = np.dot(n_t, np.array([-s, 0, 0.0]))
        score = side_pref + (0.3 if sigma == a_.get('thumb', 1) else 0)
        if best is None or score > best[0]: best = (score, dict(E=E, W=Wr2, across=at, n=n_t, d=d_t, F=F))
    return best[1]
