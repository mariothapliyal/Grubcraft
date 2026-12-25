import numpy as np
V3 = lambda *a: np.array(a, float)
def J(sh=.115, up=.182, fore=.150, hip=.058, **k): return dict(sh=V3(sh, .80, 0), hip=V3(hip, .505, 0), knee=V3(hip + .002, .27, .006), ankle=V3(hip + .004, .045, -.012), up=up, fore=fore, dirU=V3(.19, -.98, -.02), dirL=V3(.10, -.985, .13), **k)
WHO = {
    'reeve': dict(rest=dict(gender=1., asian=0, age=.97, weight=.42, muscle=.42), skin='old_caucasian_male/old_lightskinned_male_diffuse.png', scale=.580, joints=J(.112), grip='R', head=1.06, brow=('#b9b3a8', 1.2, 1.62), iris='#5f7a86', mods={'nose/nose-hump-incr': .5, 'nose/nose-scale-vert-incr': .4, 'cheek/l-cheek-inner-decr': .5, 'cheek/r-cheek-inner-decr': .5}),
    'trader': dict(rest=dict(gender=0., asian=0, age=.62, weight=.62, muscle=.5), skin='middleage_caucasian_female/middleage_lightskinned_female_diffuse.png', scale=.580, joints=J(.102, hip=.055), grip='', head=1.06, brow=('#4a2e1d', .95, 1.62), iris='#6d7a4a', mods={'cheek/l-cheek-bones-incr': .4, 'cheek/r-cheek-bones-incr': .4}),
    'smith': dict(rest=dict(gender=1., asian=0, age=.62, weight=.80, muscle=.95), skin='middleage_caucasian_male/middleage_lightskinned_male_diffuse.png', scale=.590, joints=J(.130, hip=.064), grip='R', head=1.02, brow=('#33211a', 1.5, 1.55), iris='#6b4d2e', wide=1.08, deep=1.04, arm=1.08, mods={'nose/nose-volume-incr': .5, 'chin/chin-width-incr': .5}),
    'granny': dict(rest=dict(gender=0., asian=0, age=1.0, weight=.72, muscle=.35), skin='old_caucasian_female/old_lightskinned_female_diffuse.png', scale=.555, joints=J(.100, hip=.055), grip='R', head=1.10, brow=('#bdb7ac', .8, 1.62), iris='#5d7183', mods={'nose/nose-point-down': .4, 'nose/nose-volume-incr': .4, 'head/head-age-incr': .6}),
}

import sys, os
from dress import *
import kit
BASE = '/mnt/project-files/assets-src/revamp/wild/folk-farmer/folk-farmer_lod0.glb'      # the hamlet skeleton: names, parents and rest turns


class HamletRig(kit.Rig):
    """the hamlet skeleton with this person's joints"""
    def __init__(s, p):
        super().__init__(BASE); at = {'Root': V3(0, .5, 0), 'Spine': V3(0, .58, 0), 'Neck': V3(0, .85, 0), 'Head': V3(0, .892, .006)}
        for sd, x in (('L', 1), ('R', -1)): at[f'Leg.{sd}.U'] = p.J['hip'] * [x, 1, 1]; at[f'Leg.{sd}.L'] = p.J['knee'] * [x, 1, 1]; at[f'Arm.{sd}.U'] = p.J['sh'] * [x, 1, 1]; at[f'Arm.{sd}.L'] = p.el[sd]
        s.b = bytearray(s.b); sk = s.j['skins'][0]; a = s.j['accessors'][sk['inverseBindMatrices']]; v = s.j['bufferViews'][a['bufferView']]; o = v.get('byteOffset', 0) + a.get('byteOffset', 0); up = {c: i for i, n in enumerate(s.j['nodes']) for c in n.get('children', [])}; J = sk['joints']; G = {}
        for k, n in enumerate(s.names): g = s.bind[k].copy(); g[:3, :3] = nz(g[:3, :3].T).T; g[:3, 3] = at[n]; G[n] = g; s.b[o + 64 * k:o + 64 * k + 64] = np.linalg.inv(g).T.astype('<f4').tobytes()
        for k, n in enumerate(s.names):
            par = s.j['nodes'][up[J[k]]].get('name')
            if par in G: s.j['nodes'][J[k]]['translation'] = (G[par][:3, :3].T @ (at[n] - at[par])).tolist()
            s.j['nodes'][J[k]].pop('scale', None)
        s.b = bytes(s.b); s.j['animations'] = []; s.at = at


def fl(q, n):
    q.floor = n; return q


def neat(X, Q, W, keep, n=10):
    """cut a surface and run its new edge smooth"""
    Q = Q[keep(X)[Q].all(1)]; V, Q, W = compact(X, Q, W); b = border(Q); A = adjacency(len(V), np.concatenate([b, b[:, ::-1]], 0)); d = np.maximum(np.asarray(A.sum(1)), 1); u = np.unique(b)
    for _ in range(n): Z = A @ V / d; V[u] = V[u] * .5 + Z[u] * .5
    return smooth(V, adjacency(len(V), Q), 3, .5, fix=u), Q, W


class Wear:
    """cuts and sews; X = pose F"""
    def __init__(s, kind): s.p = Person(WHO[kind]); s.kind = kind; s.P = []; v, f, *_ = compact(s.p.Vall, s.p.body_tris()); s.col = kit.simp(v, f, 9000)

    def top(s, low=.55, neck=.845, sleeve=.5, off=.006, loose=.006, sub=2, sim=True, cuffpin=True, shrink=-.05, frames=30, bend=.5, neckw=.047, **kw):
        """shirt or coat body with sleeves to `sleeve` of the forearm (negative: of the upper arm, None: none)"""
        p = s.p
        def keep(V, W):
            m = (V[:, 1] > low - .02) & ((np.hypot(V[:, 0], (V[:, 2] + .010) * .92) > neckw + .012 * ss(.0, .05, V[:, 2])) | (V[:, 1] < neck - .05) | ((V[:, 2] < -.03) & (V[:, 1] < neck + .012))) & (V[:, 1] < neck + .035)
            for sd in 'LR':
                S2, E2, W2, du, dl = p.M[sd]; fa = W[:, BI[f'Arm.{sd}.L']] > .5
                if sleeve is None: m &= (W[:, BI[f'Arm.{sd}.U']] + W[:, BI[f'Arm.{sd}.L']]) < .55
                elif sleeve >= 0: m &= ~(fa & ((V - E2) @ dl > sleeve * p.J['fore']))
                else: m &= ~fa & ~((W[:, BI[f'Arm.{sd}.U']] > .5) & ((V - S2) @ du > -sleeve * p.J['up']))
            return m & (W[:, BI['Head']] < .5)
        V, Q, W = p.region('helper-tights', keep, sub); A = adjacency(len(V), Q); V = smooth(V, A, 12, .5); N = vnormals(V, Q); arm = sum(W[:, BI[f'Arm.{a}']] for a in ('L.U', 'L.L', 'R.U', 'R.L')); V = V + N * (off + loose * np.clip(arm, 0, 1))[:, None]
        d = edge_dist(V, Q); V0 = V
        if sim: pin = ss(.022, .004, d) if cuffpin else np.where(V[:, 1] > .70, ss(.022, .004, d), 0); V = drape(V, Q, pin, s.col, frames=frames, shrink=shrink, bend=bend, **kw)
        s.clean(V, V0); return V, Q, W

    def clean(s, V, V0):
        bad = np.linalg.norm(V - V0, axis=1); print('  drape moved: mean %.4f max %.4f' % (bad.mean(), bad.max()), flush=True)

    def skirt(s, waist=.60, hem=.075, flare=.35, pleats=16, amp=.05, frames=50, shrink=-.03, bend=.25, sub=2, frontcut=None, sector=None, slim=1., puff=.012, full=.5, pinband=.03, air=1., extra=None, **kw):
        p = s.p; V, Q, W = p.region('helper-skirt', lambda V, W: V[:, 1] > -9, sub); lo, hi = V[:, 1].min(), V[:, 1].max(); V[:, 1] = hem + (V[:, 1] - lo) * (waist - hem) / (hi - lo); c = np.array([0, 0, np.median(V[V[:, 1] > waist - .03][:, 2])]); t = np.clip((waist - V[:, 1]) / (waist - hem), 0, 1); a = np.arctan2(V[:, 0], V[:, 2] - c[2]); k = 1 + flare * t ** .8 + amp * np.sin(a * pleats + .7 * np.sin(a * 3)) * ss(0, .25, t)
        V[:, 0] = V[:, 0] * k * slim; V[:, 2] = c[2] + (V[:, 2] - c[2]) * k; N = vnormals(V, Q); N *= np.sign((N * (V - c))[:, [0, 2]].sum(1).mean()); V += N * puff
        idx = np.arange(len(V))
        if frontcut:
            m = ~((np.abs(a) < np.radians(frontcut)) & (V[:, 2] > c[2])); Q = Q[m[Q].all(1)]; V, Q, W, idx = compact(V, Q, W, idx)
        if sector: m = (np.abs(a) < np.radians(sector)) & (V[:, 2] > c[2]); Q = Q[m[Q].all(1)]; V, Q, W, idx = compact(V, Q, W, idx)
        pin = ss(waist - pinband, waist - .004, V[:, 1]); V0 = V.copy(); V = drape(V, Q, pin, [s.col] + (extra or []), frames=frames, shrink=shrink, bend=bend, air=air, **kw); s.clean(V, V0)
        if full: A = adjacency(len(V), Q); V = V + smooth(V0 - V, A, 120, .5) * full * ss(0, .25, t)[idx][:, None] * [1, .35, 1]
        return V, Q

    def add(s, *a): [s.P.extend(x) if isinstance(x, list) else s.P.append(x) for x in a]

    def legs(s, mat, low=.12, top=.56, off=.008, loose=.008, frames=25):
        p = s.p; V, Q, W = p.region('helper-tights', lambda V, W: (V[:, 1] > low) & (V[:, 1] < top) & (W[:, [BI[b] for b in ('Arm.L.U', 'Arm.R.U', 'Arm.L.L', 'Arm.R.L')]].sum(1) < .1), 2); A = adjacency(len(V), Q); V = smooth(V, A, 8, .5); V += vnormals(V, Q) * (off + loose * ss(.5, .3, V[:, 1]))[:, None]; V0 = V; V = drape(V, Q, ss(.02, .004, edge_dist(V, Q)), s.col, frames=frames, shrink=-.10, bend=.3); s.clean(V, V0); s.trousers = V; return garment(p, V, Q, W, mat, .004, lining=False, name='legs')

    def panel(s, X, Q, W, keep, off, mat, relax=6, thick=.004, **kw):
        """an apron or bodice cut out of a finished garment and lifted off it"""
        m = keep(X); q = Q[m[Q].all(1)]; V, q, w = compact(X, q, W); N = vnormals(V, q); V = V + N * off; A = adjacency(len(V), q); b = np.unique(border(q)); 
        Ab = adjacency(len(V), np.concatenate([border(q), border(q)[:, ::-1]], 0)) if len(b) else None
        if Ab is not None:
            d = np.maximum(np.asarray(Ab.sum(1)), 1)
            for _ in range(14): Z = Ab @ V / d; V[b] = V[b] * .5 + Z[b] * .5
        V = smooth(V, A, relax, .5, fix=b); V = np.where((s.lift(V, X, N) < off * .6)[:, None], V + N * off * .5, V); return V, q, w

    def lift(s, V, X, N): d, i = cKDTree(X).query(V); return ((V - X[i]) * N).sum(1)

    def hand(s, sd):
        """middle of the closed hand and the way its thumb points, in B"""
        p = s.p; W = np.tile(rigid(f'Arm.{sd}.L'), (len(p.Vall), 1)); g = [p.fit(p.fing[f, 2, sd][None], rigid(f'Arm.{sd}.L')[None])[0] for f in (2, 3, 4, 5)]; h = [p.fit(p.tip[f, sd][None], rigid(f'Arm.{sd}.L')[None])[0] for f in (2, 3, 4, 5)]; k = [p.fit(p.fing[f, 1, sd][None], rigid(f'Arm.{sd}.L')[None])[0] for f in (2, 3, 4, 5)]; w = rigid(f'Arm.{sd}.L')[None]; b = lambda a: p.bind((np.mean(a, 0) - V3(0, s.p.low, 0))[None], w)[0]; c = (b(g) + b(h) + b(k)) / 3; ax = nz(b([g[0], k[0]]) - b([g[3], k[3]])); return c, ax

    def core(s):
        """for the two smallest levels: one closed body and two closed arms in place of thin cloth, which tears when it is thinned; each spot takes its look from the cloth nearest to it"""
        p = s.p; G = [a for a in s.P if a.W is not None and a.name in ('skirt', 'blouse', 'tunic', 'coat', 'coatskirt', 'shirt', 'shawl', 'bib', 'apron', 'bodice', 'chest')]; V = np.concatenate([a.V for a in G]); W = np.concatenate([a.W for a in G]); I = np.concatenate([np.full(len(a.V), i) for i, a in enumerate(G)]); at = np.concatenate([a.attr for a in G]); ot = at[:, 2] != -.02; V, W, I, at = V[ot], W[ot], I[ot], at[ot]; tr = cKDTree(V); arm = W[:, [6, 7, 8, 9]].sum(1)
        def mat(c):
            i = tr.query(c.P + c.N * .03, k=1, workers=-1)[1]; n = len(c.P); O = dict(c=np.zeros((n, 3)), h=np.zeros(n), r=np.full(n, .9))
            for g in np.unique(I[i]):
                q = np.flatnonzero(I[i] == g); d = type(c)(**{k: (v[q] if isinstance(v, np.ndarray) and len(v) == n else v) for k, v in c.__dict__.items()}); d.attr = at[i[q]] * [1, 0, 0]; d.ao = np.full(len(q), .85, np.float32); r = G[g].mat(d); O['c'][q] = r['c']; O['r'][q] = r['r']
            return dict(O, ao=.88)
        near = lambda X: W[tr.query(X, k=6)[1]].mean(1); T = V[arm < .30]; lo, hi = T[:, 1].min() + .012, .850; out = []; th = np.linspace(0, 2 * np.pi, 13)[:-1]; R = []
        for y in np.concatenate([np.linspace(lo, .56, 4), np.linspace(.62, hi, 5)]):
            q = T[np.abs(T[:, 1] - y) < .022]; c = np.array([0, y, (np.percentile(q[:, 2], 3) + np.percentile(q[:, 2], 97)) / 2]); R.append(radial(q, c, th, 80, .30, -.002))
        c = R[-1].mean(0); R.append(V3(0, .868, -.006) + nz(R[-1] - c) * .042); inn = loft([x.mean(0) + (x - x.mean(0)) * (1 - .011 / max(.02, np.linalg.norm(x - x.mean(0), axis=1).mean())) for x in R[:-1]], mat, share=.8); inn.W = near(inn.V); inn.W[:, [6, 7, 8, 9]] *= .4; inn.W /= inn.W.sum(1, keepdims=True); inn.only = 2; out.append(inn)
        t = loft(R, mat, share=1.6, keep=3); X = t.V.copy(); w = near(X); w[:, [6, 7, 8, 9]] *= .4; t.W = w / w.sum(1, keepdims=True); t.only = 3; out.append(t); th = np.linspace(0, 2 * np.pi, 8)[:-1]
        for sd, x in (('L', 1), ('R', -1)):
            a, b, c = p.J['sh'] * [x, 1, 1], p.el[sd], p.wr[sd]; q = V[W[:, [BI[f'Arm.{sd}.U'], BI[f'Arm.{sd}.L']]].sum(1) > .6]; d2 = nz(c - b); end = max(0, np.percentile((q - b) @ d2, 97)); st = [(a + (b - a) * u, nz(b - a)) for u in (-.04, .22, .72)]; e2 = (q - a) @ nz(b - a)
            if end > .02: st += [(b, nz(nz(b - a) + d2)), (b + d2 * end, d2)]
            else: m = np.percentile(e2, 97); st = [(a + nz(b - a) * m * u, nz(b - a)) for u in (-.04, .4, 1)]
            R = []
            for k, u in st:
                z = q[np.abs((q - k) @ u) < .022]; O = ortho(u, (0, 0, 1)); r = np.percentile(np.linalg.norm(np.cross(z - k, u), axis=1), 62) if len(z) else .03; k = k + ((z.min(0) + z.max(0)) / 2 - k) * .5 if len(z) else k; r = min(r, .034) if not R else r; R.append([k + r * (np.cos(v) * O[1] + np.sin(v) * O[2]) for v in th])
            t = loft(R, mat, share=1.2, keep=3); t.W = near(t.V); t.only = 3; out.append(t)
        for a in G: a.keep = min(a.keep, 2)
        for a in out: a.prism = None
        for a in s.P:
            if a.name == 'head': a.floor2, a.floor3 = 240, 64
            if a.name == 'coatskirt': a.floor2 = 230
        return out

    def finish(s, size=2048, budgets=(13500, 4600, 1300, 340)):
        for a in s.P:
            if a.W is not None: a.prism = None
        if os.environ.get('DRAFT'): size, budgets = 1024, budgets[:1]
        n = 'folk-' + s.kind; rig = HamletRig(s.p); import json; os.makedirs(f'{kit.OUT}/{n}', exist_ok=True); json.dump({sd: dict(c=s.hand(sd)[0].tolist(), d=shaftdir(s.p, sd)[0].tolist()) for sd in 'LR'}, open(f'{kit.OUT}/{n}/grip.json', 'w')); kit.build(n, s.P, budgets, size, rig, weights_fn(rig, s.p), low=[] if os.environ.get('DRAFT') else s.core(), ao_dist=.30, ao_rays=int(os.environ.get('AO', 24))); return rig


def trader():
    s = Wear('trader'); p = s.p; s.add(skin_parts(p, .83, dict(L=.12, R=.12), low=.095, wide=.115))
    sk, Q = s.skirt(waist=.625, hem=.082, flare=.62, pleats=15, amp=.06, bend=.9, shrink=0); W = skirtW()(sk); s.add(garment(p, sk, Q, W, fab('#8c3f2c', trim=LIME, hem=.014, dirt=.5), .005, name='skirt', share=1.2))
    bl, Qb, Wb = s.top(low=.60, neck=.842, sleeve=.16, loose=.010, off=.005); s.add(garment(p, bl, Qb, Wb, fab('#d3c19a', hem=.006, dirt=.1), .004, lining=False, name='blouse', share=1.2))
    for sd in 'LR': S2, E2, W2, du, dl = p.M[sd]; O = ortho(dl); r = .031; c = E2 + dl * .022; th = np.linspace(0, 2 * np.pi, 21)[:-1]; t = tube([c + r * (np.cos(a) * O[1] + np.sin(a) * O[2]) for a in th], .0085, fab('#c8b58c', hem=0, dirt=0), sides=8, closed=True, lump=.18, seed=3, squash=1.3, keep=2); t.W = p.nearW(np.array([c]), 12).repeat(len(t.V), 0); t.V = p.bind(t.V, t.W); s.add(t)
    # bodice, laced
    V, q, w = s.panel(bl, Qb, Wb, lambda X: (X[:, 1] < .775 - .05 * ss(.05, .0, np.abs(X[:, 0])) * (X[:, 2] > 0) + .03 * ss(.05, .08, np.abs(X[:, 0]))) & (np.abs(X[:, 0]) < .108) & (Wb[:, [6, 7, 8, 9]].sum(1) < .42) & ~((np.abs(X[:, 0]) < .012) & (X[:, 2] > 0)), .006, None, relax=16); w = w.copy(); w[:, [6, 7, 8, 9]] *= .35; w /= w.sum(1, keepdims=True); s.add(garment(p, V, q, w, hide('#5b4330', wear=.5), .005, lining=False, name='bodice', share=.9))
    B = p.bind(V, w)
    for i in range(6): y = .655 + i * .017; q_ = B[(np.abs(B[:, 1] - y) < .01) & (B[:, 2] > 0) & (np.abs(B[:, 0]) < .03)]; z = np.percentile(q_[:, 2], 85) + .002; t = tube([V3(-.021, y - .003, z - .002), V3(0, y + .003, z + .0005), V3(.021, y - .003, z - .002)], .0020, fab(LIME, hem=0, dirt=0), sides=5, n=5, keep=0, prism=False, share=.3); t.W = np.tile(rigid('Spine'), (len(t.V), 1)); s.add(t)
    # apron over the skirt, waistband, belt
    V, q, w = s.panel(sk, Q, W, lambda X: (np.abs(np.arctan2(X[:, 0], X[:, 2])) < np.radians(44)) & (X[:, 1] > .185) & (X[:, 2] > 0), .008, None, relax=10); s.add(garment(p, V, q, w, fab('#cfc09a', trim='#8c3f2c', hem=.009, dirt=.55, patch=[(-.045, .33, 1, .022, '#7e8a55')]), .005, name='apron', share=1.0))
    al = np.concatenate([sk, bl]); s.add(band(p, ringpts(al, .620, off=.007), .034, .005, fab('#bfae86', hem=0, dirt=.1), name='waistband', share=.5)); s.add(band(p, ringpts(al, lambda t: .592 - .014 * np.cos(t - .5), off=.011), .022, .0045, strap(), name='belt', share=.5))
    def pouch(a, y, k, col, bone='Root'):
        r = ringpts(al, y + .03, off=.018 + .012 * k); i = int((np.radians(a) + np.pi) / (2 * np.pi) * len(r)) % len(r); c = r[i]; o = nz(c * [1, 0, 1]); sd = V3(o[2], 0, -o[0]); b = Body().ell(c + V3(0, -.034 * k, 0), V3(.026, .034, .017) * k, x=sd, k=.01).ell(c + V3(0, -.012 * k, 0) + o * .002, V3(.027, .018, .019) * k, x=sd, k=.004); P_ = sculpt(b, .0016, hide(col, hem=0), 20000, bone=bone, share=.7, keep=2); s.add(P_); s.add(ball(c + o * .021 * k + V3(0, -.022 * k, 0), .0042 * k, brass, res=1, bone=bone, keep=0, share=.3))
        for z in (-.012, .012): s.add(tube([c + sd * z * k + V3(0, .014, 0) + o * -.002, c + sd * z * k + V3(0, -.004, 0) + o * .012 * k], .0032, strap(), sides=5, n=3, bone=bone, keep=0, prism=False, share=.3))
    pouch(62, .572, 1.15, '#6d4b2e'); pouch(98, .568, .9, '#7d5a35'); pouch(-66, .572, 1.0, '#54381f')
    # strings of beads: a trader's goods
    n = ringpts(bl, .822, off=.004, bw=.02)
    for y, rr, cols in ((.0, .0052, ('#b4682e', '#3f6a63')), (-.020, .0046, ('#c9a24a', '#7c3226'))):
        for i, t in enumerate(np.linspace(-np.pi * .62, np.pi * .62, 21)):
            Bf = p.bind(bl, Wb); x = .046 * np.sin(t) * (1 + abs(y) * 9); yy = .838 + y - (.030 + abs(y)) * np.cos(t * .8) ** 2; q_ = Bf[np.hypot(Bf[:, 0] - x, Bf[:, 1] - yy) < .012]; q_ = q_[q_[:, 2] > np.median(q_[:, 2]) - .02] if len(q_) else q_
            if len(q_): s.add(ball(V3(x, yy, max(np.percentile(q_[:, 2], 92), front(p, x, yy) if yy > .795 and abs(x) < .05 else 0) + rr * .8 + (.004 if yy < .80 else 0)), rr, fab(cols[i % 2], hem=0, dirt=0, rough=.35), res=1, bone='Spine', keep=1, share=.15))
    # headscarf: tied at the nape, a lock of hair at the brow
    s.add(cap(p, lambda a: 70 + 30 * ss(25, 70, abs(a)) + 34 * ss(80, 150, abs(a)), .0045, hairm('#4a2e1b', '#8a5a34', co=meridians((0, .95, 0), (0, .2, -1))), tuck=True, keep=1, thick=.004, share=1.2))
    ed = lambda a: 58 + 38 * ss(30, 85, abs(a)) + 46 * ss(80, 150, abs(a)); s.add(cap(p, ed, .0095, fab('#c08a2e', trim='#7c3226', hem=.007, dirt=.1), n=26, m=72, thick=.005, bump=lambda G: nz(G - V3(0, .95, 0)) * (.0022 * np.sin(np.arctan2(G[..., 0], -G[..., 2]) * 9 + G[..., 1] * 60) * ss(.03, -.06, G[..., 2]))[..., None], swell=lambda t, f, u: .010 * ss(120, 180, np.abs(t)) * u, share=2.4))
    b = Body(); k0 = nape(p, 140, .014); b.ell(k0, V3(.016, .013, .012), k=.006)
    for x in (1, -1): b.chain([k0, k0 + V3(.018 * x, -.012, -.010), k0 + V3(.026 * x, -.045, -.010), k0 + V3(.030 * x, -.075, -.004)], [.008, .013, .015, .006], k=.008, side=(0, 0, 1), sq=.45)
    t = sculpt(b, .0018, fab('#c08a2e', hem=0, dirt=.1), 20000, amp=.0016, nf=60, share=.8, keep=2); z = .55 + .45 * ss(k0[1] - .06, k0[1] - .01, t.V[:, 1]); t.W = np.outer(z, rigid('Head')) + np.outer(1 - z, rigid('Neck')); s.add(t)
    for x in (1, -1): e = p.eyes[0 if x > 0 else 1]; s.add(tube(np.array([V3(np.sin(a) * .007, -np.cos(a) * .007, 0) for a in np.linspace(0, 6.28, 11)[:-1]]) + V3(x * .0535, .915, .004), .0016, brass, sides=5, closed=True, bone='Head', keep=0, share=.3)); s.P[-1].floor = 60
    s.add(boots(p, hide('#5a3f2a', hem=0), top=.13)); return s


def shaftdir(p, sd):
    """the way a held shaft points in the rest pose, so that it stands upright when the forearm is level and the thumb is up"""
    x = 1 if sd == 'L' else -1; L = nz(p.J['dirL'] * V3(x, 1, 1)); q = nz(V3(-x, 0, 0) - L * (V3(-x, 0, 0) @ L)); t = nz(np.cross(L, q)); return t * np.sign(t[2]), L


def beard(p, col, light, length=.10, wide=1., bushy=1., moustache=True, seed=1):
    """from the sideburns round the jaw, over the chin and down"""
    ey = p.eyes[0][1]; z = lambda x, y: front(p, x, y); out = []; cy = ey - .076; wd = lambda y, z_: (lambda q: float(np.percentile(np.abs(q[:, 0]), 90)))(p.fb[(np.abs(p.fb[:, 1] - y) < .008) & (np.abs(p.fb[:, 2] - z_) < .008)]); b = Body(); mz = z(0, ey - .062)
    for x in (1, -1): b.chain([V3(wd(ey - .010, .018) * x, ey - .010, .018), V3((wd(ey - .036, .026) - .002) * x, ey - .036, .026), V3((wd(ey - .058, .040) - .003) * x, ey - .060, .042), V3(.024 * x, cy - .004, mz - .014), V3(0, cy - .012, mz - .008)], np.array([.0035, .0065, .0125 * (1 + bushy) / 2, .017 * bushy, .019 * bushy]), k=.010)
    b.chain([V3(0, cy - .004, mz - .008), V3(0, cy - .4 * length, mz - .002), V3(0, cy - .75 * length, mz + .002), V3(.004, cy - length, mz + .000)], [.026 * wide, .030 * wide, .022 * wide, .006], k=.016, sq=.80, side=(0, 0, 1)); fl = lambda v: nz(np.stack([-v[:, 0] * 2.5, -.6 + 0 * v[:, 0], .25 + 0 * v[:, 0]], 1))
    ww = lambda v: np.outer(ss(cy - .055, cy - .01, v[:, 1]) * .8 + .2, rigid('Head')) + np.outer(.8 - .8 * ss(cy - .055, cy - .01, v[:, 1]), rigid('Neck')); out.append(sculpt(b, .0018, hairm(col, light, co=falls), 40000, flow=fl, W=ww, amp=.0030, nf=70, share=1.6, dens=1.2, keep=3)); rg = np.random.default_rng(seed)
    for i in range(34):      # locks that break the outline
        t = rg.uniform(-1, 1); u = rg.uniform(.05, .85); a = V3(t * .028 * wide * (1 - u * .4), cy - u * length, mz + .010 * (1 - t * t) + .004); d = nz(V3(-t * .25 + rg.uniform(-.2, .2), -1, .18)); l = rg.uniform(.018, .034) * bushy; q = tube([a, a + d * l * .5 + V3(0, 0, .004), a + d * l + V3(rg.uniform(-.004, .004), 0, .001)], [.0048, .0042, .0008], hairm(col, light), sides=5, n=4, squash=.5, prism=False, keep=0, share=.3); q.W = ww(q.V); out.append(q)
    if moustache:
        ny = ey - .043
        for x in (1, -1): out.append(tube([V3(.002 * x, ny, z(0, ny) + .001), V3(.014 * x, ny - .003, z(.014 * x, ny - .003) + .003), V3(.026 * x, ny - .013, z(.026 * x, ny - .013) + .004), V3(.031 * x, ny - .026, z(.030 * x, ny - .026) + .004)], [.0050, .0066, .0052, .0014], hairm(col, light), sides=7, n=9, lump=.12, bone='Head', keep=1, share=.5, prism=False)); out[-1].floor = 90
    return out


def locks(p, col, light, th, ph0, ph1, n, length, seed=2, r=.0055, off=.008):
    """loose strands lying on the head, between two angles from the crown"""
    rg = np.random.default_rng(seed); out = []
    for i in range(n):
        a = np.radians(rg.uniform(*th)) * rg.choice([-1, 1]); b = np.radians(rg.uniform(ph0, ph1)); k = np.linspace(0, 1, 4); G = shell(p, np.full((4, 1), a) + rg.uniform(-.12, .12) * k[:, None], b + k[:, None] * length, np.full((4, 1), off), smoothk=0)[:, 0]; out.append(tube(G, np.array([.6, 1, .8, .15]) * r, hairm(col, light), sides=5, n=6, squash=.5, bone='Head', keep=0, prism=False, share=.3))
    return out


def reeve():
    s = Wear('reeve'); p = s.p; s.add(skin_parts(p, .83, dict(L=.80, R=.80))); s.add([fl(q, 90) for q in brows(p, '#a9a49a', .95, light='#e6e2d8')]); COAT, WINE = '#3f5a3c', '#7c2632'
    tu, Qt = s.skirt(waist=.62, hem=.30, flare=.16, pleats=11, amp=.03, frames=40); Wt = skirtW(full=.34, slack=.85)(tu); s.add(garment(p, tu, Qt, Wt, fab('#b39a62', trim=WINE, hem=.012, dirt=.2), .005, name='tunic', share=.8))
    V, Q, W = p.region('helper-tights', lambda V, W: (V[:, 1] > .58) & (V[:, 1] < .850) & (np.abs(V[:, 0]) < .052) & (V[:, 2] > -.0) & (W[:, [6, 8]].sum(1) < .3), 2); V = smooth(V, adjacency(len(V), Q), 10); V += vnormals(V, Q) * .001; s.add(garment(p, V, Q, W, fab('#b39a62', hem=.004, dirt=0), .003, lining=False, name='chest', share=.5, keep=2))
    ct, Qc, Wc = s.top(low=.60, neck=.845, sleeve=.86, off=.009, loose=.010); ct, Qc, Wc = neat(ct, Qc, Wc, lambda X: ~((X[:, 2] > .0) & (np.abs(X[:, 0]) < .014 + .030 * ss(.68, .84, X[:, 1])))); wool = fab(COAT, trim='#b39a62', hem=.011, dirt=.25, wear=.6); s.add(garment(p, ct, Qc, Wc, wool, .006, lining=False, name='coat', share=1.3))
    sk, Q2 = s.skirt(waist=.625, hem=.150, flare=.30, pleats=9, amp=.05, frontcut=13, extra=[(tu, tris(Qt))], puff=.022); W2 = skirtW(full=.34)(sk); s.add(garment(p, sk, Q2, W2, wool, .006, name='coatskirt', share=1.3))
    s.add(s.legs(fab('#5a4b38', hem=0, dirt=.6))); s.add(boots(p, hide('#4a3322', hem=0), top=.165))
    # turned-down collar, cuffs, sash
    al = np.concatenate([ct, sk, tu]); N = 40; th = np.linspace(-np.pi * .86, np.pi * .86, N); Bc = p.bind(ct, Wc); R_ = []
    for t in th:
        t2 = t + np.pi; d = V3(np.sin(t2), 0, np.cos(t2)); fr = abs(t) / np.pi; base = V3(0, .862 - .035 * ss(.45, .86, fr), -.004) + d * (.050 + .012 * ss(.4, .8, fr)) + V3(0, -.03 * ss(.6, .86, fr), .012 * ss(.5, .86, fr)); R_.append([base + d * .000, base + d * .010 + V3(0, .010, 0), base + d * .021 + V3(0, .001, 0), base + d * .030 + V3(0, -.014, 0), base + d * (.037 + .008 * np.sin(fr * 3)) + V3(0, -.036, 0)])
    G = np.array(R_); q = sheet(G, .007, fab('#5b4a34', hem=.004, dirt=0, thread=700), crease=180, share=.7, keep=2); q.floor = 460; q.floor2 = 110; q.W = np.tile(rigid('Spine') * .85 + rigid('Neck') * .15, (len(q.V), 1)); s.add(q)
    s.add(band(p, ringpts(al, lambda t: .606 - .016 * np.cos(t), off=.007), .062, .006, fab(WINE, hem=0, dirt=0, wear=.8), name='sash', share=.8, lump=.0022)); r = ringpts(al, .585, off=.016)
    for k, (a, l) in enumerate(((38, .20), (47, .155))): c = r[int((np.radians(a) + np.pi) / PI2_ * len(r))]; o = nz(c * [1, 0, 1]); sd = V3(o[2], 0, -o[0]); G = np.array([[c + sd * (u * (.016 + .006 * v)) + V3(0, -v * l + .012, 0) + o * (.004 + .006 * np.sin(v * 5 + u * 2) + .004 * k + .010 * v) for u in (-1, -.5, 0, .5, 1)] for v in np.linspace(0, 1, 9)]); q = sheet(G, .004, fab(WINE, trim='#c9a24a', hem=.006, dirt=0), share=.5, keep=2); q.W = skirtW(full=.34)(q.V); s.add(q)
    b = Body().ell(r[int((np.radians(42) + np.pi) / PI2_ * len(r))] + V3(0, .020, 0), V3(.020, .018, .014)); s.add(sculpt(b, .002, fab(WINE, hem=0, dirt=0), 4000, bone='Root', amp=.002, nf=70, keep=1, share=.4))
    # chain of office: brass links over the shoulders to a medal on the breast
    path = spline([V3(0, .846, -.070), V3(.050, .850, -.060), V3(.082, .846, -.020), V3(.080, .832, .030), V3(.052, .790, .080), V3(.022, .748, .095), V3(0, .735, .098)], 60); path = np.concatenate([path, (path * [-1, 1, 1])[::-1][1:]]); al2 = np.concatenate([Bc, p.bind(V, W)]); tr = cKDTree(al2); nn = np.concatenate([vnormals(Bc, Qc), vnormals(p.bind(V, W), Q)]); 
    for _ in range(3): d, i = tr.query(path, k=8); q_ = al2[i].mean(1); n_ = nz(nn[i].mean(1)); path = path + n_ * np.clip(((q_ - path) * n_).sum(1) + .005, -.1, .1)[:, None]
    L = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))]); at = np.arange(.004, L[-1], .0112)
    for j, l in enumerate(at):
        c = np.array([np.interp(l, L, path[:, k]) for k in range(3)]); t = nz(np.array([np.interp(l + .003, L, path[:, k]) for k in range(3)]) - c); n = nz(nn[tr.query(c)[1]]); n = nz(n - t * (n @ t)); sd = np.cross(t, n)
        e = ball(0, (.0062, .0052, .0026) if j % 2 else (.0052, .0036, .0022), brass, res=1, bone='Spine', keep=1 if j % 2 else 0, share=.2); e.V = c + n * .0012 + e.V @ np.stack([t, sd, n]); e.floor = 26; s.add(e)
    c = path[len(path) // 2] + V3(0, -.020, .004); s.add(lathe([(.001, -.003), (.017, -.003), (.020, 0), (.017, .003), (.013, .0025), (.010, .005), (.001, .006)], brass, 18).move(T((0, 0, 0), rot((1, 0, 0), 82))).move(T(c))); s.P[-1].bone = 'Spine'
    if s.P[-1].prism: s.P[-1].prism.bone = 'Spine'
    # hair, beard, felt cap
    s.add(beard(p, '#b3aea4', '#f3f0e8', .105, 1.0, 1.0)); HA = ('#a5a096', '#ebe7de'); s.add(cap(p, lambda a: 68 + 30 * ss(40, 75, abs(a)) + 44 * ss(80, 140, abs(a)), .0085, hairm(*HA, co=meridians((0, .95, 0), (0, 1, -.3)), dark=.6), tuck=True, n=20, thick=.007, keep=3, swell=lambda t, f, u: .012 * ss(70, 125, f) * ss(70, 130, np.abs(t)), bump=lambda G: nz(G - V3(0, .95, 0)) * ((noise(G.reshape(-1, 3), 90, 2, 4).reshape(G.shape[:2]) - .5) * .007)[..., None], share=.9)); s.add(locks(p, *HA, (95, 178), 88, 112, 26, .42, off=.018))
    felt = fab('#6f2430', hem=0, dirt=0, thread=500, wear=.7); a = np.linspace(0, PI2_, 33)[:-1]; e = lambda A: 60 + 22 * ss(35, 110, abs(A)); base = shell(p, a[None], np.radians([[e(np.degrees((x + np.pi) % PI2_ - np.pi)) for x in a]]), np.full((1, 32), .013), smoothk=0)[0]; cc = base.mean(0); up = nz(np.cross(base[8] - base[0], base[16] - base[0])); up = up * np.sign(up[1]); R3 = []
    for h, k, bk in ((-.004, .97, 0), (.0, 1.03, 0), (.016, 1.06, 0), (.034, 1.05, -.003), (.050, .96, -.008), (.062, .78, -.016), (.069, .52, -.026), (.070, .2, -.034)): q = cc + (base - cc) * k + up * h + V3(0, 0, bk); q += nz(base - cc) * (.0022 * np.sin(a * 5 + h * 90) + .0018 * np.sin(a * 11 - h * 130))[:, None] * ss(0, .03, h); R3.append(q)
    s.add(fl(loft(R3, felt, bone='Head', crease=180, share=1.0), 480)); s.P[-1].floor2, s.P[-1].floor3 = 84, 22; s.add(tube(cc + (base - cc) * 1.075 + up * .008, .0115, fab('#8a7a5c', hem=0, dirt=0, thread=400, wear=1.), sides=9, closed=True, lump=.16, squash=1.25, seed=5, bone='Head', keep=2, share=.6)); s.P[-1].prism = None; s.P[-1].floor, s.P[-1].floor2 = 400, 60
    f = cc + (base[0] - cc) * 1.13 + up * .016; s.add(ball(f, (.0085, .0085, .004), brass, res=2, bone='Head', keep=1, share=.3))
    # staff
    c, _ = s.hand('R'); d, L_ = shaftdir(p, 'R'); w = nz(np.cross(d, L_)); P_ = [c + d * z + w * .004 * np.sin(z * 9) + L_ * .003 * np.sin(z * 13 + 1) for z in np.linspace(-.600, .50, 14)]; s.add(tube(P_, [.0095, .0100, .0098, .0108, .0112, .0125], staffwood(), sides=9, n=34, lump=.07, seed=3, bone='Arm.R.L', keep=3, share=.8)); e = P_[-1]
    H = [e, e + d * .040 - L_ * .004, e + d * .085 - L_ * .024, e + d * .118 + L_ * .000, e + d * .110 + L_ * .030, e + d * .078 + L_ * .032, e + d * .066 + L_ * .012]; s.add(tube(H, [.0125, .0125, .0115, .0105, .0095, .0085, .0100], staffwood(), sides=8, n=26, lump=.06, bone='Arm.R.L', keep=3, share=.6, prism=True))
    for z in (.470, .505): s.add(tube([c + d * z + (w * np.cos(a_) + L_ * np.sin(a_)) * .0130 for a_ in np.linspace(0, PI2_, 13)[:-1]], .0040, brass, sides=6, closed=True, bone='Arm.R.L', keep=1, share=.3))
    s.add(tube([c - d * .600, c - d * .570], [.0115, .0125], steel, sides=9, n=2, crease=40, bone='Arm.R.L', keep=1, share=.3)); s.add(ball(e + d * .090 + L_ * .006, .0085, fab(LIME, hem=0, dirt=0, rough=.3), res=2, bone='Arm.R.L', keep=1, share=.3))
    for k, l in ((-1, .10), (1, .075)): G = np.array([[c + d * (.488 - v * l) + w * k * .014 + L_ * (.006 * np.sin(v * 7) + u * .007) + w * k * .004 * v for u in (-1, 0, 1)] for v in np.linspace(0, 1, 7)]); s.add(sheet(G, .0025, fab(WINE, hem=0, dirt=0), bone='Arm.R.L', keep=1, share=.3))
    return s


PI2_ = 2 * np.pi


def smith():
    s = Wear('smith'); p = s.p; s.add(skin_parts(p, .83, dict(L=None, R=None), tone='#e6bd95')); HA = ('#3a271b', '#75502f')
    s.add(s.legs(fab('#4f4638', hem=0, dirt=.6, patch=[(.07, .30, 1, .022, '#7e8a55')]), low=.13)); s.add(boots(p, hide('#3f2b1d', hem=0), top=.180))
    tu, Qt = s.skirt(waist=.62, hem=.395, flare=.14, pleats=13, amp=.03, frames=35); Wt = skirtW(top=.55, full=.38, slack=.85)(tu); sh = fab('#8d8463', trim=LIME, hem=.010, dirt=.1); s.add(garment(p, tu, Qt, Wt, sh, .005, name='tunic', share=.8))
    tp, Qs, Ws = s.top(low=.60, neck=.842, sleeve=-.62, off=.006, loose=.012); s.add(garment(p, tp, Qs, Ws, sh, .004, lining=False, name='shirt', share=1.2))
    for sd in 'LR':
        S2, E2, W2, du, dl = p.M[sd]
        # bracer
        rr = []
        for k in np.linspace(.40, .84, 7): c = E2 + dl * p.J['fore'] * k; v = p.Vall[(np.abs((p.Vall - c) @ dl) < .008) & (p.W[:, BI[f'Arm.{sd}.L']] > .8)]; v = v[np.linalg.norm(v - c, axis=1) < .06]; a = np.linspace(0, PI2_, 19)[:-1]; O2 = ortho(dl); cc = v.mean(0); dirs = [np.cos(x) * O2[1] + np.sin(x) * O2[2] for x in a]; rr.append([cc + d * (np.percentile((v - cc) @ d, 99) + .0105) for d in dirs])
        rr = np.array(rr)
        for _ in range(3): rr = (np.roll(rr, 1, 1) + np.roll(rr, -1, 1) + 2 * rr) / 4
        t = loft(rr, hide('#54381f', hem=0), share=.6, keep=2, crease=70); t.floor = 150; t.W = p.nearW(t.V); t.V = p.bind(t.V, t.W); s.add(t)
        for k in (1, 3, 5): t = tube([x + nz(x - np.mean(rr[k], 0)) * .001 for x in np.array(rr[k])], .0024, strap('#2e1d12'), sides=5, closed=True, keep=0, share=.3); t.W = np.tile(rigid(f'Arm.{sd}.L'), (len(t.V), 1)); t.V = p.bind(t.V, t.W); s.add(t)
    # apron: a bib and a hanging front, cut from thick hide
    HD = hide('#6b4629', wear=.9, hem=.008, burn=.8); V, q, w = s.panel(tp, Qs, Ws, lambda X: (np.abs(X[:, 0]) < .066 + .03 * ss(.72, .62, X[:, 1])) & (X[:, 1] < .775) & (X[:, 2] > 0) & (Ws[:, [6, 8]].sum(1) < .3), .006, None, relax=16); s.add(garment(p, V, q, w, HD, .005, lining=False, name='bib', share=.8)); Bb = V
    base = np.concatenate([tp, tu, s.trousers]); ys = np.linspace(.628, .215, 34); az = np.radians(np.linspace(-62, 62, 45)); G = []; hold = 0
    for y in ys: q = ringpts(base, y, off=.010, m=72); r_ = np.hypot(q[:, 0], q[:, 2]); r_ = np.interp(az, np.linspace(-np.pi, np.pi, 73)[:-1], r_); r_ = np.maximum(r_, hold); hold = r_ - .0006; G.append(np.stack([r_ * np.sin(az), y + .012 * (np.abs(az) / 1.08) ** 2 * ss(.4, .2, y), r_ * np.cos(az)], 1))
    G = np.array(G); u_ = np.linspace(0, 1, 34)[:, None]; k_ = .0045 * np.sin(az * 6.5 + 1.2 * np.sin(u_ * 3))[..., :] * u_
    for _ in range(12): G[1:-1] = (G[:-2] + G[2:] + 2 * G[1:-1]) / 4; G[:, 1:-1] = (G[:, :-2] + G[:, 2:] + 2 * G[:, 1:-1]) / 4
    G = G + nz(G * [1, 0, 1]) * k_[..., None] * 1.; G[..., 2] += .004 * u_; ap = G.reshape(-1, 3); i, j = np.meshgrid(np.arange(33), np.arange(44), indexing='ij'); Qa = np.stack([i * 45 + j, (i + 1) * 45 + j, (i + 1) * 45 + j + 1, i * 45 + j + 1], -1).reshape(-1, 4); Qa = Qa if (vnormals(ap, Qa) * ap)[:, [0, 2]].sum() > 0 else Qa[:, ::-1]
    s.add(garment(p, ap, Qa, skirtW(top=.55, full=.34, slack=.92)(ap), HD, .006, name='apron', share=1.0))
    al = np.concatenate([tp, tu, ap, Bb])
    for x in (1, -1):
        B = np.concatenate([p.bind(tp, Ws)]); pts = [V3(.052 * x, .770, .10), V3(.062 * x, .822, .05), V3(.060 * x, .846, .0), V3(.044 * x, .850, -.040), V3(.0, .848, -.060)]; tr = cKDTree(B); nn = vnormals(B, Qs); P_ = spline(pts, 18)
        for _ in range(3): d, i = tr.query(P_, k=6); n_ = nz(nn[i].mean(1)); P_ = P_ + n_ * (((B[i].mean(1) - P_) * n_).sum(1) + .004)[:, None]
        P_[1:-1] = (P_[:-2] + P_[2:] + 2 * P_[1:-1]) / 4; bn = np.array([nz(nn[tr.query(q)[1]] + nz(q - V3(0, q[1] - .03, 0)) * .8) for q in P_]); t = ribbon(P_, bn, .017, .004, strap('#54361f'), keep=2, share=.4); t.W = np.tile(rigid('Spine'), (len(t.V), 1)); s.add(t); s.add(ball(P_[1] + V3(0, 0, .003), .0055, brass, res=1, bone='Spine', keep=0, share=.2))
    s.add(band(p, ringpts(al, lambda t: .606 - .008 * np.cos(t), off=.006), .028, .006, strap('#4a2f1c'), name='belt', share=.6)); r = ringpts(al, .600, off=.014); z = r[len(r) // 2]
    s.add(tube([z + V3(a, b, .002) for a, b in ((-.018, -.016), (.018, -.016), (.018, .018), (-.018, .018))], .0036, steel, sides=6, closed=True, bone='Root', keep=0, share=.3))
    at = lambda a, y=0, o=0.: (lambda c: (c + V3(0, y, 0) + nz(c * [1, 0, 1]) * o, nz(c * [1, 0, 1])))(r[int((np.radians(a) + np.pi) / PI2_ * len(r)) % len(r)])
    # at the belt: a light hammer through a loop, tongs on the other hip
    c, o = at(82, 0, .012); sd = V3(o[2], 0, -o[0]); s.add(tube([c + V3(0, .030, 0), c + V3(0, -.05, 0) + o * .004, c + V3(0, -.135, 0) + o * .012], .0068, staffwood('#8a633a'), sides=7, n=6, bone='Root', keep=2, share=.4)); s.add(box((.058, .020, .020), steel, c + V3(0, .036, 0), np.stack([sd, V3(0, 1, 0), o], 1), bevel=.003, bone='Root', keep=2, share=.4)); s.add(tube([c - sd * .012 + V3(0, .016, -.0), c + o * .013 + V3(0, .014, 0), c + sd * .012 + V3(0, .016, 0), c + sd * .012 + V3(0, -.012, 0), c + o * .013 + V3(0, -.012, 0), c - sd * .012 + V3(0, -.012, 0)], .0035, strap(), sides=5, closed=True, bone='Root', keep=0, share=.3))
    c, o = at(-80, 0, .010); sd = V3(o[2], 0, -o[0])
    for x in (1, -1): s.add(tube([c + sd * .010 * x + V3(0, .040, 0), c + sd * .012 * x + V3(0, .012, 0), c + V3(0, -.012, 0) + o * .002 * x, c - sd * .010 * x + V3(0, -.075, 0) + o * .006, c - sd * .006 * x + V3(0, -.165, 0) + o * .012], [.0045, .0045, .0052, .0040, .0036], steel, sides=6, n=12, bone='Root', keep=1, share=.4))
    # hair cropped short, brow band, great beard
    s.add(cap(p, lambda a: 63 + 38 * ss(38, 76, abs(a)) - 12 * ss(80, 92, abs(a)) * ss(118, 100, abs(a)) + 26 * ss(100, 145, abs(a)), .0050, hairm(*HA, 1100, co=meridians((0, .95, 0), (0, 1, -.35))), tuck=True, n=18, thick=.005, keep=3, bump=lambda G: nz(G - V3(0, .95, 0)) * ((noise(G.reshape(-1, 3), 130, 2, 4).reshape(G.shape[:2]) - .5) * .004)[..., None], share=1.6)); s.add(beard(p, *HA, .078, 1.25, 1.30))
    a = np.linspace(-np.pi, np.pi, 37)[:-1]; bd = shell(p, a[None], np.radians(68 + 28 * ss(20, 130, np.abs(np.degrees(a)))[None]), np.full((1, 36), .0085), smoothk=0)[0]; s.add(tube(bd, .0095, strap('#6a4527'), sides=7, closed=True, squash=.30, side=(0, 1, 0), bone='Head', keep=2, share=.5)); s.P[-1].prism = None; s.P[-1].floor, s.P[-1].floor2 = 300, 60
    # the hammer in his hand
    c, _ = s.hand('R'); d, L_ = shaftdir(p, 'R'); d2 = nz(d * .90 + L_ * .42); w = nz(np.cross(d2, L_)); f = np.cross(w, d2); s.add(tube([c - d2 * .050, c, c + d2 * .07, c + d2 * .150], [.0095, .0088, .0080, .0085], staffwood('#8a633a'), sides=8, n=9, bone='Arm.R.L', keep=3, share=.5)); s.add(box((.076, .032, .032), steel, c + d2 * .150, np.stack([f, w, d2], 1) if np.linalg.det(np.stack([f, w, d2], 1)) > 0 else np.stack([f, d2, w], 1), bevel=.005, bone='Arm.R.L', keep=3, share=.7))
    return s


def granny():
    s = Wear('granny'); p = s.p; s.add(skin_parts(p, .83, dict(L=.72, R=.72))); HA = ('#aaa59b', '#f0ede6')
    sk, Q = s.skirt(waist=.625, hem=.080, flare=.62, pleats=13, amp=.06, bend=.9, shrink=0); W = skirtW()(sk); s.Qsk = Q; s.add(garment(p, sk, Q, W, fab('#47424c', stripe=('#6d6670', 34, .35), trim='#c9b98f', hem=.013, dirt=.5), .005, name='skirt', share=1.2))
    bl, Qb, Wb = s.top(low=.60, neck=.846, sleeve=.80, loose=.010, off=.006); s.add(garment(p, bl, Qb, Wb, fab('#b9a884', hem=.006, dirt=.1), .004, lining=False, name='blouse', share=1.1))
    V, q, w = s.panel(sk, Q, W, lambda X: (np.abs(np.arctan2(X[:, 0], X[:, 2])) < np.radians(38)) & (X[:, 1] > .235) & (X[:, 2] > 0), .008, None, relax=10); s.add(garment(p, V, q, w, fab('#d2c7ab', trim=LIME, hem=.010, dirt=.5, patch=[(.04, .36, 1, .020, '#a24d36')]), .005, name='apron', share=.8)); al = np.concatenate([sk, bl]); s.add(band(p, ringpts(al, .612, off=.007), .026, .005, fab('#c5b999', hem=0, dirt=0), name='band', share=.5)); s.add(boots(p, hide('#4a3527', hem=0), top=.12))
    # shawl: a deep triangle let fall over the shoulders
    n, m = 30, 88; th = np.linspace(-np.pi * .992, np.pi * .992, m); u = np.linspace(0, 1, n); G = np.zeros((n, m, 3)); nk = p.fb[(np.abs(p.fb[:, 1] - .862) < .01)] if hasattr(p, 'fb') else None
    for j, t in enumerate(th):
        t2 = t + np.pi; ln = .185 + .10 * ss(1.0, .0, abs(t)) + .055 * ss(2.4, 3.05, abs(t)); d = V3(np.sin(t2), 0, np.cos(t2)); r0 = .047
        for i, a in enumerate(u): r = r0 + a * ln; G[i, j] = V3(0, .866 - .022 * ss(1.6, 3.05, abs(t)), -.004) + d * [1.05, 0, .95] * r + V3(0, .012 - .30 * a * ln, 0) + V3(0, .004 * np.sin(t * 9) * a, 0)
    V = G.reshape(-1, 3); i, j = np.meshgrid(np.arange(n - 1), np.arange(m - 1), indexing='ij'); Q = np.stack([i * m + j, (i + 1) * m + j, (i + 1) * m + j + 1, i * m + j + 1], -1).reshape(-1, 4)
    if vnormals(V, Q)[:, 1].mean() < 0: Q = Q[:, ::-1]
    pin = np.repeat(ss(.10, .0, u), m); X = drape(V, Q, pin, [s.col, (bl, tris(Qb))], frames=70, shrink=0, bend=.6, mass=.4, gap=.005); s.clean(X, V); V, Q, W3 = X, Q, p.nearW(X, 24); A = adjacency(len(V), Q); W3 = smooth(W3, A, 25); W3 = W3 * .72 + rigid('Spine') * .28; W3[:, [BI['Arm.L.L'], BI['Arm.R.L']]] *= .3; W3 /= W3.sum(1, keepdims=True); s.add(garment(p, V, Q, W3, fab('#5f7350', two=('#39492f', lambda P: .85 * (np.abs(np.sin(P[:, 1] * 95)) > .72)), trim='#d9c48a', hem=.012, dirt=.05, thread=700, wear=.8), .006, name='shawl', share=1.5)); Bs = p.bind(V, W3); Ns = vnormals(Bs, Q); e = np.arange((n - 1) * m, n * m)
    for k in e[1::2]: t = tube([Bs[k] + Ns[k] * .001, Bs[k] + Ns[k] * .002 + V3(0, -.010, 0), Bs[k] + Ns[k] * .001 + V3(.0015 * np.sin(k), -.022, 0)], [.0022, .0026, .0008], fab('#d9c48a', hem=0, dirt=0), sides=4, n=3, prism=False, keep=0, share=.15); t.W = np.tile(W3[k], (len(t.V), 1)); s.add(t)
    q_ = Bs[(np.abs(Bs[:, 0]) < .03) & (Bs[:, 2] > 0) & (Bs[:, 1] > .76)]; b_ = V3(0, .806, np.percentile(q_[np.abs(q_[:, 1] - .806) < .015][:, 2], 90) + .002) if len(q_) else V3(0, .806, .08); s.add(ball(b_, (.012, .012, .005), brass, res=2, bone='Spine', keep=1, share=.3)); s.P[-1].floor = 80; s.add(ball(b_ + V3(0, 0, .004), (.006, .006, .003), fab('#a24d36', hem=0, dirt=0, rough=.25), res=1, bone='Spine', keep=0, share=.2))
    # white hair drawn back to a bun, loose wisps
    bc = shell(p, np.array([[np.pi]]), np.radians([[58.]]), np.array([[.021]]), smoothk=0)[0, 0]; ba = nz(bc - V3(0, .95, 0)); bO = ortho(ba, (1, 0, 0))
    s.add(cap(p, lambda a: 64 + 34 * ss(35, 80, abs(a)) - 6 * ss(80, 92, abs(a)) * ss(112, 98, abs(a)) + 38 * ss(95, 150, abs(a)), .0060, hairm(*HA, co=meridians((0, .95, 0), (0, .60, -.80)), dark=.6), tuck=True, n=22, m=60, thick=.005, keep=3, flow=lambda v: nz(bc - v), share=1.8)); b = Body().ell(bc, V3(.030, .026, .026), k=.01); a = np.linspace(0, PI2_ * 2.4, 30); s.add(sculpt(b, .0018, hairm(*HA, co=lambda P: np.stack([np.hypot((P - bc) @ bO[1], (P - bc) @ bO[2]), (P - bc) @ ba, 0 * P[:, 0]], 1), dark=.6), 9000, bone='Head', flow=lambda v: nz(np.cross(v - bc, ba)), amp=.002, nf=60, share=.6)); s.add(tube([bc + (bO[1] * np.cos(t) + bO[2] * np.sin(t)) * .024 * (1 - .60 * t / 15) + ba * (.006 + .0012 * t) for t in a], .0068, hairm(*HA, dark=.6), sides=6, n=44, bone='Head', keep=1, prism=False, share=.5)); s.P[-1].floor = 260; s.add(tube([bc + bO[1] * .044 + ba * .012 + bO[2] * .008, bc - bO[1] * .044 + ba * .016 - bO[2] * .008], [.0022, .0030], staffwood(), sides=5, n=2, bone='Head', keep=0, share=.2)); s.add(locks(p, *HA, (55, 95), 62, 88, 12, .36, r=.0030, off=.009))
    # basket on a strap at her left hip
    al = np.concatenate([sk, bl]); r = ringpts(al, .535, off=0.); c = r[int((np.radians(104) + np.pi) / PI2_ * len(r))]; o = nz(c * [1, 0, 1]); sd = V3(o[2], 0, -o[0]); c = c + o * .062 + V3(0, -.030, 0); Mx = np.stack([sd, V3(0, 1, 0), -o], 1)
    if np.linalg.det(Mx) < 0: Mx[:, 0] *= -1
    prof = [(.001, -.050), (.046, -.050), (.052, -.044), (.060, -.010), (.066, .030), (.070, .034), (.064, .036), (.058, .026), (.050, -.020), (.001, -.026)]; bk = lathe(prof, wicker, 26, crease=60, share=.9, bone='Root'); bk.move(T((0, 0, 0), np.diag([1.22, 1, .84]))); bk.move(T(c, Mx)); s.add(bk); rim = [c + Mx @ V3(.082 * np.cos(t), .034, .057 * np.sin(t)) for t in np.linspace(0, PI2_, 25)[:-1]]; s.add(tube(rim, .0052, 'rope', sides=6, closed=True, bone='Root', keep=1, share=.3)); rg = np.random.default_rng(4)
    for i in range(9): t = rg.uniform(0, 6.28); rr = rg.uniform(.0, .8); q0 = c + Mx @ V3(.052 * rr * np.cos(t), rg.uniform(.014, .026), .034 * rr * np.sin(t)); s.add(ball(q0, rg.uniform(.012, .017), fab(['#a24d36', '#c9a24a', '#8d9b4a', '#b4682e'][i % 4], hem=0, dirt=0, rough=.45), res=2, bone='Root', keep=1 if i < 5 else 0, share=.3))
    for i in range(16): t = rg.uniform(0, 6.28); q0 = c + Mx @ V3(.055 * np.cos(t) * .7, .024, .040 * np.sin(t) * .7); d = nz(Mx @ V3(np.cos(t) * .8, 1.1, np.sin(t) * .8)); G = np.array([[q0 + d * l * .055 + nz(np.cross(d, V3(0, 1, .1))) * w_ * .011 * np.sin(np.pi * min(l + .12, .97)) + V3(0, -.020 * l * l, 0) for w_ in (-1, 0, 1)] for l in np.linspace(0, 1, 4)]); s.add(sheet(G, .0016, fab(['#5e7a34', '#7f9440'][i % 2], hem=0, dirt=0), bone='Root', keep=0, share=.2))
    B = np.concatenate([Bs, p.bind(bl, Wb), p.bind(sk, W)]); P_ = [c + Mx @ V3(-.07, .034, 0), V3(.10, .66, -.075), V3(.0, .77, -.105), V3(-.062, .858, -.030), V3(-.050, .80, .085), V3(.03, .70, .115), V3(.10, .60, .080), c + Mx @ V3(.07, .034, 0)]; P_ = spline(P_, 40); tr = cKDTree(B); nn = np.concatenate([Ns, vnormals(p.bind(bl, Wb), Qb), vnormals(p.bind(sk, W), Q0_)]) if (Q0_ := getattr(s, 'Qsk', None)) is not None else None
    if nn is not None:
        for _ in range(4): d, i = tr.query(P_[2:-2], k=8); n_ = nz(nn[i].mean(1)); P_[2:-2] += n_ * np.maximum(((B[i].mean(1) - P_[2:-2]) * n_).sum(1) + .006, -.004)[:, None]
        for _ in range(3): P_[1:-1] = (P_[:-2] + P_[2:] + 2 * P_[1:-1]) / 4
    bn = np.array([nz(nn[tr.query(q, k=6)[1]].mean(0) + nz((q - V3(0, q[1], 0))) * .5) for q in P_]); t = ribbon(P_, bn, .018, .004, strap('#5e4028'), keep=2, share=.5); z = ss(.58, .68, t.V[:, 1]); t.W = np.outer(z, rigid('Spine')) + np.outer(1 - z, rigid('Root')); s.add(t)
    # besom
    c, _ = s.hand('R'); d, L_ = shaftdir(p, 'R'); w = nz(np.cross(d, L_)); s.add(tube([c - d * .47, c - d * .2, c + d * .05, c + d * .25], [.0085, .0082, .0080, .0076], staffwood('#8a6a44', '#4a3420'), sides=8, n=16, lump=.05, bone='Arm.R.L', keep=3, share=.6)); b = Body(); b.cone(c - d * .425, c - d * .600, .014, .040, k=.01, side=w, sq=1.); v0 = c - d * .5
    q = sculpt(Body().chain([c - d * .415, c - d * .455, c - d * .52, c - d * .585], [.013, .017, .029, .036], k=.01), .0024, 'straw', 9000, bone='Arm.R.L', flow=lambda v: nz(np.tile(-d, (len(v), 1)) + (v - v0 - np.outer((v - v0) @ d, d)) * 4), share=.6, amp=.003, nf=70); s.add(q)
    for i in range(46): t = rg.uniform(0, 6.28); rr = np.sqrt(rg.uniform(.1, 1)); f = w * np.cos(t) + L_ * np.sin(t); a = c - d * .50 + f * .026 * rr; s.add(tube([a, a - d * rg.uniform(.088, .112) + f * .016 * rr], [.0026, .0012], 'straw', sides=3, n=2, prism=False, bone='Arm.R.L', keep=0, share=.15))
    for z in (.428, .445): s.add(tube([c - d * z + (w * np.cos(a_) + L_ * np.sin(a_)) * (.0165 if z < .44 else .0185) for a_ in np.linspace(0, PI2_, 13)[:-1]], .0036, 'rope', sides=5, closed=True, bone='Arm.R.L', keep=1, share=.3))
    return s


if __name__ == '__main__':
    for a in sys.argv[1:] or WHO: globals()[a]().finish()
