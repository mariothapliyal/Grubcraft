"""Pose the MakeHuman body for the samurai: spine lean/twist, leg and arm IK, closed hands on a grip."""
import numpy as np
from geom import nz, rot
from mhbody import Rest, Pose, rot_between, axis_angle
from samurai import two_bone, POSES

SIDES = (('L', 1), ('R', -1))


def lat_dirs(rest, side):
    """rest-pose hand frame: finger dir f0, thumb dir lt0 (orthogonal to f0), palm normal p0 (outward from palm)."""
    w = rest.J('wrist.' + side)
    f3 = rest.J('finger3-1.' + side)
    f1 = rest.J('finger1-1.' + side)
    f5 = rest.J('finger5-1.' + side)
    f0 = nz(f3 - w)
    lt = f1 - f3
    lt = nz(lt - f0 * np.dot(lt, f0))
    # lateral spread index->pinky gives a better thumb axis
    p0 = nz(np.cross(f0, lt))
    sx = 1 if side == 'L' else -1
    med = np.array([-sx, -1.0, 0]) / np.sqrt(2)   # palm faces the body/thigh at rest
    if np.dot(p0, med) < 0:
        p0 = -p0
    # re-orthogonalise thumb axis
    lt = nz(np.cross(p0, f0)) * (1 if np.dot(np.cross(p0, f0), lt) > 0 else -1)
    return f0, lt, p0


PK = {4: 1.10, 5: 1.35}
ADDUCT = [(sg, a, cs) for cs in (0.9, 1.0, 1.15) for (sg, a) in [(1, 0.0)] + [(sg, a) for a in (8.0, 16.0, 24.0) for sg in (1, -1)]]


def solve_pose(rest, pose_name, V, sword):
    """V: variant dict. sword: callable(poseinfo)->dict with O,s,e. Returns Pose + info dict."""
    PS = POSES[pose_name]
    px, py, pz = PS['pelvis']
    root0 = rest.J('root')
    root_pos = np.array([px, root0[1] + (py - 0.915), pz])
    Rp = rot('y', PS['pyaw']) @ rot('x', PS.get('pitch', 0.0)) @ rot('z', PS.get('rroll', 0.0))
    pose = Pose(rest, root_pos)
    pose.local['root'] = Rp
    for sd in ('L', 'R'):
        pose.aim['upperarm01.' + sd] = rest.J('lowerarm01.' + sd)
        pose.aim['lowerarm01.' + sd] = rest.J('wrist.' + sd)
        pose.aim['upperleg01.' + sd] = rest.J('lowerleg01.' + sd)
        pose.aim['lowerleg01.' + sd] = rest.J('foot.' + sd)
        pose.aim['foot.' + sd] = rest.J('toe3-1.' + sd)
    # spine: lean/twist distributed
    sp = ['spine05', 'spine04', 'spine03', 'spine02', 'spine01']
    for b in sp:
        pose.local[b] = rot('y', PS['twist'] / 5) @ rot('x', -PS['lean'] / 5) @ rot('z', PS.get('roll', 0.0) / 5)
    hy, hp = PS['head']
    for b in ('neck01', 'neck02', 'neck03'):
        pose.local[b] = rot('y', hy / 4) @ rot('x', -hp / 4) @ rot('z', PS.get('hroll', 0.0) / 4)
    pose.local['head'] = rot('y', hy / 4) @ rot('x', -hp / 4) @ rot('z', PS.get('hroll', 0.0) / 4)
    info = {}
    # ---- legs (IK)
    for side, sx in SIDES:
        hip = rest.J('upperleg01.' + side)
        knee_r = rest.J('lowerleg01.' + side)
        ank_r = rest.J('foot.' + side)
        L1, L2 = np.linalg.norm(knee_r - hip), np.linalg.norm(ank_r - knee_r)
        bx, bz, yaw, lift = PS['feet'][side][:4]
        hgt = PS['feet'][side][4] if len(PS['feet'][side]) > 4 else 0.0
        f0 = rot('y', yaw) @ np.array([0, 0, 1.0])
        u0 = np.array([0, 1.0, 0])
        th = np.radians(lift)
        f = np.cos(th) * f0 - np.sin(th) * u0
        u = np.cos(th) * u0 + np.sin(th) * f0
        ball_r = rest.J('toe3-1.' + side)
        ank_h = ank_r[1]
        ball_h = ball_r[1]
        # ankle offset from ball in foot frame, from the rest foot
        back = np.dot(ball_r - ank_r, [0, 0, 1.0])
        up = ank_h - ball_h
        B = np.array([bx, ball_h + hgt, bz + (ball_r[2] - 0.07)])
        A = B - f * back + u * up
        info['ankle' + side] = A
        info['ball' + side] = B
        info['f' + side], info['u' + side] = f, u
    # first solve to get hips after spine/root
    pose.solve()
    for side, sx in SIDES:
        hip = pose.pt('upperleg01.' + side)
        knee_r = rest.J('lowerleg01.' + side)
        ank_r = rest.J('foot.' + side)
        L1, L2 = np.linalg.norm(knee_r - rest.J('upperleg01.' + side)), np.linalg.norm(ank_r - knee_r)
        A = info['ankle' + side]
        K, A2 = two_bone(hip, A, L1, L2, np.array([sx * 0.15, 0.0, 1.0]))
        pose.dirs['upperleg01.' + side] = K - hip
        pose.dirs['lowerleg01.' + side] = A2 - K
        pose.dirs['foot.' + side] = info['ball' + side] - A2 + np.array([0, 0.0, 0])
        for b in rest.names:
            if b.startswith('toe') and b.endswith('.' + side):
                pose.dirs[b] = info['f' + side] * np.array([1, 0, 1]) / max(1e-6, np.linalg.norm(info['f' + side] * np.array([1, 0, 1])))
        info['knee' + side] = K
    pose.solve()
    # ---- arms
    ctx = dict(pose=pose, rest=rest)
    sw = sword(pose)
    info['sword'] = sw
    for _it in range(5):
        shorts = []
        for side, sx in SIDES:
            mode = PS['left'] if side == 'L' else PS['right']
            sign = -1 if side == 'L' else 1
            S = pose.pt('upperarm01.' + side)
            E_r = rest.J('lowerarm01.' + side)
            W_r = rest.J('wrist.' + side)
            L1, L2 = np.linalg.norm(E_r - rest.J('upperarm01.' + side)), np.linalg.norm(W_r - E_r)
            f0, lt0, p0 = lat_dirs(rest, side)
            palm_rest = (rest.J('wrist.' + side) + rest.J('finger3-1.' + side)) / 2 + p0 * 0.002
            Rt = pose.R[rest.bi['spine03']]
            if isinstance(mode, tuple):
                fwd, down = mode[1], mode[2]
                lat = mode[3] if len(mode) > 3 else 0.07
                Wt = S + Rt @ np.array([sx * lat, -down, fwd])
                r_grip = 0.0125
                # swing arm: fist hangs, palm facing inward
                Eapprox, Wc = two_bone(S, Wt, L1, L2, Rt @ (np.array([sx, 1.0, 1.0]) * np.array(PS.get('epole', (0.15, -1.0, -0.25)))))
                t_dir = nz(Wc - Eapprox)
                n_ = nz(Rt @ np.array([sx, 0, 0]) - t_dir * np.dot(Rt @ np.array([sx, 0, 0]), t_dir))
                g = nz(np.cross(n_, t_dir)) * sign
                C = None
            else:
                Wt = None
                if mode == 'saya':
                    cz, r_grip = sw['saya_hand_z'], 0.0215
                    nvec = Rt @ np.array([sx * 0.4, 0.7, 0.5])
                elif mode == 'tsuka':
                    cz, r_grip = 0.205, 0.0158
                    nvec = Rt @ np.array([-0.2, 0.5, 0.4])
                elif mode == 'tsuka_low':
                    cz, r_grip = 0.060, 0.0158
                    nvec = Rt @ np.array([0.6, -0.5, 0.0])
                else:
                    cz, r_grip = 0.205, 0.0158
                    nvec = Rt @ np.array([-0.6, -0.5, 0.0])
                g = sw['s']
                C = sw['O'] + sw['s'] * cz
                n_ = nz(nvec - g * np.dot(nvec, g))
            # hand frame: palm normal points at the grip axis, fingers wrap along +-t.
            # try palm-normal and curl signs, keep the combination whose fingers hug the grip
            best = None
            dpalm = r_grip + 0.0135
            for psg in (1, -1):
                for sgn in (1, -1):
                    for csg in (1, -1):
                        p_t = -n_
                        f_t = nz(sgn * np.cross(g, n_))
                        l_t = nz(np.cross(p_t, f_t))
                        B0 = np.stack([f0, lt0, p0 * psg], 1)
                        if np.linalg.det(B0) < 0:
                            l_t = -l_t
                        Bt = np.stack([f_t, l_t, p_t], 1)
                        Rh = Bt @ B0.T
                        Cc = C if C is not None else (Wt - n_ * dpalm)
                        palm_t = Cc + n_ * dpalm
                        Wr = palm_t - Rh @ (palm_rest - W_r)
                        Ek, Wk = two_bone(S, Wr, L1, L2, Rt @ (np.array([sx, 1.0, 1.0]) * np.array(PS.get('epole', (0.15, -1.0, -0.25)))))
                        d0, f0_, l0_ = dict(pose.dirs), dict(pose.frames), dict(pose.local)
                        pose.dirs['upperarm01.' + side] = Ek - S
                        pose.dirs['lowerarm01.' + side] = Wk - Ek
                        pose.frames['wrist.' + side] = Rh
                        ax = l_t * csg
                        fl = (80.0, 100.0, 55.0) if r_grip < 0.02 else (65.0, 85.0, 50.0)
                        for k, a in zip((1, 2, 3), (25.0, 40.0, 35.0)):
                            pose.local[f'finger1-{k}.{side}'] = axis_angle(ax, np.radians(a))
                        for sadd, aadd, cs in ADDUCT:
                            fl_s = tuple(a_ * cs for a_ in fl)
                            for fi in (2, 3, 4, 5):
                                ad = axis_angle(p_t, np.radians(sadd * aadd * (fi - 3.0)))
                                pk = PK.get(fi, 1.0)
                                for k, a in zip((1, 2, 3), fl_s):
                                    pose.local[f'finger{fi}-{k}.{side}'] = (ad if k == 1 else np.eye(3)) @ axis_angle(ax, np.radians(a * pk))
                            pose.fk()
                            # cost: finger joints and tips on the grip surface, fingers packed side by side along the grip
                            cost = 0.0
                            tips = []
                            for fi in (2, 3, 4, 5):
                                for k in (2, 3):
                                    q = pose.pt(f'finger{fi}-{k}.{side}', 'tail')
                                    v = q - Cc
                                    dist = np.linalg.norm(v - g * np.dot(v, g))
                                    cost += (dist - (r_grip + 0.012)) ** 2
                                tips.append(float(np.dot(pose.pt(f'finger{fi}-2.{side}') - Cc, g)))
                                qt = pose.pt(f'finger{fi}-3.{side}', 'tail') - Cc
                                cost += 2.0 * (np.linalg.norm(qt - g * np.dot(qt, g)) - r_grip) ** 2
                            tips.sort()
                            for u_, w_ in zip(tips[:-1], tips[1:]):
                                cost += 0.6 * (abs(w_ - u_) - 0.019) ** 2
                            cost += 0.5 * (np.linalg.norm(pose.pt('lowerarm01.' + side, 'tail') - Wk)) ** 2
                            if best is None or cost < best[0]:
                                best = (cost, dict(Wr=Wr, Rh=Rh, Ek=Ek, Wk=Wk, ax=ax, l_t=l_t, f_t=f_t, p_t=p_t, Cc=Cc, fl=fl_s, sadd=sadd, aadd=aadd))
                        pose.dirs, pose.frames, pose.local = d0, f0_, l0_
            b = best[1]
            pose.dirs['upperarm01.' + side] = b['Ek'] - S
            pose.dirs['lowerarm01.' + side] = b['Wk'] - b['Ek']
            pose.frames['wrist.' + side] = b['Rh']
            for fi in (2, 3, 4, 5):
                ad = axis_angle(b['p_t'], np.radians(b['sadd'] * b['aadd'] * (fi - 3.0)))
                pk = PK.get(fi, 1.0)
                def setf(sc):
                    for k, a in zip((1, 2, 3), b['fl']):
                        pose.local[f'finger{fi}-{k}.{side}'] = (ad if k == 1 else np.eye(3)) @ axis_angle(b['ax'], np.radians(a * pk * sc))
                if C is not None:    # wrap each finger on its own: pick the curl that puts the tip and middle joint on the grip surface
                    bs = None
                    for sc in np.linspace(0.6, 2.6, 21):
                        setf(sc); pose.fk()
                        q3 = pose.pt(f'finger{fi}-3.{side}', 'tail') - b['Cc']; q2 = pose.pt(f'finger{fi}-2.{side}', 'tail') - b['Cc']
                        e = (np.linalg.norm(q3 - g * np.dot(q3, g)) - (r_grip + 0.002)) ** 2 + 0.5 * (np.linalg.norm(q2 - g * np.dot(q2, g)) - (r_grip + 0.008)) ** 2
                        if bs is None or e < bs[0]:
                            bs = (e, sc)
                    setf(bs[1])
                else:
                    setf(1.0)
            def setth(sc, ob, tb):
                for k, a in zip((1, 2, 3), (25.0, 40.0, 35.0)):
                    R_ = axis_angle(b['ax'], np.radians(a * sc))
                    if k == 1:
                        R_ = axis_angle(b['p_t'], np.radians(ob)) @ axis_angle(b['f_t'], np.radians(tb)) @ R_
                    pose.local[f'finger1-{k}.{side}'] = R_
            if C is not None:    # thumb wraps over the fingers: tip and middle joint on the grip surface, tip level with the index finger
                pose.fk()
                it_ = float(np.dot(pose.pt(f'finger2-3.{side}', 'tail') - b['Cc'], g))
                bt = None
                for sc in np.linspace(0.6, 3.0, 9):
                    for ob in range(-60, 61, 20):
                        for tb in range(-40, 41, 20):
                            setth(sc, ob, tb); pose.fk()
                            q3 = pose.pt(f'finger1-3.{side}', 'tail') - b['Cc']; q2 = pose.pt(f'finger1-2.{side}', 'tail') - b['Cc']
                            e = (np.linalg.norm(q3 - g * np.dot(q3, g)) - (r_grip + 0.004)) ** 2 + 0.5 * (np.linalg.norm(q2 - g * np.dot(q2, g)) - (r_grip + 0.010)) ** 2 + 0.3 * (np.dot(q3, g) - it_) ** 2
                            if bt is None or e < bt[0]:
                                bt = (e, sc, ob, tb)
                setth(*bt[1:])
            else:
                setth(1.0, 0, 0)
            shorts.append(b['Wr'] - b['Wk']) if C is not None else None
            info['hand' + side] = dict(add=(b['sadd'], b['aadd']), C=b['Cc'], g=g, n=n_, ax=b['ax'], Rh=b['Rh'], W=b['Wk'], E=b['Ek'], S=S, r=r_grip, cost=best[0])
        if shorts and C is not None and PS['sword'] == 'free':
            ms = np.mean(shorts, axis=0)
            if np.linalg.norm(ms) < 0.0015 or _it == 4:
                break
            sw['O'] = sw['O'] - ms
            info['sword'] = sw
    pose.solve()
    return pose, info
