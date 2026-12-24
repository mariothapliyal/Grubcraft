"""python sling_move.py slingers_lod0.glb : replace Auditor_Shoot in the Grubfolk Slingers with an overhead staff-sling throw.
Same clip name and length; the stone leaves at RELEASE, when the old crossbow kicked. Legs keep the old clip. The hands are solved on to
the staff frame by frame and may turn round it, so nothing leaves the grip. Run after fix_held.py (a build writes the old clip back)."""
import sys, json, struct
import numpy as np
from fix_held import quat, turn
from rig import Rig, accessor
from scipy.interpolate import PchipInterpolator
CLIP, IDLE, RELEASE = 'Auditor_Shoot', 'Auditor_Idle', .29
PR, D = np.array([-.045, 1.150, .125]), np.array([.03, -.20, .98]); D = D / np.linalg.norm(D)       # staff in the bind pose (concord/slingers.py)
#        time   pitch  roll  grip x     y     z    lean  twist
KEYS = [(.000,    0,    0,  None, None, None,     0,    0),
        (.090,   75,  110,  -.120, 1.300, .220,  -6,   10),
        (.180,  150,  180,  -.165, 1.400, .250, -13,   22),
        (.225,  135,  180,  -.150, 1.420, .260,  -6,   12),
        (.290,   58,  180,  -.090, 1.340, .235,  12,  -12),
        (.350,  -14,  180,  -.050, 1.200, .200,  20,  -20),
        (.430,  -26,  100,  -.045, 1.140, .170,  16,  -14),
        (.667,    0,    0,  None, None, None,     0,    0)]


def rot(ax, deg):
    ax = np.asarray(ax, float) / np.linalg.norm(ax); a = np.radians(deg); K = np.array([[0, -ax[2], ax[1]], [ax[2], 0, -ax[0]], [-ax[1], ax[0], 0]]); return np.eye(3) + np.sin(a) * K + (1 - np.cos(a)) * K @ K


def about(p, R): M = np.eye(4); M[:3, :3] = R; M[:3, 3] = p - R @ p; return M


def main(path):
    r = Rig(path); j, i = r.j, r.i; node = {n: r.joints[k] for n, k in i.items()}; kids = {}
    for n in i:
        p = r.par.get(node[n]); kids.setdefault(r.names[r.joints.index(p)] if p in r.joints else None, []).append(n)
    def below(n): return [n] + [m for c in kids.get(n, []) for m in below(c)]
    A = r.clips[CLIP]; T = float(max(accessor(j, r.b, s['input'])[-1, 0] for s in A['samplers'])); M0 = r.pose(CLIP, 0); G0 = M0[i['Weapon']] @ r.ibm[i['Weapon']]; p0 = (G0 @ np.r_[PR, 1])[:3]; d0 = G0[:3, :3] @ D; d0 /= np.linalg.norm(d0)
    K = np.array([[t, a, b, *(p0 if x is None else (x, y, z)), l, w] for t, a, b, x, y, z, l, w in KEYS]); K[-1, 0] = T; f = PchipInterpolator(K[:, 0], K[:, 1:]); ts = np.linspace(0, T, int(round(T * 60)) + 1); out = {}; psi = {'L': 0., 'R': 0.}; worst = 0
    arms = {s: [i[n + s] for n in ('UpperArm.', 'LowerArm.', 'Wrist.')] for s in 'LR'}; moved = ['Abdomen', 'Torso', 'Chest', 'Neck', 'Head', 'Weapon'] + [n + s for s in 'LR' for n in ('UpperArm.', 'LowerArm.', 'Wrist.')]
    for t in ts:
        th, roll, x, y, z, lean, tw = f(t); L = r.pose(CLIP, t / T); N = L.copy()
        up = below('Abdomen'); S = L[i['Abdomen']] @ np.linalg.inv(M0[i['Abdomen']])
        for n in up: N[i[n]] = S @ M0[i[n]]                              # start from the first frame above the belt
        for n in ('Abdomen', 'Torso', 'Chest'):
            q = about(N[i[n]][:3, 3], rot([0, 1, 0], -tw / 3) @ rot([1, 0, 0], lean / 3))
            for m in below(n): N[i[m]] = q @ N[i[m]]
        for n in ('Neck', 'Head'):                                       # eyes stay on the target
            q = about(N[i[n]][:3, 3], rot([1, 0, 0], -lean * .42) @ rot([0, 1, 0], tw * .45))
            for m in below(n): N[i[m]] = q @ N[i[m]]
        P = np.array([x, y, z]); F = np.eye(4); F[:3, :3] = rot([1, 0, 0], -th); d = F[:3, :3] @ d0; F[:3, 3] = P - F[:3, :3] @ p0
        N[i['Weapon']] = about(P, rot(d, roll)) @ F @ M0[i['Weapon']]
        for s in 'LR':
            a, b, c = arms[s]; sh = N[a][:3, 3]; l1 = np.linalg.norm(M0[b][:3, 3] - M0[a][:3, 3]); l2 = np.linalg.norm(M0[c][:3, 3] - M0[b][:3, 3]); fore0 = np.linalg.inv(M0[c][:3, :3]) @ (M0[c][:3, 3] - M0[b][:3, 3]) / l2; best = None
            for g in psi[s] + np.linspace(-40, 40, 41) if t > 0 else [0.]:   # turn the hand round the staff to suit the forearm
                H = about(P, rot(d, g)) @ F @ M0[c]; w = H[:3, 3]; v = w - sh; R_ = np.linalg.norm(v); q = min(R_, (l1 + l2) * .998); v = v / R_; h = np.array([(-.75 if s == 'R' else .55), -.8, -.15]); e0 = M0[b][:3, 3] - M0[a][:3, 3]; k = np.exp(-(th / 25) ** 2); h = h * (1 - k) + k * e0 / np.linalg.norm(e0); h = h - v * (h @ v); h /= np.linalg.norm(h)
                ca = np.clip((l1 ** 2 + q * q - l2 ** 2) / (2 * l1 * q), -1, 1); el = sh + v * l1 * ca + h * l1 * np.sqrt(1 - ca * ca); fd = (w - el) / np.linalg.norm(w - el); cost = -(H[:3, :3] @ fore0 @ fd) + .0004 * abs(g - psi[s]) + 6 * max(0, R_ - q)
                if best is None or cost < best[0]: best = (cost, g, H, el, w, R_ - q)
            cost, psi[s], H, el, w, miss = best; worst = max(worst, miss)
            Ra = turn(N[b][:3, 3] - N[a][:3, 3], el - sh); Nb0 = N[b].copy(); N[a][:3, :3] = Ra @ N[a][:3, :3]; Rb = turn(Ra @ (N[c][:3, 3] - Nb0[:3, 3]), w - el) @ Ra; Hf = Rb @ N[c][:3, :3]; X = H[:3, :3] @ np.linalg.inv(Hf); u = (w - el) / np.linalg.norm(w - el); X = X / np.cbrt(np.linalg.det(X)); side = turn(X @ u, u) @ X; ang = np.degrees(np.arctan2(np.array([side[2, 1] - side[1, 2], side[0, 2] - side[2, 0], side[1, 0] - side[0, 1]]) @ u, np.trace(side) - 1))
            N[b][:3, :3] = rot(u, ang * .5) @ Rb @ N[b][:3, :3]; N[b][:3, 3] = el; N[c] = H
        for n in moved:
            Pm = N[r.joints.index(r.par[node[n]])]; Lm = np.linalg.inv(Pm) @ N[i[n]]; sc = np.linalg.norm(Lm[:3, :3], axis=0); q = quat(Lm[:3, :3] / sc); o = out.setdefault(n, ([], [])); q = -q if o[1] and q @ o[1][-1] < 0 else q; o[0].append(Lm[:3, 3]); o[1].append(q)
    B = bytearray(r.b[:j['buffers'][0]['byteLength']])
    def add(x, typ):
        x = np.ascontiguousarray(x, 'f4'); B.extend(b'\0' * (-len(B) % 4)); j['bufferViews'].append(dict(buffer=0, byteOffset=len(B), byteLength=x.nbytes)); B.extend(x.tobytes()); q = dict(bufferView=len(j['bufferViews']) - 1, componentType=5126, count=len(x), type=typ)
        if typ == 'SCALAR': q['min'], q['max'] = [float(x.min())], [float(x.max())]
        j['accessors'].append(q); return len(j['accessors']) - 1
    ti = add(ts, 'SCALAR')
    for n, (tr, q) in out.items():
        A['channels'] = [x for x in A['channels'] if not (x['target'].get('node') == node[n] and x['target']['path'] in ('translation', 'rotation'))]
        for p_, v, ty in (('translation', tr, 'VEC3'), ('rotation', q, 'VEC4')): A['samplers'].append(dict(input=ti, output=add(np.array(v), ty), interpolation='LINEAR')); A['channels'].append(dict(sampler=len(A['samplers']) - 1, target=dict(node=node[n], path=p_)))
    used = sorted({x['sampler'] for x in A['channels']}); mp = {u: k for k, u in enumerate(used)}; A['samplers'] = [A['samplers'][u] for u in used]
    for x in A['channels']: x['sampler'] = mp[x['sampler']]
    B.extend(b'\0' * (-len(B) % 4)); j['buffers'] = [dict(byteLength=len(B))]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(js) + len(B)) + struct.pack('<I4s', len(js), b'JSON') + js + struct.pack('<I4s', len(B), b'BIN\0') + bytes(B))
    print(f'{CLIP} length {T:.4f}, keys {len(ts)}, release {RELEASE}, hand short of the staff by at most {worst * 100:.1f} cm')


if __name__ == '__main__': main(sys.argv[1])
