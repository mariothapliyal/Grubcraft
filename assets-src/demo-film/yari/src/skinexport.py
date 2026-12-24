"""Yari skinned export: python skinexport.py OUT --variants 1 --lods 0,1,2
One shared 24-bone skeleton (generic names, no finger bones, no scale), at most 4 weights per vertex,
rigid armour plates weighted to one bone each, clips 'idle' and 'march' at 30 fps in lod0 files.
Bind pose = the 'stand' build. Animation comes from the MakeHuman FK of re-solved poses."""
import sys, os, argparse
import numpy as np
from scipy.spatial import cKDTree
sys.path.insert(0, os.path.dirname(__file__))
from geom import nz
import samurai as S1
from samurai import POSES
from samurai2 import build2, get_rest, sword_for, SIDES
from rigpose import solve_pose
from export_glb import write_glb

FPS = 30
# (name, parent, MakeHuman bone driving it)
BONES = [('hips', None, 'root'), ('spine', 'hips', 'spine05'), ('chest', 'spine', 'spine03'), ('neck', 'chest', 'neck01'),
         ('head', 'neck', 'head'), ('helmet', 'head', 'head'), ('banner', 'chest', 'spine03')]
for sd in 'LR':
    BONES += [('clavicle.' + sd, 'chest', 'clavicle.' + sd), ('upperarm.' + sd, 'clavicle.' + sd, 'upperarm01.' + sd),
              ('forearm.' + sd, 'upperarm.' + sd, 'lowerarm01.' + sd), ('hand.' + sd, 'forearm.' + sd, 'wrist.' + sd),
              ('thigh.' + sd, 'hips', 'upperleg01.' + sd), ('shin.' + sd, 'thigh.' + sd, 'lowerleg01.' + sd),
              ('foot.' + sd, 'shin.' + sd, 'foot.' + sd)]
BONES += [('weapon.L', 'hand.L', 'wrist.L'), ('weapon.R', 'hand.R', 'wrist.R')]
NAMES = [b[0] for b in BONES]
BI = {n: i for i, n in enumerate(NAMES)}
PAR = [BI[b[1]] if b[1] else -1 for b in BONES]
assert len(NAMES) <= 64


def mh_to_bone(rest):
    """for every MakeHuman bone, the index of the nearest ancestor-or-self that drives one of our bones"""
    drive = {}
    for n, p, mh in BONES:
        if n in ('helmet', 'banner', 'weapon.L', 'weapon.R'):
            continue
        drive[mh] = BI[n]
    out = np.zeros(len(rest.names), int)
    for i, nm in enumerate(rest.names):
        j = i
        while j >= 0 and rest.names[j] not in drive:
            j = rest.parent[j]
        out[i] = drive[rest.names[j]] if j >= 0 else 0
    return out


def vertex_weights(c, M):
    rest = c.rest
    m2b = mh_to_bone(rest)
    A = np.zeros((rest.nbody, len(NAMES)))
    for i in range(len(rest.names)):
        A[:, m2b[i]] += rest.W[:, i]
    tree = cKDTree(c.Vp)
    for p in M.parts:
        nm, g = p.name, getattr(p, 'grp', None)
        side = None
        for sfx in ('L', 'R'):
            if nm.endswith(sfx) or any(nm.startswith(pre + sfx) for pre in ('sode', 'kote', 'cuff', 'tie', 'suneate', 'waraji')):
                side = sfx
        one = None
        two = None
        if g == 'helmet' or nm.startswith(('eye',)):
            one = 'helmet' if g == 'helmet' else 'head'
        elif g == 'banner':
            one = 'banner'
        elif g == 'weapon':
            one = 'hips'   # sheathed short sword rides the hips; weapon.L carries no weights
        elif g == 'spear':
            one = 'weapon.R'
        elif nm.startswith(('do', 'munaita', 'watagami', 'maedate')):
            one = 'chest'
        elif nm.startswith(('kusazuri', 'klace')):
            k = int(nm[len('kusazuri') if nm.startswith('kusazuri') else len('klace'):].split('_')[0])
            ang = 2 * np.pi * (k + 0.5) / (10 if c.D.level >= 3 else 8)
            one = None
            two = ('thigh.L' if np.sin(ang) >= 0 else 'thigh.R')
        elif nm.startswith('sode'):
            one = 'upperarm.' + nm[4]
        elif nm.startswith(('kote', 'cuff')):
            one = 'forearm.' + nm[4] if nm.startswith('kote') else 'forearm.' + nm[4]
        elif nm.startswith(('suneate', 'tie')):
            one = 'shin.' + (nm[7] if nm.startswith('suneate') else nm[3])
        elif nm.startswith('waraji'):
            one = 'foot.' + nm[6]
        J = np.zeros((len(p.V), 4), np.uint8)
        Wt = np.zeros((len(p.V), 4), np.float32)
        if two:       # skirt plate: half on the hips, half on the thigh, so it swings less than the leg
            J[:, 0] = BI['hips']; Wt[:, 0] = 0.55
            J[:, 1] = BI[two]; Wt[:, 1] = 0.45
        elif one:
            J[:, 0] = BI[one]; Wt[:, 0] = 1.0
        else:
            tr, ids = tree, None
            lim = None
            if nm.startswith(('hakama', 'wrap')) and nm[-1] in 'LR':
                lim = c.cl['leg' + nm[-1]] | c.cl['foot' + nm[-1]]
            elif nm.startswith('sleeve'):
                lim = c.cl['arm' + nm[-1]] | c.cl['hand' + nm[-1]]
            if lim is not None:
                ids = np.flatnonzero(lim)
                tr = cKDTree(c.Vp[ids])
            d, idx = tr.query(p.V, k=4)
            if ids is not None:
                idx = ids[idx]
            d = np.maximum(d, 1e-4)
            w = 1.0 / d ** 2
            w /= w.sum(1, keepdims=True)
            B = np.einsum('vk,vkb->vb', w, A[idx])
            top = np.argsort(-B, axis=1)[:, :4]
            Wt = np.take_along_axis(B, top, 1)
            Wt = (Wt / np.maximum(Wt.sum(1, keepdims=True), 1e-9)).astype(np.float32)
            J = top.astype(np.uint8)
            Wt[J.astype(int) < 0] = 0
        p.J, p.Wt = J, Wt


def ortho(R):
    u, _, vt = np.linalg.svd(R)
    Rn = u @ vt
    if np.linalg.det(Rn) < 0:
        u[:, -1] *= -1
        Rn = u @ vt
    return Rn


def world(pose, hips_ref=None):
    """list of 4x4 world matrices for our bones from a solved MakeHuman pose"""
    rest = pose.r
    W = []
    for n, p, mh in BONES:
        i = rest.bi[mh]
        m = np.eye(4); m[:3, :3] = ortho(pose.R[i]); m[:3, 3] = pose.H[i]
        W.append(m)
    return W


def quat(R):
    m = R
    t = np.trace(m)
    if t > 0:
        s = np.sqrt(t + 1) * 2; q = [(m[2, 1] - m[1, 2]) / s, (m[0, 2] - m[2, 0]) / s, (m[1, 0] - m[0, 1]) / s, s / 4]
    else:
        i = int(np.argmax(np.diag(m))); j, k = (i + 1) % 3, (i + 2) % 3
        s = np.sqrt(m[i, i] - m[j, j] - m[k, k] + 1) * 2
        q = [0, 0, 0, 0]
        q[i] = s / 4; q[j] = (m[j, i] + m[i, j]) / s; q[k] = (m[k, i] + m[i, k]) / s; q[3] = (m[k, j] - m[j, k]) / s
    q = np.array(q); return q / np.linalg.norm(q)


def locals_from_world(W):
    T, Q = [], []
    for k in range(len(NAMES)):
        L = W[k] if PAR[k] < 0 else np.linalg.inv(W[PAR[k]]) @ W[k]
        T.append(L[:3, 3]); Q.append(quat(L[:3, :3]))
    return np.array(T), np.array(Q)


def spear_frame(info):
    sw = info['sword']; s_, O_ = sw['s'], sw['O']
    up = np.array([0, 1.0, 0]) if sw['level'] else np.array([1.0, 0, 0])
    e_ = nz(up - s_ * np.dot(up, s_))
    F = np.eye(4); F[:3, :3] = np.stack([np.cross(e_, s_), e_, s_], 1); F[:3, 3] = O_
    return F


def frame_world(rest, name, hips_bind_world, bind_world, V, spear_bind):
    pose, info = solve_pose(rest, name, V, sword_for(name, rest))
    W = world(pose)
    # the sheathed sword follows the hips rigidly; the spear follows its own frame (both hands grip it)
    Hb = hips_bind_world
    W[BI['weapon.L']] = W[BI['hips']] @ np.linalg.inv(Hb) @ bind_world[BI['weapon.L']]
    W[BI['weapon.R']] = spear_frame(info) @ np.linalg.inv(spear_bind) @ bind_world[BI['weapon.R']]
    return W


def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


RGRIP = ('grip', 1.12, (0.8, 0.0, -0.6), 0.0158)


def march_params(phi):
    """phi in [0,1): one full two-step cycle (1.1 s, 1.28 m). phi=0 is the march1 pose, 0.5 march2."""
    half = (phi * 2) % 1.0
    first = phi < 0.5
    z_st = 0.34 - 0.64 * half
    z_sw = -0.30 + 0.64 * smooth(half)
    lift_st = 38 * smooth((half - 0.62) / 0.38)
    lift_sw = 38 * (1 - smooth(half / 0.55))
    hgt = 0.085 * np.sin(np.pi * min(1, half * 1.05)) ** 1.2
    if first:
        L = (0.10, z_st, 4, lift_st, 0.0); R = (-0.10, z_sw, -4, lift_sw, hgt)
    else:
        R = (-0.10, z_st, -4, lift_st, 0.0); L = (0.10, z_sw, 4, lift_sw, hgt)
    return march_body(phi, L, R, 0)


def march_body(phi, L, R, style):
    """body motion shared with the samurai thread's march (twist, shoulder roll, head bob), free LEFT arm bent at the elbow."""
    c2 = np.cos(2 * np.pi * phi); s2 = np.sin(2 * np.pi * phi)
    twist = (5 if style == 0 else 7) * c2
    roll = (3.0 if style == 0 else 3.8) * c2
    bob = (1.6 if style == 0 else 1.1) * np.sin(4 * np.pi * phi)
    if style == 0:
        arm = ('swing', 0.02 - 0.30 * c2, 0.46 - 0.03 * c2)
    else:
        cp = np.cos(2 * np.pi * phi - 0.45)
        arm = ('swing', 0.05 - 0.38 * cp, 0.43 - 0.05 * cp)
    return dict(pelvis=(0.012 * s2, 0.895 - 0.012 * np.cos(4 * np.pi * phi), 0.03),
                lean=3, twist=twist, roll=roll, pyaw=2.5 * c2,
                feet=dict(L=L, R=R), head=(-twist, bob), hroll=-0.55 * roll, left=arm, right=RGRIP, sword='sheath', spear='upright')


def march2_params(phi):
    """same feet and cadence as march (1.1 s, 1.28 m); bigger, lagging arm swing and a little more sway."""
    P = march_params(phi)
    return march_body(phi, P['feet']['L'], P['feet']['R'], 1)


def idle_params(phi):
    s = np.sin(2 * np.pi * phi); c2 = np.cos(2 * np.pi * phi)
    return dict(pelvis=(0.008 * s, 0.915 + 0.003 * np.sin(4 * np.pi * phi), 0.0), lean=0.8 * c2, twist=-3 + 1.2 * s, pyaw=0,
                feet=dict(L=(0.115, 0.07, 6, 0), R=(-0.115, 0.07, -6, 0)), head=(4 + 3 * s, 1.5 * c2),
                left=('swing', 0.02 + 0.02 * np.sin(2 * np.pi * phi + 1), 0.56 + 0.01 * s), right=RGRIP, sword='sheath', spear='upright')


def brace_params(phi):
    s = np.sin(2 * np.pi * phi); c2 = np.cos(2 * np.pi * phi)
    P = dict(POSES['brace'])
    P['pelvis'] = (0.0, 0.84 + 0.006 * np.sin(4 * np.pi * phi), 0.10 + 0.01 * s)
    P['lean'] = 9 + 1.0 * s; P['twist'] = 6 + 1.0 * c2; P['head'] = (-2 + 1.5 * s, 3)
    P['sp_off'] = 0.035 * np.sin(4 * np.pi * phi + 0.6)       # small shifts of the spear, two per loop
    return P


def run(out, vid, lods, anim=True):
    L = S1.VARIANTS[vid]['name']
    os.makedirs(f'{out}/{L}', exist_ok=True)
    rest = get_rest(vid)
    Vv = S1.VARIANTS[vid]
    anims = []
    bind_world = None
    # bind = stand build (lod 0 context gives the pose)
    for lod in lods:
        M, c = build2(vid, 'stand', lod)
        bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
        assert not bad, bad
        if bind_world is None:
            bind_world = world(c.pose)
            # weapon bone: starts as the left hand bone (it is its child)
            bind_world[BI['weapon.L']] = bind_world[BI['hand.L']].copy()
            bind_world[BI['weapon.R']] = bind_world[BI['hand.R']].copy()
            spear_bind = spear_frame(c.info)
            bT, bQ = locals_from_world(bind_world)
            ibm = np.array([np.linalg.inv(w) for w in bind_world])
            if anim:
                for cname, fn, secs in (('idle', idle_params, 3.0), ('march', march_params, 2 * 0.55), ('march2', march2_params, 2 * 0.55), ('brace', brace_params, 3.0)):
                    nf = int(round(secs * FPS))
                    Ws = []
                    for f in range(nf):
                        POSES['_anim'] = fn(f / nf)
                        Ws.append(frame_world(rest, '_anim', bind_world[BI['hips']], bind_world, Vv, spear_bind))
                    Ws.append(Ws[0])
                    TT, QQ = [], []
                    for W in Ws:
                        t, q = locals_from_world(W)
                        TT.append(t); QQ.append(q)
                    TT, QQ = np.array(TT), np.array(QQ)
                    for f in range(1, len(QQ)):       # keep quaternions on one hemisphere
                        flip = np.einsum('bi,bi->b', QQ[f], QQ[f - 1]) < 0
                        QQ[f][flip] *= -1
                    QQ[-1] = QQ[0]
                    anims.append((cname, np.arange(len(Ws)) / FPS, TT, QQ))
        vertex_weights(c, M)
        skin = dict(names=NAMES, parents=PAR, t=bT, q=bQ, ibm=ibm, anims=anims if lod == lods[0] else [])
        path = f'{out}/{L}/yari_{L}_skinned_lod{lod}.glb'
        t, nv = write_glb(M, path, f'yari_{L}_skinned_lod{lod}', tex=(f'yari_{L}_albedo.png', f'yari_{L}_normal.png', f'yari_{L}_orm.png'), skin=skin)
        print(vid, 'lod', lod, 'tris', t, 'verts', nv, 'bones', len(NAMES), flush=True)


if __name__ == '__main__':
    ap = argparse.ArgumentParser()
    ap.add_argument('out'); ap.add_argument('--variants', default='1'); ap.add_argument('--lods', default='0,1,2')
    ap.add_argument('--noanim', action='store_true')
    a = ap.parse_args()
    for v in map(int, a.variants.split(',')):
        run(a.out, v, [int(x) for x in a.lods.split(',')], not a.noanim)
