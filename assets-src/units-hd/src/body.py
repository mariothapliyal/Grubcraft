"""MakeHuman (CC0) body refitted to the game's 62-joint skeleton in its own rest pose (T-pose).
Every MakeHuman bone gets an affine map (turn, stretch along the bone, move) that lands its joints on the
game joints; skinning blends the maps. Also gives every body vertex its game-joint weights."""
import json, struct, os
import numpy as np
from mhbody import Rest, rot_between, MH

SKEL = os.environ.get('GAME_SKEL', '/mnt/project-files/assets-src/grubcraft/yari-ashigaru/yari-ashigaru.glb')
_CT = {5126: 'f4', 5123: 'u2', 5121: 'u1', 5125: 'u4'}
_NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}


def load_glb(p):
    d = open(p, 'rb').read(); n = struct.unpack('<I', d[12:16])[0]
    return json.loads(d[20:20 + n]), d[28 + n:]


def accessor(j, b, i):
    a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]
    c = _NC[a['type']]; t = _CT[a['componentType']]
    return np.frombuffer(b, t, a['count'] * c, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, c)


class Skeleton:
    """The game's rig, read from the reference glb: names in skin order, rest world matrices."""

    def __init__(self, path=SKEL):
        self.j, self.b = load_glb(path)
        sk = self.j['skins'][0]
        self.joints = sk['joints']
        self.names = [self.j['nodes'][k]['name'] for k in self.joints]
        self.i = {n: k for k, n in enumerate(self.names)}
        self.ibm = accessor(self.j, self.b, sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float)
        self.bind = np.linalg.inv(self.ibm)      # what the mesh was bound to
        self.pos = {n: self.bind[k][:3, 3] for n, k in self.i.items()}


SK = Skeleton()
P = SK.pos


def nz(v):
    v = np.asarray(v, float); return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


class Seg:
    def __init__(self, h, t, H, T, R=None, wid=1.0):
        """map segment h->t onto H->T; R optional full rotation, wid scales across the bone"""
        self.h, self.H = np.asarray(h, float), np.asarray(H, float)
        d, D = t - h, np.asarray(T) - H
        L, LL = np.linalg.norm(d), np.linalg.norm(D)
        a = d / L
        R0 = rot_between(d, D) if R is None else rot_between(R @ d, D) @ R
        S = wid * np.eye(3) + (LL / L - wid) * np.outer(a, a)
        self.M = R0 @ S; self.R = R0

    def __call__(self, x):
        return (x - self.h) @ self.M.T + self.H


def fit(rest, head_drop=0.0):
    """returns V (T-pose body), W (nv, 62) game weights, maps"""
    r = rest; J = r.J
    G = {}
    fingers = {1: 'Thumb', 2: 'Index', 3: 'Middle', 4: 'Ring', 5: 'Pinky'}
    for s, sx in (('L', 1.0), ('R', -1.0)):
        S_, E_, W_ = P['UpperArm.' + s], P['LowerArm.' + s], P['Wrist.' + s]
        S_ = S_ + [sx * 0.012, -0.004, -0.012]
        hw = np.array([sx * 0.618, 1.436, 0.084])                    # where the visible wrist sits (the game's wrist joint is up the forearm)
        G['upperarm' + s] = Seg(J('upperarm01.' + s), J('lowerarm01.' + s), S_, E_, wid=0.97)
        # hand frame: fingers out, thumb forward, palm down
        w = J('wrist.' + s); f3 = J('finger3-1.' + s)
        f0 = nz(f3 - w); lt = J('finger2-1.' + s) - J('finger5-1.' + s); lt = nz(lt - f0 * np.dot(lt, f0)); up = np.cross(f0, lt)
        F1 = nz(P['Middle2.' + s] - hw); L1 = np.array([0, 0, 1.0]); L1 = nz(L1 - F1 * np.dot(L1, F1)); U1 = np.cross(F1, L1)
        Rh = np.stack([F1, L1, U1], 1) @ np.stack([f0, lt, up], 1).T
        G['hand' + s] = Seg(w, f3, hw, P['Middle2.' + s], R=Rh)
        # forearm: half of the hand's roll
        fa = Seg(J('lowerarm01.' + s), w, E_, hw)
        D = nz(hw - E_)
        a = nz(fa.R @ lt - D * np.dot(fa.R @ lt, D)); b = nz(Rh @ lt - D * np.dot(Rh @ lt, D))
        ang = np.arctan2(np.dot(np.cross(a, b), D), np.dot(a, b))
        def roll(t):
            c_, s_ = np.cos(ang * t), np.sin(ang * t); K = np.array([[0, -D[2], D[1]], [D[2], 0, -D[0]], [-D[1], D[0], 0]])
            return np.eye(3) + s_ * K + (1 - c_) * K @ K
        G['fore1' + s] = Seg(J('lowerarm01.' + s), w, E_, hw, R=roll(0.25) @ fa.R)
        G['fore2' + s] = Seg(J('lowerarm01.' + s), w, E_, hw, R=roll(0.75) @ fa.R)
        for k, nm in fingers.items():
            js = [J(f'finger{k}-{q}.{s}') for q in (1, 2, 3)] + [J(f'finger{k}-3.{s}', 'tail')]
            if k == 1:
                tg = [G['hand' + s](js[0]), P['Thumb2.' + s], P['Thumb3.' + s]]
                tg.append(tg[2] + nz(tg[2] - tg[1] + np.array([sx * .012, 0, 0])) * 0.031)
            else:
                tg = [P[nm + '2.' + s], P[nm + '3.' + s], P[nm + '4.' + s]]
                tg.append(tg[2] + (tg[2] - tg[1]) * 0.93)
            for q in range(3):
                G[f'f{k}{q + 1}{s}'] = Seg(js[q], js[q + 1], tg[q], tg[q + 1], R=Rh, wid=0.97)
        A_ = np.array([sx * 0.121, 0.075, 0.030])
        G['thigh' + s] = Seg(J('upperleg01.' + s), J('lowerleg01.' + s), P['UpperLeg.' + s] + [0, -0.02, -0.01], P['LowerLeg.' + s] + [0, 0, -0.035], wid=1.0)
        G['shin' + s] = Seg(J('lowerleg01.' + s), J('foot.' + s), P['LowerLeg.' + s] + [0, 0, -0.035], A_, wid=1.0)
        fv = J('toe3-1.' + s) - J('foot.' + s); fv[1] = 0; fv = nz(fv)
        Rf = rot_between(fv, np.array([sx * 0.06, 0, 1.0]) / np.hypot(1, .06))
        off = A_ - J('foot.' + s)
        G['foot' + s] = lambda x, Rf=Rf, h=J('foot.' + s), A=A_: (x - h) @ Rf.T + A
    # torso warp: heights and widths
    ys = [0.0, 0.80, 0.903, 1.075, 1.264, 1.368, 1.475, 1.568, 2.0]
    yt = [0.055, 0.855, 0.955, 1.115, 1.310, 1.418, 1.507, 1.592, 2.024]
    wx = [1, 1, 1, 1, 0.97, 0.88, 1, 1, 1]
    def torso(x):
        y = np.interp(x[:, 1], ys, yt)
        return np.stack([x[:, 0] * np.interp(x[:, 1], ys, wx), y - head_drop * (x[:, 1] > 9), x[:, 2] + np.interp(x[:, 1], [0.9, 1.2, 1.475, 1.568], [0.030, 0.034, 0.034, 0.012])], 1)
    # MakeHuman bone -> map key, game joint
    grp, jn = {}, {}
    def anc(i):
        while i >= 0:
            yield r.names[i]; i = r.parent[i]
    for i, n in enumerate(r.names):
        s = n[-1] if n[-2:-1] == '.' else ''
        key, jt = None, None
        for a in anc(i):
            b = a.split('.')[0]
            if b.startswith('finger'):
                k, q = int(b[6]), int(b[8]); key = f'f{k}{q}{s}'
                jt = (f'Thumb{q}.{s}' if k == 1 else f'{fingers[k]}{q + 1}.{s}'); break
            if b.startswith('metacarpal'):
                key = 'hand' + s; jt = f'{fingers[int(b[10]) + 1]}1.{s}'; break
            if b == 'wrist': key, jt = 'hand' + s, 'Wrist.' + s; break
            if b == 'lowerarm02': key, jt = 'fore2' + s, 'LowerArm.' + s; break
            if b == 'lowerarm01': key, jt = 'fore1' + s, 'LowerArm.' + s; break
            if b in ('upperarm01', 'upperarm02'): key, jt = 'upperarm' + s, 'UpperArm.' + s; break
            if b in ('shoulder01', 'clavicle'): key, jt = 'torso', 'Shoulder.' + s; break
            if b.startswith(('foot', 'toe')): key, jt = 'foot' + s, 'Foot.' + s; break
            if b.startswith('lowerleg'): key, jt = 'shin' + s, 'LowerLeg.' + s; break
            if b.startswith('upperleg'): key, jt = 'thigh' + s, 'UpperLeg.' + s; break
            if b == 'head': key, jt = 'torso', 'Head'; break
            if b.startswith('neck'): key, jt = 'torso', 'Neck'; break
        if key is None: key, jt = 'torso', 'SPINE'
        grp[i], jn[i] = key, jt
    V = np.zeros_like(r.V); keys = sorted(set(grp.values())); KW = {}
    for k in keys:
        w = r.W[:, [i for i in grp if grp[i] == k]].sum(1); KW[k] = w
        f = torso if k == 'torso' else G[k]
        m = w > 1e-6; V[m] += w[m, None] * f(r.V[m])
    W = np.zeros((len(V), 62))
    for i in grp:
        if jn[i] != 'SPINE': W[:, SK.i[jn[i]]] += r.W[:, i]
    sp = r.W[:, [i for i in grp if jn[i] == 'SPINE']].sum(1)
    W += sp[:, None] * spine_weights(V[:, 1])
    # forearm end follows the game's wrist joint
    for s in 'LR':
        t = np.clip((np.abs(V[:, 0]) - 0.535) / 0.07, 0, 1) * (np.sign(V[:, 0]) == (1 if s == 'L' else -1)); t = t * t * (3 - 2 * t)
        a, b = SK.i['LowerArm.' + s], SK.i['Wrist.' + s]
        W[:, b] += W[:, a] * t; W[:, a] *= 1 - t
    W /= W.sum(1, keepdims=True)
    return V, W, dict(G=G, KW=KW, torso=torso)


def spine_weights(y):
    y = np.asarray(y, float); names = ['Body', 'Hips', 'Abdomen', 'Torso', 'Chest', 'Neck', 'Head']
    c = np.array([0.88, 0.95, 1.08, 1.26, 1.43, 1.545, 1.62])
    out = np.zeros((len(y), 62))
    k = np.clip(np.searchsorted(c, y) - 1, 0, len(c) - 2); t = np.clip((y - c[k]) / (c[k + 1] - c[k]), 0, 1); t = t * t * (3 - 2 * t)
    ids = np.array([SK.i[n] for n in names])
    out[np.arange(len(y)), ids[k]] = 1 - t; out[np.arange(len(y)), ids[k + 1]] += t
    return out


BODY = {  # vid -> MakeHuman shape
    'A': dict(age=0.66, muscle=0.62, weight=0.45, mods={'head/head-rectangular': 0.5, 'chin/chin-bones-incr': 0.5, 'nose/nose-hump-incr': 0.4}),
    'B': dict(age=0.50, muscle=0.55, weight=0.35, mods={'head/head-oval': 0.7, 'nose/nose-scale-vert-decr': 0.4, 'cheek/l-cheek-bones-incr': 0.4, 'cheek/r-cheek-bones-incr': 0.4}),
    'C': dict(age=0.80, muscle=0.75, weight=0.70, mods={'head/head-square': 0.7, 'chin/chin-prominent-incr': 0.5, 'nose/nose-scale-horiz-incr': 0.6, 'nose/nose-flaring-incr': 0.4}),
}
_C = {}


def body(vid):
    if vid not in _C:
        b = BODY[vid]
        r = Rest(asian=b.get('asian', 1.0), age=b['age'], muscle=b['muscle'], weight=b['weight'], mods={k: v for k, v in b['mods'].items() if os.path.exists(f'{MH}/targets/{k}.target')})
        V, W, info = fit(r); _C[vid] = (r, V, W, info)
    return _C[vid]
