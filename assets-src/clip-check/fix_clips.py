"""Lifts a finished model's body out of the ground (and, with --down, sets it back on it) in the clips the game plays.
    python fix_clips.py MODEL_FOLDER... [--down] [--dry]      changes <model>_lod0..3.glb in place; run it again after a rebuild
Only the height of the skeleton's root changes, by one smooth curve measured on lod0 and used at every level, so clip
length, strike timing and poses stay as they were. Up to PRESS of the body's points may stay pressed into the soil."""
import json, os, struct, sys
import numpy as np
from check_clips import Model, kind, lowest, find, game_clips
PRESS, SOIL, WORTH = .06, .04, .10
def curve(m, clip, down):
    T = np.linspace(0, m.times(clip)[-1], max(3, int(round(m.times(clip)[-1] * 24)) + 1)); Y = m.skin(clip, T)[..., 1] - m.floor
    b = np.array([kind(n) for n in m.dom]) == 'body'; z = np.quantile(Y[:, b], PRESS, axis=1); up = np.maximum(-SOIL - z, 0)
    if down and not clip.lower().startswith(('die', 'death')): up -= np.where(up > 0, 0, np.maximum(lowest(Y[..., None].repeat(2, -1), m.dom) - .02, 0))
    if np.abs(up).max() < WORTH: return None
    if down: w = up
    else: w = np.array([up[max(0, i - 2):i + 3].max() for i in range(len(up))])      # never less than needed after smoothing
    p = np.r_[[w[0]] * 2, w, [w[-1]] * 2]; w = np.convolve(p, [.1, .2, .4, .2, .1], 'valid')
    if m.loops(clip): w[-1] = w[0] = (w[0] + w[-1]) / 2
    elif not down: w[0] = up[0]
    return T, w
def loops(m, clip):
    a, b = m.skin(clip, np.array([0, m.times(clip)[-1]])); return np.abs(a - b).max() < .02
Model.loops = loops
def apply(path, curves):
    m = Model(path); curves = {c: v for c, v in curves.items() if c in m.clips}       # far levels borrow lod0's clips
    if not curves: return
    j = m.j; J = j['skins'][0]['joints']; root = [i for i in J if m.par.get(i) not in J]; blob = bytearray(m.b[m.base:])
    assert len(root) == 1, 'one root bone expected'
    root = root[0]; par = np.eye(4) if root not in m.par else m.world(None, np.zeros(1))[m.par[root], 0]; inv = np.linalg.inv(par[:3, :3])
    def add(a, typ):
        while len(blob) % 4: blob.append(0)
        a = np.asarray(a, '<f4'); j['bufferViews'].append(dict(buffer=0, byteOffset=len(blob), byteLength=a.nbytes)); blob.extend(a.tobytes()); d = dict(bufferView=len(j['bufferViews']) - 1, componentType=5126, count=len(a), type=typ)
        if typ == 'SCALAR': d.update(min=[float(a.min())], max=[float(a.max())])
        j['accessors'].append(d); return len(j['accessors']) - 1
    for clip, (T, w) in curves.items():
        A = m.clips[clip]; ch = [c for c in A['channels'] if c['target'].get('node') == root and c['target']['path'] == 'translation']
        v = np.tile(np.array(j['nodes'][root].get('translation', (0, 0, 0)), float), (len(T), 1))
        if ch: s = A['samplers'][ch[0]['sampler']]; assert s.get('interpolation', 'LINEAR') == 'LINEAR'; t, o = m.arr(s['input']).ravel(), m.arr(s['output']); T2 = np.unique(np.r_[T, t].round(5)); v = np.stack([np.interp(T2, t, o[:, k]) for k in range(3)], 1)
        else: T2 = T
        v = v + np.interp(T2, T, w)[:, None] * inv[:, 1]; A['samplers'].append(dict(input=add(T2, 'SCALAR'), output=add(v, 'VEC3'), interpolation='LINEAR')); k = len(A['samplers']) - 1
        if ch: ch[0]['sampler'] = k
        else: A['channels'].append(dict(sampler=k, target=dict(node=root, path='translation')))
    while len(blob) % 4: blob.append(0)
    j['buffers'][0]['byteLength'] = len(blob); t = json.dumps(j, separators=(',', ':')).encode(); t += b' ' * (-len(t) % 4)
    out = struct.pack('<III', 0x46546C67, 2, 28 + len(t) + len(blob)) + struct.pack('<II', len(t), 0x4E4F534A) + t + struct.pack('<II', len(blob), 0x004E4942) + bytes(blob)
    with open(path, 'wb') as h: h.write(out)
if __name__ == '__main__':
    for d in [a for a in sys.argv[1:] if not a.startswith('--')]:
        for f in find(d):
            m = Model(f); m.floor = m.skin(None, np.zeros(1))[0][:, 1].min(); used = game_clips(os.path.dirname(f))[0]; C = {}
            for c in m.clips:
                r = curve(m, c, '--down' in sys.argv) if not used or c in used else None
                if r: C[c] = r
            print(os.path.basename(f)[:-9], {c: [round(float(w.min()), 2), round(float(w.max()), 2)] for c, (T, w) in C.items()} or 'nothing to change')
            if C and '--dry' not in sys.argv:
                for l in range(4):
                    if os.path.exists(f.replace('_lod0', f'_lod{l}')): apply(f.replace('_lod0', f'_lod{l}'), C)
