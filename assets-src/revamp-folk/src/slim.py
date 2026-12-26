"""Give the hamlet people a man's build: today's chunky bodies (a head a quarter of the height) narrowed, their heads and arms brought to size.
slim.py IN_DIR OUT_DIR NAME...: rewrites every level's glb; the maps and the triangles stay as they are."""
import json, struct, sys, os, shutil
import numpy as np
SIDE = {'folk-farmer': .60, 'folk-porter': .61, 'folk-child': .64}
HEAD = {'folk-farmer': .50, 'folk-porter': .50, 'folk-child': .52}
ARM = .87          # their arms' length against today's
KIND = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}; WIDE = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}

def load(p):
    b = open(p, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; return json.loads(b[20:20 + n]), bytearray(b[28 + n:])
def save(p, j, d):
    j['buffers'][0]['byteLength'] = len(d)
    s = json.dumps(j, separators=(',', ':')).encode(); s += b' ' * (-len(s) % 4); d = bytes(d) + b'\0' * (-len(d) % 4)
    open(p, 'wb').write(struct.pack('<4sII', b'glTF', 2, 28 + len(s) + len(d)) + struct.pack('<I4s', len(s), b'JSON') + s + struct.pack('<I4s', len(d), b'BIN\0') + d)
def view(j, d, i):
    a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; t = KIND[a['componentType']]; w = WIDE[a['type']]; st = v.get('byteStride') or w * np.dtype(t).itemsize
    return np.ndarray((a['count'], w), t, d, v.get('byteOffset', 0) + a.get('byteOffset', 0), (st, np.dtype(t).itemsize))
def own(j, d, sm):
    """the sampler's values, in a place no other move shares"""
    v = view(j, d, sm['output']).copy(); d += b'\0' * (-len(d) % 4); j['bufferViews'].append(dict(buffer=0, byteOffset=len(d), byteLength=v.nbytes)); d += v.tobytes(); a = dict(j['accessors'][sm['output']], bufferView=len(j['bufferViews']) - 1); a.pop('byteOffset', None); j['accessors'].append(a); sm['output'] = len(j['accessors']) - 1
def quat(q):
    x, y, z, w = q; return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
def toquat(m):
    k = np.array([[m[0, 0] - m[1, 1] - m[2, 2], 0, 0, 0], [m[0, 1] + m[1, 0], m[1, 1] - m[0, 0] - m[2, 2], 0, 0], [m[0, 2] + m[2, 0], m[1, 2] + m[2, 1], m[2, 2] - m[0, 0] - m[1, 1], 0], [m[2, 1] - m[1, 2], m[0, 2] - m[2, 0], m[1, 0] - m[0, 1], m.trace()]]) / 3; w, v = np.linalg.eigh(k); q = v[:, -1]; return q if q[3] >= 0 else -q
nz = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)
def between(a, b):
    a, b = nz(a), nz(b); v = np.cross(a, b); c = a @ b; K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3) + K + K @ K / (1 + c)

def slim(src, dst, name):
    j, d = load(src); s, h = SIDE[name], HEAD[name]; nodes = j['nodes']; sk = j['skins'][0]; J = sk['joints']; names = [nodes[i]['name'] for i in J]; ib = view(j, d, sk['inverseBindMatrices'])
    G = {n: np.linalg.inv(ib[k].reshape(4, 4).T.astype(float)) for k, n in enumerate(names)}; at = {n: g[:3, 3].copy() for n, g in G.items()}
    neck, head, arm = at['Neck'], at['Head'], at['Arm.L.U'][1]; hy = neck[1] + (head[1] - neck[1]) * .6; S = np.array([s, 1, s])
    def body(p): return p * S
    def necks(p): q = p * S; q[..., 1] = np.where(p[..., 1] > neck[1], neck[1] + (p[..., 1] - neck[1]) * .6, p[..., 1]); return q
    def arms(p): q = p * S; q[..., 1] = arm + (p[..., 1] - arm) * ARM; return q
    def heads(p): return (p - head) * h + [head[0] * s, hy, head[2] * s]
    way = lambda n: heads if n == 'Head' else necks if n == 'Neck' else arms if n.startswith('Arm') else body
    sc = lambda n: np.full(3, h) if n == 'Head' else S * [1, .6, 1] if n == 'Neck' else S * [1, ARM, 1] if n.startswith('Arm') else S
    prim = j['meshes'][next(n for n in nodes if 'mesh' in n and 'skin' in n)['mesh']]['primitives']
    for p in prim:
        a = p['attributes']; P, N = view(j, d, a['POSITION']), view(j, d, a['NORMAL']); W = view(j, d, a['WEIGHTS_0']).astype(float); W = W / W.sum(1, keepdims=True); I = view(j, d, a['JOINTS_0']); o = P.astype(float); out = 0 * o; sca = 0 * o
        for k, n in enumerate(names):
            w = (W * (I == k)).sum(1)[:, None]; out += w * way(n)(o); sca += w * sc(n)
        P[:] = out; N[:] = nz(N / sca)
        if 'TANGENT' in a: T = view(j, d, a['TANGENT']); t = T[:, :3] * sca; T[:, :3] = nz(t - N * (t * N).sum(1, keepdims=True))
        A = j['accessors'][a['POSITION']]; A['min'], A['max'] = P.min(0).tolist(), P.max(0).tolist()
    new = {n: way(n)(at[n][None])[0] for n in names}; up = {c: i for i, n in enumerate(nodes) for c in n.get('children', [])}
    for k, n in enumerate(names):
        g = G[n].copy(); g[:3, 3] = new[n]; ib[k] = np.linalg.inv(g).T.reshape(16); par = nodes[up[J[k]]].get('name')
        if par in G: nodes[J[k]]['translation'] = (G[par][:3, :3].T @ (new[n] - new[par])).tolist()
    # moves: joints keep their turns; a joint that is moved too keeps its place against its new one
    for an in j.get('animations', []):
        ch = {(c['target']['node'], c['target']['path']): an['samplers'][c['sampler']] for c in an['channels']}
        for sm in ch.values(): own(j, d, sm)
        for (node, path), sm in ch.items():
            n = nodes[node].get('name')
            if path == 'translation' and n in G and nodes[up[node]].get('name') in G:
                par = nodes[up[node]]['name']; v = view(j, d, sm['output']); r = G[par][:3, :3]; v[:] = v + (r.T @ ((new[n] - new[par]) - (at[n] - at[par])))
        if name != 'folk-porter': continue
        # his hands stay on the straps (and his brow): the arms reach again for where they held them
        for sd in 'LR':
            U, L = J[names.index(f'Arm.{sd}.U')], J[names.index(f'Arm.{sd}.L')]; qu, ql = view(j, d, ch[U, 'rotation']['output']), view(j, d, ch[L, 'rotation']['output']); assert len(qu) == len(ql)
            Rs, Ru, Rl = G['Spine'][:3, :3], G[f'Arm.{sd}.U'][:3, :3], G[f'Arm.{sd}.L'][:3, :3]; a0, a1 = at[f'Arm.{sd}.U'], at[f'Arm.{sd}.L']; wr0 = np.array([a1[0] * 1.075, a0[1] - .365, .018]); n0, n1 = new[f'Arm.{sd}.U'], new[f'Arm.{sd}.L']; wr1 = arms(wr0[None])[0]
            for i in range(len(qu)):
                gu = Rs @ quat(qu[i]); gl = gu @ quat(ql[i]); du, dl = gu @ Ru.T, gl @ Rl.T; el = a0 + du @ (a1 - a0); w = el + dl @ (wr0 - a1)
                f = np.clip((w[1] - neck[1]) / .1, 0, 1); to = body(w[None])[0] * (1 - f) + heads(w[None])[0] * f; pole = du @ (a1 - a0) - (w - a0) * ((du @ (a1 - a0)) @ (w - a0)) / ((w - a0) @ (w - a0)); r, l1, l2 = to - n0, np.linalg.norm(n1 - n0), np.linalg.norm(wr1 - n1); m = np.clip(np.linalg.norm(r), abs(l1 - l2) * 1.02, (l1 + l2) * .995); u = nz(r); c = (l1 * l1 + m * m - l2 * l2) / (2 * l1 * m); pp = nz(pole - u * (u @ pole)); nu = u * c + pp * np.sqrt(max(0, 1 - c * c)); nl = nz(u * m - nu * l1)
                Du = between(n1 - n0, nu); Dl = between(dl @ (wr1 - n1), nl) @ dl; gu2, gl2 = Du @ Ru, Dl @ Rl; qu[i], ql[i] = toquat(Rs.T @ gu2), toquat(gu2.T @ gl2)
    save(dst, j, d); q = view(j, d, prim[0]['attributes']['POSITION']); print(name, os.path.basename(dst), 'height %.3f' % np.ptp(q[:, 1]), 'crown', q.max(0).round(3), q.min(0).round(3))

if __name__ == '__main__':
    a, b = sys.argv[1:3]
    for n in sys.argv[3:]:
        os.makedirs(f'{b}/{n}', exist_ok=True)
        for f in os.listdir(f'{a}/{n}'):
            if f.endswith('.glb'): slim(f'{a}/{n}/{f}', f'{b}/{n}/{f}', n)
            else: shutil.copy(f'{a}/{n}/{f}', f'{b}/{n}/{f}')
