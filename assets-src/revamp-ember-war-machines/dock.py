"""Seiro's gangway now lands about level (3 degrees up) on a wall whose parapet stands to 4.37 m, instead of 19.5 degrees down.
Only the Attack clip changes: the swing is scaled and the two hoisting ropes are aimed and stretched to the new corner."""
import sys, json
import numpy as np
from wm import nz, rotm
OLD, NEW = 129.5, 107.0
def qm(q): x, y, z, w = q; return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
def mq(m):
    w = np.sqrt(max(0, 1 + np.trace(m))) / 2
    if w > 1e-3: return np.array([(m[2, 1] - m[1, 2]) / (4 * w), (m[0, 2] - m[2, 0]) / (4 * w), (m[1, 0] - m[0, 1]) / (4 * w), w])
    i = int(np.argmax(np.diag(m))); j, k = (i + 1) % 3, (i + 2) % 3; s = np.sqrt(max(1e-12, 1 + m[i, i] - m[j, j] - m[k, k])) * 2; q = np.zeros(4); q[i] = s / 4; q[j] = (m[j, i] + m[i, j]) / s; q[k] = (m[k, i] + m[i, k]) / s; q[3] = (m[k, j] - m[j, k]) / s; return q
def patch(path):
    b = bytearray(open(path, 'rb').read()); n = int.from_bytes(b[12:16], 'little'); j = json.loads(b[20:20 + n]); base = 28 + n; N = j['nodes']; ix = {x.get('name'): i for i, x in enumerate(N)}; par = {c: i for i, x in enumerate(N) for c in x.get('children', [])}
    def view(a):
        a = j['accessors'][a]; v = j['bufferViews'][a['bufferView']]; k = {'SCALAR': 1, 'VEC3': 3, 'VEC4': 4}[a['type']]; assert a['componentType'] == 5126; return np.frombuffer(b, '<f4', a['count'] * k, base + v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, k)
    def world(i):
        R, t = np.eye(3), np.zeros(3)
        while i is not None: x = N[i]; q = qm(x.get('rotation', [0, 0, 0, 1])); t = q @ t + np.array(x.get('translation', [0, 0, 0.])); R = q @ R; i = par.get(i)
        return R, t
    an = next(a for a in j['animations'] if a['name'] == 'Attack'); ch = {(c['target']['node'], c['target']['path']): an['samplers'][c['sampler']] for c in an['channels']}; get = lambda n, p: view(ch[ix[n], p]['output'])
    Rb, H = world(ix['Bridge']); Rt, _ = world(ix['Top']); q = get('Bridge', 'rotation'); ang = []
    for i in range(len(q)):
        W = Rt @ qm(q[i]) @ Rb.T; ang.append(np.degrees(np.arctan2(W[2, 1] - W[1, 2], W[1, 1] + W[2, 2])))
    ang = np.array(ang); new = ang * NEW / OLD; print('gangway swing: was', ang.max().round(1), 'now', new.max().round(1)); q[:] = [mq(Rt.T @ rotm((1, 0, 0), a) @ Rb) for a in new]
    for i in range(1, len(q)):
        if q[i] @ q[i - 1] < 0: q[i] *= -1
    for s, sx in (('L', 1), ('R', -1)):
        Rr, pul = world(ix[f'Rope.{s}']); from seiro import bw, BW, BL; t = bw((sx * (BW - .04), BL - .12, .1)); tip = np.array([t[0], t[2], -t[1]]); d0 = tip - pul; r = get(f'Rope.{s}', 'rotation'); sc = get(f'Rope.{s}', 'scale'); t0 = view(ch[ix[f'Rope.{s}'], 'rotation']['input']).ravel(); tb = view(ch[ix['Bridge'], 'rotation']['input']).ravel()
        from crew import turn
        def pose(tt): a = np.interp(tt, tb, new); d = H + rotm((1, 0, 0), a) @ (tip - H) - pul; return turn(d0, d), np.linalg.norm(d) / np.linalg.norm(d0)
        r[:] = [mq(Rt.T @ pose(tt)[0] @ Rr) for tt in t0]
        for i in range(1, len(r)):
            if r[i] @ r[i - 1] < 0: r[i] *= -1
        ts = view(ch[ix[f'Rope.{s}'], 'scale']['input']).ravel(); sc[:] = [(1, pose(tt)[1], 1) for tt in ts]
    open(path, 'wb').write(b)
