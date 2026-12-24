"""From a list of detailed pieces to the game's files: four detail levels on the game's rig and one set of 2K maps.
U = Unit('Bone Pikes', 'concord/bone-pikes/bone-pikes.glb'); U.add(...) many times; U.build(outdir)."""
import os, sys, time, math
import numpy as np, bpy
from mathutils.bvhtree import BVHTree
from mathutils import Vector
import mats, geo
from rig import Rig, write, quantise, GAME
T0 = time.time()
def log(*a): print(f'[{time.time() - T0:6.1f}]', *a, flush=True)
def b2(V): V = np.asarray(V, float); return np.stack([V[:, 0], -V[:, 2], V[:, 1]], 1)      # game -> Blender axes
def g2(V): V = np.asarray(V, float); return np.stack([V[:, 0], V[:, 2], -V[:, 1]], 1)


def mkmesh(V, F, name='m', uv=None, sharp=52):
    m = bpy.data.meshes.new(name); m.from_pydata(b2(V).tolist(), [], [tuple(int(i) for i in f) for f in F]); m.update()
    if uv is not None: u = m.uv_layers.new(name='uv'); u.data.foreach_set('uv', np.asarray(uv, 'f4').ravel())
    m.shade_smooth()
    if sharp: m.set_sharp_from_angle(angle=math.radians(sharp))
    return m


def link(m, name='o'): o = bpy.data.objects.new(name, m); bpy.context.scene.collection.objects.link(o); return o


def modded(V, F, mods, uv=None):
    """apply Blender modifiers [(TYPE, {settings})], triangulate, return V, F, loop uv"""
    m = mkmesh(V, F, uv=uv, sharp=0); o = link(m)
    for t, k in mods:
        x = o.modifiers.new(t, t)
        for a, b in k.items(): setattr(x, a, b)
    o.modifiers.new('tri', 'TRIANGULATE'); dg = bpy.context.evaluated_depsgraph_get(); e = o.evaluated_get(dg).to_mesh()
    n = len(e.vertices); v = np.empty(n * 3); e.vertices.foreach_get('co', v); f = np.empty(len(e.loops), int); e.loops.foreach_get('vertex_index', f)
    u = None
    if e.uv_layers: u = np.empty(len(e.loops) * 2); e.uv_layers[0].data.foreach_get('uv', u); u = u.reshape(-1, 3, 2)
    out = g2(v.reshape(-1, 3)), f.reshape(-1, 3), u; o.to_mesh_clear(); bpy.data.objects.remove(o); bpy.data.meshes.remove(m); return out


def decimate(V, F, n, uv=None):
    if len(F) <= n: return np.asarray(V, float), np.asarray(F, int).reshape(-1, 3), uv
    r = modded(V, F, [('DECIMATE', dict(ratio=max(n / len(F), 1e-4), use_collapse_triangulate=True))], uv); return r


def outer(V, F, dirs=40, far=.6, seed=1):
    """drop faces that no outside view can see (the inside of a skull)"""
    F = np.asarray(F); t = BVHTree.FromPolygons(V.tolist(), F.tolist()); rng = np.random.default_rng(seed); D = geo.nz(rng.normal(size=(dirs, 3))); C = V[F].mean(1); N = geo.nz(np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])); keep = np.zeros(len(F), bool)
    for i in range(len(F)):
        p = Vector(C[i] + N[i] * 2e-4)
        for d in D:
            if d @ N[i] < .08: continue
            if t.ray_cast(p, Vector(d), far)[0] is None: keep[i] = True; break
    return compact(V, F[keep])


def solid(V, F, vox=.0018, dirs=70, rings=3):
    """one closed skin round many touching pieces, without the hidden inside: what the low levels are thinned from"""
    v, f, _ = modded(V, F, [('REMESH', dict(mode='VOXEL', voxel_size=vox))]); v, f, _ = decimate(v, f, 40000); t = BVHTree.FromPolygons(v.tolist(), f.tolist()); D = geo.nz(np.random.default_rng(1).normal(size=(dirs, 3))); C = v[f].mean(1); N = geo.nz(np.cross(v[f[:, 1]] - v[f[:, 0]], v[f[:, 2]] - v[f[:, 0]])); keep = np.zeros(len(f), bool)
    for i in range(len(f)):
        p = Vector(C[i] + N[i] * 5e-4)
        for d in D[(D @ N[i]) > .05]:
            if t.ray_cast(p, Vector(d), .6)[0] is None: keep[i] = True; break
    for _ in range(rings): on = np.zeros(len(v), bool); on[f[keep].ravel()] = True; keep = on[f].any(1)
    return compact(v, f[keep])


def filled(V, F, cells=34):
    """one closed solid round a piece, hollow insides filled slice by slice: helmets, skulls and coats keep their outside only"""
    import scipy.ndimage as ndi; V, F = np.asarray(V, float), np.asarray(F); e = np.sort(np.ptp(V, axis=0)); h = max(min(e[2] / cells, max(e[1] / 9, e[0] / 5)), e[2] / 160, 1.5e-3); A = V[F]; n = np.maximum(1, np.ceil(np.linalg.norm(A - np.roll(A, 1, 1), axis=2).max(1) / h * 1.6)).astype(int); pts = [V]
    for k in np.unique(n):
        B = A[n == k]; w = np.array([(i / k, j / k, 1 - (i + j) / k) for i in range(k + 1) for j in range(k + 1 - i)]); pts.append(np.einsum('wk,nkc->nwc', w, B).reshape(-1, 3))
    P = np.concatenate(pts); lo = V.min(0) - 4 * h; I = ((P - lo) / h).astype(int); G = np.zeros(I.max(0) + 5, bool); G[tuple(I.T)] = True; G = ndi.binary_closing(np.pad(G, 3), iterations=2)[3:-3, 3:-3, 3:-3] | G; G = ndi.binary_fill_holes(G)
    for y in range(G.shape[1]): G[:, y] = ndi.binary_fill_holes(G[:, y])
    vs, fs, o = [], [], 0
    for ax in range(3):
        for sg in (1, -1):
            N = G & ~np.roll(G, -sg, ax); c = np.argwhere(N).astype(float); u, w = np.eye(3)[(ax + 1) % 3] / 2, np.eye(3)[(ax + 2) % 3] / 2; m = c + np.eye(3)[ax] * sg / 2; q = np.stack([m - u - w, m + u - w, m + u + w, m - u + w][::sg], 1); vs.append(q.reshape(-1, 3)); fs.append(np.arange(len(q) * 4).reshape(-1, 4) + o); o += len(q) * 4
    X = np.concatenate(vs); Q = np.concatenate(fs); k, inv = np.unique(np.round(X * 2).astype(int), axis=0, return_inverse=True); Q = inv.ravel()[Q]; X = k / 2.0; import scipy.sparse as sp
    ed = np.concatenate([Q[:, [i, (i + 1) % 4]] for i in range(4)]); ed = np.concatenate([ed, ed[:, ::-1]]); M = sp.coo_matrix((np.ones(len(ed)), ed.T), shape=(len(X),) * 2).tocsr(); M.data[:] = 1; M = sp.diags(1 / np.asarray(M.sum(1)).ravel()) @ M
    for _ in range(3): X = X + .6 * (M @ X - X)
    return lo + (X + .5) * h, np.concatenate([Q[:, [0, 1, 2]], Q[:, [0, 2, 3]]])


def compact(V, F, *att):
    u, i = np.unique(F.ravel(), return_inverse=True); return (V[u], i.reshape(-1, 3))


def islands(F, n):
    import scipy.sparse as sp; from scipy.sparse.csgraph import connected_components as cc
    e = np.concatenate([F[:, [0, 1]], F[:, [1, 2]]]); return cc(sp.coo_matrix((np.ones(len(e)), e.T), shape=(n, n)), False)[1][F[:, 0]]


def grain(V, F, seed):
    """per corner: along the plank, across it, and one random number for each loose piece, so wood runs the right way"""
    I = islands(F, len(V)); rng = np.random.default_rng(seed); out = np.zeros((len(F), 3, 3)); A = V[F]; N = geo.nz(np.cross(A[:, 1] - A[:, 0], A[:, 2] - A[:, 0])); o = np.argsort(I, kind='stable'); st = np.r_[0, np.flatnonzero(np.diff(I[o])) + 1, len(F)]
    for a, b in zip(st[:-1], st[1:]):
        k = o[a:b]; P = A[k].reshape(-1, 3); c = P.mean(0); w, X = np.linalg.eigh((P - c).T @ (P - c)); ax = X[:, 2]; n = N[k]; ac = np.cross(n, ax); L = np.linalg.norm(ac, axis=1); end = L < .3; u = np.repeat(ax[None], len(k), 0); u[end] = X[:, 1]; ac[end] = X[:, 0]; ac = geo.nz(ac); r = rng.random(3)
        out[k, :, 0] = np.einsum('fck,fk->fc', A[k], u) + r[0] * 9; out[k, :, 1] = np.einsum('fck,fk->fc', A[k], ac) + r[1] * 9; out[k, :, 2] = r[2]
    return out


def closest(p, A, B, C):
    """nearest point of each triangle to p: distance squared and barycentric weights"""
    ab, ac, ap = B - A, C - A, p - A; d = lambda a, b: np.einsum('ij,ij->i', a, b); d00, d01, d11, d20, d21 = d(ab, ab), d(ab, ac), d(ac, ac), d(ap, ab), d(ap, ac); den = d00 * d11 - d01 * d01 + 1e-18; v = (d11 * d20 - d01 * d21) / den; w = (d00 * d21 - d01 * d20) / den; best = np.full(len(A), 9e9); W = np.zeros((len(A), 3))
    def put(bw, ok):
        q = bw[:, :1] * A + bw[:, 1:2] * B + bw[:, 2:] * C - p; e = d(q, q); m = ok & (e < best); best[m] = e[m]; W[m] = bw[m]
    put(np.stack([1 - v - w, v, w], 1), (v >= 0) & (w >= 0) & (v + w <= 1)); al = np.ones(len(A), bool)
    t = np.clip(d20 / (d00 + 1e-18), 0, 1); put(np.stack([1 - t, t, 0 * t], 1), al); t = np.clip(d21 / (d11 + 1e-18), 0, 1); put(np.stack([1 - t, 0 * t, t], 1), al); bc = C - B; t = np.clip(d(p - B, bc) / (d(bc, bc) + 1e-18), 0, 1); put(np.stack([0 * t, 1 - t, t], 1), al)
    return best, W


class Unit:
    def __init__(self, name, ref, slug=None, budget=(20000, 8000, 2000, 400), res=2048):
        bpy.ops.wm.read_factory_settings(use_empty=True); mats.SOCK.clear()
        self.name, self.rig, self.budget, self.res = name, Rig(ref if ref.startswith('/') else f'{GAME}/{ref}'), budget, res; self.slug = slug or os.path.splitext(os.path.basename(ref))[0]; self.parts = []

    def add(self, name, m, mat, bone, tri=None, mods=(), sheet=False, dens=1.0, g1=None, g2=None, g3=None, imp=1.0, hide=None, th=.004, low=None, fix=False):
        """m = (V, F). bone: joint name, or f(V) -> (n, joints) weights. tri: level-0 triangles. sheet: one-sided cloth that gets a back.
        g2 / g3 at levels 2 / 3: None = thinned out, ('drop',), (group, 'hull', n) or (group, 'prism', sides)."""
        if isinstance(m, list):       # [(mesh, material, modifiers)]: several materials painted on one piece
            q = [modded(a[0][0], a[0][1], list(a[2]) if len(a) > 2 else []) for a in m]; o = np.cumsum([0] + [len(a[0]) for a in q]); V = np.concatenate([a[0] for a in q]); F = np.concatenate([a[1] + k for a, k in zip(q, o)]); mat = [a[1] for a in m]; fm = np.repeat(np.arange(len(m)), [len(a[1]) for a in q])
        else: V, F, _ = modded(m[0], m[1], list(mods)); mat = [mat]; fm = np.zeros(len(F), int)
        if low is not None: low = modded(low[0], low[1], [])[:2]; tri = tri or len(low[1])
        self.parts.append(dict(name=name, V=V, F=F, mat=mat, fm=fm, g1=g1, fix=fix or low is not None, bone=bone, tri=tri, sheet=sheet, dens=dens, g2=g2, g3=g3, imp=imp, th=th, low=low))

    def weights(self, bone, V):
        n = len(self.rig.names)
        if callable(bone): W = np.maximum(bone(np.asarray(V)), 0); return W / W.sum(1, keepdims=True)
        W = np.zeros((len(V), n)); W[:, self.rig.i[bone]] = 1; return W

    def w(self, **k):
        """weight matrix from per-joint arrays: U.w(Hips=a, UpperLeg_L=b)"""
        n = len(next(iter(k.values()))); W = np.zeros((n, len(self.rig.names)))
        for j, v in k.items(): W[:, self.rig.i[j if j in self.rig.i else j.replace('_', '.')]] += v
        return W

    def build(self, out, ao=.35, emissive=None):
        os.makedirs(out, exist_ok=True); P = self.parts
        if os.environ.get('QUICK'): return self.quick(out)
        log(self.name, len(P), 'pieces', sum(len(p['F']) for p in P), 'source triangles')
        # ---- level 0 shapes
        half = lambda p: .5 if p['sheet'] else 1.0
        ask = lambda p: min(p['tri'] or 9e9, len((p['low'] or (0, p['F']))[1]) / half(p)); hold = sum(ask(p) for p in P if p['fix']); tot = sum(ask(p) for p in P if not p['fix']); k = min(1.0, (self.budget[0] * .97 - hold) / max(tot, 1)); log('level 0 asks for', int(tot), '+ fixed', int(hold), 'scale', round(k, 2))
        for p in P:
            t = ask(p) * (1 if p['fix'] else k) * half(p) + .5; p['v'], p['f'], _ = decimate(*(p['low'] or (p['V'], p['F'])), max(4, int(t)))
        # ---- one UV set
        off = lambda i: np.array([(i % 16) * 5.0, (i // 16) * 6.0, 0.0])
        lo = []
        for i, p in enumerate(P): o = link(mkmesh(p['v'], p['f'], uv=np.zeros((len(p['f']) * 3, 2)))); lo.append(o)
        def sel(os_): bpy.ops.object.select_all(action='DESELECT'); [o.select_set(True) for o in os_]; bpy.context.view_layer.objects.active = os_[0]
        sel(lo); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.smart_project(angle_limit=math.radians(75), island_margin=0, area_weight=.3); bpy.ops.uv.select_all(action='SELECT'); bpy.ops.uv.average_islands_scale(); bpy.ops.object.mode_set(mode='OBJECT')
        for o, p in zip(lo, P):
            u = np.empty(len(o.data.loops) * 2, 'f4'); o.data.uv_layers[0].data.foreach_get('uv', u); o.data.uv_layers[0].data.foreach_set('uv', u * p['dens'])
        bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.select_all(action='SELECT'); bpy.ops.uv.pack_islands(rotate=True, margin_method='FRACTION', margin=.0009, shape_method='AABB' if sum(len(p['f']) for p in P) > 60000 else 'CONCAVE'); bpy.ops.object.mode_set(mode='OBJECT')
        for o, p in zip(lo, P): u = np.empty(len(o.data.loops) * 2, 'f4'); o.data.uv_layers[0].data.foreach_get('uv', u); p['uv'] = u.reshape(-1, 3, 2).astype(float)
        a = sum(np.abs(np.linalg.det(np.stack([p["uv"][:, 1] - p["uv"][:, 0], p["uv"][:, 2] - p["uv"][:, 0]], 1))).sum() / 2 for p in P); log('uv used', round(float(a), 2))
        import pickle; pickle.dump([(p['name'], p['v'], p['f'], p['uv']) for p in P], open(f'/tmp/cc/out/{self.slug}.pkl', 'wb'))
        if os.environ.get('NOBAKE'): return self.export(out) if os.path.exists(f'{out}/albedo.png') and not setattr(self, 'emissive', os.path.exists(f'{out}/emissive.png')) else None
        self.bake(out, lo, off, sel, ao); self.export(out)

    def quick(self, out):
        """re-export the detail levels from the last build's saved shapes, without baking"""
        import pickle; q = pickle.load(open(f'/tmp/cc/out/{self.slug}.pkl', 'rb')); self.emissive = os.path.exists(f'{out}/emissive.png')
        for p, a in zip(self.parts, q): assert p['name'] == a[0]; p['v'], p['f'], p['uv'] = a[1:]
        self.export(out)

    def bake(self, out, lo, off, sel, ao):
        P, res = self.parts, self.res; S = bpy.context.scene; S.render.engine = 'CYCLES'; S.cycles.device = 'CPU'; S.cycles.samples = 4; S.cycles.use_denoising = False; S.render.bake.margin = 10; S.render.bake.margin_type = 'EXTEND'
        w = bpy.data.worlds.new('w'); S.world = w; w.light_settings.distance = ao
        def image(n): im = bpy.data.images.new(n, res, res, float_buffer=True, alpha=True); im.colorspace_settings.name = 'Non-Color'; im.generated_color = (0, 0, 0, 0); return im
        def grab(im): a = np.empty(res * res * 4, 'f4'); im.pixels.foreach_get(a); return a.reshape(res, res, 4)
        lm = bpy.data.materials.new('low'); lm.use_nodes = True; ln = lm.node_tree.nodes; tx = ln.new('ShaderNodeTexImage'); ln.active = tx
        # ambient occlusion of the whole figure, on the level-0 mesh itself
        vo = 0; allv, allf, allu = [], [], []
        for p in P: allv.append(p['v']); allf.append(p['f'] + vo); allu.append(p['uv'].reshape(-1, 2)); vo += len(p['v'])
        [bpy.data.objects.remove(o) for o in lo]
        A = link(mkmesh(np.concatenate(allv), np.concatenate(allf), uv=np.concatenate(allu)), 'ao'); A.data.materials.append(lm); im = image('ao'); tx.image = im; sel([A]); S.cycles.samples = 24
        bpy.ops.object.bake(type='AO', margin=10); AO = grab(im)[..., 0]; bpy.data.objects.remove(A); log('ao')
        # exploded high -> low: pieces moved apart so that neighbours never bake onto each other
        mm = sorted({q for p in P for q in p['mat']}); hv, hf, hr, hm, lv = [], [], [], [], []; vo = 0
        for i, p in enumerate(P): hv.append(p['V'] + off(i)); hr.append(p['V']); hf.append(p['F'] + vo); hm.append(np.array([mm.index(q) for q in p['mat']])[p['fm']]); vo += len(p['V']); lv.append(p['v'] + off(i))
        H = link(mkmesh(np.concatenate(hv), np.concatenate(hf), sharp=40), 'hi'); a = H.data.attributes.new('rco', 'FLOAT_VECTOR', 'POINT'); a.data.foreach_set('vector', b2(np.concatenate(hr)).astype('f4').ravel())
        if any('skuv' in p for p in P): a = H.data.attributes.new('skuv', 'FLOAT_VECTOR', 'POINT'); a.data.foreach_set('vector', np.concatenate([np.c_[p['skuv'], np.zeros(len(p['V']))] if 'skuv' in p else np.zeros((len(p['V']), 3)) for p in P]).astype('f4').ravel()); mats.IMG.update(skin=self.skin, tint=getattr(self, 'tint', None))
        a = H.data.attributes.new('gco', 'FLOAT_VECTOR', 'CORNER'); a.data.foreach_set('vector', np.concatenate([grain(p['V'], p['F'], i) for i, p in enumerate(P)]).astype('f4').ravel())
        for q in mm: H.data.materials.append(mats.make(q))
        H.data.polygons.foreach_set('material_index', np.concatenate(hm).astype('i4'))
        Lm = link(mkmesh(np.concatenate(lv), np.concatenate(allf), uv=np.concatenate(allu)), 'lo'); Lm.data.materials.append(lm)
        sz = max(np.ptp(self.parts[0]['V'], axis=0).max(), .5); ext = getattr(self, 'ext', .008); R = {}
        for kind, s in (('color', 6), ('rmc', 4), ('team', 1), ('emit', 1), ('normal', 3)):
            if kind == 'emit' and not any(mats.SPEC[q].get('emit') for q in mm): R[kind] = None; continue
            mats.show('bsdf' if kind == 'normal' else kind); im = image(kind); tx.image = im; sel([H, Lm]); bpy.context.view_layer.objects.active = Lm; S.cycles.samples = s
            bpy.ops.object.bake(type='NORMAL' if kind == 'normal' else 'EMIT', use_selected_to_active=True, cage_extrusion=ext, max_ray_distance=ext * 2.5, margin=10); R[kind] = grab(im).copy(); log('baked', kind)
        srgb = lambda x: np.where(x <= .0031308, x * 12.92, 1.055 * np.maximum(x, 1e-9) ** (1 / 2.4) - .055)
        from PIL import Image
        def save(n, a): Image.fromarray((np.clip(a[::-1], 0, 1) * 255 + .5).astype('u1')).save(f'{out}/{n}.png', optimize=False, compress_level=6)
        hole = R['color'][..., 3] < .5; nm = R['normal'][..., :3].copy(); bad = (nm.sum(-1) < .2); nm[bad] = (.5, .5, 1)
        cav = R['rmc'][..., 2]; occ = np.clip(AO, 0, 1) * (.35 + .65 * cav); occ[bad & (AO < .01)] = 1
        save('albedo', srgb(R['color'][..., :3])); save('normal', nm); save('orm', np.stack([occ, np.clip(R['rmc'][..., 0], .04, 1), R['rmc'][..., 1]], -1)); save('team', R['team'][..., 0])
        self.emissive = R['emit'] is not None
        if self.emissive: save('emissive', srgb(R['emit'][..., :3]))
        log('maps saved')

    # ---- detail levels
    def level(self, L):
        P = self.parts; n = self.budget[L]; g = {}; plain = []
        for p in P:
            q = p[f'g{L}'] if L else None
            if q is None: plain.append(p)
            elif q[0] != 'drop': g.setdefault(q[0], [q, []])[1].append(p)
            if q and len(q) > 2 and q[2] is not None: g[q[0]][0] = q
        used = 0; out = []
        for key, (q, ps) in g.items(): r = self.proxy(ps, q[1], q[2]); out += r; used += sum(len(x[1]) for x in r)
        if L == 0: share = {id(p): 9e9 for p in plain}
        else:
            w = np.array([max(len(p['f']) * (2 if p['sheet'] else 1), 4) ** .8 * p['imp'] for p in plain]); share = {id(p): max(4, (n - used) * x / max(w.sum(), 1e-9)) for p, x in zip(plain, w)}
        for p in plain:
            t = share[id(p)] / (2 if p['sheet'] else 1)
            if L >= 2 and not p['sheet'] and len(p['f']) > t: out += self.proxy([p], 'skin', int(max(t, 8))); continue      # thin and open pieces only thin out cleanly as one closed skin
            v, f, u = decimate(p['v'], p['f'], int(t), p['uv'].reshape(-1, 2))
            u = np.asarray(u).reshape(-1, 3, 2)
            if len(f): out += self.sided(v, f, u, p, L)
        return out

    def sided(self, v, f, u, p, L):
        r = [(v, f, u, p['bone'])]
        if not p['sheet']: return r
        N = np.zeros_like(v); fn = np.cross(v[f[:, 1]] - v[f[:, 0]], v[f[:, 2]] - v[f[:, 0]]); [np.add.at(N, f[:, k], fn) for k in range(3)]; b = v - geo.nz(N) * (p['th'] * (1 + L * .5) if L < 2 else .0012); r.append((b, f[:, ::-1], u[:, ::-1], p['bone']))
        if L < 2:       # a rim joining front and back
            e = {}
            for i, t in enumerate(f):
                for k in range(3): a, c = int(t[k]), int(t[(k + 1) % 3]); e[(a, c)] = (i, k)
            rv, rf, ru = [], [], []
            for (a, c), (i, k) in e.items():
                if (c, a) in e: continue
                ua, uc = u[i][k], u[i][(k + 1) % 3]; m = u[i].mean(0); o = len(rv); rv += [v[a], v[c], b[c], b[a]]; rf += [(o, o + 3, o + 1), (o + 1, o + 3, o + 2)]; ia, ic = ua + (m - ua) * .12, uc + (m - uc) * .12; ru += [(ua, ia, uc), (uc, ia, ic)]
            if rf: r.append((np.array(rv), np.array(rf), np.array(ru), p['bone']))
        return r

    def proxy(self, ps, kind, n):
        """stand-in shape for a group of pieces, coloured from the nearest spot of the level-0 surface"""
        V = np.concatenate([p['v'] for p in ps]); bones = {}
        if kind == 'prism':
            c = V.mean(0); d = np.linalg.svd(V - c, full_matrices=False)[2][0]; t = (V - c) @ d; r = np.sqrt(((V - c - t[:, None] * d) ** 2).sum(1)); a, b = t.min(), t.max(); q = np.linspace(a, b, 3); rr = [max(.004, np.quantile(r[np.abs(t - x) <= (b - a) * .3], .6)) for x in q]; v, f = geo.tube([c + d * x for x in q[[0, 2]]], [max(rr[0], rr[1]) , max(rr[1], rr[2])], n); f = [t_ for t_ in f]
        elif kind == 'bent':        # a tube through slices along the piece, for ribs and horns
            c = V.mean(0); d = np.linalg.svd(V - c, full_matrices=False)[2][:2]; e = V[np.argmax(((V - c) ** 2).sum(1))]; t = np.linalg.norm(V - e, axis=1); w = np.linspace(0, t.max(), 5); mid = np.array([V[np.abs(t - x) <= t.max() / 6].mean(0) for x in w]); v, f = geo.tube(mid, .0085, n)
        elif kind == 'mesh': v, f = np.asarray(n[0], float), n[1]
        elif kind == 'skin':
            v, f = filled(ps[0]['V'], ps[0]['F']); v, f, _ = decimate(v, f, n)
        else:
            import scipy.spatial as ss
            h = ss.ConvexHull(V); v, f = geo.fix(V, [tuple(s) for s in self.orient(V, h)]); v, f = compact(v, np.array(f)); 
            if len(f) > n: v, f, _ = decimate(v, f, n)
        f = np.array([(q[0], q[i], q[i + 1]) for q in f for i in range(1, len(q) - 1)])
        sv, sf, su, so, sc = [], [], [], [], []; o = 0; cc = 0
        for i, p in enumerate(ps):
            if 'chart' not in p: k, e = np.unique(np.round(np.c_[p['v'][p['f'].ravel()], p['uv'].reshape(-1, 2)], 5), axis=0, return_inverse=True); p['chart'] = islands(e.reshape(-1, 3), len(k))
            sv.append(p['v']); sf.append(p['f'] + o); su.append(p['uv']); so += [i] * len(p['f']); sc.append(p['chart'] + cc); o += len(p['v']); cc = sc[-1].max() + 1
        sv, sf, su, sc = map(np.concatenate, (sv, sf, su, sc)); T = BVHTree.FromPolygons(sv.tolist(), sf.tolist()); A, B, C = sv[sf[:, 0]], sv[sf[:, 1]], sv[sf[:, 2]]; sn = geo.nz(np.cross(B - A, C - A)); X = v[f]; N = geo.nz(np.cross(X[:, 1] - X[:, 0], X[:, 2] - X[:, 0])); uu = np.zeros((len(f), 3, 2))
        for i in range(len(f)):
            c = sn @ N[i] > .5; c = np.flatnonzero(c) if c.any() else np.arange(len(sf)); k = c[np.argmin(closest(X[i].mean(0), A[c], B[c], C[c])[0])]; c = np.flatnonzero((sc == sc[k]) & (sn @ sn[k] > .3))
            for q in range(3): e, w = closest(X[i, q], A[c], B[c], C[c]); m = np.argmin(e); uu[i, q] = w[m] @ su[c[m]]
            uu[i] = uu[i].mean(0) + (uu[i] - uu[i].mean(0)) * .97
        if len({(p['bone'] if isinstance(p['bone'], str) else id(p['bone'])) for p in ps}) == 1: return [(v, f, uu, ps[0]['bone'])]
        cen = [(p['v'], p) for p in ps]
        def blend(X):
            W = np.zeros((len(X), len(self.rig.names)))
            for i, x in enumerate(X):
                k = T.find_nearest(Vector(x))[2]; W[i] = self.weights(ps[so[k]]['bone'], x[None])[0]
            return W
        return [(v, f, uu, blend)]

    @staticmethod
    def orient(V, h):
        for s, e in zip(h.simplices, h.equations): yield s if np.dot(np.cross(V[s[1]] - V[s[0]], V[s[2]] - V[s[0]]), e[:3]) > 0 else s[::-1]

    def export(self, out):
        rep = []
        for L in range(4):
            ps = self.level(L); vo = 0; V, F, U_, W = [], [], [], []
            for v, f, u, b in ps: V.append(v); F.append(np.asarray(f) + vo); U_.append(u); W.append(self.weights(b, v)); vo += len(v)
            V, F, U_, W = map(np.concatenate, (V, F, U_, W)); ar = np.linalg.norm(np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]), axis=1) > 1e-10; F, U_ = F[ar], U_[ar]
            m = mkmesh(V, F, uv=U_.reshape(-1, 2), sharp=52 if L < 2 else 60); m.calc_tangents(uvmap='uv'); nl = len(m.loops); g = lambda n, d: (lambda a: (m.loops.foreach_get(n, a), a.reshape(nl, -1))[1])(np.empty(nl * d, 'f4'))
            N, T, S = g2(g('normal', 3)), g2(g('tangent', 3)), g('bitangent_sign', 1); vi = F.ravel(); J, w = quantise(W); uv = U_.reshape(-1, 2).copy(); uv[:, 1] = 1 - uv[:, 1]
            badT = np.linalg.norm(T, axis=1) < .5; T[badT] = geo.nz(np.cross(N[badT], [0.3, .9, .2])); S[S == 0] = 1
            rec = np.concatenate([V[vi], N, T, S, uv, J[vi], w[vi]], 1).astype('f4'); key = np.round(rec, 4); _, ix, inv = np.unique(key, axis=0, return_index=True, return_inverse=True); r = rec[ix]; I = inv.reshape(-1, 3); I = I[(I[:, 0] != I[:, 1]) & (I[:, 1] != I[:, 2]) & (I[:, 0] != I[:, 2])]
            write(f'{out}/{self.slug}_lod{L}.glb', self.rig, self.name, dict(P=r[:, :3], N=geo.nz(r[:, 3:6]), T=np.c_[geo.nz(r[:, 6:9]), r[:, 9]], U=r[:, 10:12], J=r[:, 12:16], W=r[:, 16:20], I=I), clips=L == 0, emissive=self.emissive); rep.append(len(I)); bpy.data.meshes.remove(m)
        self.tris = rep; log('levels', rep); return rep
