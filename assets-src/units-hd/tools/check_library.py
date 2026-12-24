"""python check_library.py [BODY ...] [--fixed] [--json OUT]: plays the fight library's clips on the revamped soldiers, as the game does
(joints matched by name; a Concord weapon follows the hand as its own Idle holds it), and measures every frame, in metres:
  foot / body / held  how far the lowest feet, body or held things go under the ground (0 = never)
  hang                how high the whole man hangs when his lowest point leaves the ground
  off                 how far the second hand comes away from a two-handed weapon
  lie                 at the end of a death: the height of the lowest hip or chest point, and of the held thing
and for the paired kills, with the victim `reach` in front, turned round:
  gap                 weapon to body at the contact frame, 0 = touching;   through: how far the tip comes out of the far side
  early               how long before contact the weapon already cuts deep into the body
Uses Model from check_clips.py in /mnt/project-files/tools/clip-check (or CLIP_CHECK=folder). --fixed reads <file>-fixed.glb where there is one."""
import json, os, re, sys
import numpy as np
from scipy.spatial import ConvexHull, cKDTree
H = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.environ.get('CLIP_CHECK', '/mnt/project-files/tools/clip-check'))
from check_clips import Model
S = '/mnt/project-files/assets-src/'; L = S + 'grubcraft/fight-library/'; E = L + 'ember-men/'
RON = os.environ.get('MODELS_RON', H + '/../../models.ron')
BODY = {  # body: (folder, idle, held bones, two-handed, library files whose own (non-victim) clips it plays, name filter)
    'samurai': ('ember/katana-samurai', None, {}, 1, ['ember-men-moves-2', 'ember-men-katana-3', 'ember-men-reactions-1', 'ember-men-finishers-1'], r'Katana|Hit_(Chest|Head)|Death_'),
    'yari': ('ember/yari-ashigaru', None, {}, 1, ['ember-men-moves-2', 'ember-men-spear-3', 'ember-men-reactions-1', 'ember-men-finishers-1'], r'Spear|Hit_(Chest|Head)|Death_(Back|Knees|Crumple)'),
    'yumi': ('ember/yumi-ashigaru', None, {}, 0, ['ember-men-moves-2', 'ember-men-reactions-1'], r'Hit_(Chest|Head)|Death_(Back|Knees|Crumple)'),
    'oni': ('ember/oni-bound', None, {}, 1, ['oni-kanabo-1'], r'Kanabo'),
    'wardens': ('concord/gravewardens', 'Wardens_Idle', {'Weapon': 'Wrist.R', 'Shield': 'Wrist.L'}, 0, ['men-shield-1', '../foes/gravewardens-kills', 'ember-men-reactions-1'], r'Shield1|Mace|Death_(Back|Knees|Crumple)'),
    'militia': ('concord/grubfolk-militia', 'Militia_Idle', {'Weapon': 'Wrist.R', 'Shield': 'Wrist.L'}, 0, ['../foes/grubfolk-militia-kills', 'ember-men-moves-2', 'ember-men-reactions-1'], r'Militia|Hit_(Chest|Head)|Death_(Back|Knees|Crumple)'),
    'pikes': ('concord/bone-pikes', 'Pikes_Idle', {'Weapon': 'Wrist.R'}, 1, ['../foes/bone-pikes-moves-2', '../foes/bone-pikes-kills', 'ember-men-reactions-1'], r'Pike|Death_(Back|Knees|Crumple)')}
VICTIMS = ['ember-men-moves-2', 'ember-men-katana-3', 'ember-men-spear-3', 'men-shield-1', 'oni-kanabo-1', 'ember-men-victims-2', 'ember-men-victims-3', 'ember-men-victims-4', 'ember-men-victims-5', 'ember-men-victims-pike-1']
FIX = '--fixed' in sys.argv; _m = {}
def model(p):
    if p not in _m: _m[p] = Model(p)
    return _m[p]
OWN = {b: f'{L}foes/{os.path.basename(BODY[b][0])}-deaths-fixed.glb' for b in ('yumi', 'pikes', 'militia', 'wardens')}
def lib(f, b=None, clip=''):
    if FIX and b in OWN and re.search(r'_Killed$|^F_Death_|Shield1_Death', clip) and os.path.exists(OWN[b]): return OWN[b]
    p = os.path.normpath(E + f + '.glb'); q = p[:-4] + '-fixed.glb'
    return q if FIX and os.path.exists(q) else p
def body(b): d = BODY[b][0]; return model(f'{S}revamp/{d}/{os.path.basename(d)}_lod0.glb')
def graft(b, m, c, clip, T):
    """World matrices of body b's nodes while library model c plays clip"""
    n = len(T); at = {x: i for i, x in enumerate(c.name)}; local = {}; W = c.world(clip, T); inv = np.linalg.inv; out = np.zeros((len(m.name), n, 4, 4)); R = m.world(None, np.zeros(1))[:, 0]; keyed = {c.name[x['target']['node']] for x in c.clips[clip]['channels'] if 'node' in x['target']}
    idle, held = BODY[b][1:3]; own = 'Weapon' in keyed; I = m.world(idle, np.zeros(1))[:, 0] if held else None; mi = {x: i for i, x in enumerate(m.name)}
    for i in m.order:
        nm = m.name[i]; p = m.par.get(i); Pm = out[p] if p is not None else np.tile(np.eye(4), (n, 1, 1)); rest = inv(R[p]) @ R[i] if p is not None else R[i]
        if nm in held and not own: k = mi[held[nm]]; out[i] = None if False else np.nan; continue
        if nm in at and nm in keyed: k = at[nm]; q = c.par.get(k); out[i] = Pm @ ((inv(W[q]) @ W[k]) if q is not None else W[k])
        else: out[i] = Pm @ rest
    for nm, h in held.items():
        if not own: out[mi[nm]] = out[mi[h]] @ (inv(I[mi[h]]) @ I[mi[nm]]); follow(m, out, mi[nm])
    return out
def follow(m, W, i):
    """joints under joint i keep their rest place on it"""
    R = m.world(None, np.zeros(1))[:, 0]
    for k in m.order:
        p = m.par.get(k)
        while p is not None and p != i: p = m.par.get(p)
        if p == i: W[k] = W[i] @ (np.linalg.inv(R[i]) @ R[k])
def skin(m, W, pick=None):
    pick = np.arange(len(m.P)) if pick is None else pick; M = np.stack([W[k] @ m.ib[i] for i, k in enumerate(m.jo)], 1)[:, :, :3]; P = np.c_[m.P[pick], np.ones(len(pick))]; J, w = m.J[pick], m.W[pick]; out = np.zeros((W.shape[1], len(P), 3))
    for k in range(J.shape[1]):
        g = w[:, k] > 0
        if g.any(): out[:, g] += w[g, k][None, :, None] * np.einsum('tvij,vj->tvi', M[:, J[g, k]], P[g])
    return out
def parts(b, m):
    """What each point belongs to: weapon, shield, foot, trunk, handR, handL, other"""
    if hasattr(m, 'part'): return m.part
    R = m.world(None, np.zeros(1))[:, 0]; at = {x: i for i, x in enumerate(m.name)}; k = np.full(len(m.P), 'other', object); rest = skin(m, R[:, None])[0]; own = np.array([bool(re.match('Wrist|Index|Middle|Ring|Pinky|Thumb', d)) for d in m.dom])
    for s in 'LR': h = own & np.char.endswith(m.dom.astype(str), '.' + s); far = np.linalg.norm(rest - R[at['Wrist.' + s], :3, 3], axis=1) > .24; k[h] = 'hand' + s; k[h & far] = 'weapon' if s == 'R' or b == 'yumi' else 'shield'
    k[m.dom == 'Weapon'] = 'weapon'; k[m.dom == 'Shield'] = 'shield'; k[np.isin(m.dom, ['Foot.L', 'Foot.R'])] = 'foot'
    ax = R[at['Chest'], :3, 3]; near = np.hypot(rest[:, 0] - ax[0], rest[:, 2] - ax[2]) < .27 * (1.5 if b == 'oni' else 1); y0, y1 = R[at['Hips'], 1, 3] - .05, R[at['Neck'], 1, 3] + .06
    k[np.isin(m.dom, ['Hips', 'Body', 'Abdomen', 'Torso', 'Chest']) & near & (rest[:, 1] > y0) & (rest[:, 1] < y1)] = 'trunk'; k[(m.dom == 'Head') & near] = 'head'; m.floor = rest[k == 'foot', 1].min(); m.part = k; return k
def low(P, g, f=.01): z = P[:, g, 1]; n = max(1, int(z.shape[1] * f)); return np.partition(z, n, axis=1)[:, n]
def solo(b, f, clip):
    m = body(b); c = model(f); k = parts(b, m); T = c.times(clip); T = np.linspace(0, T[-1], int(round(T[-1] * 30)) + 1); P = skin(m, graft(b, m, c, clip, T)); P[..., 1] -= m.floor
    r = dict(body=b, clip=clip, file=os.path.basename(f)); tm = lambda i: round(float(T[i]), 2)
    foot, held, rest = k == 'foot', np.isin(k, ['weapon', 'shield']), ~np.isin(k, ['foot', 'weapon', 'shield'])
    for n, g in (('foot', foot), ('held', held), ('trunk', rest)):
        if g.sum() > 9: z = low(P, g, .004 if n == 'held' else .02); i = int(z.argmin()); r[n] = round(float(max(0, -z[i])), 3); r[n + '_t'] = tm(i)
    a = low(P, np.ones(len(k), bool), .003); r['hang'] = round(float(a.max()), 3); r['hang_t'] = tm(int(a.argmax())); r['hang_share'] = round(float((a > .05).mean()), 2)
    if BODY[b][3] and not clip.endswith('_Killed'):
        w = np.where(k == 'weapon')[0]; h = np.where(k == 'handL')[0]; rng = np.random.default_rng(0); d = []
        X = P[:, w]; 
        for i in range(len(T)):          # to the shaft's line, not its points: long shafts have few
            q = X[i]; ce = q.mean(0); u = np.linalg.svd(q - ce, full_matrices=False)[2][0]; v = P[i, h] - ce; s = v @ u; e = (q - ce) @ u; s2 = np.clip(s, e.min() - .3, e.max() + .3); d.append(np.linalg.norm(v - s2[:, None] * u, axis=1).min())
        d = np.array(d); r['off'] = round(float(d.max()), 3); r['off_t'] = tm(int(d.argmax())); r['off_share'] = round(float((d > .10).mean()), 2)
    if re.search('Death|Killed', clip):
        r['lie'] = round(float(low(P[-1:], np.isin(k, ['trunk']))[0]), 3)
        if held.sum() > 9: r['lie_held'] = round(float(low(P[-1:], held, .3)[0]), 3); r['held_top'] = round(float(P[-1, held, 1].max()), 3)
    return r
def pairs():
    t = open(RON).read(); K, D = {}, {}
    for a, body_ in re.findall(r'\(anim: "(K_\w+)"([^\n]*)\)', t):
        g = lambda n: (re.search(n + r': Some\("?([\w.]+)', body_) or [0, None])[1]
        (K if a.endswith('_Kill') else D)[g('pair')] = dict(anim=a, contact=float(g('contact')), reach=float(g('reach') or 0), size=float(g('victim_size') or 1))
    return K, D
def pair(name, kb, kf, K, vb, vf, D):
    mk, mv = body(kb), body(vb); pk, pv = parts(kb, mk), parts(vb, mv); c, v = model(kf), model(vf); end = min(c.times(K['anim'])[-1], v.times(D['anim'])[-1]); T = np.arange(0, min(end, K['contact'] + .5) + 1e-6, 1 / 30)
    A = skin(mk, graft(kb, mk, c, K['anim'], T), np.where(np.isin(pk, ['weapon', 'shield'] if 'Bash' in name else ['weapon']))[0]); A[..., 1] -= mk.floor
    B = skin(mv, graft(vb, mv, v, D['anim'], T), np.where(np.isin(pv, ['trunk', 'head', 'other']))[0]); B[..., 1] -= mv.floor; tr = np.isin(pv[np.isin(pv, ['trunk', 'head', 'other'])], ['trunk', 'head'])
    B = B * K['size'] * [-1, 1, -1] + [0, 0, K['reach']]; ci = int(round(K['contact'] * 30)); gap, dep, thr = [], [], []
    for i in range(len(T)):
        h = ConvexHull(B[i][tr]); s = (A[i] @ h.equations[:, :3].T + h.equations[:, 3]).max(1); ins = s < 0; gap.append(0 if ins.any() else cKDTree(B[i]).query(A[i])[0].min()); dep.append(-min(0, s.min()))
        x = 0
        if ins.any() and 'Bash' not in name:
            q = A[i]; ce = q.mean(0); u = np.linalg.svd(q - ce, full_matrices=False)[2][0]; u = u * np.sign(u[2] or 1); e = (q - ce) @ u; x = max(0, e.max() - e[ins].max())
        thr.append(x)
    gap, dep, thr = map(np.array, (gap, dep, thr)); near = slice(max(0, ci - 1), ci + 2); e = np.where(dep[:max(0, ci - 1)] > .05)[0]
    return dict(pair=name, killer=kb, victim=vb, gap=round(float(gap[near].min()), 3), gap_all=round(float(gap.min()), 3), touch=round(float(T[int(np.argmax(gap < .02))]), 2) if (gap < .02).any() else None, contact=K['contact'], deep=round(float(dep.max()), 3), through=round(float(thr.max()), 3), through_t=round(float(T[int(thr.argmax())]), 2), early=round((ci - int(e[0])) / 30, 2) if len(e) else 0)
KILLER = {'Katana': 'samurai', 'Spear': 'yari', 'Kanabo': 'oni', 'Shield1': 'wardens', 'Mace': 'wardens', 'Pike': 'pikes', 'Militia': 'militia'}
def job(a): 
    try: return (solo if len(a) == 3 else pair)(*a)
    except Exception as e: return dict(error=repr(e), job=str(a)[:200])
def jobs(bodies):
    J = []
    for b in bodies:
        for f in BODY[b][4]: J += [(b, lib(f, b, c), c) for c in model(lib(f)).clips if re.search(BODY[b][5], c) and not c.endswith('_Killed')]
        if b != 'oni': J += [(b, lib(f, b, c), c) for f in VICTIMS for c in model(lib(f)).clips if c.endswith('_Killed')]
    K, D = pairs(); own = {c: lib(f) for b in BODY for f in BODY[b][4] for c in model(lib(f)).clips}; vic = {c: f for f in VICTIMS for c in model(lib(f)).clips}
    for n in K:
        kb = KILLER.get(n.split('_')[0])
        if kb and kb in bodies: J += [(n, kb, own[K[n]['anim']], K[n], vb, lib(vic[D[n]['anim']], vb, D[n]['anim']), D[n]) for vb in (['samurai', 'wardens'] if kb != 'samurai' else ['samurai', 'wardens', 'yumi'])]
    return J
if __name__ == '__main__':
    from multiprocessing import Pool
    a = sys.argv[1:]; js = a[a.index('--json') + 1] if '--json' in a else None; bs = [x for x in a if x in BODY] or list(BODY)
    J = jobs(bs)
    with Pool(4) as p: R = p.map(job, J, 6)
    for r in R:
        if 'error' in r: print('ERROR', r)
        elif 'pair' in r: print('PAIR', ' '.join(f'{k}={v}' for k, v in r.items() if k != 'pair').replace('killer=', r['pair'] + ' '))
        elif max(r.get('foot', 0), r.get('trunk', 0) - .03, r.get('held', 0)) > .07 or r['hang'] > .08 or r.get('off', 0) > .12 or r.get('lie', 0) > .12 or r.get('held_top', 0) > 1.0: print(f"{r['body']:<8}{r['clip']:<28}", ' '.join(f'{k}={v}' for k, v in r.items() if k not in ('body_', 'clip', 'file')))
    print(len(R), 'measured')
    if js: json.dump(R, open(js, 'w'), indent=0)
