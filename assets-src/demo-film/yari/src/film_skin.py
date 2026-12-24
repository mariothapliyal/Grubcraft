"""Film clips on the shared 23-bone skeleton: run (loop), thrust, stagger, fall (one-shots), built from the contact poses.
python film_skin.py OUTDIR --variants 1,2,3 --lods 0,1   -> OUTDIR/<A|B|C>/yari_<V>_film_skinned_lod<N>.glb (clips in the first lod)"""
import sys, os, argparse
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import skinexport as K
from skinexport import (NAMES, PAR, BI, FPS, world, locals_from_world, spear_frame, vertex_weights, S1, build2, get_rest, write_glb, POSES, smooth, solve_pose, sword_for)

JIT = None


def slerp(q0, q1, u):
    d = np.einsum('bi,bi->b', q0, q1)
    q1 = np.where((d < 0)[:, None], -q1, q1)
    d = np.abs(d)
    th = np.arccos(np.clip(d, -1, 1))
    s = np.sin(th)
    a = np.where(s > 1e-5, np.sin((1 - u) * th) / np.maximum(s, 1e-9), 1 - u)
    b = np.where(s > 1e-5, np.sin(u * th) / np.maximum(s, 1e-9), u)
    q = a[:, None] * q0 + b[:, None] * q1
    return q / np.linalg.norm(q, axis=1, keepdims=True)


def run_params(phi):
    """running in place, 0.6 s per cycle, 2.1 m per cycle (3.5 m/s); spear carried low in both hands like the charge pose."""
    half = (phi * 2) % 1.0
    first = phi < 0.5
    z_st = 0.50 - 1.05 * half
    z_sw = -0.50 + 1.05 * smooth(half)
    lift_st = 40 * smooth((half - 0.55) / 0.45)
    lift_sw = 50 * (1 - smooth(half / 0.5))
    hgt = 0.34 * np.sin(np.pi * min(1, half)) ** 1.2
    if first:
        L = (0.11, z_st, 3, lift_st, 0.0); R = (-0.11, z_sw, -3, lift_sw, hgt)
    else:
        R = (-0.11, z_st, -3, lift_st, 0.0); L = (0.11, z_sw, 3, lift_sw, hgt)
    c2 = np.cos(2 * np.pi * phi); s2 = np.sin(2 * np.pi * phi)
    P = dict(POSES['charge'])
    P['pelvis'] = (0.012 * s2, 0.85 - 0.04 * np.cos(4 * np.pi * phi), 0.15)
    P['feet'] = dict(L=L, R=R)
    P['lean'] = 22 + 1.5 * np.cos(4 * np.pi * phi); P['twist'] = -8 * c2; P['pyaw'] = 3 * c2
    P['roll'] = 3 * c2; P['head'] = (8 * c2, -12 + 2 * np.sin(4 * np.pi * phi)); P['hroll'] = -1.5 * 3 * c2
    P['sp'] = dict(P['sp'], off=(-0.08, 0.18 + 0.015 * np.sin(4 * np.pi * phi), 0.30))
    return P


def derived():
    t1 = POSES['thrust1']
    wind = dict(t1)
    wind.update(pelvis=(0.0, 0.80, 0.02), lean=10, twist=-6, head=(2, -6), feet=dict(L=(0.14, 0.40, 8, 0), R=(-0.17, -0.40, -8, 8)),
                sp=dict(t1['sp'], off=(-0.06, 0.32, 0.0)))
    st2 = dict(POSES['pushed'])
    st2.update(pelvis=(0.0, 0.72, -0.20), lean=-24, twist=12, head=(-4, 6), feet=dict(L=(0.15, 0.28, 10, 6), R=(-0.15, -0.46, -10, 0)),
               sp=dict(POSES['pushed']['sp'], s=(0, 0.75, 1)))
    return wind, st2


def clips():
    wind, st2 = derived()
    brace = POSES['brace']
    # (name, loop?, [(time, pose, ease)])
    return [
        ('thrust', [(0.0, brace), (0.40, wind), (0.58, POSES['thrust1']), (0.80, POSES['thrust1']), (1.60, brace)]),
        ('stagger', [(0.0, brace), (0.22, POSES['pushed']), (0.55, st2), (1.00, POSES['pushed']), (1.50, brace)]),
        ('fall', [(0.0, POSES['pushed']), (0.30, st2), (0.62, POSES['fall']), (1.05, 'body1'), (1.50, 'body1')]),
    ]


def key_world(rest, Vv, pose, bind_world, spear_bind, dy_ground):
    if isinstance(pose, str):
        POSES['_key'] = dict(POSES[pose])
    else:
        POSES['_key'] = pose
    P = POSES['_key']
    p, info = solve_pose(rest, '_key', Vv, sword_for('_key', rest))
    W = world(p)
    free = 'free' in P
    if free:
        for k in range(len(W)):
            W[k][1, 3] += dy_ground
    Hb = bind_world[BI['hips']]
    W[BI['weapon.L']] = W[BI['hips']] @ np.linalg.inv(Hb) @ bind_world[BI['weapon.L']]
    W[BI['weapon.R']] = spear_frame(info) @ np.linalg.inv(spear_bind) @ bind_world[BI['weapon.R']]
    return W


def sample(keys_W, times, secs):
    nf = int(round(secs * FPS)) + 1
    TT, QQ = [], []
    kl = [locals_from_world(W) for W in keys_W]
    for f in range(nf):
        t = f / FPS
        i = int(np.clip(np.searchsorted(times, t, side='right') - 1, 0, len(times) - 2))
        u = np.clip((t - times[i]) / (times[i + 1] - times[i]), 0, 1)
        e = smooth(u)
        T0, Q0 = kl[i]; T1, Q1 = kl[i + 1]
        TT.append(T0 * (1 - e) + T1 * e); QQ.append(slerp(Q0, Q1, e))
    TT, QQ = np.array(TT), np.array(QQ)
    for f in range(1, len(QQ)):
        flip = np.einsum('bi,bi->b', QQ[f], QQ[f - 1]) < 0
        QQ[f][flip] *= -1
    return TT, QQ


def run(out, vid, lods):
    L = S1.VARIANTS[vid]['name']
    os.makedirs(f'{out}/{L}', exist_ok=True)
    rest = get_rest(vid)
    Vv = S1.VARIANTS[vid]
    banner0 = Vv.get('banner'); Vv['banner'] = False        # film: no stiff banner on the clips
    try:
        anims = []
        bind_world = None
        # ground offset of the lying body (lowest body point to y=0), same rule as the static poses
        Mg, _ = build2(vid, 'body1', 1)
        dy_ground = -min(p.V[:, 1].min() for p in Mg.parts if p.grp != 'spear')
        for lod in lods:
            M, c = build2(vid, 'stand', lod)
            bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
            assert not bad, bad
            if bind_world is None:
                bind_world = world(c.pose)
                bind_world[BI['weapon.L']] = bind_world[BI['hand.L']].copy()
                bind_world[BI['weapon.R']] = bind_world[BI['hand.R']].copy()
                spear_bind = spear_frame(c.info)
                bT, bQ = locals_from_world(bind_world)
                ibm = np.array([np.linalg.inv(w) for w in bind_world])
                # run loop
                nf = int(round(0.6 * FPS))
                Ws = [key_world(rest, Vv, run_params(f / nf), bind_world, spear_bind, dy_ground) for f in range(nf)]
                Ws.append(Ws[0])
                TT, QQ = [], []
                for W in Ws:
                    t, q = locals_from_world(W); TT.append(t); QQ.append(q)
                TT, QQ = np.array(TT), np.array(QQ)
                for f in range(1, len(QQ)):
                    flip = np.einsum('bi,bi->b', QQ[f], QQ[f - 1]) < 0
                    QQ[f][flip] *= -1
                QQ[-1] = QQ[0]
                anims.append(('run', np.arange(len(Ws)) / FPS, TT, QQ))
                for name, keys in clips():
                    times = np.array([k[0] for k in keys])
                    kW = [key_world(rest, Vv, k[1], bind_world, spear_bind, dy_ground) for k in keys]
                    TT, QQ = sample(kW, times, times[-1])
                    anims.append((name, np.arange(len(TT)) / FPS, TT, QQ))
            vertex_weights(c, M)
            skin = dict(names=NAMES, parents=PAR, t=bT, q=bQ, ibm=ibm, anims=anims if lod == lods[0] else [])
            path = f'{out}/{L}/yari_{L}_film_skinned_lod{lod}.glb'
            t, nv = write_glb(M, path, f'yari_{L}_film_skinned_lod{lod}', tex=(f'yari_{L}_albedo.png', f'yari_{L}_normal.png', f'yari_{L}_orm.png'), skin=skin)
            print(vid, 'lod', lod, 'tris', t, 'bones', len(NAMES), [a[0] for a in anims], flush=True)
    finally:
        Vv['banner'] = banner0


if __name__ == '__main__':
    ap = argparse.ArgumentParser()
    ap.add_argument('out'); ap.add_argument('--variants', default='1,2,3'); ap.add_argument('--lods', default='0,1')
    a = ap.parse_args()
    for v in map(int, a.variants.split(',')):
        run(a.out, v, [int(x) for x in a.lods.split(',')])
