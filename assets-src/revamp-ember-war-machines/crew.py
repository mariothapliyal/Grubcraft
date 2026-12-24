"""Crew for the war machines, taken from the film yari spearman (branch claude/project-thread-4m4jwr, original work on the CC0
MakeHuman body): spear and banner removed, re-posed, thinned out per detail level, his maps cropped into our atlas."""
import os, sys
import numpy as np
from PIL import Image
from wm import nz, rotm
from export import load, acc
SRC = os.environ.get('YARI_DIR', '/tmp/w/yari')
RECTS = {'face': (0, 0, 512, 512), 'skin': (512, 0, 512, 512), 'lacquer': (1024, 0, 512, 512), 'lacing': (1536, 0, 512, 512), 'kimono': (0, 512, 512, 512), 'hakama': (512, 512, 512, 512), 'leather': (1024, 512, 512, 512), 'metal': (1536, 512, 512, 512),
         'hair': (0, 1024, 512, 512), 'straw': (512, 1024, 512, 512), 'tsuka': (1024, 1024, 512, 512), 'saya': (1536, 1024, 512, 512), 'blade': (0, 1536, 1024, 128), 'eye': (0, 1664, 128, 128), 'lame': (1024, 1536, 512, 512), 'brass': (0, 1792, 512, 256),
         'cord': (512, 1792, 512, 256), 'tabi': (1536, 1536, 512, 512), 'banner': (0, 2048, 1024, 512), 'nobori': (1024, 2048, 512, 512), 'wood': (1536, 2048, 512, 512), 'lamep': (0, 2560, 512, 512), 'teeth': (1024, 2560, 256, 256), 'lacqp': (512, 2560, 512, 512)}
AW, AH = 2048, 3072
G2W = np.array([[1, 0, 0], [0, 0, -1], [0, 1, 0.]])          # glTF -> work space
lin = lambda c: np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)

class Man:
    def __init__(self, vid='B', lod=1, drop=('spear', 'banner'), keep=None):
        self.vid = vid; self.dropped = drop; j, b = load(f'{SRC}/yari_{vid}_film_skinned_lod{lod}.glb'); p = j['meshes'][0]['primitives'][0]; a = {k: acc(j, b, i) for k, i in p['attributes'].items()}; I = acc(j, b, p['indices']).reshape(-1, 3).astype(int)
        sk = j['skins'][0]; self.names = [j['nodes'][k]['name'] for k in sk['joints']]; self.bi = {n: i for i, n in enumerate(self.names)}
        ib = acc(j, b, sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float); self.J = {n: G2W @ np.linalg.inv(ib[i])[:3, 3] for i, n in enumerate(self.names)}
        P = a['POSITION'].astype(float) @ G2W.T; W = np.zeros((len(P), 23)); np.put_along_axis(W, a['JOINTS_0'].astype(int), a['WEIGHTS_0'].astype(float), 1); W[W < 1e-6] = 0
        # put_along_axis with repeated zero joints may lose weight: rebuild
        W[:] = 0
        for q in range(4): np.add.at(W, (np.arange(len(P)), a['JOINTS_0'][:, q].astype(int)), a['WEIGHTS_0'][:, q])
        U = a['TEXCOORD_0'].astype(float); uv = U[I].mean(1) * [AW, AH]; rn = np.full(len(I), '', object)
        for k, (x, y, w, h) in RECTS.items(): rn[(uv[:, 0] >= x) & (uv[:, 0] < x + w) & (uv[:, 1] >= y) & (uv[:, 1] < y + h)] = k
        dom = W.argmax(1)[I[:, 0]]; wr = self.bi['weapon.R']; bn = self.bi['banner']; hp = self.bi['hips']; keepm = np.ones(len(I), bool); self.shaft = None
        sp = (dom == wr) & (rn == 'wood'); q = P[np.unique(I[sp])]; c = q.mean(0); ax = np.linalg.svd(q - c, full_matrices=False)[2][0]; self.shaft = (c, ax * np.sign(ax[2]))
        if 'spear' in drop: keepm &= dom != wr
        if 'banner' in drop: keepm &= (dom != bn) & (rn != 'banner') & (rn != 'nobori')
        if 'sword' in drop: keepm &= ~((dom == hp) & np.isin(rn, ['saya', 'tsuka', 'brass', 'metal', 'cord']))
        if 'hat' in drop: keepm &= ~((dom == self.bi['helmet']) & np.isin(rn, ['lacquer', 'cord', 'brass']))
        if 'top' in drop: keepm &= P[I].mean(1)[:, 2] < 1.02
        if 'armor' in drop: keepm &= ~np.isin(rn, ['lame', 'lacqp', 'lamep', 'lacing'])
        # the left hand becomes a mirror of the closed right one
        hl, hr = self.bi['hand.L'], self.bi['hand.R']; isL = (dom == hl) & (rn == 'skin'); isR = (dom == hr) & (rn == 'skin'); keepm &= ~isL
        if 'hands' in drop: keepm &= ~isR
        wa = W[:, [self.bi[f'{b}.{s}'] for b in ('forearm', 'hand') for s in 'LR']].sum(1); wb = W[:, [self.bi[b] for b in ('hips', 'spine', 'chest', 'thigh.L', 'thigh.R')]].sum(1)
        keepm &= ~((rn == 'cord') & ((wa[I] > .05).any(1) & (wb[I] > .05).any(1)))                 # sword cord caught between hand and hip
        self.F = I[keepm]; self.rn = rn[keepm]; self.P, self.U, self.W = P, U, W
        if 'hands' not in drop:
            f = I[isR]; v, inv = np.unique(f, return_inverse=True); q = P[v]; w = np.zeros((len(v), 23)); w[:, hl] = 1; n = len(self.P)
            # stored where the right hand is; `hand` places it with a mirrored frame
            self.P = np.r_[self.P, q]; self.U = np.r_[self.U, U[v]]; self.W = np.r_[self.W, w]; self.F = np.r_[self.F, inv.reshape(-1, 3)[:, ::-1] + n]; self.rn = np.r_[self.rn, rn[isR]]
            self.W[np.unique(f)] = 0; self.W[np.unique(f), hr] = 1; self.mir = np.zeros(len(self.P), bool); self.mir[n:] = True; fl = self.bi['forearm.L']; self.W[:n, fl] += self.W[:n, hl]; self.W[:n, hl] = 0

        # the breastplate is stiff and the cloth beneath it stays beneath it, whatever the arms do
        if not {'top', 'armor'} & set(drop):
            dm = self.W.argmax(1); c = self.bi['chest']; armb = [self.bi[f'{q}.{s}'] for q in ('clavicle', 'upperarm') for s in 'LR']; v = np.unique(self.F[np.isin(self.rn, ['lame', 'lacqp'])]); self.W[v, c] += self.W[np.ix_(v, armb)].sum(1); self.W[np.ix_(v, armb)] = 0
            d0 = dm[self.F]; z = self.P[self.F].mean(1)[:, 2]; k = (self.rn == 'kimono') & (np.isin(d0, [self.bi['hips'], self.bi['spine'], c, self.bi['thigh.L'], self.bi['thigh.R']]).all(1)) & (z < 1.20); self.F, self.rn = self.F[~k], self.rn[~k]
            v = np.unique(self.F[self.rn == 'kimono']); v = v[np.isin(dm[v], [c, self.bi['spine']] + armb[:2]) & (self.P[v, 2] < 1.36)]; q = self.P[v]; m = self.J['chest']; r = (q - m) * [1, 1, 0]; self.P[v] = q - nz(r) * .014
            a = np.isin(self.rn, ['lame', 'lacqp']); v = np.unique(self.F[a]); N = np.zeros_like(self.P); t = self.P[self.F[a]]; np.add.at(N, self.F[a].ravel(), np.repeat(np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]), 3, 0)); self.P[v] += nz(self.P[v] * [1, 1, 0] - m * [1, 1, 0]) * .008
        # sleeves hang loose in the film pose; keep them near the arm so they do not become spikes when the arm moves
        dom = self.W.argmax(1)
        for s in 'LR':
            for a, b, mx in (('upperarm', 'forearm', .095), ('forearm', 'hand', .062)):
                A, B = self.J[f'{a}.{s}'], self.J[f'{b}.{s}']; m = dom == self.bi[f'{a}.{s}']; d = nz(B - A); L = np.linalg.norm(B - A); q = self.P[m] - A; t = q @ d; r = q - t[:, None] * d; n = np.linalg.norm(r, axis=1); f = np.minimum(1, mx / np.maximum(n, 1e-9)); self.P[m] = A + np.clip(t, -.10, L + .03)[:, None] * d + r * f[:, None]

    def hand(self, side, wrist, fore, shaft):
        """map for a hand: `fore` the forearm's direction, `shaft` what the fist closes on (thumb end)"""
        a, b = self.J['forearm.R'], self.J['hand.R']; f0 = nz(b - a); s0 = self.shaft[1]; s0 = nz(s0 - f0 * (s0 @ f0)); A = np.stack([f0, s0, np.cross(f0, s0)], 1)
        f1 = nz(fore); s1 = np.asarray(shaft, float); s1 = nz(s1 - f1 * (s1 @ f1)); t = np.cross(f1, s1) * (1 if side == 'R' else -1); B = np.stack([f1, s1, t], 1); return (B @ A.T, b, np.asarray(wrist, float))

    def grip(self, side, center, fore, shaft):
        """like hand, but the bar's axis lands on `center`"""
        M, b, w = self.hand(side, (0, 0, 0), fore, shaft); c, ax = self.shaft; k = c + ax * ((b - c) @ ax); return (M, b, np.asarray(center, float) - M @ (k - b))

    def arms(self, maps, side, center, shaft, pole, shoulder=None, lift=None):
        """two-bone arm to a grip; maps: bone -> (R, from, to)"""
        S0, E0, H0 = (self.J[f'{b}.{side}'] for b in ('upperarm', 'forearm', 'hand')); S = S0 if shoulder is None else shoulder; l1, l2 = np.linalg.norm(E0 - S0), np.linalg.norm(H0 - E0) * 1.0; w = np.asarray(center, float); E = None
        for _ in range(6):                                                   # the wrist depends on the forearm's direction
            fore = nz(w - E) if E is not None else nz(center - S); g = self.grip(side, center, fore, shaft); w = g[2]
            d = w - S; L = np.linalg.norm(d); 
            if L > (l1 + l2) * .995: w = S + d / L * (l1 + l2) * .995; d = w - S; L = np.linalg.norm(d)
            x = (l1 ** 2 - l2 ** 2 + L ** 2) / (2 * L); h = np.sqrt(max(l1 ** 2 - x ** 2, 0)); u = d / L; p = np.asarray(pole, float) - S; p = nz(p - u * (p @ u)); E = S + u * x + p * h
        g = self.grip(side, center, nz(w - E), shaft); maps[f'upperarm.{side}'] = (turn(E0 - S0, E - S), S0, S); maps[f'forearm.{side}'] = (turn(H0 - E0, w - E), E0, E); maps[f'hand.{side}'] = g; return E, w

    def skin(self, maps):
        out = np.zeros_like(self.P)
        for n, i in self.bi.items():
            w = self.W[:, i]; m = w > 1e-6
            if not m.any(): continue
            f = maps.get(n)
            q = self.P[m]
            if f is None: r = q
            elif callable(f): r = f(q)
            else: r = (q - f[1]) @ f[0].T + f[2]
            out[m] += w[m, None] * r
        return out / self.W.sum(1, keepdims=True)

    def rects(self, K, px=128, big=None, team=(), tone=None, prefix='crew'):
        """crop the needed pieces of his maps into the atlas"""
        big = big or {}; maps = {k: Image.open(f'{SRC}/yari_{self.vid}_{k}.png').convert('RGB') for k in ('albedo', 'normal', 'orm')}
        for r in sorted(set(self.rn)):
            key = f'{prefix}_{self.vid}_{r}'
            if key in K.images: continue
            x, y, w, h = RECTS[r]; p = big.get(r, px); W, H = (p, p * h // w) if w >= h else (p * w // h, p); im = {k: np.asarray(v.crop((x, y, x + w, y + h)).resize((W, H), Image.LANCZOS), np.float32) / 255 for k, v in maps.items()}
            im['albedo'] = lin(im['albedo']); im['normal'] = im['normal'] * 2 - 1; im['team'] = np.zeros((H, W), np.float32); im['px'] = (W, H); im['rot'] = False
            if r in team: g = im['albedo'].mean(-1, keepdims=True); g = g / g.mean(); im['albedo'] = np.clip(g * .62, 0, .95).repeat(3, -1); im['team'][:] = 1
            if tone and r in tone: im['albedo'] = im['albedo'] * np.asarray(tone[r])
            K.images[key] = im

    def add(self, K, Pnew, wmap, targets=(8000, 3000, 900, 260), xf=None, prefix='crew'):
        """wmap: bone of the man -> {bone of the machine: share}. Decimates per level with Blender, seams kept."""
        for l, n in enumerate(targets):
            if not n: continue
            if l == 3 or n < 200: P, F, UV, W, R = self.lumps(Pnew, n, l == 3)
            elif l == 0: P, F, UV, W, R = decimate(Pnew, self.F, self.U, self.W, self.rn, n)
            else:                                                            # plates stand proud and the cloth under them goes, or the thinned cloth cuts through
                dom = self.W.argmax(1)[self.F[:, 0]]; q = Pnew.copy(); a = np.isin(self.rn, ['lame', 'lacqp', 'lamep', 'lacing']); v = np.unique(self.F[a]); N = np.zeros_like(q); t = q[self.F]; np.add.at(N, self.F.ravel(), np.repeat(np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]), 3, 0)); q[v] += nz(N[v]) * (.006 if l == 1 else .010)
                small = ['eye', 'cord', 'lacing', 'brass'] if l == 1 else ['eye', 'cord', 'lacing', 'brass', 'straw', 'metal']; rest = self.P[self.F].mean(1)[:, 2]
                k = ~np.isin(self.rn, small) & ~((self.rn == 'kimono') & np.isin(dom, [self.bi['hips'], self.bi['spine'], self.bi['chest']]) & (rest < 1.24) & ('top' not in self.dropped))
                P, F, UV, W, R = decimate(q, self.F[k], self.U, self.W, self.rn[k], n)
            if xf is not None: P = P @ xf[0].T + xf[1]
            ww = {}
            for i, b in enumerate(self.names):
                if W[:, i].max() > 1e-4:
                    for t, s in (wmap(b) if callable(wmap) else wmap[b]).items(): ww[t] = ww.get(t, 0) + W[:, i] * s
            K.raw[l].append(dict(P=P, F=F, W=ww, tri=P[F], U=self.uvf(UV, R, prefix)))

    def lumps(self, P, target, far=True):
        """farthest level: one closed hull for each limb, so nothing thins out to splinters"""
        from scipy.spatial import ConvexHull, cKDTree
        import fast_simplification as fs
        dom = self.W.argmax(1); vr = np.full(len(P), '', object); vr[self.F.ravel()] = np.repeat(self.rn, 3); used = vr != ''; b = self.bi; G = []
        if 'hat' not in self.dropped: G.append(((vr == 'lacquer') & np.isin(dom, [b['helmet'], b['head']]), 'lacquer', 1.0))
        G += [(np.isin(dom, [b['head'], b['helmet'], b['neck']]) & (vr != 'lacquer') & (vr != 'cord'), 'skin' if 'skin' in set(self.rn) else 'face', .8), (np.isin(dom, [b['chest'], b['spine'], b['clavicle.L'], b['clavicle.R']]), 'kimono' if 'top' in self.dropped or 'lame' not in set(self.rn) else 'lame', 1.3), (np.isin(dom, [b['hips']]), 'lamep' if 'lamep' in set(self.rn) else 'hakama', 1.0)]
        for s in 'LR': G += [(dom == b[f'upperarm.{s}'], 'kimono', .7), (np.isin(dom, [b[f'forearm.{s}'], b[f'hand.{s}']]), 'kimono', .7), (dom == b[f'thigh.{s}'], 'hakama', .9), (np.isin(dom, [b[f'shin.{s}'], b[f'foot.{s}']]), 'tabi' if 'tabi' in set(self.rn) else 'hakama', .9)]
        G = G[-6:-4] * 0 + [g for i, g in enumerate(G) if not far or 'legsfar' not in self.dropped or i >= len(G) - 8 and (i - len(G)) % 4 > 1]; G = [(m & used, r, k) for m, r, k in G]; G = [g for g in G if g[0].sum() > 8 and g[1] in set(self.rn)]; tot = sum(g[2] for g in G); out = [[], [], [], [], []]; o = 0
        for m, r, k in G:
            q = P[m]; w = self.W[m]; h = ConvexHull(q); v = h.vertices; ix = np.full(len(q), -1); ix[v] = np.arange(len(v)); f = ix[h.simplices]; V = q[v]; c = V.mean(0); t = V[f]; fl = (np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]) * (t.mean(1) - c)).sum(1) < 0; f[fl] = f[fl][:, ::-1]
            n = max(8, int(target * k / tot)); 
            for ag in (3, 5, 7, 9):
                if len(f) > n * 1.15: V, f = fs.simplify(np.asarray(V, 'f4'), np.asarray(f, 'i4'), target_count=n, agg=ag)
            V = V.astype(float); _, nn = cKDTree(q).query(V); lo, hi = q.min(0), q.max(0); u = (V - lo) / np.maximum(hi - lo, 1e-4); a = 0 if hi[0] - lo[0] > hi[1] - lo[1] else 1
            out[0].append(V); out[1].append(np.asarray(f, int) + o); x, y, W_, H_ = RECTS[r]; out[2].append((np.stack([.1 + .8 * u[:, a], .1 + .8 * (1 - u[:, 2])], 1) * [W_, H_] + [x, y]) / [AW, AH]); out[3].append(w[nn]); out[4].append(np.full(len(V), r, object)); o += len(V)
        return tuple(np.concatenate(q) for q in out)

    def uvf(self, UV, R, prefix):
        def f(K):
            out = np.zeros_like(UV)
            for r in set(R):
                m = R == r; x, y, w, h = RECTS[r]; q = np.clip((UV[m] * [AW, AH] - [x, y]) / [w, h], 0, 1); im = K.images[f'{prefix}_{self.vid}_{r}']; X, Y, W_, H_ = im['rect']
                if im['rot']: q = q[:, ::-1]
                out[m] = (q * [W_, H_] + [X, Y]) / K.W
            return out
        return f


def turn(a, b):
    a, b = nz(a), nz(b); v = np.cross(a, b); c = a @ b
    if c < -.9999: return rotm(np.cross(a, [0, 1, 0.1]), 180)
    K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3) + K + K @ K / (1 + c)


def decimate(P, F, U, W, rn, target):
    """returns split vertices again: P, F, UV, W, piece name per vertex"""
    import bpy
    q, inv = np.unique(np.round(P * 50000), axis=0, return_inverse=True); inv = inv.ravel(); n = len(q); V = np.zeros((n, 3)); V[inv] = P; WW = np.zeros((n, W.shape[1])); WW[inv] = W; f = inv[F]; ok = (f[:, 0] != f[:, 1]) & (f[:, 1] != f[:, 2]) & (f[:, 0] != f[:, 2]); f, FF, R = f[ok], F[ok], rn[ok]
    names = sorted(set(R)); mi = np.array([names.index(r) for r in R]); me = bpy.data.meshes.new('d'); me.from_pydata(V.tolist(), [], f.tolist())
    for r in names: me.materials.append(bpy.data.materials.new(r))
    uvl = me.uv_layers.new(name='u'); 
    if len(me.polygons) != len(f): raise RuntimeError('faces lost')
    uvl.data.foreach_set('uv', U[FF].reshape(-1).astype('f4')); me.polygons.foreach_set('material_index', mi.astype('i4')); ob = bpy.data.objects.new('d', me); bpy.context.scene.collection.objects.link(ob)
    for i in range(W.shape[1]):
        g = ob.vertex_groups.new(name=str(i))
        for v in np.nonzero(WW[:, i] > 1e-4)[0]: g.add([int(v)], float(WW[v, i]), 'REPLACE')
    if target < len(f): m = ob.modifiers.new('d', 'DECIMATE'); m.ratio = target / len(f); m.use_collapse_triangulate = True
    dg = bpy.context.evaluated_depsgraph_get(); dg.update(); e = ob.evaluated_get(dg); m2 = e.to_mesh(); m2.calc_loop_triangles(); nt = len(m2.loop_triangles)
    vv = np.zeros(len(m2.vertices) * 3, 'f4'); m2.vertices.foreach_get('co', vv); vv = vv.reshape(-1, 3).astype(float); uu = np.zeros(len(m2.loops) * 2, 'f4'); m2.uv_layers[0].data.foreach_get('uv', uu); uu = uu.reshape(-1, 2).astype(float)
    lt = np.zeros(nt * 3, 'i4'); m2.loop_triangles.foreach_get('loops', lt); lv = np.zeros(len(m2.loops), 'i4'); m2.loops.foreach_get('vertex_index', lv); tm = np.zeros(nt, 'i4'); m2.loop_triangles.foreach_get('material_index', tm)
    w2 = np.zeros((len(vv), W.shape[1]))
    for v in m2.vertices:
        for g in v.groups: w2[v.index, g.group] = g.weight
    w2 /= np.maximum(w2.sum(1, keepdims=True), 1e-9); c = lt; key = np.c_[lv[c], np.round(uu[c] * 40000), np.repeat(tm, 3)]; _, fi, iv = np.unique(key, axis=0, return_index=True, return_inverse=True)
    out = (vv[lv[c]][fi], iv.reshape(-1, 3), uu[c][fi], w2[lv[c]][fi], np.array([names[k] for k in np.repeat(tm, 3)[fi]], object)); e.to_mesh_clear(); bpy.data.objects.remove(ob); bpy.data.meshes.remove(me); return out


# ------------------------------------------------------------------------------ the game's Farmer rig (gunner, kite rider)
FARMER = {'hips': 'Hips', 'spine': 'Abdomen', 'chest': 'Torso', 'neck': 'Neck', 'head': 'Head', 'helmet': 'Head', 'banner': 'Torso', 'weapon.L': 'Hips', 'weapon.R': 'Hips'}
for s_ in 'LR': FARMER.update({f'clavicle.{s_}': f'Shoulder.{s_}', f'upperarm.{s_}': f'UpperArm.{s_}', f'forearm.{s_}': f'LowerArm.{s_}', f'hand.{s_}': f'Wrist.{s_}', f'thigh.{s_}': f'UpperLeg.{s_}', f'shin.{s_}': f'LowerLeg.{s_}', f'foot.{s_}': f'Foot.{s_}'})

def farmer_pose(man, GP):
    """bind-pose maps that lay the man on the game rig's T-pose. GP: joint positions in work space"""
    zs, zt = [0, .071, .483, .908, 1.367, 1.57, 2.0], [0, .075, .53, .955, 1.425, 1.612, 2.03]
    def torso(p): q = p.copy(); q[:, 2] = np.interp(p[:, 2], zs, zt); return q
    maps = {n: torso for n in man.names}
    for s, sx in (('L', 1), ('R', -1)):
        S0, E0, H0 = (man.J[f'{b}.{s}'] for b in ('upperarm', 'forearm', 'hand')); S, E = GP[f'UpperArm.{s}'] + [sx * .012, 0, -.012], GP[f'LowerArm.{s}']; H = np.array([sx * .60, -.084, 1.436])
        def seg(a, b, A, B): d, D = b - a, B - A; R = turn(d, D); u = nz(d); L = np.linalg.norm(D) / np.linalg.norm(d); return (R @ (np.eye(3) + (L - 1) * np.outer(u, u)), a, A)
        maps[f'upperarm.{s}'] = seg(S0, E0, S, E); maps[f'forearm.{s}'] = seg(E0, H0, E, H); maps[f'hand.{s}'] = man.hand(s, H, H - E, (0, -1, 0))
    return maps


def worker(man, lean=0.0, twist=0.0, grips=None, shaft=(1, 0, 0), poles=None, zs=None, head=0.0, hipx=None, sit=0.0):
    """a man on straight legs, bent forward at the hips, both hands closed on something. Own frame: faces -Y, feet at the origin.
    grips: {'L': centre, 'R': centre}; zs: (ankle, knee, hip) heights to meet the machine's leg bones"""
    a, k, h = zs or (.071, .483, .908); src, dst = [0, .071, .483, .908, 2.2], [0, a, k, h, h + 1.292]; J = man.J; hp = np.array([0, J['hips'][1], h]); R = rotm((0, 0, 1), twist) @ rotm((1, 0, 0), lean)
    def low(p): q = p.copy(); q[:, 2] = np.interp(p[:, 2], src, dst); return q
    def up(p): return (low(p) - hp) @ R.T + hp
    nk = up(J['neck'][None])[0]; H = R @ rotm((1, 0, 0), head)
    def hd(p): return (low(p) - low(J['neck'][None])[0]) @ H.T + nk
    maps = {n: low for n in man.names}
    for n in ('spine', 'chest', 'clavicle.L', 'clavicle.R', 'banner'): maps[n] = up
    maps['neck'] = maps['head'] = maps['helmet'] = hd
    if hipx is not None:
        for s, sx in (('L', 1), ('R', -1)):
            d = sx * hipx - J[f'thigh.{s}'][0]
            for n in ('thigh', 'shin', 'foot'): maps[f'{n}.{s}'] = lambda p, d=d: low(p) + [d, 0, 0]
    for s in 'LR':
        S = up(J[f'upperarm.{s}'][None])[0]; sx = 1 if s == 'L' else -1
        if grips: 
            g = np.asarray(grips[s], float); f = nz(g - S); sh = np.asarray(shaft[s] if isinstance(shaft, dict) else shaft, float); po = (poles or {}).get(s, S + [sx * .5, .1, -.5]); man.arms(maps, s, g, sh, po, shoulder=S)
    return maps

def feet_map(n, body, thigh='Thigh{n}.{s}', shin='Shin{n}.{s}'):
    m = {b: {body: 1.} for b in ('hips', 'spine', 'chest', 'neck', 'head', 'helmet', 'banner', 'weapon.L', 'weapon.R')}
    for s in 'LR':
        for b in ('clavicle', 'upperarm', 'forearm', 'hand'): m[f'{b}.{s}'] = {body: 1.}
        m[f'thigh.{s}'] = {thigh.format(n=n, s=s): 1.}; m[f'shin.{s}'] = m[f'foot.{s}'] = {shin.format(n=n, s=s): 1.}
    return m
