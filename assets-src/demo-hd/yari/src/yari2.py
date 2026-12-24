"""Yari ashigaru v2: MakeHuman body + garments and armour that wrap the posed body."""
import numpy as np
from hdlib import *
import body, poser, conform, meshpart
from yari import VARIANTS, SHAFT_R
from conform import conformal, make_bvh, ray_table, from_table, NTH

Y = np.array([0, 1.0, 0]); X = np.array([1.0, 0, 0]); Z = np.array([0, 0, 1.0])
_rigs = {}
def get_rig(cfg):
    key = (tuple(cfg['shape']), cfg['height'])
    if key not in _rigs: _rigs[key] = body.Rig(shape=cfg['shape'], height=cfg['height'])
    return _rigs[key]

# ------------------------------------------------------------------ poses (world metres, +x = character's left, +z forward)
POSES2 = {
 'stand': dict(
    P=dict(pelvis_T=(0, 0, 0), pelvis_rot=(0.05, 0.0, 0.0), spine=(0.0, -0.05, 0.0), neck=(0.0, 0.0), head=(0.0, 0.0),
           feet={1: dict(a=(0.115, 0.066, 0.03), yaw=0.2), -1: dict(a=(-0.125, 0.066, -0.02), yaw=-0.22)}, knee_pole=(0, 0, 1.0),
           arms={-1: dict(mode='grip', s=1.05, pole=(-0.5, -0.8, -0.35)), 1: dict(mode='free', wrist=(0.2, 0.88, 0.04), pole=(0.5, -0.5, -0.9))}),
    spear=dict(O=(-0.245, 0.0, 0.2), d=(0.03, 1.0, 0.02))),
}

def tri_mask(rig, vmask):
    return vmask[rig.vi[rig.tris]].sum(1) >= 2

def groups(rig):
    dom = np.array(rig.order)[rig.Wm.argmax(1)]
    def g(pred): return np.array([pred(b) for b in dom])
    out = {}
    torso_pref = ('root', 'spine', 'neck', 'breast', 'clavicle', 'shoulder')
    out['torso'] = g(lambda b: b.startswith(torso_pref) or b.startswith('pelvis'))
    out['head'] = g(lambda b: b.startswith(('head', 'jaw', 'eye', 'special', 'oris', 'orbic', 'levator', 'temporalis', 'tongue', 'oculi', 'risorius')))
    for s in (1, -1):
        sd = poser.lr(s)
        out['arm' + sd] = g(lambda b: b.endswith(sd) and b.startswith(('upperarm', 'lowerarm', 'wrist', 'finger', 'metacarpal')))
        out['leg' + sd] = g(lambda b: b.endswith(sd) and b.startswith(('upperleg', 'lowerleg', 'foot', 'toe')))
    return out

def subbvh(rig, V, masks):
    m = np.zeros(len(V), bool)
    for k in masks: m |= k
    sel = tri_mask(rig, m)
    F = rig.vi[rig.tris[sel]]
    return make_bvh(V, F)

def saw(x, k, sharp=1.0):
    f = (x * k) % 1.0; return f ** sharp

def helix(th, t, turns, phase=0.0):
    return 0.5 + 0.5 * np.sin(th + 2 * np.pi * turns * t + phase)

def build_parts(cfg, pose):
    rig = get_rig(cfg); spec = POSES2[pose]
    P = dict(spec['P']); sp = dict(O=np.array(spec['spear']['O'], float), d=unit(np.array(spec['spear']['d'], float)))
    ps = poser.solve(rig, P, sp); V, R, H = ps.V, ps.R, ps.H
    G = groups(rig); parts = []
    def add(p): parts.append(p); return p
    def hd(b): return H[b]
    def tailp(b): return R[b] @ (rig.tail(b) - rig.head(b)) + H[b]
    up = np.array([0, 0, -1.0])

    # ---- body skin pieces: head, neck, eyes, hands ------------------------------------------------
    yv = rig.V0[rig.vi][:, 1]
    head_tris = rig.tris[(yv > 1.39)[rig.tris].all(1)]
    for k, isl in enumerate(sorted(meshpart.islands(rig, head_tris), key=len, reverse=True)):
        nm = ['head', 'neck', 'extra', 'eyeL', 'eyeR'][k] if k < 5 else f'hp{k}'
        add(meshpart.MeshPart(nm, 'skin:eye' if nm.startswith('eye') else 'skin:head', rig, isl, density=2.0 if nm == 'head' else 1.2, caps=(nm != 'eyeL' and nm != 'eyeR')))
    for s in (1, -1):
        sd = poser.lr(s); w0 = rig.head('wrist' + sd); ax = unit(rig.head('wrist' + sd) - rig.head('lowerarm02' + sd))
        vm = ((rig.V0[rig.vi] - w0) @ ax > -0.012) & (np.abs(rig.V0[rig.vi][:, 1] - w0[1]) < .5) & (np.sign(rig.V0[rig.vi][:, 0]) == s)
        ht = rig.tris[vm[rig.tris].all(1)]
        for k, isl in enumerate(sorted(meshpart.islands(rig, ht), key=len, reverse=True)):
            add(meshpart.MeshPart(f'hand{sd}{k}', 'skin:hand', rig, isl, density=2.0 if k == 0 else 1.0, caps=(k == 0)))

    # ---- body masks / bvh --------------------------------------------------------------------------
    bv_torso = subbvh(rig, V, [G['torso']])
    # centreline of the torso
    root = hd('root'); spine_pts = [root + R['root'] @ np.array([0, -.17, 0]), root, hd('spine05'), hd('spine04'), hd('spine03'), hd('spine02'), hd('spine01'), hd('neck01'), hd('neck02')]
    Vt = V[tri_mask_verts(rig, G['torso'])] if False else V[G['torso']]
    def recentre(pts, band=.025):
        out = []
        for p in pts:
            s = np.abs(Vt[:, 1] - p[1]) < band
            q = np.array(p, float)
            if s.sum() > 20:
                for ax in (0, 2):
                    q[ax] = (Vt[s, ax].min() + Vt[s, ax].max()) / 2
            out.append(q)
        return out
    spine_pts = recentre(spine_pts)
    # ---- jacket ------------------------------------------------------------------------------------
    jacket = conformal('jacket', 'cloth:kimono', spine_pts, up, bv_torso, lambda t: .022 + .01 * np.sin(np.pi * t), loose=.45, cap0=.01, cap1=.02, density=1.0,
                       extra=lambda th, t, Rr: .004 * np.sin(5 * th + 9 * t) * np.exp(-((t - .1) / .2) ** 2))
    add(jacket)
    # ---- sleeves + kote + shoulder plates ----------------------------------------------------------
    sleeve_cols = {}
    for s in (1, -1):
        sd = poser.lr(s); S_ = hd('upperarm01' + sd); E = hd('lowerarm01' + sd); Wr = hd('wrist' + sd)
        fd = unit(Wr - E); ud = unit(E - S_)
        bv_arm = subbvh(rig, V, [G['arm' + sd], G['torso']])
        p0 = S_ + unit(hd('spine01') - S_) * .03 + np.array([0, .035, 0])
        bva = subbvh(rig, V, [G['arm' + sd]])
        ex = lambda th, t, Rr: .004 * np.sin(7 * th + 4 * t) * (.3 + t)
        add(conformal('sleeve' + sd, 'cloth:sleeve', [S_ + ud * -.045 + np.array([0, .02, 0]), S_ + ud * .0, E - ud * .03], up, bva, lambda t: .03 + .018 * t, loose=.5, cap0=.012, cap1=.012, density=1.0, rmax=.16, n=60, extra=ex))
        add(conformal('sleeveF' + sd, 'cloth:sleeve', [E - ud * .06, E + fd * .03, E + fd * .1], up, bva, lambda t: .035, loose=.6, cap0=.012, cap1=.012, density=1.0, rmax=.16, n=40, extra=ex))
        bv_fore = subbvh(rig, V, [G['arm' + sd]])
        add(conformal('kote' + sd, 'kote', [E + fd * .012, E + fd * .08, Wr - fd * .005], up, bv_fore, .011, cap0=.006, cap1=.006, density=1.4, n=120))
        side = np.array([s, 0, 0.0]); tg = unit(np.cross(Y, side))
        for i, a in enumerate([-.055, -.005, .045, .095]):
            c = S_ + ud * a + side * (.068 + .008 * i)
            pp = [c, c + ud * .045 + side * .004, c + ud * .09 + side * .008]
            add(Part(f'sode{sd}{i}', 'plate', loft(pp, .066 - .004 * i, lambda t: .007, tg, cap0=.012, cap1=.012, power=3.0), density=1.4))
    # ---- do cuirass --------------------------------------------------------------------------------
    sp3 = [hd('spine05'), hd('spine04'), hd('spine03'), hd('spine02'), hd('spine01') + np.array([0, .01, 0])]
    sp3 = recentre(sp3)
    add(conformal('do', 'lacquer', sp3, up, bv_torso, lambda t: .05 + .006 * t, loose=.3, cap0=.012, cap1=.02, density=1.3,
                  extra=lambda th, t, Rr: .0055 * (saw(t, 9, 1.0)) - .0035, params=dict(rows=9)))
    # obi
    # ---- kusazuri: plates hung all round the hips -----------------------------------------------------
    bv_legs = subbvh(rig, V, [G['legL'] if 'legL' in G else G['leg.L'], G['leg.R'], G['torso']])
    pel = hd('root'); Tdir = unit(hd('spine05') - pel)
    NPL = 24
    C0, T0, N0, B0, L0, R0 = ray_table([pel + np.array([0, .02, 0]), pel + np.array([0, .03, 0]) + Tdir * .0, pel + np.array([0, .04, 0])], up, bv_torso, n=6)
    ring = [(R0[2][j]) for j in range(NTH)]
    for i in range(NPL):
        a = 2 * np.pi * (i + .5) / NPL; d = np.cos(a) * N0[2] + np.sin(a) * B0[2]
        rj = R0[2][int(round(a / (2 * np.pi) * NTH)) % NTH] + .06
        top = C0[2] + d * rj + np.array([0, .0, 0])
        pts = []
        for k, dy in enumerate([0, -.07, -.14, -.2]):
            p = top + np.array([0, dy, 0]) + d * (.016 * k)
            pts.append(p)
        # push out of the legs
        for _ in range(3):
            for k in range(1, 4):
                hit = bv_legs.find_nearest(tuple(pts[k]))
                if hit[0] is not None:
                    q = np.array(hit[0]); nrm = np.array(hit[1]); dist = np.linalg.norm(pts[k] - q)
                    inside = np.dot(pts[k] - q, nrm) < 0
                    if inside or dist < .03: pts[k] = q + nrm * .032
        tang = unit(np.cross(Y, d))
        add(Part(f'kus{i}', 'plate', loft(pts, .046, lambda t: .006 + .002 * t, tang, cap0=.012, cap1=.012, power=3.0), density=1.6, min_lod=0))
    # ---- legs ---------------------------------------------------------------------------------------
    for s in (1, -1):
        sd = poser.lr(s)
        hip = hd('upperleg01' + sd); knee = hd('lowerleg01' + sd); ank = hd('foot' + sd)
        bv_leg = subbvh(rig, V, [G['leg' + sd], G['torso']])
        shin_pt = lambda f: knee + (ank - knee) * f
        side = np.array([s, 0, 0.0])
        add(conformal('trouser' + sd, 'cloth:legs', [pel + side * .05 + np.array([0, -.04, 0]), hip, hd('upperleg02' + sd), knee, shin_pt(.45)], up, subbvh(rig, V, [G['leg' + sd]]),
                      lambda t: .03 + .012 * np.sin(np.pi * t) - .02 * np.exp(-((t - 1) / .1) ** 2), loose=.6, cap0=.01, cap1=.012, density=1.0, rmax=.22,
                      extra=lambda th, t, Rr: .004 * np.sin(5 * th + 6 * t)))
        bv_l = subbvh(rig, V, [G['leg' + sd]])
        add(conformal('wrap' + sd, 'cloth:legs', [shin_pt(.30), shin_pt(.65), ank + (knee - ank) * .02], up, bv_l, lambda t: .007, cap0=.006, cap1=.006, density=1.3, n=120,
                      extra=lambda th, t, Rr: .0025 * helix(th, t, 7)))
        add(conformal('suneate' + sd, 'iron:plate', [knee + (ank - knee) * .1, shin_pt(.4), shin_pt(.8)], up, bv_l, lambda t: .015, cap0=.008, cap1=.008, density=1.4, n=120))
        # feet: tabi + straw sole
        toe_t = tailp('toe1-1' + sd)
        add(conformal('tabi' + sd, 'cloth:tabi', [ank + (knee - ank) * .02, tailp('foot' + sd), hd('toe1-1' + sd), toe_t], up, bv_l, .005, cap0=.006, cap1=.01, density=1.3, n=100))
        Rf = R['foot' + sd]; Hf = hd('foot' + sd); h0 = rig.head('foot' + sd)
        def fw(p): return Rf @ (np.asarray(p) - h0) + Hf
        heel = np.array([h0[0], .0035, h0[2] - .05]); toe = np.array([rig.tail('toe1-1' + sd)[0], .0035, rig.tail('toe1-1' + sd)[2] + .02])
        mid = (heel + toe) / 2
        sole = loft([fw(heel), fw(mid), fw(toe)], lambda t: .043 + .008 * np.sin(np.pi * t), .0055, Rf @ X, cap0=.02, cap1=.03, power=3.0)
        add(Part('sole' + sd, 'straw', sole, density=1.6))
    # ---- hat + chin cord --------------------------------------------------------------------------
    Rh = R['head']; Hh = hd('head'); h0 = rig.head('head')
    def hw(p): return Rh @ (np.asarray(p) - h0) + Hh
    apex = hw((0, 1.605, 0.02)); axis = Rh @ Y
    def prof(Rr=.235, Hh_=.125, th=.006):
        r = np.linspace(0, Rr, 14); outer = [(Hh_ * (1 - (x / Rr)) ** 1.15, x) for x in r]
        return outer + [(-.003, Rr + .004)] + [(Hh_ * (1 - (x / Rr)) ** 1.15 - th, x) for x in r[::-1]]
    add(Part('jingasa', 'hat', revolve(prof(), apex, axis, Rh @ X), density=1.3))
    # hair (topknot cap) + headband
    def hair_prof(R=.118, Ri=.112, a0=12):
        ang = np.radians(np.linspace(90, a0, 12))
        o = [(R * np.sin(a) * .95, R * np.cos(a)) for a in ang]
        return o + [(o[-1][0] - .002, Ri * np.cos(np.radians(a0)) - .0)] + [(Ri * np.sin(a) * .95, Ri * np.cos(a)) for a in ang[::-1]]
    hc = hw((0, 1.575, .018))
    add(Part('hair', 'hair', revolve(hair_prof(), hc, axis, Rh @ X), density=1.2))
    add(Part('headband', 'cloth:band', revolve([(.012, .109), (.012, .118), (-.012, .118), (-.012, .109)], hw((0, 1.565, .018)), axis, Rh @ X), density=1.2))
    add(Part('topknot', 'hair', loft([hw((0, 1.64, -.03)), hw((0, 1.675, -.05)), hw((0, 1.70, -.045))], lambda t: .017 - .006 * t, .017, Rh @ X, cap0=.012, cap1=.012), density=2.0, min_lod=1))
    cord = [hw((.085, 1.57, .02)), hw((.06, 1.45, .06)), hw((0, 1.41, .075)), hw((-.06, 1.45, .06)), hw((-.085, 1.57, .02))]
    add(Part('chin_cord', 'cord', loft(cord, .003, .003, Rh @ Y, cap0=.005, cap1=.005), density=3, min_lod=1))
    # ---- spear --------------------------------------------------------------------------------------
    O, d = sp['O'], sp['d']; upv = unit(np.cross(d, X)) if abs(d[0]) < .9 else Z; SL = 2.78
    add(Part('shaft', 'wood', loft([O, O + d * SL], SHAFT_R, SHAFT_R, upv, cap0=.004, cap1=.004), density=.9, uvs=.4))
    add(Part('butt', 'iron:plain', loft([O - d * .012, O + d * .09], SHAFT_R + .003, SHAFT_R + .003, upv, cap0=.012, cap1=.01), density=2.5, min_lod=1))
    add(Part('socket', 'iron:plain', loft([O + d * (SL - .01), O + d * (SL + .09)], lambda t: SHAFT_R + .004 + .004 * t, lambda t: SHAFT_R + .004 + .004 * t, upv, cap0=.01, cap1=.015), density=2.5))
    bl = lambda t: np.interp(t, [0, .12, .38, 1], [.014, .02, .03, 0.0])
    add(Part('blade', 'iron:blade', loft([O + d * (SL + .07), O + d * (SL + .43)], bl, lambda t: np.interp(t, [0, .5, 1], [.007, .0065, 0]), unit(np.cross(d, upv)), cap0=.015, power=1.25), density=2.5))
    return parts, ps
