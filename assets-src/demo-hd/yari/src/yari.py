"""Yari ashigaru figure: skeleton FK/IK, poses and part list (all closed solids)."""
import numpy as np
from hdlib import *

# ---------------------------------------------------------------- variants
VARIANTS = {
 'A': dict(name='taro', seed=11, height=1.62, build=1.0, jaw=1.0, cheek=1.0, nose=1.0, brow=1.0, age=.35,
           stache=True, beard=False, scar=False, skin=(0.62,0.44,0.31), hair=(0.05,0.045,0.04),
           kimono=(0.13,0.19,0.34), sleeve=(0.10,0.15,0.28), legs=(0.30,0.26,0.20), obi=(0.62,0.55,0.38),
           lacquer=(0.045,0.04,0.04), lacing=(0.42,0.12,0.08), hat=(0.05,0.045,0.045), hatcrest=True, hband=(0.80,0.78,0.70),
           wear=.55, rust=.35, dirt=.4),
 'B': dict(name='jiro', seed=23, height=1.58, build=1.1, jaw=1.15, cheek=1.1, nose=1.12, brow=1.2, age=.7,
           stache=False, beard=True, scar=False, skin=(0.55,0.37,0.26), hair=(0.12,0.10,0.09),
           kimono=(0.46,0.20,0.12), sleeve=(0.38,0.16,0.10), legs=(0.36,0.30,0.22), obi=(0.20,0.20,0.17),
           lacquer=(0.20,0.11,0.07), lacing=(0.55,0.50,0.38), hat=(0.22,0.20,0.18), hatcrest=False, hband=(0.70,0.62,0.50),
           wear=.9, rust=.75, dirt=.7),
 'C': dict(name='saburo', seed=37, height=1.65, build=.93, jaw=.88, cheek=.92, nose=.92, brow=.85, age=.1,
           stache=False, beard=False, scar=True, skin=(0.69,0.50,0.37), hair=(0.03,0.03,0.03),
           kimono=(0.40,0.42,0.30), sleeve=(0.50,0.47,0.36), legs=(0.52,0.48,0.38), obi=(0.30,0.12,0.10),
           lacquer=(0.16,0.19,0.10), lacing=(0.62,0.58,0.46), hat=(0.30,0.20,0.12), hatcrest=True, hband=(0.55,0.15,0.12),
           wear=.35, rust=.2, dirt=.5),
}

Y = np.array([0, 1.0, 0]); X = np.array([1.0, 0, 0]); Z = np.array([0, 0, 1.0])

def ik2(root, target, a, b, pole):
    d = target - root; dist = np.linalg.norm(d)
    dist = min(dist, a + b - 1e-4); u = unit(d)
    h = (a*a - b*b + dist*dist) / (2*dist)
    r = np.sqrt(max(a*a - h*h, 0))
    p = pole - np.dot(pole, u) * u
    p = unit(p) if np.linalg.norm(p) > 1e-6 else unit(np.cross(u, X))
    mid = root + u * h + p * r
    return mid, root + u * dist

# ---------------------------------------------------------------- poses
# s = +1 is the character's left (+x). Right hand holds the rear of the spear.
POSES = {
 'stand': dict(
    pelvis=(0, 0.915, 0), yaw=0.04, pitch=0.0, roll=0.0, waist=(0.0, -0.03), chest=(0.01, -0.02), head=(0.0, 0.0),
    feet={+1: dict(a=(0.115, 0.086, 0.03), yaw=0.18, pitch=0.0), -1: dict(a=(-0.125, 0.086, -0.03), yaw=-0.2, pitch=0.0)},
    knee_pole=(0.0, 0.0, 1.0),
    spear=dict(O=(-0.255, 0.0, 0.17), d=(0.035, 1.0, 0.02), sR=1.02, sL=None),
    free={+1: dict(wrist=(0.255, 0.935, 0.05), pole=(0.6, -0.5, -0.7))},
    elbow_pole={-1: (-0.5, -0.8, -0.35)}),
 'brace': dict(
    pelvis=(0, 0.775, 0.06), yaw=-0.35, pitch=0.22, roll=0.02, waist=(0.04, -0.2), chest=(0.03, -0.2), head=(-0.18, 0.55),
    feet={+1: dict(a=(0.17, 0.086, 0.52), yaw=0.15, pitch=0.0), -1: dict(a=(-0.22, 0.086, -0.30), yaw=-0.65, pitch=0.05)},
    knee_pole=(0.0, 0.0, 1.0),
    spear=dict(O=None, d=(0.03, 0.10, 1.0), sR=0.85, sL=1.62, FR=(-0.11, 1.0, 0.0)),
    free={}, elbow_pole={-1: (-0.6, -0.5, -0.4), 1: (0.5, -0.6, -0.3)}),
 'march1': dict(
    pelvis=(0, 0.905, 0.0), yaw=0.12, pitch=0.05, roll=0.02, waist=(0.0, -0.1), chest=(0.01, -0.1), head=(0.0, 0.1),
    feet={+1: dict(a=(0.10, 0.086, 0.27), yaw=0.1, pitch=-0.08), -1: dict(a=(-0.11, 0.2, -0.25), yaw=-0.12, pitch=0.62)},
    knee_pole=(0.0, 0.0, 1.0),
    spear=dict(O=None, d=(0.0, 1.0, 0.16), sR=1.0, sL=None, FR=(-0.255, 1.20, 0.10)),
    free={+1: dict(wrist=(0.215, 0.99, -0.20), pole=(0.4, -0.5, -0.9))},
    elbow_pole={-1: (-0.9, -0.5, -0.1)}),
 'march2': dict(
    pelvis=(0, 0.905, 0.0), yaw=-0.12, pitch=0.05, roll=-0.02, waist=(0.0, 0.1), chest=(0.01, 0.1), head=(0.0, -0.1),
    feet={+1: dict(a=(0.11, 0.2, -0.25), yaw=0.12, pitch=0.62), -1: dict(a=(-0.10, 0.086, 0.27), yaw=-0.1, pitch=-0.08)},
    knee_pole=(0.0, 0.0, 1.0),
    spear=dict(O=None, d=(0.0, 1.0, 0.16), sR=1.0, sL=None, FR=(-0.255, 1.20, 0.14)),
    free={+1: dict(wrist=(0.235, 0.96, 0.22), pole=(0.4, -0.5, -0.9))},
    elbow_pole={-1: (-0.9, -0.5, -0.1)}),
}

SHAFT_R = 0.0155

def solve(pose, cfg):
    """Return a dict of world-space joints/frames for a pose."""
    P = POSES[pose]; k = cfg['height'] / 1.62
    J = {}
    p0 = np.array(P['pelvis'], float)
    Rp = rot_y(P['yaw']) @ rot_x(P['pitch']) @ rot_z(P['roll'])
    J['Rp'], J['P0'] = Rp, p0
    W = p0 + Rp @ (0, .12, 0); Rw = Rp @ rot_x(P['waist'][0]) @ rot_y(P['waist'][1])
    Ch = W + Rw @ (0, .17, 0); Rc = Rw @ rot_x(P['chest'][0]) @ rot_y(P['chest'][1])
    Nb = Ch + Rc @ (0, .15, 0)
    J.update(W=W, Rw=Rw, Ch=Ch, Rc=Rc, Nb=Nb)
    J['Hp'] = Nb + Rc @ (0, .07, .01)
    J['Rh'] = Rc @ rot_x(P['head'][0]) @ rot_y(P['head'][1])
    J['S'] = {s: Ch + Rc @ (s * .19 * cfg['build'], .13, -.005) for s in (1, -1)}
    J['H'] = {s: p0 + Rp @ (s * .095 * cfg['build'], -.03, 0) for s in (1, -1)}
    # legs
    J['leg'] = {}
    for s in (1, -1):
        f = P['feet'][s]; A = np.array(f['a'], float)
        K, A2 = ik2(J['H'][s], A, .42, .405, np.array(P['knee_pole']) + np.array([s * .12, 0, 0]))
        J['leg'][s] = dict(A=A2, K=K, yaw=f['yaw'], pitch=f['pitch'])
    # spear
    sp = P['spear']; d = unit(np.array(sp['d'], float))
    if sp.get('FR') is not None:
        FR = np.array(sp['FR'], float); O = FR - d * sp['sR']
    else:
        O = np.array(sp['O'], float); FR = O + d * sp['sR']
    J['spear'] = dict(O=O, d=d)
    grips = {-1: FR}
    if sp.get('sL') is not None: grips[1] = O + d * sp['sL']
    J['arm'] = {}
    for s in (1, -1):
        S = J['S'][s]
        if s in grips:
            F = grips[s]
            q = (S - F); q = unit(q - np.dot(q, d) * d)
            Wr = F + q * 0.058
            pole = np.array(P['elbow_pole'].get(s, (s*.5, -.6, -.4)), float)
            E, Wr = ik2(S, Wr, .30, .255, pole)
            J['arm'][s] = dict(E=E, W=Wr, F=F, a=d, q=q, rs=SHAFT_R, grip=True)
        else:
            fr = P['free'][s]; Wt = np.array(fr['wrist'], float)
            E, Wr = ik2(S, Wt, .30, .255, np.array(fr['pole'], float))
            fd = unit(Wr - E); F = Wr + fd * .055
            out = np.array([s, 0, 0.0]); a = unit(np.cross(fd, out)) if abs(np.dot(fd, out)) < .95 else Z
            J['arm'][s] = dict(E=E, W=Wr, F=F, a=a, q=-fd, rs=0.012, grip=False)
    return J

def Rtof(R, o, v): return R @ np.asarray(v, float) + o
def Rpts(R, o, pts): return np.array([R @ np.asarray(p, float) + o for p in pts])

# ---------------------------------------------------------------- parts
def ad(th, c): return (th - c + np.pi) % (2 * np.pi) - np.pi

def ridge(n, per, amp, sharp=3.0):
    """row ridges along t: n rows."""
    def f(t): return amp * (0.5 + 0.5 * np.cos(2 * np.pi * n * t)) ** sharp
    return f

def build(cfg, pose):
    J = solve(pose, cfg); parts = []; rng = np.random.RandomState(cfg['seed'])
    Rp, Rw, Rc, Rh = J['Rp'], J['Rw'], J['Rc'], J['Rh']
    b = cfg['build']; age = cfg['age']
    def add(name, mat, fn, **kw): parts.append(Part(name, mat, fn, **kw))

    # ---- torso (cloth) -------------------------------------------------
    spine_pts = [J['P0'] + Rp @ (0, -.10, 0), J['P0'], J['W'], J['Ch'], J['Nb'], J['Nb'] + Rc @ (0, .02, 0)]
    kt = np.array([0, .16, .38, .69, .90, 1.0])
    rxk = np.array([.12, .165, .137, .17, .165, .07]) * b
    ryk = np.array([.09, .105, .092, .118, .105, .05])
    def trx(t, o=0.0): return np.interp(t, kt, rxk) + o
    def try_(t, o=0.0): return np.interp(t, kt, ryk) + o
    tor_up = Rw @ X
    spine = loft(spine_pts, lambda t: trx(t, .008), lambda t: try_(t, .008), tor_up, cap0=.06, cap1=.03, power=2.2)
    add('kimono_torso', 'cloth:kimono', spine, disp=lambda th, t: .003 * np.sin(14 * t + 3 * th) * np.sin(th) ** 2)
    st = spine(np.linspace(0, 1, 2))
    # ---- neck + head ----------------------------------------------------
    nk = loft([J['Nb'] + Rc @ (0, -.03, .005), J['Hp'] + Rh @ (0, .02, .0)], 0.05 * b, 0.052, Rh @ X, cap0=.03, cap1=.03)
    add('neck', 'skin', nk, density=.8)
    # head in local coords, origin at pivot
    hp = [(0, -.022, .047), (0, .02, .036), (0, .07, .015), (0, .12, .002), (0, .17, -.014), (0, .192, -.02)]
    hk = np.array([0, .12, .3, .5, .75, .9, 1.0])
    hrx = np.array([.02, .052, .068, .076, .075, .058, .0]) * np.array([cfg['jaw'] * .5 + .5, cfg['jaw'], cfg['cheek'], 1, 1, 1, 1])
    hry = np.array([.045, .070, .088, .095, .096, .08, .0])
    def head_disp(th, t):
        y = -.022 + t * .214
        fr = np.exp(-(ad(th, np.pi / 2) / .9) ** 2)
        d = 0 * th
        d += .007 * cfg['brow'] * np.exp(-((y - .101) / .011) ** 2) * fr
        for sgn in (1, -1):
            thc = np.pi / 2 - sgn * .55
            d += -.0055 * np.exp(-((y - .085) / .012) ** 2) * np.exp(-(ad(th, thc) / .16) ** 2)       # eye sockets
            d += .005 * cfg['cheek'] * np.exp(-((y - .058) / .018) ** 2) * np.exp(-(ad(th, np.pi / 2 - sgn * .85) / .25) ** 2)
        d += .004 * np.exp(-((y - .02) / .008) ** 2) * fr                                             # lips
        d += .006 * np.exp(-((y + .012) / .012) ** 2) * np.exp(-(ad(th, np.pi / 2) / .4) ** 2)           # chin
        d += .0015 * age * np.sin(60 * y) * fr * np.exp(-((y - .125) / .02) ** 2)                      # forehead lines
        return d
    hpw = Rpts(Rh, J['Hp'], hp)
    head = loft(hpw, lambda t: np.interp(t, hk, hrx), lambda t: np.interp(t, hk, hry), Rh @ X, cap0=.035, cap1=.075, power=2.1)
    add('head', 'skin:head', head, density=2.4, disp=head_disp, params=dict(inv=(Rh.T, J['Hp'])))
    def hw(v): return Rtof(Rh, J['Hp'], v)
    nose = loft([hw((0, .088, .094 * 1)), hw((0, .068, .106 * cfg['nose'])), hw((0, .05, .112 * cfg['nose']))],
                lambda t: .008 + .008 * t * cfg['nose'], lambda t: .01 + .006 * t, Rh @ X, cap0=.01, cap1=.012)
    add('nose', 'skin', nose, density=3.0, min_lod=1)
    for s in (1, -1):
        ear = loft([hw((s * .077, .05, -.012)), hw((s * .081, .08, -.014)), hw((s * .080, .105, -.012))],
                   .006, lambda t: .016 * np.sin(np.pi * (.15 + .7 * t)) + .006, Rh @ X, cap0=.012, cap1=.015)
        add('ear%+d' % s, 'skin', ear, density=2.5, min_lod=2)
    # moustache / beard
    if cfg['stache']:
        add('moustache', 'hair', loft([hw((-.036, .034, .078)), hw((-.012, .04, .092)), hw((.012, .04, .092)), hw((.036, .034, .078))],
            .007, .006, Rh @ Y, cap0=.01, cap1=.01), density=2.5, min_lod=1)
    if cfg['beard']:
        add('beard', 'hair', loft([hw((0, -.004, .092)), hw((0, -.03, .075)), hw((0, -.05, .06))],
            lambda t: .028 - .01 * t, lambda t: .018 - .005 * t, Rh @ X, cap0=.02, cap1=.02), density=2.0, min_lod=1)
    # topknot + headband
    add('topknot', 'hair', loft([hw((0, .17, -.05)), hw((0, .215, -.075)), hw((0, .24, -.04))], .012, .012, Rh @ X, cap0=.02, cap1=.03), density=2, min_lod=1)
    hb = [hw((.077 * np.cos(a), .112, .092 * np.sin(a) - .006)) for a in np.linspace(0, 2 * np.pi, 16, endpoint=False)]
    add('headband', 'cloth:hband', loft(hb, .016, .004, Rh @ Y, loop=True, power=3), density=1.6, loop=True)
    # jingasa
    def prof(R=.235, H=.125, th=.006):
        r = np.linspace(0, R, 14)
        outer = [(H * (1 - (x / R)) ** 1.15 , x) for x in r]
        outer = [(h, x) for h, x in outer]
        rim = [(-.003, R + .004)]
        inner = [(H * (1 - (x / R)) ** 1.15 - th, x) for x in r[::-1]]
        return outer + rim + inner
    hat_pivot = hw((0, .125, .0)); hat_axis = Rh @ np.array([0, 1.0, 0])
    hat = revolve(prof(), hat_pivot, hat_axis, Rh @ X)
    add('jingasa', 'hat', hat, density=1.3, disp=None)
    cord = [hw((.16, .105, .05)), hw((.09, .0, .09)), hw((0, -.045, .098)), hw((-.09, .0, .09)), hw((-.16, .105, .05))]
    add('chin_cord', 'cord', loft(cord, .003, .003, Rh @ Y, cap0=.005, cap1=.005), density=3, min_lod=1)

    # ---- do cuirass + obi + plates --------------------------------------
    t0, t1 = .33, .80
    def tsub(t): return t0 + (t1 - t0) * t
    dpath = [spine(np.array([x]))['C'][0] for x in np.linspace(t0, t1, 7)]
    dpath = [p + 0 for p in dpath]
    def do_rx(t): return trx(tsub(t), .022)
    def do_ry(t): return try_(tsub(t), .02)
    dofn = loft(dpath, do_rx, do_ry, tor_up, cap0=.03, cap1=.04, power=2.4)
    def do_disp(th, t):
        rows = 9
        band = (0.5 + 0.5 * np.cos(2 * np.pi * rows * t)) ** 2
        return .0045 * band - .004 * np.exp(-(ad(th, np.pi / 2) / .06) ** 2)
    add('do', 'lamellae', dofn, density=1.2, disp=do_disp)
    wpath = [J['W'] + Rw @ (0, -.075, 0)]
    ang = np.linspace(0, 2 * np.pi, 14, endpoint=False)
    obi = [J['W'] + Rw @ (np.cos(a) * .152 * b, -.075, np.sin(a) * .112) for a in ang]
    add('obi', 'cloth:obi', loft(obi, .036, .014, Rw @ Y, loop=True, power=2.6), density=1.3, loop=True)
    # kusazuri plates hang from the hip
    NP = 10
    for i in range(NP):
        ph = 2 * np.pi * (i + .5) / NP + .0
        top = Rp @ (np.sin(ph) * .205 * b, .008, np.cos(ph) * .145) + J['P0']
        out = Rp @ (np.sin(ph) * .035, 0, np.cos(ph) * .03)
        mid = top + Rp @ (0, -.1, 0) + out * .5
        bot = top + Rp @ (0, -.205, 0) + out * 1.0
        tang = Rp @ unit(np.array([np.cos(ph) * .205 * b, 0, -np.sin(ph) * .145]))
        # swing the front plates with the leg motion
        add('kusazuri%d' % i, 'plate', loft([top, mid, bot], lambda t: .047 * b, lambda t: .0075 + .002 * t, tang, cap0=.012, cap1=.012, power=3.0),
            density=1.5, min_lod=(0 if i % 2 == 0 else 1))
    # skirt
    skp = [J['P0'] + Rp @ (0, .0, 0), J['P0'] + Rp @ (0, -.12, 0), J['P0'] + Rp @ (0, -.255, 0)]
    add('skirt', 'cloth:kimono', loft(skp, lambda t: (.168 + .035 * t) * b, lambda t: .12 + .03 * t, Rp @ X, cap0=.07, cap1=.04, power=2.3),
        density=.9, disp=lambda th, t: .004 * np.sin(11 * th + 2 * t) * t)
    # collar
    col = [J['Nb'] + Rc @ (np.cos(a) * .072, .0, np.sin(a) * .06 + .012) for a in np.linspace(0, 2 * np.pi, 12, endpoint=False)]
    add('collar', 'cloth:kimono', loft(col, .02, .017, Rc @ Y, loop=True), density=1.6, loop=True)

    # ---- arms -----------------------------------------------------------
    for s in (1, -1):
        A = J['arm'][s]; S = J['S'][s]; E, Wr = A['E'], A['W']
        fd = unit(Wr - E); ud = unit(E - S)
        sag = np.array([0, -.022, 0])
        sl = loft([S + Rc @ (s * .0, .035, 0), (S + E) / 2 + sag + ud * 0, E + fd * .03 + sag * .6],
                  lambda t: .056 + .022 * t, lambda t: .054 + .02 * t, Rc @ Y, cap0=.045, cap1=.04, power=2.3)
        add('sleeve%+d' % s, 'cloth:sleeve', sl, density=1.0, disp=lambda th, t: .004 * np.sin(9 * th + 5 * t))
        add('forearm%+d' % s, 'skin', loft([E + fd * .02, Wr + fd * .035], .031, .031, Rc @ Y, cap0=.02, cap1=.025), density=1.2, min_lod=0)
        add('kote%+d' % s, 'kote', loft([E + fd * .05, E + fd * .17, Wr - fd * .02], lambda t: .041 - .008 * t, lambda t: .04 - .008 * t, Rc @ Y, cap0=.015, cap1=.012),
            density=1.4, disp=lambda th, t: .0028 * (0.5 + 0.5 * np.cos(2 * np.pi * 7 * t)) ** 2)
        # fist
        F, a, q, rs = A['F'], A['a'], A['q'], A['rs']
        e1 = q; e2 = unit(np.cross(a, q)); R = rs + .0105
        def pt(r, ph, off): return F + a * off + r * (np.cos(ph) * e1 + np.sin(ph) * e2)
        sg = 1.0 if s == -1 else -1.0   # finger wrap direction mirrors with the hand
        phs = np.radians(np.array([38, 90, 150, 210, 270, 328]))
        fing = [pt(R, sg * p, 0) for p in phs]
        def fdisp(th, t):
            return -.0035 * sum(np.exp(-((np.cos(th) - c) / .09) ** 2) for c in (-.5, 0, .5))
        add('fingers%+d' % s, 'skin', loft(fing, .043, .0105, a, cap0=.011, cap1=.011, power=3.0), density=3.2, disp=fdisp)
        add('palm%+d' % s, 'skin', loft([F + q * .066, F + q * .036, F + q * .007], .044, lambda t: .021 - .003 * t, a, cap0=.02, cap1=.01, power=2.6), density=2.2)
        th = [pt(rs + .017, sg * np.radians(15), -.052), pt(rs + .027, sg * np.radians(-20), -.044), pt(rs + .0295, sg * np.radians(-55), -.03), pt(rs + .0275, sg * np.radians(-90), -.017)]
        add('thumb%+d' % s, 'skin', loft(th, lambda t: .0092 - .002 * t, lambda t: .0085 - .0015 * t, a, cap0=.01, cap1=.01), density=3.5, min_lod=1)

    # ---- legs -----------------------------------------------------------
    for s in (1, -1):
        L = J['leg'][s]; H = J['H'][s]; K = L['K']; Aa = L['A']
        td = unit(K - H); sd = unit(Aa - K)
        add('thigh%+d' % s, 'cloth:legs', loft([H + td * .02, (H + K) / 2 + td * 0, K + td * .02 * 0], lambda t: .078 - .022 * t, lambda t: .076 - .02 * t, X, cap0=.06, cap1=.045, power=2.2),
            density=1.0, disp=lambda th, t: .003 * np.sin(8 * th - 5 * t))
        add('shin%+d' % s, 'cloth:legs', loft([K - sd * .0, (K + Aa) / 2, Aa + sd * .02], lambda t: .05 - .016 * t, lambda t: .048 - .016 * t, X, cap0=.04, cap1=.03, power=2.1),
            density=1.1, disp=lambda th, t: .0025 * np.sin(20 * t + th))
        fw = unit(np.cross(X, sd)); fw = unit(np.cross(sd, np.cross(Z, sd)) + 0) if False else Z - np.dot(Z, sd) * sd; fw = unit(fw)
        lat = unit(np.cross(sd, fw))
        sp0 = K + sd * .06 + fw * .046; sp1 = Aa + sd * .0 + fw * .036
        add('suneate%+d' % s, 'iron:plate', loft([sp0, (sp0 + sp1) / 2 + fw * .004, sp1], .036, .0085, lat, cap0=.012, cap1=.012, power=3.0),
            density=1.5, min_lod=0)
        # foot
        Rf = rot_y(L['yaw']) @ rot_x(L['pitch'])
        fw_ = lambda p: Rtof(Rf, Aa, p)
        foot = loft([fw_((0, -.05, -.07)), fw_((0, -.045, .0)), fw_((0, -.052, .06)), fw_((0, -.062, .135))],
                    lambda t: .04 + .012 * t, lambda t: .036 - .014 * t, Rf @ X, cap0=.03, cap1=.04, power=2.3)
        add('foot%+d' % s, 'cloth:tabi', foot, density=1.5)
        sole = loft([fw_((0, -.083, -.085)), fw_((0, -.083, .02)), fw_((0, -.083, .18))], lambda t: .045 + .006 * np.sin(np.pi * t), .0085, Rf @ X, cap0=.02, cap1=.03, power=3.0)
        add('sole%+d' % s, 'straw', sole, density=1.6)

    # ---- spear -----------------------------------------------------------
    O, d = J['spear']['O'], J['spear']['d']; up = unit(np.cross(d, X)) if abs(d[0]) < .9 else Z
    SL = 2.78
    add('shaft', 'wood', loft([O, O + d * SL], SHAFT_R, SHAFT_R, up, cap0=.004, cap1=.004, power=2.0), density=.9, uvs=.4)
    add('butt', 'iron:plain', loft([O - d * .012, O + d * .09], lambda t: SHAFT_R + .003 + .0 * t, lambda t: SHAFT_R + .003, up, cap0=.012, cap1=.01), density=2.5, min_lod=1)
    add('socket', 'iron:plain', loft([O + d * (SL - .01), O + d * (SL + .09)], lambda t: SHAFT_R + .004 + .004 * t, lambda t: SHAFT_R + .004 + .004 * t, up, cap0=.01, cap1=.015), density=2.5)
    bl = lambda t: np.interp(t, [0, .12, .38, 1], [.014, .02, .03, 0.0])
    add('blade', 'iron:blade', loft([O + d * (SL + .07), O + d * (SL + .43)], bl, lambda t: np.interp(t, [0, .5, 1], [.007, .0065, 0]), unit(np.cross(d, up)), cap0=.015, power=1.25), density=2.5)
    return parts, J
