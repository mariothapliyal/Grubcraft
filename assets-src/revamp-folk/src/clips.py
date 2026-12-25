"""Moves for the hamlet people, solved on whatever 12-bone hamlet skeleton a glb holds.
python clips.py IN.glb OUT.glb KIND      KIND = farmer porter child (gestures only, the old clips stay) or reeve trader smith granny (every clip)
Bodies are described the way a person would be: where the wrist goes, which way the elbow points, where the palm faces. The elbow's
hinge and the knee's are solved from that, so neither can bend the wrong way."""
import sys, json, struct
import numpy as np
from slim import load, save, view, quat, toquat

V3 = lambda *a: np.array(a, float); PI2 = 2 * np.pi; FPS = 24
nz = lambda v: v / max(np.linalg.norm(v), 1e-9)
def R(ax, d):
    a = nz(V3(*ax)); t = np.radians(d); K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]]); return np.eye(3) + np.sin(t) * K + (1 - np.cos(t)) * K @ K
X, Y, Z = (lambda d: R((1, 0, 0), d)), (lambda d: R((0, 1, 0), d)), (lambda d: R((0, 0, 1), d))
def frame(a, b): a = nz(a); b = nz(b - a * (a @ b)); return np.stack([a, b, np.cross(a, b)], 1)
sn = lambda t, k=1, ph=0.: np.sin(PI2 * (k * t + ph))
ease = lambda x: x * x * x * (x * (6 * x - 15) + 10)


def seq(t, keys):
    """periodic keys [(time 0..1, vector)], eased from one to the next; repeat a key to hold it"""
    K = sorted(keys, key=lambda k: k[0]); T = [k[0] for k in K]; i = int(np.searchsorted(T, t, 'right')) - 1; a = K[i]; b = K[(i + 1) % len(K)]; ta, tb = a[0], b[0]
    if i < 0: ta -= 1
    if tb <= ta: tb += 1
    if i < 0 and t < ta: t += 1
    x = np.clip((t - ta) / max(tb - ta, 1e-6), 0, 1); return np.asarray(a[1], float) * (1 - ease(x)) + np.asarray(b[1], float) * ease(x)


class Body:
    def __init__(s, path, scale=1., wrist=None):
        s.j, s.d = load(path); n = s.j['nodes']; sk = s.j['skins'][0]; s.J = sk['joints']; s.names = [n[i]['name'] for i in s.J]; ib = view(s.j, s.d, sk['inverseBindMatrices']); s.G = {}
        for k, m in enumerate(s.names): g = np.linalg.inv(ib[k].reshape(4, 4).T.astype(float)); s.G[m] = (g[:3, :3] / np.linalg.norm(g[:3, :3], axis=0), g[:3, 3])
        import os; g = os.path.join(os.path.dirname(path), 'grip.json'); gr = json.load(open(g)) if os.path.exists(g) else {}; scale = gr.get('k', scale); up = {c: i for i, x in enumerate(n) for c in x.get('children', [])}; s.par = {m: n[up[i]].get('name') if n[up[i]].get('name') in s.names else None for m, i in zip(s.names, s.J)}; s.node = dict(zip(s.names, s.J)); s.k = scale
        s.at = {m: g[1] for m, g in s.G.items()}; s.wr = {}; s.sole = []
        for sd, x in (('L', 1), ('R', -1)):
            e = s.at[f'Arm.{sd}.L']; s.wr[sd] = e + (nz(V3(.10 * x, -.985, .13)) * gr.get('fore', .150) * gr.get('k', 1.) if wrist is None else np.asarray(wrist) * [x, 1, 1] * scale)
            f = s.at[f'Leg.{sd}.L']; s.sole += [(f'Leg.{sd}.L', V3(f[0] + a, 0, z) ) for a in (-.02, .02) for z in (-.045 * scale, .085 * scale)]
        s.grip = gr or None

    def old(s, clip, t):
        """rotations relative to the rest pose of an old clip, in the parent's frame: bone -> D (model axes)"""
        an = next(a for a in s.j['animations'] if a['name'] == clip); D = {}
        L = {m: quat(np.array(s.j['nodes'][i].get('rotation', [0, 0, 0, 1.]))) for m, i in s.node.items()}; root = None
        for c in an['channels']:
            m = s.j['nodes'][c['target']['node']].get('name'); sm = an['samplers'][c['sampler']]
            if m not in s.names: continue
            T, v = view(s.j, s.d, sm['input'])[:, 0], view(s.j, s.d, sm['output']); x = np.array([np.interp(t * T[-1], T, v[:, k]) for k in range(v.shape[1])])
            if c['target']['path'] == 'rotation': L[m] = quat(x / np.linalg.norm(x))
            if c['target']['path'] == 'translation' and m == 'Root': root = x
        W = {}
        for m in s.order(): p = s.par[m]; W[m] = (W[p] if p else np.eye(3)) @ L[m]
        return {m: W[m] @ s.G[m][0].T for m in W}, root

    def order(s): return ['Root', 'Leg.L.U', 'Leg.L.L', 'Leg.R.U', 'Leg.R.L', 'Spine', 'Arm.L.U', 'Arm.L.L', 'Arm.R.U', 'Arm.R.L', 'Neck', 'Head']

    def arm(s, sd, a):
        """turns of the upper arm and forearm against the rest pose, in the chest's frame"""
        if 'shaft' in a: return s.shaft(sd, a)
        x = 1 if sd == 'L' else -1; m = V3(x, 1, 1); S, E, Wr = s.at[f'Arm.{sd}.U'], s.at[f'Arm.{sd}.L'], s.wr[sd]; l1, l2 = np.linalg.norm(E - S), np.linalg.norm(Wr - E); u0, f0 = nz(E - S), nz(Wr - E); k = s.k
        lift = V3(*a.get('lift', (0, 0, 0))) * m * k
        if 'wrist' in a:
            d = V3(*a['wrist']) * m * k - S - lift; n = np.clip(np.linalg.norm(d), abs(l1 - l2) * 1.15, (l1 + l2) * .992); u = nz(d); pole = V3(*a.get('elbow', (.35, -.6, -1))) * m; p = nz(pole - u * (u @ pole)); c = (l1 * l1 + n * n - l2 * l2) / (2 * l1 * n); up = u * c + p * np.sqrt(max(0, 1 - c * c)); fo = nz(u * n - up * l1)
        else: up, fo = nz(V3(*a['upper']) * m), nz(V3(*a['fore']) * m)
        # the hinge: across the plane of the bend, forearm folding towards the front of the arm
        h = np.cross(up, fo)
        if np.linalg.norm(h) < .12: q = V3(*a.get('elbow', (.35, -.6, -1))) * m; h = np.cross(q, up) * 1. + h * 0
        h0 = nz(np.cross(u0, V3(0, 0, 1))); Du = frame(up, h) @ frame(u0, h0).T; Dl = frame(fo, h) @ frame(f0, h0).T
        # roll the forearm so the palm looks where it should, within what a wrist can turn
        if 'palm' in a:
            p0 = Dl @ V3(-x, 0, 0); p0 = nz(p0 - fo * (p0 @ fo)); w = V3(*a['palm']) * m; w = nz(w - fo * (w @ fo)); ang = np.degrees(np.arctan2(np.cross(p0, w) @ fo, p0 @ w)); lim = a.get('lim', 88); ang = np.clip(ang, -lim, lim); Dl = R(fo, ang) @ Dl; Du = R(up, ang * .18) @ Du
        return Du, Dl, lift

    def shaft(s, sd, a):
        """the closed hand at a given place on a shaft that points a given way: turn about the shaft until the elbow is an upper arm away"""
        x = 1 if sd == 'L' else -1; S, E = s.at[f'Arm.{sd}.U'], s.at[f'Arm.{sd}.L']; c, d0 = (np.array(s.grip[sd][k]) for k in 'cd'); G, T = a['shaft']; T = nz(T); l1 = np.linalg.norm(E - S); u0, f0 = nz(E - S), nz(s.wr[sd] - E); g0 = c - E; ref = V3(x, 0, 0); B0 = frame(d0, g0); best = None; bl = nz(V3(*a['blade'])) if 'blade' in a else None; b0 = np.array(s.grip[sd].get('b', (0, 0, 0)))
        for slide in np.linspace(-.12, .12, 25):
            for r in np.arange(0, 360, 2.):
                Dl = R(T, r) @ frame(T, V3(-x, .2, .9)) @ B0.T; el = G + T * slide - Dl @ g0; e = abs(np.linalg.norm(el - S) - l1); u = nz(el - S); f = Dl @ f0
                cost = e * 60 + abs(slide) * 4 + .8 * max(0, u[1] + .35) + .7 * max(0, -u[0] * x) + 1.2 * max(0, u[2] - .45) + .8 * max(0, .10 - f[2]) + .5 * max(0, -np.cross(u, f) @ V3(-1, 0, 0) - .2) + (0 if bl is None else 1.0 * (1 - (Dl @ b0) @ bl))
                if best is None or cost < best[0]: best = (cost, Dl, u, e, slide)
        s.cost, Dl, u, e, slide = best; s.err = max(getattr(s, 'err', 0), e); f = Dl @ f0; h0 = nz(np.cross(u0, V3(0, 0, 1))); h1 = Dl @ h0; h1 = nz(h1 - u * (h1 @ u)); hb = np.cross(u, f); hb = nz(hb) if np.linalg.norm(hb) > .1 else h1; h = nz(h1 * .5 + hb * .5) if h1 @ hb > 0 else hb; return frame(u, h) @ frame(u0, h0).T, Dl, V3(0, 0, 0)

    def solve(s, q):
        """q: pos, root, spine, neck, head (matrices), L, R (arms), legs: 'plant' or {side: (hip angle, knee angle, out)}. Returns bone -> (world turn D, world head)"""
        I = np.eye(3); D, H = {}, {}; D['Root'] = q.get('root', I); H['Root'] = s.at['Root'] + V3(*q.get('pos', (0, 0, 0))) * s.k
        def child(b, d, extra=0): p = s.par[b]; D[b] = d; H[b] = H[p] + D[p] @ (s.at[b] - s.at[p] + extra)
        child('Spine', D['Root'] @ q.get('spine', I)); child('Neck', D['Spine'] @ q.get('neck', I)); child('Head', D['Neck'] @ q.get('head', I))
        for sd in 'LR':
            a = q[sd]
            if isinstance(a, dict) and 'world' in a: g, tt = a['world']; M = D['Spine'].T; bw = {'blade': M @ V3(*a['blade'])} if 'blade' in a else {}; a = dict(**bw, shaft=(M @ (V3(*g) - H['Spine']) + s.at['Spine'], M @ nz(V3(*tt))))
            if isinstance(a, dict) and 'onshaft' in a:
                g, tt = a['onshaft']; M = D['Spine'].T; tg = M @ (V3(*g) - H['Spine']) + s.at['Spine']; tt = M @ nz(V3(*tt)); m_ = V3(1 if sd == 'L' else -1, 1, 1); of = V3(0, 0, 0)
                for _ in range(5): a = dict(a0 := q[sd], wrist=(tg - of) * m_ / s.k); a.pop('onshaft'); D2 = s.arm(sd, a)[1]; of = D2 @ (np.array(s.grip[sd]['c']) - s.wr[sd])
            if isinstance(a, dict): Du, Dl, lift = s.arm(sd, a)
            else: Du, Dl = a; lift = 0
            child(f'Arm.{sd}.U', D['Spine'] @ Du, lift); child(f'Arm.{sd}.L', D['Spine'] @ Dl)
        lg = q.get('legs', 'plant')
        for sd, x in (('L', 1), ('R', -1)):
            U, L = f'Leg.{sd}.U', f'Leg.{sd}.L'; hp, kn = s.at[U], s.at[L]; an = kn * [1, 0, 1] + V3(0, .045, -.012) * s.k
            if lg == 'plant' or sd not in lg:
                st = V3(*q.get('step' + sd, (0, 0, 0))) * [x, 1, 1] * s.k; h = H['Root'] + D['Root'] @ (hp - s.at['Root']); t = an + st; l1, l2 = np.linalg.norm(kn - hp), np.linalg.norm(an - kn); d = t - h; n = np.clip(np.linalg.norm(d), .05, (l1 + l2) * .9995); u = nz(d); yaw = q.get('toe' + sd, 0) * x; p = Y(yaw) @ V3(.10 * x, 0, 1); p = nz(p - u * (u @ p)); c = (l1 * l1 + n * n - l2 * l2) / (2 * l1 * n); up = u * c + p * np.sqrt(max(0, 1 - c * c)); fo = nz(u * n - up * l1); hx = lambda d_: frame(d_, Y(yaw) @ V3(1, 0, 0)); h1 = lambda d_: frame(d_, V3(1, 0, 0))
                D_u, D_l = hx(up) @ h1(nz(kn - hp)).T, hx(fo) @ h1(nz(an - kn)).T
            else: a, k_, o = lg[sd]; D_u = D['Root'] @ Z(o * x) @ X(-a); D_l = D_u @ X(k_)
            child(U, D_u); child(L, D_l)
        if q.get('ground'):
            y = min((H[b] + D[b] @ (p - s.at[b]))[1] for b, p in s.sole); q['low'] = y
        return D, H

    def local(s, D, H):
        out = {}
        for b in s.order():
            p = s.par[b]; g = D[b] @ s.G[b][0]; r = toquat((D[p] @ s.G[p][0]).T @ g) if p else toquat(g); t = (D[p] @ s.G[p][0]).T @ (H[b] - H[p]) if p else H[b]; out[b] = (r, t)
        return out

    def bake(s, name, dur, fn, smoothroot=0):
        n = max(8, int(round(dur * FPS))) if dur > .55 else 16; T = np.linspace(0, dur, n + 1).astype('<f4'); F = []; Q = [fn(i / n) for i in range(n)]; lows = None
        S = [s.solve(q) for q in Q]
        if Q[0].get('ground'):
            lows = np.array([q['low'] for q in Q])
            if smoothroot:
                k = np.exp(-.5 * (np.minimum(np.arange(n), n - np.arange(n)) / (smoothroot * n)) ** 2); k /= k.sum(); sm = np.real(np.fft.ifft(np.fft.fft(lows) * np.fft.fft(k))); lows = np.minimum(sm, lows + .02) - 0 * sm; lows = lows + min(0, (np.array([q['low'] for q in Q]) - lows).min())
            for (D, H), y in zip(S, lows):
                for b in H: H[b] = H[b] - V3(0, y, 0)
        L = [s.local(D, H) for D, H in S]; L.append(L[0]); add = s.add; ti = add(T[:, None], 'SCALAR', True); ch, sm = [], []
        for b in s.order():
            q = np.array([l[b][0] for l in L])
            for i in range(1, len(q)):
                if q[i] @ q[i - 1] < 0: q[i] = -q[i]
            t = np.array([l[b][1] for l in L])
            for path, v, ty in (('rotation', q, 'VEC4'), ('translation', t, 'VEC3')):
                if np.ptp(v, axis=0).max() < 1e-5: v = v[[0, -1]]; i_ = add(T[[0, -1]][:, None], 'SCALAR', True)
                else: i_ = ti
                sm.append(dict(input=i_, output=add(v.astype('<f4'), ty), interpolation='LINEAR')); ch.append(dict(sampler=len(sm) - 1, target=dict(node=s.node[b], path=path)))
        an = s.j.setdefault('animations', []); an[:] = [a for a in an if a['name'] != name]; an.append(dict(name=name, samplers=sm, channels=ch)); print(f'  {name}: {dur:.2f} s')

    def add(s, a, typ, mm=False):
        a = np.ascontiguousarray(a, '<f4'); s.d += b'\0' * (-len(s.d) % 4); s.j['bufferViews'].append(dict(buffer=0, byteOffset=len(s.d), byteLength=a.nbytes)); s.d += a.tobytes(); r = dict(bufferView=len(s.j['bufferViews']) - 1, componentType=5126, count=len(a), type=typ)
        if mm: r['min'], r['max'] = [float(a.min())], [float(a.max())]
        s.j['accessors'].append(r); return len(s.j['accessors']) - 1


# ------------------------------------------------------------------ gestures. Wrists are in the chest's frame: x out to that arm's own side, y up, z ahead
HANG = dict(wrist=(.158, .478, .030), elbow=(.5, -.1, -1), palm=(-1, 0, -.15))
def breathe(t, k=1): return .9 * sn(t, k)
def crouch(a, l=.235): t = np.radians(a); return V3(0, l * (np.cos(t) - 1), -l * np.sin(t))


def talk(b, free, other, dur, style=0, stoop=0, amp=1.):
    """conversation: small open-handed beats, a nod, the weight drifting from foot to foot"""
    lo, mid, out, tell = (.125, .600, .175), (.110, .665, .200), (.185, .655, .185), (.085, .700, .180)
    A = {0: [(0, lo), (.10, out), (.24, out), (.34, mid), (.42, (.150, .640, .205)), (.54, out), (.66, lo), (.92, lo)],
         1: [(0, lo), (.12, mid), (.20, (.100, .635, .210)), (.28, mid), (.44, out), (.62, out), (.76, lo), (.9, lo)],
         2: [(0, tell), (.14, mid), (.22, tell), (.32, out), (.50, out), (.62, lo), (.90, lo)]}[style]
    P = [(k, (-.25, 1., .25) if v is out else (-1, .35, .1) if v in (mid, tell) else (-.9, .5, .2)) for k, v in A]
    lo_ = V3(.13, .58, .165)
    def f(t):
        w = seq(t, A); w = lo_ + (w - lo_) * amp + V3(0, .004 * sn(t, 3), 0); arm = dict(wrist=w, elbow=(.55, -1, -.55), palm=seq((t - .02) % 1, P)); q = dict(pos=(.008 * sn(t), -.002 + .0015 * sn(t, 2), 0), root=Z(-.6 * sn(t)), spine=X(stoop + 1.5 + 1.2 * sn(t, 2, .1)) @ Y(3 * sn(t, 1, -.05)) @ Z(.8 * sn(t)), neck=X(-stoop * .45), head=X(-stoop * .4 + 2 + seq(t, [(0, [0]), (.12, [5]), (.2, [-1]), (.40, [3]), (.46, [-2]), (.56, [4]), (.7, [0])])[0]) @ Y(-5 * sn(t, 1, .12)) @ Z(3 * sn(t, 1, .3)))
        for sd in 'LR':
            if sd in free: q[sd] = arm if sd == free[0] else dict(arm, wrist=lo_ + (seq((t - .035) % 1, A) - lo_) * amp * .72)
            else: q[sd] = other(t)
        return q
    b.bake('Attack', dur, f)


def wave(b, side, other, stoop=0, wide=1., high=True):
    def f(t):
        s_ = sn(t, 3); e = (1, -.35, -.05); a = dict(upper=(.80, .02 + .03 * s_, .26) if high else (.60, -.62 + .03 * s_, .40), fore=(.10 + .36 * s_ * wide, .97, .12), palm=(-.0, .05, 1), lift=(-.006, .016, 0), lim=100)
        q = dict(pos=(.006 * sn(t), 0, 0), spine=X(stoop - 1) @ Z((3 if side == 'R' else -3) + .8 * s_) @ Y(3 * (1 if side == 'R' else -1)), neck=X(-stoop * .5), head=X(-stoop * .45 - 3 + 2 * sn(t, 1)) @ Z((-4 if side == 'R' else 4) + 1.5 * sn(t, 1, .2)))
        q[side] = a; q['L' if side == 'R' else 'R'] = other(t); return q
    b.bake('Attack2', 2.0, f)


def cower(b, armL, armR, dur=2.0, a=44, bow=30):
    def f(t):
        tr = .5 * sn(t, 14) * (.6 + .4 * sn(t, 1)) + .35 * sn(t, 9, .3); d = sn(t); p = crouch(a + 2.0 * d); q = dict(pos=p + V3(.0012 * sn(t, 12), 0, 0), root=X(6), spine=X(bow + 1.6 * d + tr * .5) @ Z(tr * .6), neck=X(13), head=X(17 + 2 * sn(t, 1, .2)) @ Y(seq(t, [(0, [4]), (.35, [4]), (.5, [-7]), (.75, [-7]), (.9, [4])])[0]) @ Z(tr), stepL=(.012, 0, .012), stepR=(.012, 0, -.012), L=armL(t, tr), R=armR(t, tr)); return q
    b.bake('Block', dur, f)


def cover(back=0., out=0.):
    """hands over the back of the head, elbows drawn in beside the face"""
    return lambda t, tr: dict(wrist=(.066 + out + .001 * tr, .975 - back + .002 * tr, -.045), elbow=(.75, .25, 1), palm=(-.55, -.7, .6), lift=(-.004, .022, .012), lim=130)


def hammer(b, side, other, hold=None, dur=1.6, up=(.165, .930, .060), hit=(.070, .690, .275), name='Hit', lean=6, n=2, stoop=0, elbow=(.75, -.8, -.35), bend=0):
    """raise, a hang at the top, a fast blow, a small bounce"""
    def f(t):
        u = (t * n) % 1; second = int(t * n) % 2; w = seq(u, [(0, hit), (.05, V3(*hit) + [0, .030, -.012]), (.12, V3(*hit) + [0, .018, -.006]), (.56, up), (.72, V3(*up) + [.004, .012, -.014]), (.985, hit)]); g = seq(u, [(0, [1.]), (.12, [.75]), (.56, [0.]), (.72, [-.12]), (.985, [1.])])[0]; sg = 1 if side == 'R' else -1; w = V3(*w) + V3(.012, .010, 0) * (second * (1 - abs(g)) + 0)
        q = dict(pos=crouch(bend + 3 * g) + V3(0, -.002 - .003 * g, .006 * g), root=Y(3 * sg * g), spine=X(stoop + lean * (.4 + .8 * g)) @ Y(sg * (-9 + 17 * g)), neck=X(6 - stoop * .4), head=X(8 - stoop * .4 + 2 * g) @ Y(-sg * (-9 + 17 * g) * .7), stepL=(.006, 0, .028 if side == 'R' else -.012), stepR=(.006, 0, -.012 if side == 'R' else .028))
        q[side] = dict(wrist=w, elbow=elbow, palm=(-1, .05, 0)); o = 'L' if side == 'R' else 'R'; q[o] = hold(t) if hold else other(t); return q
    b.bake(name, dur, f)


def steady(p=(.030, .665, .215)): return lambda t: dict(wrist=V3(*p) + V3(0, .001 * sn(t, 2), 0), elbow=(.9, -1, -.2), palm=(-1, .1, .35))


def point(b, side, other, stoop=0, dur=3.0):
    def f(t):
        sg = 1 if side == 'R' else -1; w = V3(.085 + .006 * sn(t), .845 + .007 * sn(t, 1, .2) + .004 * sn(t, 2), .325); q = dict(pos=(.004 * sn(t), 0, .004), root=Y(4 * sg), spine=X(stoop + 3 + .6 * sn(t)) @ Y(sg * 12), neck=X(-stoop * .5) @ Y(-sg * 5), head=X(-stoop * .45 - 2 + 1.2 * sn(t, 1, .4)) @ Y(-sg * (8 + 2.5 * sn(t))), stepL=(.004, 0, -.02 if side == 'L' else .03), stepR=(.004, 0, .03 if side == 'L' else -.02))
        q[side] = dict(wrist=w, elbow=(.5, -1, .0), palm=(-.75, -.65, 0), lift=(0, .006, .012)); q['L' if side == 'R' else 'R'] = other(t); return q
    b.bake('Shoot', dur, f)


# ------------------------------------------------------------------ gaits
def cyc(p, K): T, v = zip(*K); T = np.array(T); v = np.array(v, float); from scipy.interpolate import CubicSpline; return CubicSpline(np.append(T, T[0] + 1), np.append(v, v[0]), bc_type='periodic')
HIP = cyc(0, [(0, 25), (.12, 22), (.30, 5), (.50, -13), (.62, -5), (.75, 18), (.88, 28)]); KNEE = cyc(0, [(0, 5), (.12, 15), (.30, 7), (.42, 6), (.52, 18), (.64, 46), (.74, 56), (.88, 24)])
RHIP = cyc(0, [(0, 28), (.12, 18), (.28, -10), (.38, -20), (.52, -4), (.68, 38), (.85, 42)]); RKNEE = cyc(0, [(0, 16), (.12, 32), (.28, 14), (.38, 18), (.52, 78), (.68, 92), (.85, 34)])


def walk(b, armL, armR, amp=1., stoop=0, dur=.5, sway=1.):
    def f(t):
        g = lambda p: (HIP(p % 1) * amp, 3 + KNEE(p % 1) * (.45 + .55 * amp), 1.0); s_ = np.cos(PI2 * t); return dict(ground=True, pos=(.010 * sway * sn(t, 1, .03), 0, 0), root=Y(-5 * amp * s_) @ Z(2.2 * sway * sn(t, 1, .02)), spine=X(stoop + 3) @ Y(9 * amp * s_) @ Z(-2.4 * sway * sn(t, 1, .02)), neck=X(-stoop * .5), head=X(-stoop * .45 - 2 + .8 * sn(t, 2)) @ Y(-4 * amp * s_), legs=dict(L=g(t), R=g(t + .5)), L=armL(t), R=armR(t))
    b.bake('Walk', dur, f, .06)


def run(b, armL, armR, amp=1., stoop=0, dur=1 / 3):
    def f(t):
        g = lambda p: (RHIP(p % 1) * amp + 5, RKNEE(p % 1) * (.4 + .6 * amp), 0.5); s_ = np.cos(PI2 * t); return dict(ground=True, pos=(.004 * sn(t), 0, 0), root=X(5) @ Y(-7 * amp * s_), spine=X(stoop + 9) @ Y(14 * amp * s_), neck=X(-6 - stoop * .4), head=X(-6 - stoop * .4) @ Y(-6 * amp * s_), legs=dict(L=g(t), R=g(t + .5)), L=armL(t), R=armR(t))
    b.bake('Run', dur, f, .16)


def swing(side, amp=24, bend=16, out=.10, extra=14):
    """the arm swings against its own leg; the elbow folds a little on the way forward"""
    ph = .5 if side == 'L' else 0.
    def f(t): s_ = np.cos(PI2 * (t + ph)); a = np.radians(amp * s_ + 2); e = a + np.radians(bend + extra * max(s_, -.3)); return dict(upper=(out, -np.cos(a), np.sin(a)), fore=(out * .3, -np.cos(e), np.sin(e)), palm=(-1, 0, -.15), elbow=(.2, 0, -1))
    return f


def idle(b, armL, armR, dur=3.0, stoop=0, look=6, shift=1.):
    def f(t): s_ = sn(t); return dict(pos=(.010 * shift * s_, -.0015 + .0015 * sn(t, 2), 0), root=Z(-1.0 * shift * s_), spine=X(stoop + breathe(t, 2)) @ Z(1.3 * shift * s_), neck=X(-stoop * .5), head=X(-stoop * .45 + .8 * sn(t, 2, .1)) @ Y(seq(t, [(0, [0]), (.18, [look]), (.42, [look]), (.6, [-look * .7]), (.82, [-look * .7])])[0]) @ Z(.8 * sn(t, 1, .3)), stepL=(.008, 0, .010), stepR=(.008, 0, -.010), L=armL(t), R=armR(t))
    b.bake('Idle', dur, f)


# ------------------------------------------------------------------ who does what
def upright(sway=0., fwd=1., out=.16, u=(.16, -1., .06), rise=0.):
    """a long shaft held upright: forearm level, thumb up"""
    return lambda t: dict(upper=V3(*u) + V3(0, 0, sway * sn(t)), fore=(out, rise + .3 * sway * sn(t), fwd), palm=(-1, 0, .16), elbow=(.4, -.5, -1))


def people(b, kind):
    hang = lambda t: dict(HANG, wrist=V3(*HANG['wrist']) + V3(0, 0, .003 * sn(t)))
    if kind == 'reeve':
        st = upright(); belly = lambda t: dict(wrist=(.045, .620, .150), elbow=(1, -.5, -.5), palm=(-.4, .1, -1)); idle(b, hang, st, 4.0, 4, 8); walk(b, swing('L', 18, 14), upright(.10), .86, 5); run(b, swing('L', 34, 55), upright(.22, .9, .16, (.16, -1, -.1), .25), .82, 6)
        talk(b, 'L', st, 4.0, 0, 4); wave(b, 'L', st, 3); cower(b, cover(.018, .010), lambda t, tr: dict(wrist=(.070, .965, .140), elbow=(1, -.1, .5), palm=(0, -.4, -1), lim=95, lift=(0, .012, 0)), 2.0, 38, 26); hammer(b, 'L', st, stoop=3); point(b, 'L', st, 3)
        def lean(t):        # both hands on the staff, looking over the hamlet
            y = seq(t, [(0, [-22]), (.16, [-22]), (.40, [18]), (.66, [24]), (.80, [2]), (.90, [-20])])[0]; T = nz(V3(.02, 1, -.05)); G = V3(-.075, 0, .270) + T * .600; q = dict(pos=(-.012, -.004 + .001 * sn(t, 3), .012), root=Z(1.8), spine=X(12 + .9 * sn(t, 2)) @ Z(-2) @ Y(y * .15), neck=X(-5) @ Y(y * .25), head=X(-6) @ Y(y * .55), stepL=(.014, 0, -.030), stepR=(0, 0, .018), R=dict(world=(G, T)), L=dict(onshaft=(G + T * .085, T), elbow=(1, -.9, .1), palm=(-.6, 0, -1), lim=110)); return q
        b.bake('Cheer', 5.0, lean)
    if kind == 'trader':
        clasp = lambda t: dict(wrist=(.045, .610 + .002 * sn(t, 2), .165), elbow=(1, -.55, -.6), palm=(-1, .3, -.3)); hip = lambda t: dict(wrist=(.128, .600, -.005), elbow=(1, .0, -.45), palm=(-.7, -.3, -.4)); idle(b, clasp, clasp, 4.0, 0, 8); walk(b, swing('L', 18, 16, .16), swing('R', 18, 16, .16), .74, 0, sway=1.3); run(b, swing('L', 34, 62, .16), swing('R', 34, 62, .16), .70, 0)
        talk(b, 'RL', hang, 3.4, 1); wave(b, 'R', hip); cower(b, cover(.022), cover(.022), 2.0, 38, 28); hammer(b, 'R', None, steady()); point(b, 'R', hip)
        def wares(t):       # lifts a piece from one side of the counter, looks, sets it down on the other
            c = seq(t, [(0, (.10, .600, .215)), (.10, (.10, .600, .215)), (.26, (.03, .700, .185)), (.40, (.03, .705, .180)), (.56, (-.10, .600, .220)), (.66, (-.10, .600, .220)), (.82, (0, .650, .190))]); tw = c[0] * 130; bow = seq(t, [(0, [12]), (.10, [12]), (.28, [3]), (.42, [3]), (.56, [12]), (.66, [12]), (.82, [6])])[0]; w = .038; q = dict(pos=(c[0] * .09, -.002, -.006), root=Y(tw * .2), spine=X(bow) @ Y(tw * .75), neck=X(4), head=X(10 - bow * .2) @ Y(tw * .25), stepL=(.010, 0, .012), stepR=(.010, 0, -.012))
            o = seq(t, [(0, [.022]), (.06, [.0]), (.50, [.0]), (.60, [.022]), (.9, [.022])])[0]
            for sd, x in (('L', 1), ('R', -1)): q[sd] = dict(wrist=(w + o + c[0] * x * .45, c[1], c[2] - .008), elbow=(.8, -1, -.35), palm=(-1, .12, 0))
            return q
        b.bake('Cheer', 4.0, wares)
    if kind == 'smith':
        carry = lambda t: dict(HANG, wrist=(.178, .486, .040 + .003 * sn(t))); side = lambda t: dict(HANG, wrist=(.190, .490, .020 + .003 * sn(t))); fist = lambda t: dict(wrist=(.150, .600, .010), elbow=(1, .1, -.6), palm=(-.6, -.4, -.5)); idle(b, side, carry, 3.6, 2, 7, 1.2); walk(b, swing('L', 24, 18, .22), swing('R', 18, 16, .20), .95, 3, sway=1.4); run(b, swing('L', 44, 70, .22), swing('R', 36, 66, .22), .95, 2)
        talk(b, 'L', carry, 3.2, 2, 2, 1.05); wave(b, 'L', carry); cower(b, cover(.022), lambda t, tr: dict(wrist=(.072, .985, .095), elbow=(.9, .1, .8), palm=(-.2, -.6, -1), lim=95, lift=(0, .014, 0)), 2.0, 42, 28); hammer(b, 'R', None, steady((.055, .665, .225))); point(b, 'L', carry)
        hammer(b, 'R', None, steady((.060, .570, .240)), 2.0, (.185, .985, .050), (.075, .600, .285), 'Cheer', 14, 2, 2, bend=16)
    if kind == 'granny':
        st = upright(0, 1, .20, (.20, -1., .10), -.02); rest = lambda t: dict(wrist=(.050, .600 + .0015 * sn(t, 2), .150), elbow=(1, -.45, -.5), palm=(-.5, .1, -1)); S = 13; idle(b, rest, st, 4.0, S, 6, .8); walk(b, swing('L', 14, 26, .18), upright(.10, 1, .2, (.2, -1, .1)), .62, S, sway=1.5); run(b, swing('L', 24, 60, .18), upright(.18, 1, .2, (.2, -1, .02), .2), .60, S)
        talk(b, 'L', st, 4.0, 2, S, .9); wave(b, 'L', st, S - 3, .8); cower(b, cover(.022), lambda t, tr: dict(wrist=(.080, .955, .130), elbow=(1, -.1, .5), palm=(0, -.4, -1), lim=95, lift=(0, .012, 0)), 2.0, 34, 30); hammer(b, 'L', st, stoop=S - 4); point(b, 'L', st, S - 3)
        def sweep(t):       # both hands on the shaft, short strokes across in front
            u = seq(t, [(0, [1.]), (.06, [1.]), (.46, [-1.]), (.54, [-1.]), (.94, [1.])])[0]; lift = .030 * max(0., np.sin(PI2 * (t - .52) / .84)) if t > .52 else 0; tip = V3(-.075 - .115 * u, .012 + lift, .345 + .02 * u * u); G = V3(-.055 - .045 * u, .530 + lift * .5, .282); T = nz(G - tip); G = tip + T * .600
            q = dict(pos=(-.006 * u, -.006, -.010), root=Y(-4 * u), spine=X(17) @ Y(-7 * u), neck=X(0), head=X(3) @ Y(5 * u) @ Z(5), stepL=(.010, 0, .028), stepR=(.010, 0, -.016), R=dict(world=(G, T)), L=dict(onshaft=(G + T * .150, T), elbow=(1, -.8, -.1), palm=(-.7, 0, -.7), lim=110)); return q
        b.bake('Cheer', 1.9, sweep)

    if kind == 'farmer':
        st = upright(.02); k = b.k; idle(b, hang, st, 2.0, 3, 3, .7); walk(b, swing('L', 20, 16, .16), upright(.10), .90, 4); run(b, swing('L', 38, 60, .16), upright(.22, .9, .16, (.16, -1, -.1), .25), .86, 5)
        talk(b, 'L', st, 3.6, 0, 3); wave(b, 'L', st, 2); cower(b, brim, lambda t, tr: dict(wrist=(.155, .800, .190), elbow=(1, -.7, .1), palm=(-.6, -.2, -.6), lim=95), 2.0, 40, 24); hammer(b, 'L', st, stoop=2, up=(.205, .890, .100)); point(b, 'L', st, 2)
        def hoe(t):         # both hands on the shaft: lift, chop, draw the earth back
            u = seq(t, [(0, [0.]), (.10, [-.04]), (.40, [1.]), (.46, [1.]), (.92, [0.])])[0]; pull = seq(t, [(0, [0.]), (.40, [0.]), (.66, [1.]), (.92, [0.])])[0]; lift = seq(t, [(0, [0.]), (.44, [0.]), (.64, [0.]), (.80, [1.]), (.95, [0.])])[0] * 0
            an = np.radians(HOE_A[0] * (1 - u) + HOE_A[1] * u); G = V3(-.080 * (1 - u) + .050 * u, .625 * (1 - u) + HOE_Y * u, .135 * (1 - u) + .140 * u - .030 * pull * u) * k; T = nz(V3(.10, -np.sin(an), np.cos(an))); bow = 9 * (1 - u) + 40 * u + 3 * pull * u
            q = dict(pos=crouch(20 * u) * k + V3(0, -.004, -.012 * u), root=X(3 * u) @ Y(-4), spine=X(bow) @ Y(-4 + 6 * u), neck=X(-3 - 4 * u), head=X(3 - 3 * u) @ Y(2), stepL=(.012, 0, .060), stepR=(.012, 0, -.050), R=dict(world=(G, T), blade=(0, -np.cos(an), -np.sin(an))), L=dict(onshaft=(G + T * .165 * k, T), elbow=(1, -.8, -.1), palm=(-.7, 0, -.7), lim=110)); return q
        b.bake('Cheer', 1.5, hoe)
    if kind == 'porter':
        hold = lambda t: dict(wrist=(.135, .715 + .0015 * sn(t, 2), .085), elbow=(1, -.75, 0), palm=(-.2, 0, -1), lim=110); idle(b, hold, hold, 2.0, 4, 3, .7); walk(b, hold, hold, .85, 7); run(b, hold, hold, .82, 7)
        talk(b, 'R', hold, 3.2, 1, 4); wave(b, 'R', hold, 3); cower(b, cover(.012, .004), cover(.012, .004), 2.0, 40, 24); hammer(b, 'R', hold, stoop=3); point(b, 'R', hold, 3)
        def mop(t):         # wipes his brow with the back of the wrist, blows out, settles the straps
            x = seq(t, [(0, [.115]), (.12, [.105]), (.36, [.052]), (.44, [.052]), (.66, [.105]), (.80, [.115])])[0]; q = dict(pos=(-.006, -.004 + .002 * sn(t, 2), 0), root=Z(1.0), spine=X(3 - 2.5 * sn(t, 1, -.1)) @ Z(-2), neck=X(-4), head=X(-7 + 3 * sn(t, 2, .1)) @ Y(-6 + (x - .07) * 160) @ Z(3), stepL=(.010, 0, .014), stepR=(.010, 0, -.012), L=hold(t), R=dict(wrist=(x, .972 + .004 * sn(t, 2), .104 + (.115 - x) * .22), elbow=(1, .05, .15), palm=(-.35, -.35, -1), lim=110, lift=(0, .012, 0))); return q
        b.bake('Cheer', 1.5, mop)
    if kind == 'child':
        k = b.k; idle(b, hang, hang, 2.0, 0, 5, 1.1); walk(b, swing('L', 26, 20, .14), swing('R', 26, 20, .14), 1.0, 0); run(b, swing('L', 42, 72, .16), swing('R', 42, 72, .16), .95, 0)
        talk(b, 'RL', None, 2.4, 2, 0, 1.1); wave(b, 'R', hang, 0, 1.25); cv = cover(-.030, .006); cower(b, cv, cv, 2.0, 46, 26); hammer(b, 'R', None, steady(), 1.4); point(b, 'R', hang)
        def jump(t):        # up on the toes and off the ground, both arms waving
            a = np.clip((t - .22) / .60, 0, 1); h = .20 * a * (1 - a) * 4 * .75; c = seq(t, [(0, [.55]), (.10, [1.]), (.24, [0.]), (.78, [0.]), (.92, [.75])])[0]; w = sn(t, 2); up = seq(t, [(.05, [0.]), (.30, [1.]), (.70, [1.]), (.95, [0.])])[0]; tk = np.sin(np.pi * a); q = dict(pos=crouch(30 * c) + V3(0, h, .02 * c), spine=X(9 * c - 4 * up), neck=X(-4 * c), head=X(-6 * up - 4 * c) @ Z(3 * sn(t)), legs='plant', stepL=(.012, h + .035 * tk, -.030 * tk), stepR=(.012, h + .020 * tk, -.010 * tk))
            for sd, s_ in (('L', w), ('R', -w)): q[sd] = dict(upper=(.72 + .10 * (1 - up), .60 + .22 * up, .22), fore=(.30 + .26 * s_, 1., .10), palm=(-.1, .05, 1), lift=(-.006, .020, 0), lim=100)
            return q
        b.bake('Cheer', 2 / 3, jump)


HOE_A = (-14., 59.); HOE_Y = .430
def brim(t, tr): return dict(wrist=(.150, .905 + .002 * tr, .060), elbow=(1, .10, .30), palm=(-1, -.3, .2), lift=(0, .012, 0), lim=110)


def gestures(b, kind):
    """the three who were here before: the hand that holds a hoe or a strap keeps to it"""
    I = lambda sd: (lambda t: (lambda D: (D['Spine'].T @ D[f'Arm.{sd}.U'], D['Spine'].T @ D[f'Arm.{sd}.L']))(b.old('Idle', 0)[0])); L, R_ = I('L'), I('R')
    if kind == 'farmer': talk(b, 'L', R_, 3.6, 0, 2); wave(b, 'L', R_, high=False); cower(b, cover(.01), lambda t, tr: dict(wrist=(.215, .900, .175), elbow=(1, -.6, .1), palm=(-.6, -.2, -.6), lim=95, lift=(0, .012, 0)), 2.0, 40, 26); hammer(b, 'L', R_); point(b, 'L', R_)
    if kind == 'porter': talk(b, 'R', L, 3.2, 1, 4); wave(b, 'R', L, 3, high=False); cower(b, cover(.01), cover(.01), 2.0, 42, 26); hammer(b, 'R', L, stoop=3); point(b, 'R', L, 3)
    if kind == 'child': talk(b, 'RL', None, 2.4, 2, 0, 1.1); wave(b, 'R', L, 0, 1.25, high=False); cower(b, cover(), cover(), 2.0, 46, 28); hammer(b, 'R', None, steady(), 1.4); point(b, 'R', L)


if __name__ == '__main__':
    src, dst, kind = sys.argv[1:4]; old = len(sys.argv) > 4 and sys.argv[4] == 'old'      # 'old': gestures only, for the first farmer, porter and child
    b = Body(src, .68 if kind == 'child' else 1., (.018, -.158, .018) if old else None)
    print(kind); (gestures if old else people)(b, kind); save(dst, b.j, b.d); print('  shaft miss', getattr(b, 'err', None))
