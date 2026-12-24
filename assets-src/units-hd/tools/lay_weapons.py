"""python lay_weapons.py ember|yumi|pikes|militia|wardens : corrects the library's deaths and killed halves for what each man holds.
The shared moves were made with a katana or empty hands, so a pike, spear or bow goes through the ground, or stands on end by the corpse.
Here the held thing turns about the hand that holds it: never under the ground, and flat by the time its man lies down. Clip length, strike
timing and every other joint stay as they were. `ember` writes <file>-fixed.glb beside each library file (only Wrist.R changes, plus the
hovering in F_Katana_Blow_2 and 3); the others write foes/<unit>-deaths-fixed.glb, all the shared deaths and killed halves on that unit's rig."""
from check_library import *
import struct
G = .015


def turn(a, b):
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b); v = np.cross(a, b); K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3) + K + K @ K / max(1 + a @ b, 1e-6)


def quats(R):
    out = []
    for m in R:
        K = np.array([[m[0, 0] - m[1, 1] - m[2, 2], 0, 0, 0], [m[0, 1] + m[1, 0], m[1, 1] - m[0, 0] - m[2, 2], 0, 0], [m[0, 2] + m[2, 0], m[1, 2] + m[2, 1], m[2, 2] - m[0, 0] - m[1, 1], 0], [m[2, 1] - m[1, 2], m[0, 2] - m[2, 0], m[1, 0] - m[0, 1], m.trace()]]); q = np.linalg.eigh(K)[1][:, -1]
        out.append(-q if out and q @ out[-1] < 0 else q)
    return np.array(out)


def lift(X, piv, top=None):
    """turn (3x3) about piv that brings the points X above the ground and, if given, below `top`"""
    R = np.eye(3)
    for _ in range(6):
        Y = (X - piv) @ R.T + piv; i = Y[:, 1].argmin(); want = None
        if Y[i, 1] < G: want = G
        elif top is not None:
            i = Y[:, 1].argmax()
            if Y[i, 1] > top: want = top
        if want is None: break
        d = Y[i] - piv; L = np.linalg.norm(d); y = np.clip(want - piv[1], -L * .999, L * .999); h = d * [1, 0, 1]; n = np.linalg.norm(h)
        if n < .02 * L: h, n = np.array([.4, 0, 1.]), 1.077
        e = h / n * np.sqrt(L * L - y * y); e[1] = y; R = turn(d, e) @ R
    return R


def laid(b, f, clip, joint, kind, T):
    m = body(b); c = model(f); W = graft(b, m, c, clip, T); at = {x: i for i, x in enumerate(m.name)}; k = parts(b, m); g = np.where(k == kind)[0]; P = skin(m, W, g); fl = m.floor; P[..., 1] -= fl
    hand = {'Weapon': 'Wrist.R', 'Shield': 'Wrist.L'}.get(joint, joint); hd = np.where(k == ('handR' if hand.endswith('R') else 'handL'))[0]; piv = skin(m, W, hd).mean(1) - [0, fl, 0] if joint in ('Weapon', 'Shield') else W[at[hand], :, :3, 3] - [0, fl, 0]
    lo, hi = P[..., 1].min(1), P[..., 1].max(1)
    if lo.min() > -.10 and hi[-1] < .75: return W, None
    y = W[at['Hips'], :, 1, 3]; fall = np.clip((y[0] - y) / max(y[0] - y[-1], .3), 0, 1); fall = np.maximum.accumulate(fall); s = np.clip((fall - .25) / .6, 0, 1); s = s * s * (3 - 2 * s); flat = .30 if kind == 'weapon' else .55
    R = []
    for i in range(len(T)):
        top = None if s[i] <= 0 else max(flat, piv[i, 1] + .05, G + .06) * s[i] + (1 - s[i]) * max(hi[i], flat); R.append(lift(P[i], piv[i], top))
    q = quats(np.array(R)); q0 = np.tile([0, 0, 0, 1.], (len(q), 1)); p = np.concatenate([q[:1].repeat(3, 0), q, q[-1:].repeat(3, 0)]); q = sum(w * p[i:i + len(q)] for i, w in enumerate((.05, .12, .2, .26, .2, .12, .05))); q /= np.linalg.norm(q, axis=1, keepdims=True)
    for i in range(len(T)):          # smoothing may have let it dip again
        x, y_, z, w = q[i]; S = np.array([[1 - 2 * (y_ * y_ + z * z), 2 * (x * y_ - z * w), 2 * (x * z + y_ * w)], [2 * (x * y_ + z * w), 1 - 2 * (x * x + z * z), 2 * (y_ * z - x * w)], [2 * (x * z - y_ * w), 2 * (y_ * z + x * w), 1 - 2 * (x * x + y_ * y_)]])
        X = (P[i] - piv[i]) @ S.T + piv[i]; S = lift(X, piv[i]) @ S; pw = piv[i] + [0, fl, 0]; X = (P[i] - piv[i]) @ S.T + piv[i]; up = max(0, G - X[:, 1].min()) if joint in ('Weapon', 'Shield') else 0
        A = np.eye(4); A[:3, :3] = S; A[:3, 3] = pw - S @ pw + [0, up, 0]; W[at[joint], i] = A @ W[at[joint], i]
    if joint in ('Weapon', 'Shield'): follow(m, W, at[joint])
    return W, at[joint]


class Out:
    """appends clips or channels to a glb"""
    def __init__(s, path):
        b = open(path, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; s.j = json.loads(b[20:20 + n]); s.b = bytearray(b[28 + n:28 + n + s.j['buffers'][0]['byteLength']])
    def add(s, a, typ):
        a = np.ascontiguousarray(a, '<f4'); s.b.extend(b'\0' * (-len(s.b) % 4)); s.j['bufferViews'].append(dict(buffer=0, byteOffset=len(s.b), byteLength=a.nbytes)); s.b.extend(a.tobytes()); d = dict(bufferView=len(s.j['bufferViews']) - 1, componentType=5126, count=len(a), type=typ)
        if typ == 'SCALAR': d.update(min=[float(a.min())], max=[float(a.max())])
        s.j['accessors'].append(d); return len(s.j['accessors']) - 1
    def key(s, A, node, path, ti, v):
        A['samplers'].append(dict(input=ti, output=s.add(v, 'VEC4' if path == 'rotation' else 'VEC3'), interpolation='LINEAR')); c = [c for c in A['channels'] if c['target'].get('node') == node and c['target']['path'] == path]
        if c: c[0]['sampler'] = len(A['samplers']) - 1
        else: A['channels'].append(dict(sampler=len(A['samplers']) - 1, target=dict(node=node, path=path)))
    def save(s, path):
        s.b.extend(b'\0' * (-len(s.b) % 4)); s.j['buffers'] = [dict(byteLength=len(s.b))]; t = json.dumps(s.j, separators=(',', ':')).encode(); t += b' ' * (-len(t) % 4)
        with open(path, 'wb') as h: h.write(struct.pack('<III', 0x46546C67, 2, 28 + len(t) + len(s.b)) + struct.pack('<II', len(t), 0x4E4F534A) + t + struct.pack('<II', len(s.b), 0x004E4942) + bytes(s.b))


def local(m, W, i): p = m.par.get(i); return (np.linalg.inv(W[p]) @ W[i]) if p is not None else W[i]
def grid_t(c, clip): e = float(c.times(clip)[-1]); return np.linspace(0, e, int(round(e * 30)) + 1)
DEATHS = r'_Killed$|^F_Death_(Back|Knees|Crumple)$'
SRC = VICTIMS + ['ember-men-reactions-1']


def src(f): return E + ('ember-men-moves-2-fixed' if f == 'ember-men-moves-2' else f) + '.glb'


def ember():
    for f in SRC + ['ember-men-finishers-1']:
        p = src(f); c = model(p); o = Out(p); n = 0; at = {x: i for i, x in enumerate(c.name)}
        for A in o.j['animations']:
            clip = A['name']
            if re.search(DEATHS + '|Death_[AB]$', clip) and not re.search('Shield1_Death', clip):
                T = grid_t(c, clip); W, k = laid('yari' if 'Katana_Death' not in clip else 'samurai', p, clip, 'Wrist.R', 'weapon', T)
                if k is not None: b = 'yari' if 'Katana_Death' not in clip else 'samurai'; L = local(body(b), W, k)[:, :3, :3]; o.key(A, at['Wrist.R'], 'rotation', o.add(T, 'SCALAR'), quats(L / np.linalg.norm(L, axis=1, keepdims=True))); n += 1
            if clip in ('F_Katana_Blow_2', 'F_Katana_Blow_3'):
                T = grid_t(c, clip); m = body('samurai'); parts('samurai', m); P = skin(m, graft('samurai', m, c, clip, T)); h = np.maximum(low(P, np.ones(len(m.P), bool), .003) - m.floor - .01, 0); q = np.r_[[h[0]] * 3, h, [h[-1]] * 3]; h = np.convolve(q, np.ones(7) / 7, 'valid'); r = at['Body'] if 'Body' in at else at['Root']; done = 0
                for nm in ('Body', 'Foot.L', 'Foot.R', 'PT.L', 'PT.R'):       # the feet are not under the body on this rig
                    i = at[nm]; W = c.world(clip, T); W[i][:, 1, 3] -= h; L = local(c, W, i)[:, :3, 3]; o.key(A, i, 'translation', o.add(T, 'SCALAR'), L)
                n += 1; print(clip, 'set down by up to', round(float(h.max()), 3))
        if n: q = E + f + '-fixed.glb'; o.save(q); print(n, 'clips changed ->', os.path.basename(q))


def unit(b, joints):
    d = BODY[b][0]; o = Out(f'{S}revamp/{d}/{os.path.basename(d)}_lod3.glb'); m = body(b); at = {x.get('name'): i for i, x in enumerate(o.j['nodes'])}; o.j['animations'] = []; n = 0
    for k in ('images', 'textures', 'materials', 'samplers'): o.j.pop(k, None)
    for x in o.j['meshes']:
        for p in x['primitives']: p.pop('material', None)
    for f in SRC:
        c = model(src(f))
        for clip in c.clips:
            if not re.search(DEATHS + ('|Shield1_Death' if b == 'wardens' else ''), clip): continue
            T = grid_t(c, clip); W = None
            for joint, kind in joints:
                w, k = laid(b, src(f), clip, joint, kind, T); W = w if W is None else W
                if k is not None: W[k] = w[k]; follow(m, W, k) if joint in ('Weapon', 'Shield') else None; n += 1
            A = dict(name=clip, samplers=[], channels=[]); ti = o.add(T, 'SCALAR')
            for i in m.order:
                if m.name[i] not in at or i not in m.jo: continue
                Q = local(m, W, i); sc = np.linalg.norm(Q[:, :3, :3], axis=1); o.key(A, at[m.name[i]], 'translation', ti, Q[:, :3, 3]); o.key(A, at[m.name[i]], 'rotation', ti, quats(Q[:, :3, :3] / sc[:, None]))
            o.j['animations'].append(A)
    q = f'{L}foes/{os.path.basename(d)}-deaths-fixed.glb'; o.save(q); print(b, len(o.j['animations']), 'clips,', n, 'held things laid down ->', q)


if __name__ == '__main__':
    J = {'yumi': [('Wrist.L', 'weapon')], 'pikes': [('Weapon', 'weapon')], 'militia': [('Weapon', 'weapon'), ('Shield', 'shield')], 'wardens': [('Weapon', 'weapon'), ('Shield', 'shield')]}
    for a in sys.argv[1:]: ember() if a == 'ember' else unit(a, J[a])
