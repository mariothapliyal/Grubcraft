"""Measures animation faults over every key of every clip in finished models (<model>_lod0.glb), at the size they are drawn.
    python check_clips.py FOLDER... [--all] [--json OUT]        FOLDER: a model's folder, or one that holds model folders
What it looks for, all in metres on the skinned mesh:
  sinks    feet, weapons or bodies pressed into the ground
  floats   a standing creature whose lowest point hangs above the ground for a fifth of the clip or more
  leaves   a weapon or shield that comes away from the hand that holds it in the rest pose
  death    a body that ends up in the air, in the ground, or propped on something
The floor is the lowest point of the rest pose, because the game stands every model on it. Only clips the game plays are
checked (models.ron and siege-kit.ron), and one line a clip and kind of fault is printed. To be listed, a fault must be
about 5% of the creature's height and at least 10 cm, and a lying body may press 15 cm into the soil. --all lists half of that.
Skeletons without a skin and creatures that fly are only checked for sinking."""
import glob, json, os, re, struct, subprocess, sys
import numpy as np
CT = {5120: 'i1', 5121: 'u1', 5122: '<i2', 5123: '<u2', 5125: '<u4', 5126: '<f4'}; NC = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}
class Model:
    def __init__(s, path):
        b = open(path, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; s.j = json.loads(b[20:20 + n]); s.b = bytearray(b); s.base = 28 + n; s.path = path
        N = s.j['nodes']; s.par = {c: i for i, x in enumerate(N) for c in x.get('children', [])}; s.name = [x.get('name', str(i)) for i, x in enumerate(N)]
        s.order = []; seen = set()
        def add(i):
            if i in seen: return
            if i in s.par: add(s.par[i])
            seen.add(i); s.order.append(i)
        for i in range(len(N)): add(i)
        P, J, W, F = [], [], [], []; nv = 0; s.rigid = []
        sk = s.j['skins'][0]; s.jo = sk['joints']; s.ib = s.arr(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float)
        for i, x in enumerate(N):
            if 'mesh' not in x or 'skin' not in x: continue
            for p in s.j['meshes'][x['mesh']]['primitives']:
                a = p['attributes']
                if 'JOINTS_0' not in a: continue
                w = s.arr(a['WEIGHTS_0']).astype(float); w /= np.maximum(w.sum(1, keepdims=True), 1e-9)
                P.append(s.arr(a['POSITION'])); J.append(s.arr(a['JOINTS_0']).astype(int)); W.append(w); F.append((s.arr(p['indices']).ravel() if 'indices' in p else np.arange(len(P[-1]))).astype(int).reshape(-1, 3) + nv); nv += len(P[-1])
        s.P, s.J, s.W, s.F = np.concatenate(P).astype(float), np.concatenate(J), np.concatenate(W), np.concatenate(F)
        s.dom = np.array([s.name[k] for k in s.jo])[s.J[np.arange(nv), s.W.argmax(1)]]; s.clips = {a['name']: a for a in s.j.get('animations', [])}
    def arr(s, i):
        a = s.j['accessors'][i]; v = s.j['bufferViews'][a['bufferView']]; k = NC[a['type']]; d = np.dtype(CT[a['componentType']]); o = s.base + v.get('byteOffset', 0) + a.get('byteOffset', 0); st = v.get('byteStride') or k * d.itemsize
        if st == k * d.itemsize: return np.frombuffer(s.b, d, a['count'] * k, o).reshape(-1, k)
        return np.ndarray((a['count'], k), d, s.b, o, (st, d.itemsize)).copy()
    def times(s, clip): return np.unique(np.round(np.concatenate([s.arr(x['input']).ravel() for x in s.clips[clip]['samplers']]), 4))
    def world(s, clip, T):
        """World matrix of every node at the times T: (nodes, times, 4, 4). clip None: the rest pose."""
        N = s.j['nodes']; n = len(T); tr = {}
        if clip:
            for c in s.clips[clip]['channels']:
                sm = s.clips[clip]['samplers'][c['sampler']]; t = s.arr(sm['input']).ravel().astype(float); v = s.arr(sm['output']).astype(float); p = c['target']['path']
                if sm.get('interpolation') == 'CUBICSPLINE': v = v[1::3]
                if p == 'rotation':
                    v = v.copy()
                    for i in range(1, len(v)): v[i] *= 1 if v[i] @ v[i - 1] >= 0 else -1
                o = np.stack([np.interp(T, t, v[:, k]) for k in range(v.shape[1])], 1) if sm.get('interpolation') != 'STEP' else v[np.clip(np.searchsorted(t, T + 1e-6, 'right') - 1, 0, len(t) - 1)]
                tr[c['target']['node'], p] = o
        W = np.zeros((len(N), n, 4, 4))
        for i in s.order:
            x = N[i]
            if 'matrix' in x: M = np.tile(np.array(x['matrix'], float).reshape(4, 4).T, (n, 1, 1))
            else:
                t = tr.get((i, 'translation'), np.tile(np.array(x.get('translation', (0, 0, 0)), float), (n, 1))); q = tr.get((i, 'rotation'), np.tile(np.array(x.get('rotation', (0, 0, 0, 1)), float), (n, 1))); c = tr.get((i, 'scale'), np.tile(np.array(x.get('scale', (1, 1, 1)), float), (n, 1)))
                q = q / np.linalg.norm(q, axis=1, keepdims=True); a, b, d, w = q.T; M = np.zeros((n, 4, 4)); M[:, 3, 3] = 1
                M[:, 0] = np.stack([1 - 2 * (b * b + d * d), 2 * (a * b - d * w), 2 * (a * d + b * w), t[:, 0]], 1); M[:, 1] = np.stack([2 * (a * b + d * w), 1 - 2 * (a * a + d * d), 2 * (b * d - a * w), t[:, 1]], 1); M[:, 2] = np.stack([2 * (a * d - b * w), 2 * (b * d + a * w), 1 - 2 * (a * a + b * b), t[:, 2]], 1); M[:, :3, :3] *= c[:, None, :]
            W[i] = W[s.par[i]] @ M if i in s.par else M
        return W
    def skin(s, clip, T, pick=None):
        """Points (times, verts, 3)."""
        W = s.world(clip, T); M = np.stack([W[k] @ s.ib[i] for i, k in enumerate(s.jo)], 1)[:, :, :3]; pick = slice(None) if pick is None else pick
        P = np.c_[s.P[pick], np.ones(len(s.P[pick]))]; J, w = s.J[pick], s.W[pick]; out = np.zeros((len(T), len(P), 3))
        for k in range(J.shape[1]):
            g = w[:, k] > 0
            if g.any(): out[:, g] += w[g, k][None, :, None] * np.einsum('tvij,vj->tvi', M[:, J[g, k]], P[g])
        return out
HERE = os.path.dirname(os.path.abspath(__file__)); RON = os.environ.get('GRUBCRAFT_ASSETS', f'{HERE}/..'); CHECKER = '/mnt/project-files/tools/check-model'
def game_clips(folder):
    """The clips the game plays on the model this one replaces, and that model's name; None if the game has no such model."""
    o = subprocess.run(['bash', CHECKER, folder], capture_output=True, text=True).stdout; n = re.search(r'replacing "([^"]+)"', o)
    if not n: return None, None
    for f in ('models.ron', 'buildings/siege-kit.ron', 'buildings/creatures.ron', 'buildings/landmarks.ron'):
        if not os.path.exists(f'{RON}/{f}'): continue
        t = open(f'{RON}/{f}').read(); i = t.find(f'name: "{n[1]}"')
        if i >= 0:
            c = re.search(r'clips:\s*\{(.*?)\}', t[i:], re.S); return {b: a for a, b in re.findall(r'"([^"]+)"\s*:\s*"([^"]+)"', re.sub(r'//.*', '', c[1]))}, n[1]
    return None, n[1]
HELD = re.compile(r'^(Weapon|Shield|Bow|Quiver|Spear|Staff|Lance|Sword|Blade|Axe|Tool|Book|Lantern|Arrow)', re.I); HAND = re.compile(r'(Wrist|Hand|Finger|Grip|Palm|LowerArm)', re.I)
FOOT = re.compile(r'(Foot|^PT|tarsus|Hoof|FF[BF]|Toe|LowerLeg|tibia|claw)', re.I); BODY = re.compile(r'(Hips|Body|Abdomen|Torso|Chest|Neck|Head|Thorax|^Abd|^B\d|Hull|Sac|Spines|Horn|Mand)', re.I); LOOSE = re.compile(r'(Float|Halo|Orbit|Motes)', re.I)
def kind(n): return 'held' if HELD.match(n) else 'loose' if LOOSE.search(n) else 'foot' if FOOT.search(n) else 'body' if BODY.search(n) else 'limb'
def lowest(P, dom, part=.004):
    """The height under which the lowest few per mille of the points lie: single spikes don't count."""
    k = max(1, int(len(dom) * part)); return np.partition(P[..., 1], k, axis=1)[:, k]
def gap(A, B):
    """Closest distance between two point sets at each time."""
    from scipy.spatial import cKDTree
    return np.array([cKDTree(b).query(a)[0].min() for a, b in zip(A, B)])
def check(path, fine=False):
    m = Model(path); used, like = game_clips(os.path.dirname(path)); rest = m.skin(None, np.zeros(1))[0]; H = np.ptp(rest[:, 1]); lo0 = rest[:, 1].min(); m.floor = lo0; thr = max(.10, .05 * H) * (.5 if fine else 1); play = [c for c in m.clips if not used or c in used]; K = np.array([kind(n) for n in m.dom]); fly = bool(re.search('moth|kite|skyglass|wraith|crow|dove|butterfly|dragonfly', path)); out = []
    held = sorted({n for n in m.dom if HELD.match(n)}); r = np.random.default_rng(0)
    # which hand holds what, in the rest pose
    grips = []
    for h in held:
        hv = np.where(m.dom == h)[0]; hv = r.choice(hv, min(len(hv), 1500), replace=False)
        for side in 'LR':
            hd = np.where(np.char.find(np.char.lower(m.dom.astype(str)), 'wrist.' + side.lower()) >= 0)[0]
            if len(hd): grips.append((h, side, hv, r.choice(hd, min(len(hd), 1500), replace=False)))
    for c in play:
        T = m.times(c); P = m.skin(c, T); P[..., 1] -= lo0; t = lambda i: f'{T[i]:.2f}s of {T[-1]:.2f}'
        dead = c.lower().startswith(('die', 'death')) or 'die' in c.lower()
        L = P[..., 1]
        for k in ('foot', 'held', 'body', 'limb'):
            g = K == k
            if g.sum() < 12: continue
            z = np.partition(L[:, g], max(1, int(g.sum() * .01)), axis=1)[:, max(1, int(g.sum() * .01))]; i = int(z.argmin())
            if -z[i] > (max(thr, .15) if dead and k in ('body', 'limb') else thr):
                bad = np.where(z < -thr)[0]; who = m.dom[g][L[i, g].argsort()[:max(5, int(g.sum() * .01))]]; n, q = np.unique(who, return_counts=True)
                out.append(dict(clip=c, fault='sinks', part=k, bones=' '.join(n[q.argsort()[::-1][:3]]), size=round(float(-z[i]), 3), at=t(i), share=round(len(bad) / len(T), 2), end=bool(z[-1] < -thr)))
        low = lowest(P, m.dom)
        if not fly and not dead:
            up = low > thr; 
            if up.mean() > .2 and not re.search('run|cheer|leap|jump|launch|charge|fly|burrow|gallop|thrown', c, re.I): i = int(low.argmax()); out.append(dict(clip=c, fault='floats', part='all', bones='', size=round(float(low[i]), 3), at=t(i), share=round(float(up.mean()), 2)))
        if dead:
            e = P[-1]; b = K == 'body'; bl = float(np.quantile(e[b, 1], .01)) if b.any() else 0; al = float(low[-1])
            if al > thr * .8: out.append(dict(clip=c, fault='death floats', part='all', bones='', size=round(al, 3), at='end'))
            elif bl > max(.10, .09 * H) : w = m.dom[e[:, 1] < al + .04 * H + .02]; n, q = np.unique(w, return_counts=True); out.append(dict(clip=c, fault='death propped', part='body', bones='rests on ' + ' '.join(n[q.argsort()[::-1][:3]]), size=round(bl, 3), at='end'))
        if grips:
            G = [(h, s_, gap(P[:, a], P[:, b])) for h, s_, a, b in grips]; g0 = {(h, s_): gap(rest[None, a], rest[None, b])[0] for h, s_, a, b in grips}
            for h in held:
                x = [(s_, g) for hh, s_, g in G if hh == h]; near = np.min([g for _, g in x], 0); i = int(near.argmax()); base = min(g0[h, s_] for s_, _ in x)
                if near[i] > max(base, .02) + .06:
                    d = np.where(near > max(base, .02) + .06)[0]; out.append(dict(clip=c, fault='leaves', part=h, bones='both hands', size=round(float(near[i]), 3), at=t(i), share=round(len(d) / len(T), 2), dead=dead))
    best = {}
    for o in out:
        o['share'] = o.get('share', 1); k = o['clip'], o['fault']
        if used: o['act'] = used.get(o['clip'], '')
        if k not in best or o['size'] > best[k]['size']: best[k] = o
    out = list(best.values())
    return dict(like=like, model=os.path.basename(path)[:-9], height=round(float(H), 2), fly=fly, listed=round(thr, 3), held=held, clips=len(play), faults=out)
def find(d):
    x = [f for f in glob.glob(d.rstrip('/') + '/*_lod0.glb')]; return x or [f for q in sorted(glob.glob(d.rstrip('/') + '/*/')) for f in glob.glob(q + '*_lod0.glb')]
def job(f):
    try:
        with open(f, 'rb') as h: a = h.read(20); j = json.loads(h.read(struct.unpack('<I', a[12:16])[0]))
        if not j.get('animations'): return None
        if not j.get('skins'): return dict(model=os.path.basename(f)[:-9], path=f, skip='no skin', faults=[])
        return dict(check(f, '--all' in sys.argv), path=f)
    except Exception as e: return dict(model=os.path.basename(f)[:-9], path=f, skip=repr(e)[:160], faults=[])
if __name__ == '__main__':
    from multiprocessing import Pool
    a = sys.argv[1:]; js = a[a.index('--json') + 1] if '--json' in a else None; F = [f for d in a if not d.startswith('--') and d != js for f in find(d)]
    with Pool(4) as p: R = [r for r in p.imap(job, F, 1) if r]
    for r in R:
        print(f"{r['path'].split('/revamp/')[-1].split('/')[0]}/{r['model']}: " + (r.get('skip') or f"{r['height']} m, {r['clips']} clips, held {' '.join(r['held']) or '-'}{', flies' if r['fly'] else ''}: {len(r['faults'])} listed"))
        for o in r['faults']: print(f"    {o['clip']:<14} {o['fault']:<13} {o['part']:<8} {o['size']:.2f} m  at {o['at']}  {round(o['share'] * 100)}% of the clip  {o['bones']}{'  (still at the end)' if o.get('end') else ''}")
    if js: json.dump(R, open(js, 'w'), indent=1)
