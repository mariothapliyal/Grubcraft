"""The BodyParts3D skeleton (CC BY 4.0) laid on the Concord's human rig: every bone moved, turned and stretched onto
the game's joints, fists closed round a shaft where the clips hold one, and teeth added. pieces(rig, ...) -> list of dicts."""
import os
import numpy as np
from geo import *
NPZ = os.environ.get('BONES', '/mnt/project-files/assets-src/revamp/concord/_shared/bones.npz')
_B = None


def B():
    global _B
    if _B is None: z = np.load(NPZ); _B = {k[:-2]: (z[k].astype(float), z[k[:-1] + 'F']) for k in z.files if k.endswith('|V') and '#' not in k}
    return _B


def seg(h, t, H, T, R=None, wid=1.0):
    h, t, H, T = (np.asarray(q, float) for q in (h, t, H, T)); d, D = t - h, T - H; L, LL = np.linalg.norm(d), np.linalg.norm(D); a = d / L
    def between(a, b):
        a, b = nz(a), nz(b); v = np.cross(a, b); c = np.dot(a, b); K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3) + K + K @ K / (1 + c)
    R0 = between(d, D) if R is None else between(R @ d, D) @ R
    M = R0 @ (wid * np.eye(3) + (LL / L - wid) * np.outer(a, a)); f = lambda x: (x - h) @ M.T + H; f.R = R0; return f


SKULL = ['Frontal bone', 'Occipital bone', 'Sphenoid bone', 'Ethmoid', 'Vomer'] + [f'{s} {b}' for s in ('Left', 'Right') for b in ('parietal bone', 'temporal bone', 'zygomatic bone', 'nasal bone', 'maxilla', 'lacrimal bone', 'palatine bone')]
TY = ([.70, .752, .82, .93, 1.04, 1.177, 1.345, 1.47, 1.8], [.825, .880, .955, 1.06, 1.145, 1.255, 1.455, 1.565, 1.895])


def torso(V):
    y = np.interp(V[:, 1], *TY); sx = np.interp(V[:, 1], [.8, .95, 1.05, 1.3], [1.18, 1.18, 1.12, 1.15]); return np.stack([V[:, 0] * sx, y, (V[:, 2] - .07) * 1.12 + np.interp(V[:, 1], [.82, 1.1, 1.47], [.048, .030, .046])], 1)


SK = 1.24  # skull scale


def skull_at(V, s=SK): return (V - [0, 1.478, .062]) * [s, s, s] + [0, 1.562, .040]


def teeth(up=True, s=SK):
    b = B(); V = np.concatenate([b['Left maxilla'][0], b['Right maxilla'][0]]) if up else b['Mandible'][0]; c = np.array([0, 0, .128]); out = []
    A = np.arctan2(V[:, 0], V[:, 2] - c[2]); r = np.hypot(V[:, 0], V[:, 2] - c[2])
    for k in range(14):
        a = (k - 6.5) * .19; near = (np.abs(A - a) < .09) & (r > .018)
        if up: near &= V[:, 1] < 1.482
        else: near &= V[:, 1] > np.interp(abs(a), [0, 1.3], [1.434, 1.444])
        if not near.any(): continue
        Q = V[near]; q = Q[Q[:, 1] < Q[:, 1].min() + .004] if up else Q[Q[:, 1] > Q[:, 1].max() - .004]; p = np.median(q, 0)
        n = nz([np.sin(a), 0, np.cos(a)]); t = np.array([n[2], 0, -n[0]]); ak = abs(k - 6.5); w, d, h = (.0042, .0030, .0085) if ak < 2 else ((.0038, .0040, .0095) if ak < 3 else (.0044, .0048, .0068))
        sg = -1 if up else 1; R = []
        for f, ww, dd in ((-.5, .75, .9), (.1, 1.0, 1.0), (.65, 1.05, .85), (1.0, .85, .45)):
            e = np.linspace(0, 2 * np.pi, 8, endpoint=False) + .39; R.append(p + np.array([0, sg * f * h, 0]) + (np.cos(e) * w * ww * 1.05)[:, None] * t + (np.sin(e) * d * dd)[:, None] * n)
        if up and k in (3,) or not up and k in (9,): continue      # a missing tooth each
        out.append(loft(R))
    return join(*out)


def hand_frame(s):
    b = B(); S = {'L': 'Left', 'R': 'Right'}[s]; l_ = S.lower(); mc = lambda n: b[f'{S} {n} metacarpal bone'][0]
    lo = lambda V: V[V[:, 1] < V[:, 1].min() + .006].mean(0); hi = lambda V: V[V[:, 1] > V[:, 1].max() - .006].mean(0)
    w = b[f'{S} lunate'][0].mean(0) + [0, .006, 0]; k = lo(mc('third')); f = nz(k - w); l = lo(mc('second')) - lo(mc('fifth')); l = nz(l - f * np.dot(l, f)); u = np.cross(l, f) if s == 'L' else np.cross(f, l)
    return w, np.stack([f, l, u], 1), k      # fingers, towards the thumb, back of the hand


def hand(s, W, F, scale=1.0, curl=(62, 88, 52), thumb=(28, 38, 30), spread=0.0, r=.02):
    """hand bones; W = where the wrist sits, F = columns (fingers, thumb side, back of hand) in the rig's bind space"""
    b = B(); S = {'L': 'Left', 'R': 'Right'}[s]; l_ = S.lower(); w, F0, _ = hand_frame(s); out = []
    loc = lambda V: (V - w) @ F0; lh = 1 if s == 'L' else -1      # local: x fingers, y thumb side, z back
    for n in ('scaphoid', 'lunate', 'triquetral', 'pisiform', 'trapezium', 'trapezoid', 'capitate', 'hamate'): out.append((n, loc(b[f'{S} {n}'][0]), b[f'{S} {n}'][1]))
    for q, (mc, nm) in enumerate((('second', 'index finger'), ('third', 'middle finger'), ('fourth', 'ring finger'), ('fifth', 'little finger'))):
        V, Fc = b[f'{S} {mc} metacarpal bone']; out.append((mc, loc(V), Fc)); piv = None; M = np.eye(3); T = np.zeros(3)
        for j, ph in enumerate(('Proximal', 'Middle', 'Distal')):
            V, Fc = b[f'{ph} phalanx of {l_} {nm}']; V = loc(V); ax_ = V[V[:, 0] < V[:, 0].min() + .005].mean(0) if j == 0 else None
            if j == 0: p0 = V[V[:, 0] < V[:, 0].min() + .005].mean(0)
            else:
                d = V.mean(0) - prev.mean(0); p0 = V[np.argsort(V @ nz(d))[:max(4, len(V) // 12)]].mean(0)
            tip0 = V.mean(0) - p0; now = np.degrees(np.arctan2(-tip0[2], tip0[0]))     # curl the finger already has
            tgt = sum(curl[:j + 1]) + q * 3 * (j == 0); p1 = M @ p0 + T; M = aa((0, 1, 0), tgt - now); T = p1 - M @ p0
            out.append((ph + nm, V @ M.T + T, Fc)); prev = V
    V, Fc = b[f'{S} first metacarpal bone']; V = loc(V); p0 = V[V[:, 0] < V[:, 0].min() + .006].mean(0); M = aa((1, 0, 0), -thumb[0]) @ aa((0, 0, 1), -10); T = p0 - M @ p0; out.append(('thumb', V @ M.T + T, Fc))
    for j, ph in enumerate(('Proximal', 'Distal')):
        V, Fc = b[f'{ph} phalanx of {l_} thumb']; V = loc(V); d = nz(V.mean(0) - p0); p1 = V[np.argsort(V @ d)[:max(4, len(V) // 12)]].mean(0); q1 = M @ p1 + T; M = aa((0, 0, 1), -thumb[j + 1]) @ aa((0, 1, 0), thumb[j + 1] * .35) @ M; T = q1 - M @ p1; out.append((ph + 'thumb', V @ M.T + T, Fc))
    return [(n, (V * scale) @ F.T + W, f) for n, V, f in out]


def grip(rig, s, bone, p, d, clip, u=0.0, a=.082, b=.036, scale=1.02, thumb=1):
    """Close a hand round a line fixed to `bone` (bind space point p, direction d) as a clip holds it. Returns the wrist
    point and hand frame in the wrist's bind space, and where that wrist point is in the forearm's bind space, so the
    forearm ends exactly at the hand. thumb=-1 points the thumb against d."""
    M = rig.pose(clip, u) @ rig.ibm; iw = np.linalg.inv(M[rig.i['Wrist.' + s]]); la = M[rig.i['LowerArm.' + s]]; mul = lambda A, q: (A @ [*q, 1])[:3]
    T = iw @ M[rig.i[bone]]; Q = mul(T, p); l = nz(T[:3, :3] @ np.asarray(d, float)) * thumb; w = rig.P['Wrist.' + s]; e = mul(iw @ la, rig.P['LowerArm.' + s]); Q = Q + l * np.dot(w - Q, l)
    f = nz(Q - e); f = nz(f - l * np.dot(f, l)); u_ = np.cross(l, f) if s == 'L' else np.cross(f, l)
    t = np.arctan2(b, a); f, u_ = f * np.cos(t) + u_ * np.sin(t), u_ * np.cos(t) - f * np.sin(t)      # turn so the palm, not the wrist, meets the shaft
    W = Q - f * a * scale + u_ * b * scale; Fa = mul(np.linalg.inv(la) @ np.linalg.inv(iw), W)
    if not hasattr(rig, 'holds'): rig.holds = {}
    rig.holds[s] = dict(W=W, Fa=Fa, d=nz(np.asarray(d, float)), p=np.asarray(p, float), bone=bone, clip=clip, u=u); return W, np.stack([f, l, u_], 1), Fa


def pieces(rig, grips=None, legs=True, arms=True, ribs=True, head=True, jaw=6, tri=1.0, rel=None):
    """grips: {'L': grip(...)}; missing hands hang half open"""
    b = B(); P = rig.P; out = []; grips = grips or {}
    def add(n, V, F, bone, t, g2=None, g3=None): out.append(dict(name=n, V=V, F=[tuple(f) for f in F], bone=bone, tri=int(t * tri), g2=g2, g3=g3))
    if head:
        V, F = join(*[b[n] for n in SKULL]); add('Skull', skull_at(V), F, 'Head', 2600, None, ('skull', 'hull', 40))
        R = rx(jaw); piv = np.array([0, 1.497, .082]); jw = lambda V: skull_at((V - piv) @ R.T + piv - [0, .002, 0]); V, F = b['Mandible']; add('Jaw', jw(V), F, 'Head', 620, None, ('skull', 'hull', 40))
        V, F = teeth(True); add('TeethUp', skull_at(V), F, 'Head', 330, ('drop',), ('drop',)); V, F = teeth(False); add('TeethLow', jw(V), F, 'Head', 330, ('drop',), ('drop',))
    for n, (V, F) in b.items():
        if 'vertebra' in n and 'disk' not in n or n in ('Atlas', 'Axis') or (n.startswith('Intervertebral') and ('lumbar' in n or 'th' in n)):
            y = V[:, 1].mean(); W = torso(V); bone = 'Neck' if y > 1.37 else ('Chest' if y > 1.30 else ('Torso' if y > 1.08 else 'Abdomen')); add(n, W, F, bone, 60 if 'disk' in n else 110, ('spine' + bone, 'prism', 5), ('spine', 'prism', 3))
    if ribs:
        for n, (V, F) in b.items():
            if n.endswith(' rib') or 'costal cartilage' in n: add(n, torso(V), F, 'Torso', 130 if n.endswith('rib') else 40, (n, 'bent', 3) if n.endswith('rib') and 'eleventh' not in n and 'twelfth' not in n and 'first' not in n else ('drop',), ('ribs', 'hull', 36))
        V, F = join(b['Manubrium'], b['Body of sternum'], b['Xiphoid process']); add('Sternum', torso(V), F, 'Torso', 200, None, ('ribs', 'hull', 36))
        for s, S in (('L', 'Left'), ('R', 'Right')):
            add(S + ' clavicle', torso(b[S + ' clavicle'][0]), b[S + ' clavicle'][1], 'Shoulder.' + s, 90, None, ('drop',)); add(S + ' scapula', torso(b[S + ' scapula'][0]), b[S + ' scapula'][1], 'Shoulder.' + s, 260, None, ('drop',))
    V, F = join(b['Left hip bone'], b['Right hip bone'], b['Sacrum']); add('Pelvis', torso(V), F, 'Hips', 900, None, ('pelvis', 'hull', 20))
    for s, S in (('L', 'Left'), ('R', 'Right')):
        sx = 1 if s == 'L' else -1
        if arms:
            Sh, El = P['UpperArm.' + s] + [sx * .010, -.012, -.012], P['LowerArm.' + s].copy(); w0, F0, _ = hand_frame(s); scale = 1.02
            if s in grips: Wr, Fh, Fa = grips[s]; cu, th = (35, 78, 74), (58, 40, 42)
            else: Fh = np.stack([nz([sx * 1, -.08, 0]), nz([0, 0, 1.]), np.array([0, 1., 0])], 1); Wr = P['Wrist.' + s] + [-sx * .015, 0, 0]; Fa = Wr; cu, th = (24, 34, 22), (12, 15, 15)
            V, F = b[S + ' humerus']; h, e = V[V[:, 1] > V[:, 1].max() - .03].mean(0), V[V[:, 1] < V[:, 1].min() + .012].mean(0); m = seg(h, e, Sh, El, wid=.92); add('Humerus' + s, m(V), F, 'UpperArm.' + s, 240, None, (f'ua{s}', 'prism', 3))
            Vu, Fu = b[S + ' ulna']; Vr, Fr = b[S + ' radius']; e0 = (Vu[Vu[:, 1] > Vu[:, 1].max() - .025].mean(0) + Vr[Vr[:, 1] > Vr[:, 1].max() - .01].mean(0)) / 2
            R0 = (Fh @ F0.T) if s not in grips else None; fa = seg(e0, w0, El, Fa, R=R0, wid=1.0); V, F = join((Vu, Fu), (Vr, Fr)); add('Forearm' + s, fa(V), F, 'LowerArm.' + s, 260, None, (f'la{s}', 'prism', 3))
            for n, V, F in hand(s, Wr, Fh, scale, cu, th): add(f'Hand{s} {n}', V, F, 'Wrist.' + s, 44 if len(F) > 420 or 'phalanx' in n.lower() or 'Prox' in n or 'Mid' in n or 'Dist' in n else 28, (f'hand{s}', 'hull', 40), (f'hand{s}', 'hull', 10))
        if legs:
            Hp, Kn = np.array([sx * .094, .955, .048]), np.array([sx * .119, .528, .052]); An = np.array([sx * .121, .088, .024])
            V, F = b[S + ' femur']; top = V[V[:, 1] > V[:, 1].max() - .035]; h = top[np.abs(top[:, 0]) < np.abs(top[:, 0]).min() + .03].mean(0); k = V[V[:, 1] < V[:, 1].min() + .02].mean(0); add('Femur' + s, seg(h, k, Hp, Kn, wid=1.12)(V), F, 'UpperLeg.' + s, 300, None, (f'ul{s}', 'prism', 3))
            Vt, Ft = b[S + ' tibia']; Vf, Ff = b[S + ' fibula']; k = Vt[Vt[:, 1] > Vt[:, 1].max() - .015].mean(0); a = Vt[Vt[:, 1] < Vt[:, 1].min() + .012].mean(0); sh = seg(k, a, Kn - [0, .012, 0], An, wid=1.12)
            V, F = join((Vt, Ft), (Vf, Ff)); add('Shin' + s, sh(V), F, 'LowerLeg.' + s, 320, None, (f'll{s}', 'prism', 3)); V, F = b[S + ' patella']; add('Patella' + s, sh(V) + [0, .006, .008], F, 'LowerLeg.' + s, 40, ('drop',), ('drop',))
            c = b[S + ' talus'][0].mean(0); toe = b[f'Distal phalanx of {S.lower()} second toe'][0].mean(0); d = toe - c; ang = np.degrees(np.arctan2(d[0], d[2])); R = ry(sx * 5 - ang); mf = lambda V: ((V - [c[0], -.0705, c[2] - .03]) @ R.T) * 1.13 + [An[0], .004, An[2] - .030]
            ft = [n for n in b if (n.startswith(S) and any(q in n for q in ('talus', 'calcaneus', 'cuboid', 'cuneiform', 'metatarsal'))) or (S.lower() in n and ('toe' in n or 'Navicular' in n))]
            for n in ft: add('Foot ' + n, mf(b[n][0]), b[n][1], 'Foot.' + s, 110 if 'calc' in n or 'talus' in n else (44 if 'metatarsal' in n else 24), (f'foot{s}', 'hull', 40), (f'foot{s}', 'hull', 12))
    return out
