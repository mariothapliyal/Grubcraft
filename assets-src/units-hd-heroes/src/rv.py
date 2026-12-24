"""Shared pipeline for the Ember heroes, spirits and workers.
A unit is a list of parts. Every part has a dense high mesh with a procedural/scanned material and a decimated low
mesh; the lows are culled, unwrapped into one 2K atlas, baked in Cycles, cut into 4 detail levels and written on the
game's own rig. Everything is Y up, metres, facing +Z (Blender is only used as a mesh and bake library)."""
import bpy, bmesh, os, sys, json, math, time
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from scipy.spatial import cKDTree
from scipy import sparse
from body import SK, load_glb, accessor, spine_weights
import rig

SCAN = os.environ.get('SCAN_DIR', '/tmp/scan')
NB = len(SK.names)


# ------------------------------------------------------------------ small maths
def nz(v): v = np.asarray(v, float); return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)
def sm(t, a=0., b=1.): t = np.clip((np.asarray(t, float) - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
_rng = np.random.default_rng(5); _G = _rng.normal(size=(4096, 3)); _G /= np.linalg.norm(_G, axis=1, keepdims=True); _PM = _rng.permutation(4096)
_Q = np.linalg.qr(_rng.normal(size=(3, 3)))[0]
def noise(P, f=1., oct=3, seed=0):
    """smooth gradient noise in about -1..1 at points P, base frequency f per metre"""
    P = (np.asarray(P, float) * f) @ _Q + seed * 7.31; out = 0; amp = 1; tot = 0
    for _ in range(oct):
        i = np.floor(P).astype(int); t = P - i; w3 = t * t * t * (t * (t * 6 - 15) + 10); v = 0
        for dx in (0, 1):
            for dy in (0, 1):
                for dz in (0, 1):
                    g = _G[_PM[(_PM[(_PM[(i[:, 0] + dx) & 4095] + i[:, 1] + dy) & 4095] + i[:, 2] + dz) & 4095]]
                    w = (w3[:, 0] if dx else 1 - w3[:, 0]) * (w3[:, 1] if dy else 1 - w3[:, 1]) * (w3[:, 2] if dz else 1 - w3[:, 2]); v = v + w * ((t - [dx, dy, dz]) * g).sum(1)
        out = out + amp * v; tot += amp; amp *= .5; P = (P * 2.03) @ _Q + 3.7
    return out / tot * 2.2


class Faces(list):
    """face list that carries its own unwrap: vt (points) and ft (per-face indices)"""
    vt = None; ft = None

def tubeuv(F, m, n, L, rad, closed, caps):
    """one seam along the tube, caps as discs"""
    F = Faces(F); mm = m + 1 if closed else m; L = np.asarray(L, float); w = 2 * np.pi * rad
    vt = [(i / n * w, L[k]) for k in range(mm) for i in range(n + 1)]; ft = [(k * (n + 1) + i, k * (n + 1) + i + 1, (k + 1) * (n + 1) + i + 1, (k + 1) * (n + 1) + i) for k in range(mm - 1) for i in range(n)]
    for c in range(caps):
        b = len(vt); a = np.arange(n) * 2 * np.pi / n * (1 if c else 1); vt += [(-1. - c + rad * np.cos(t), rad * np.sin(t)) for t in a]; ft.append(tuple(b + i for i in range(n))[::1 if c else -1])
    F.vt, F.ft = np.array(vt), ft; return F

# ------------------------------------------------------------------ geometry makers: return V, faces (list of tuples)
def frames(path, up=(0, 1, 0)):
    p = np.asarray(path, float); t = np.gradient(p, axis=0); t = nz(t); X = []; x = None
    for k in range(len(p)):
        if x is None:
            h = np.asarray(up, float); h = np.array([1., 0, 0]) if abs(h @ t[0]) > .95 else h; x = nz(np.cross(h, t[0]))
        else: x = nz(x - t[k] * (x @ t[k]))
        X.append(x)
    X = np.array(X); return X, np.cross(t, X), t

def tube(path, r, n=12, cap=True, up=(0, 1, 0), flat=1., twist=0., shape=None, closed=False):
    """r: scalar/list; flat squashes the second axis; shape(a)->radius factor"""
    p = np.asarray(path, float); X, Y, T = frames(p, up); r = np.broadcast_to(np.asarray(r, float), (len(p),))
    fl = np.broadcast_to(np.asarray(flat, float), (len(p),))
    V = []; F = []
    a = np.arange(n) * 2 * np.pi / n
    s = np.ones(n) if shape is None else shape(a)
    for k in range(len(p)):
        b = a + twist * k / max(len(p) - 1, 1)
        V.append(p[k] + (r[k] * s * np.cos(b))[:, None] * X[k] + (r[k] * fl[k] * s * np.sin(b))[:, None] * Y[k])
    V = np.concatenate(V); m = len(p)
    for k in range(m if closed else m - 1):
        k2 = (k + 1) % m
        for i in range(n): j = (i + 1) % n; F.append((k * n + i, k * n + j, k2 * n + j, k2 * n + i))
    cp = cap and not closed
    if cp: F += [tuple(range(n))[::-1], tuple((m - 1) * n + i for i in range(n))]
    q = np.concatenate([p, p[:1]]) if closed else p; L = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]); return V, tubeuv(F, m, n, L, float(np.mean(r)), closed, 2 if cp else 0)

def grid(G, wrap=False):
    """(m,n,3) point grid -> quads"""
    G = np.asarray(G, float); m, n = G.shape[:2]; F = []
    for i in range(m - 1):
        for j in range(n if wrap else n - 1): k = (j + 1) % n; F.append((i * n + j, i * n + k, (i + 1) * n + k, (i + 1) * n + j))
    return G.reshape(-1, 3), F

def lathe(prof, n=32, c=(0, 0, 0), axis=None, sx=1., sz=1.):
    """(r, y) profile about +Y (or an axis)"""
    a = np.arange(n) * 2 * np.pi / n; G = np.array([[(np.sin(t) * r * sx, y, np.cos(t) * r * sz) for t in a] for r, y in prof])
    if axis is not None: x, y_, z = basis(axis); G = G @ np.stack([x, y_, z])
    V, F = grid(G + np.asarray(c, float), wrap=True); q = np.asarray(prof, float); return V, tubeuv(F, len(q), n, np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(q, axis=0), axis=1))]), float(q[:, 0].mean()), False, 0)

def basis(y, hint=(0, 0, 1)):
    """rows x, y, z with y along the given axis, right-handed"""
    y = nz(y); h = np.asarray(hint, float); h = np.array([1., 0, 0]) if abs(h @ y) > .95 else h
    z = nz(h - y * (h @ y)); return np.cross(y, z), y, z

def merge(*vf):
    V = []; F = Faces(); o = 0; vt = []; ft = []; q_ = 0; ok = all(getattr(f, 'ft', None) is not None for _, f in vf)
    for k, (v, f) in enumerate(vf):
        V.append(np.asarray(v, float)); F += [tuple(i + o for i in q) for q in f]; o += len(v)
        if ok: vt.append(f.vt + [0, 50. * k]); ft += [tuple(i + q_ for i in q) for q in f.ft]; q_ += len(f.vt)
    if ok: F.vt, F.ft = np.concatenate(vt), ft
    return np.concatenate(V), F

def box(c, s, R=None):
    x, y, z = np.asarray(s) / 2.; V = np.array([[i * x, j * y, k * z] for i in (-1, 1) for j in (-1, 1) for k in (-1, 1)])
    if R is not None: V = V @ np.asarray(R)
    return V + np.asarray(c), [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]

def mirror(V, F): return V * [-1, 1, 1], Faces([tuple(reversed(f)) for f in F])


# ------------------------------------------------------------------ Blender mesh helpers
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if not bpy.context.scene.world: bpy.context.scene.world = bpy.data.worlds.new('W')

def obj(name, V, F, mats=()):
    me = bpy.data.meshes.new(name); me.from_pydata(np.asarray(V, float).tolist(), [], [tuple(int(i) for i in f) for f in F]); me.validate()
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o)
    for m in mats: me.materials.append(m)
    return o

def arrays(o):
    """evaluated, triangulated copy: V, T"""
    dg = bpy.context.evaluated_depsgraph_get(); e = o.evaluated_get(dg); me = e.to_mesh(); me.calc_loop_triangles()
    V = np.empty(len(me.vertices) * 3); me.vertices.foreach_get('co', V)
    T = np.empty(len(me.loop_triangles) * 3, np.int32); me.loop_triangles.foreach_get('vertices', T)
    e.to_mesh_clear(); return V.reshape(-1, 3), T.reshape(-1, 3)

def vnormals(V, T):
    n = np.cross(V[T[:, 1]] - V[T[:, 0]], V[T[:, 2]] - V[T[:, 0]]); N = np.zeros_like(V)
    for k in range(3): np.add.at(N, T[:, k], n)
    return nz(N)

def refine(V, F, sub=1, solid=0., bevel=0., offset=0., simple=False):
    o = obj('t', V, F)
    bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6); bm.to_mesh(o.data); bm.free()
    if solid: m = o.modifiers.new('s', 'SOLIDIFY'); m.thickness = solid; m.offset = offset; m.use_even_offset = False
    if bevel: m = o.modifiers.new('b', 'BEVEL'); m.width = bevel; m.segments = 2; m.limit_method = 'ANGLE'; m.angle_limit = .6
    if sub: m = o.modifiers.new('u', 'SUBSURF'); m.levels = sub; m.render_levels = sub; m.subdivision_type = 'SIMPLE' if simple else 'CATMULL_CLARK'
    V, T = arrays(o); bpy.data.objects.remove(o); return V, T

def outward(V, T):
    """flip a closed mesh that is wound inside out"""
    v = V[T] - V.mean(0); vol = np.einsum('ij,ij->', v[:, 0], np.cross(v[:, 1], v[:, 2]))
    return T[:, ::-1].copy() if vol < 0 else T

def decimate(V, T, n):
    if len(T) <= n: return V, T
    o = obj('t', V, T); m = o.modifiers.new('d', 'DECIMATE'); m.ratio = n / len(T); m.use_collapse_triangulate = True
    V, T = arrays(o); bpy.data.objects.remove(o); return V, T

def lap_smooth(V, T, it=5, lam=.5, mask=None):
    n = len(V); e = np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]); e = np.concatenate([e, e[:, ::-1]])
    A = sparse.coo_matrix((np.ones(len(e)), (e[:, 0], e[:, 1])), (n, n)).tocsr(); A.data[:] = 1; d = np.maximum(np.asarray(A.sum(1)).ravel(), 1)
    for _ in range(it):
        D = (A @ V) / d[:, None] - V
        V = V + lam * (D if mask is None else D * mask[:, None])
    return V

def cloth(V, F, pin, collider, frames=45, dist=.004, stiff=8., bend=.4, gravity=1., shrink=0., mass=.3, thick=.004, quality=6, selfc=False):
    """settle a garment on the body; pin 0..1 per vertex. F faces kept."""
    sc = bpy.context.scene; sc.gravity = (0, -9.81 * gravity, 0); sc.frame_start = 1; sc.frame_end = frames
    c = obj('col', *collider); cm = c.modifiers.new('c', 'COLLISION'); c.collision.thickness_outer = thick; c.collision.cloth_friction = 12
    c.collision.damping = .6; c.collision.use_culling = False
    o = obj('cl', V, F); g = o.vertex_groups.new(name='pin')
    for i, w in enumerate(pin):
        if w > 0: g.add([i], float(w), 'REPLACE')
    m = o.modifiers.new('cloth', 'CLOTH'); s = m.settings; s.quality = quality; s.mass = mass
    s.tension_stiffness = s.compression_stiffness = stiff; s.shear_stiffness = stiff * .5; s.bending_stiffness = bend; s.air_damping = 2
    s.vertex_group_mass = 'pin'; s.shrink_min = shrink; m.collision_settings.distance_min = dist; m.collision_settings.collision_quality = 3
    m.collision_settings.use_self_collision = selfc; m.collision_settings.self_distance_min = .003
    m.point_cache.frame_start = 1; m.point_cache.frame_end = frames
    for f in range(1, frames + 1): sc.frame_set(f)
    dg = bpy.context.evaluated_depsgraph_get(); me = o.evaluated_get(dg).to_mesh(); out = np.array([v.co for v in me.vertices])
    bpy.data.objects.remove(o); bpy.data.objects.remove(c); sc.frame_set(1); return out


# ------------------------------------------------------------------ materials
class Mat:
    """node material; scan = ambientCG CC0 id sampled by box projection"""
    def __init__(self, name, col, rough=(.6, .8), metal=0., scan=None, scale=3., amt=.8, bump=.5, bdist=.002, fine=None, var=.25, varf=6.,
                 wear=None, dirt=(.35, (.02, .015, .01)), mud=0., mudh=.35, emit=None, team=False, vcol=False, img=None, spec=.5):
        self.team = team; self.emit = emit; self.name = name
        m = self.m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; L = nt.links; N = nt.nodes
        b = N['Principled BSDF']; tc = N.new('ShaderNodeTexCoord').outputs['Object']; geo = N.new('ShaderNodeNewGeometry')
        def math_(op, a, c=None, cl=False):
            n = N.new('ShaderNodeMath'); n.operation = op; n.use_clamp = cl
            for i, x in enumerate((a, c)):
                if x is None: continue
                if hasattr(x, 'links') or hasattr(x, 'is_output'): L.new(x, n.inputs[i])
                else: n.inputs[i].default_value = x
            return n.outputs[0]
        def rng(x, a, b_, c=0., d=1.):
            n = N.new('ShaderNodeMapRange'); L.new(x, n.inputs['Value'])
            for k, v in zip(('From Min', 'From Max', 'To Min', 'To Max'), (a, b_, c, d)): n.inputs[k].default_value = v
            return n.outputs[0]
        def mixc(f, a, c, mode='MIX'):
            n = N.new('ShaderNodeMix'); n.data_type = 'RGBA'; n.blend_type = mode
            for s, x in ((n.inputs[0], f), (n.inputs[6], a), (n.inputs[7], c)):
                if hasattr(x, 'is_output'): L.new(x, s)
                elif hasattr(x, '__len__'): s.default_value = (*x[:3], 1)
                else: s.default_value = x
            return n.outputs[2]
        def noise_(f, det=6, rough_=.6):
            n = N.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = f; n.inputs['Detail'].default_value = det
            n.inputs['Roughness'].default_value = rough_; L.new(tc, n.inputs['Vector']); return n.outputs['Fac']
        def scan_(kind):
            p = f'{SCAN}/{scan}/{scan}_2K-JPG_{kind}.jpg'
            if not os.path.exists(p): return None
            n = N.new('ShaderNodeTexImage'); n.image = bpy.data.images.load(p, check_existing=True); n.projection = 'BOX'; n.projection_blend = .25
            if kind != 'Color': n.image.colorspace_settings.name = 'Non-Color'
            mp = N.new('ShaderNodeMapping'); mp.inputs['Scale'].default_value = (scale,) * 3; L.new(tc, mp.inputs['Vector']); L.new(mp.outputs[0], n.inputs[0]); return n.outputs[0]
        if vcol: a = N.new('ShaderNodeVertexColor'); a.layer_name = 'Col'; base = a.outputs[0]
        elif img: a = N.new('ShaderNodeTexImage'); a.image = bpy.data.images.load(img); base = a.outputs[0]
        else: base = tuple(col)
        h = None
        if scan:
            c = scan_('Color'); im = c.node.image; px = np.empty(im.size[0] * im.size[1] * 4, np.float32); im.pixels.foreach_get(px)
            lum = float((px.reshape(-1, 4)[::97, :3] @ [.3, .59, .11]).mean()); lin = max(lum ** 2.2, .01)
            bw = N.new('ShaderNodeRGBToBW'); L.new(c, bw.inputs[0]); f = math_('POWER', math_('DIVIDE', bw.outputs[0], lin), amt); f = math_('MINIMUM', f, 1.8)
            cc = N.new('ShaderNodeCombineColor'); [L.new(f, cc.inputs[i]) for i in range(3)]; base = mixc(1., base, cc.outputs[0], 'MULTIPLY')
            h = scan_('Displacement')
        v = rng(noise_(varf), .3, .7, 1 - var, 1 + var); cc = N.new('ShaderNodeCombineColor'); [L.new(v, cc.inputs[i]) for i in range(3)]
        base = mixc(1., base, cc.outputs[0], 'MULTIPLY')
        ro = rng(noise_(varf * 4), .3, .7, rough[0], rough[1])
        if scan and (r := scan_('Roughness')): ro = math_('ADD', math_('MULTIPLY', ro, .6), math_('MULTIPLY', r, .4 * (rough[0] + rough[1]) / 1.2))
        me = metal
        if wear:   # (colour, amount, rough, metal): rubbed edges
            p = rng(geo.outputs['Pointiness'], .5 + .06 / max(wear[1], .05) * .5, .5 + .06 / max(wear[1], .05)); w = math_('MULTIPLY', p, rng(noise_(38, 8, .7), .35, .6), True)
            base = mixc(w, base, wear[0]); ro = math_('ADD', math_('MULTIPLY', ro, math_('SUBTRACT', 1., w)), math_('MULTIPLY', w, wear[2]))
            me = math_('ADD', math_('MULTIPLY', math_('SUBTRACT', 1., w), metal), math_('MULTIPLY', w, wear[3]))
        if dirt:
            ao = N.new('ShaderNodeAmbientOcclusion'); ao.samples = 6; ao.inputs['Distance'].default_value = .035; ao.only_local = True
            d = math_('MULTIPLY', rng(ao.outputs['AO'], .85, .25), dirt[0] * 1.6, True); base = mixc(d, base, dirt[1])
        if mud:
            sp = N.new('ShaderNodeSeparateXYZ'); L.new(tc, sp.inputs[0]); y = math_('ADD', sp.outputs[1], math_('MULTIPLY', noise_(14), -.25))
            d = math_('MULTIPLY', rng(y, mudh - .12, -.18), mud, True); base = mixc(d, base, (.075, .055, .038)); ro = math_('MAXIMUM', ro, math_('MULTIPLY', d, .9))
        def put(x, s):
            if hasattr(x, 'is_output'): L.new(x, s)
            else: s.default_value = (*x, 1) if hasattr(x, '__len__') else x
        put(base, b.inputs['Base Color']); put(ro, b.inputs['Roughness']); put(me, b.inputs['Metallic'])
        if fine:   # (frequency, amount, detail)
            q = math_('MULTIPLY', noise_(fine[0], fine[2] if len(fine) > 2 else 8, .65), fine[1]); h = q if h is None else math_('ADD', h, q)
        if h is not None:
            bp = N.new('ShaderNodeBump'); bp.inputs['Strength'].default_value = bump; bp.inputs['Distance'].default_value = bdist; L.new(h, bp.inputs['Height']); L.new(bp.outputs[0], b.inputs['Normal'])
        self.sock = dict(base=base, ro=ro, me=me)
        em = N.new('ShaderNodeEmission'); self.em = em; self.out0 = next(n for n in N if n.type == 'OUTPUT_MATERIAL'); self.out1 = N.new('ShaderNodeOutputMaterial'); L.new(em.outputs[0], self.out1.inputs[0])
        self.cc = N.new('ShaderNodeCombineColor')

    def mode(self, kind):
        nt = self.m.node_tree; L = nt.links; c = self.em.inputs['Color']
        for l in list(c.links): L.remove(l)
        self.out0.is_active_output = kind is None; self.out1.is_active_output = kind is not None
        def put(x, s):
            for l in list(s.links): L.remove(l)
            if hasattr(x, 'is_output'): L.new(x, s)
            else: s.default_value = (*x[:3], 1) if hasattr(x, '__len__') else x
        if kind == 'albedo': put(self.sock['base'], c)
        elif kind == 'rmt':
            for i, x in enumerate((self.sock['ro'], self.sock['me'], 1. if self.team else 0.)): put(x, self.cc.inputs[i])
            put(self.cc.outputs[0], c)
        elif kind == 'emit':
            e = self.emit
            put((0., 0., 0.) if e is None else (self.sock['base'] if e == 'col' else e), c)


# ------------------------------------------------------------------ weights
def rigid(bone):
    def f(P): W = np.zeros((len(P), NB)); W[:, SK.i[bone]] = 1; return W
    return f

def blend(fn):
    """fn(P) -> {bone: weight array}"""
    def f(P):
        W = np.zeros((len(P), NB))
        for b, w in fn(P).items(): W[:, SK.i[b]] += w
        return W / W.sum(1, keepdims=True)
    return f

def from_body(BV, BW, k=12, allow=None):
    """distance-weighted transfer from the body's vertices"""
    t = cKDTree(BV)
    def f(P):
        d, i = t.query(P, k=k); w = 1 / (d + .004) ** 2; W = (BW[i] * w[..., None]).sum(1)
        if allow is not None: W = W * np.array([any(n.startswith(a) for a in allow) for n in SK.names]) + 1e-9 * 0
        return W / np.maximum(W.sum(1, keepdims=True), 1e-9)
    return f

def skirt(top=.95, bottom=.72, width=.10, amt=1., bones=('Hips', 'UpperLeg')):
    def f(P):
        h = sm(P[:, 1], bottom, top); l = sm(P[:, 0], -width, width); W = np.zeros((len(P), NB)); q = (1 - h) * amt
        W[:, SK.i[bones[0]]] = 1 - q; W[:, SK.i[bones[1] + '.L']] = q * l; W[:, SK.i[bones[1] + '.R']] = q * (1 - l); return W
    return f


# ------------------------------------------------------------------ clips and skinning
class Clip:
    def __init__(self, path):
        self.j, self.b = load_glb(path); j = self.j; self.par = {}
        for i, n in enumerate(j['nodes']):
            for c in n.get('children', []): self.par[c] = i
        s = j['skins'][0]; self.joints = s['joints']; self.ibm = accessor(j, self.b, s['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1).astype(float)
        self.names = [a['name'] for a in j.get('animations', [])]

    def mats(self, clip=None, t=0.):
        j = self.j; TR = [dict(t=np.array(n.get('translation', (0, 0, 0)), float), r=np.array(n.get('rotation', (0, 0, 0, 1)), float), s=np.array(n.get('scale', (1, 1, 1)), float), m=n.get('matrix')) for n in j['nodes']]
        if clip:
            a = next(x for x in j['animations'] if x['name'] == clip)
            for c in a['channels']:
                s = a['samplers'][c['sampler']]; T = accessor(j, self.b, s['input']).ravel(); O = accessor(j, self.b, s['output']).astype(float)
                k = int(np.clip(np.searchsorted(T, t) - 1, 0, max(len(T) - 2, 0))); u = 0 if len(T) < 2 else np.clip((t - T[k]) / max(T[k + 1] - T[k], 1e-9), 0, 1)
                x, y = O[k], O[min(k + 1, len(O) - 1)]; p = c['target']['path']
                if p == 'rotation' and x @ y < 0: y = -y
                v = x * (1 - u) + y * u; q = TR[c['target']['node']]; q[{'rotation': 'r', 'translation': 't', 'scale': 's'}.get(p, 'r')] = nz(v) if p == 'rotation' else v
        G = {}
        def g(i):
            if i in G: return G[i]
            q = TR[i]
            if q['m'] is not None and not clip: M = np.array(q['m'], float).reshape(4, 4).T
            else:
                x, y, z, w = q['r']; R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
                M = np.eye(4); M[:3, :3] = R * q['s']; M[:3, 3] = q['t']
            G[i] = g(self.par[i]) @ M if i in self.par else M; return G[i]
        return np.array([g(k) for k in self.joints]) @ self.ibm

    def dur(self, clip): a = next(x for x in self.j['animations'] if x['name'] == clip); return max(self.j['accessors'][s['input']]['max'][0] for s in a['samplers'])

    def skin(self, P, W, clip=None, t=0.):
        M = self.mats(clip, t); H = np.concatenate([P, np.ones((len(P), 1))], 1); A = np.einsum('ij,jkl->ikl', W, M[:, :3]); return np.einsum('ikl,il->ik', A, H)


# ------------------------------------------------------------------ the unit
class Unit:
    fillin = True   # far levels: the hollow inside sleeves, skirts and trouser legs becomes solid, so only the outside is left to show
    def __init__(self, name, old, work='/tmp/work', res=2048):
        self.name, self.old, self.res = name, old, res; self.parts = []; self.work = f'{work}/{name}'; os.makedirs(self.work, exist_ok=True); self.clip = Clip(old)
        self.t0 = time.time()

    def add(self, name, V, F, mat, W, low=400, dens=1., grp=None, sub=1, solid=0., bevel=0., offset=0., simple=False, disp=None, vcol=None, uv=None,
            decal=False, keep=False, closed=False, thin=None, hiuv=None):
        """disp(P,N)->offset along normal; vcol(P,N)->rgb; uv=(V,Fq,VT,FTq) reference unwrap; decal: only baked, no low mesh;
        keep: never culled; thin=(path, r): prism that replaces it at the two lowest levels"""
        if uv is None and not solid and getattr(F, 'ft', None) is not None: uv = (V, F, F.vt, F.ft)
        HV, HT = refine(V, F, sub, solid, bevel, offset, simple)
        if closed: HT = outward(HV, HT)
        if disp: n = vnormals(HV, HT); HV = HV + n * np.asarray(disp(HV, n)).reshape(len(HV), -1)
        p = dict(name=name, HV=HV, HT=HT, mat=mat, W=W if callable(W) else rigid(W), low=low, dens=dens, grp=grp or name, uv=uv, decal=decal, keep=keep, thin=thin, vcol=None if vcol is None else np.asarray(vcol(HV, vnormals(HV, HT))), hiuv=hiuv)
        if not decal and solid:   # sheets: thin the single surface, then give it its thickness back, so its two sides never cross
            sv, st = refine(V, F, min(sub, 1), 0., bevel, 0., simple)
            if disp and sub: n = vnormals(sv, st); sv = sv + n * np.asarray(disp(sv, n)).reshape(len(sv), -1)
            p['S'] = (sv, st); a, b = decimate(sv, st, int(low * .47)); p['LV'], p['LT'] = refine(a, b, 0, solid, 0., offset); p['solid'] = solid
        elif not decal: p['LV'], p['LT'] = decimate(HV, HT, low)
        if not decal and not solid:
            q = HV[HT] - HV.mean(0); vol = np.einsum('ij,ij->i', q[:, 0], np.cross(q[:, 1], q[:, 2])).sum(); ar = np.linalg.norm(np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0]), axis=1).sum()
            if vol < -.02 * ar ** 1.5: print('!! inside out?', name, flush=True)
        self.parts.append(p); print(f'[{time.time() - self.t0:5.0f}s] {name}: high {len(HT)} low {0 if decal else len(p["LT"])}', flush=True); return p

    # ---- assemble the low mesh
    def assemble(self, poses, cull=True, cullmax=.02, only=None):
        """only: names of the parts that may lose hidden triangles (the skin under clothes); the rest stay whole so no gap opens in a pose nobody tested"""
        P = []; T = []; W = []; pi = []; o = 0
        for k, p in enumerate(self.parts):
            if p['decal']: continue
            P.append(p['LV']); T.append(p['LT'] + o); w = p['W'](p['LV']); J, q = rig.quantise(w); w4 = np.zeros_like(w); np.put_along_axis(w4, J.astype(int), q, 1)
            W.append(w4 / w4.sum(1, keepdims=True)); pi += [k] * len(p['LT']); o += len(p['LV'])
        P = np.concatenate(P); T = np.concatenate(T); W = np.concatenate(W); pi = np.array(pi); op = np.zeros(len(T))
        if cull:
            n = 32; i = np.arange(n); z = .06 + .94 * (1 - (i + .5) / n); a = i * np.pi * (3 - 5 ** .5); D = np.stack([np.cos(a) * np.sqrt(1 - z * z), np.sin(a) * np.sqrt(1 - z * z), z], 1)
            for c, t in poses:
                Q = self.clip.skin(P, W, c, t); bvh = BVHTree.FromPolygons(Q.tolist(), T.tolist()); q = Q[T]; N = nz(np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0]))
                hx = np.where(np.abs(N[:, :1]) > .9, [[0, 1, 0]], [[1, 0, 0]]); X = nz(np.cross(hx, N)); Y = np.cross(N, X)
                for f in range(len(T)):
                    if op[f] > .3: continue
                    B = np.stack([X[f], Y[f], N[f]]); d = D @ B; free = 0
                    for s in (q[f].mean(0), q[f][0] * .6 + q[f][1] * .2 + q[f][2] * .2, q[f][2] * .6 + q[f][1] * .3 + q[f][0] * .1):
                        s = Vector(s + N[f] * .0015); c_ = sum(bvh.ray_cast(s, Vector(r), 3.)[0] is None for r in d); free = max(free, c_ / n)
                        if free > .3: break
                    op[f] = max(op[f], free)
            keep = np.array([self.parts[k]['keep'] or bool(only and self.parts[k]['name'] not in only) for k in pi]); ok = (op > cullmax) | keep; print('culled', (~ok).sum(), 'of', len(T)); T, pi, op = T[ok], pi[ok], op[ok]
        else: op[:] = 1
        q = np.sort(T, 1); g = np.zeros(len(T), bool); g[np.unique(q, axis=0, return_index=True)[1]] = True; g &= (q[:, 0] < q[:, 1]) & (q[:, 1] < q[:, 2]); T, pi, op = T[g], pi[g], op[g]   # no doubled or collapsed triangles
        used = np.unique(T); m = -np.ones(len(P), int); m[used] = np.arange(len(used)); self.P, self.T, self.W, self.pi, self.op = P[used], m[T], W[used], pi, op
        print(f'[{time.time() - self.t0:5.0f}s] LOD0 {len(self.T)} tris;', {self.parts[k]['name']: int((pi == k).sum()) for k in np.unique(pi)}, flush=True)

    def unwrap(self):
        o = self.lo = obj('LOW', self.P, self.T); me = o.data; assert len(me.polygons) == len(self.T), 'degenerate faces'
        bpy.context.view_layer.objects.active = o; o.select_set(True); me.uv_layers.new(name='UVMap')
        bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.smart_project(angle_limit=math.radians(80), island_margin=0., area_weight=.3); bpy.ops.object.mode_set(mode='OBJECT')
        uv = np.empty(len(me.loops) * 2); me.uv_layers[0].data.foreach_get('uv', uv); uv = uv.reshape(-1, 3, 2)
        off = 10.
        for k, p in enumerate(self.parts):
            if p['uv'] is None or p['decal']: continue
            s = self.pi == k
            if not s.any(): continue
            V, F, VT, FT = p["uv"]; tr = []; tt = []
            for f, g in zip(F, FT):
                for a in range(1, len(f) - 1): tr.append((f[0], f[a], f[a + 1])); tt.append((g[0], g[a], g[a + 1]))
            C = self.P[self.T[s]]; q = project_uv(C, np.asarray(V)[np.array(tr)], np.asarray(VT)[np.array(tt)])
            ar = lambda a, b: np.abs(a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]); a2 = ar(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0]); a3 = np.linalg.norm(np.cross(C[:, 1] - C[:, 0], C[:, 2] - C[:, 0]), axis=1); g = a2 / np.maximum(a3, 1e-14); ok = g > .12 * np.median(g)
            idx = np.where(s)[0]; q -= q.reshape(-1, 2).min(0); uv[idx[ok]] = q[ok] + off; off += np.ptp(q.reshape(-1, 2), axis=0).max() + 1
        # islands -> metric scale x density
        isl = self.isl = islands(self.T, uv); A3 = np.linalg.norm(np.cross(self.P[self.T[:, 1]] - self.P[self.T[:, 0]], self.P[self.T[:, 2]] - self.P[self.T[:, 0]]), axis=1); e1, e2 = uv[:, 1] - uv[:, 0], uv[:, 2] - uv[:, 0]; A2 = np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0])
        print({p['name']: len(np.unique(isl[self.pi == k])) for k, p in enumerate(self.parts)}, flush=True); n = isl.max() + 1; a3 = np.bincount(isl, A3, n); a2 = np.bincount(isl, A2, n); dens = np.array([self.parts[k]['dens'] for k in self.pi]) * np.clip(.35 + .65 * self.op / .3, 0, 1)
        d = np.bincount(isl, dens * A3, n) / np.maximum(a3, 1e-12); s = np.sqrt(a3 / np.maximum(a2, 1e-12)) * d
        cen = np.stack([np.bincount(isl, uv[:, :, i].mean(1), n) / np.bincount(isl, minlength=n) for i in (0, 1)], 1); uv = (uv - cen[isl][:, None]) * s[isl][:, None, None]; g = int(np.ceil(np.sqrt(n))); uv += np.stack([isl % g, isl // g], 1)[:, None] * 3.
        me.uv_layers[0].data.foreach_set('uv', uv.ravel()); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.select_all(action='SELECT')
        bpy.ops.uv.pack_islands(rotate=True, rotate_method='ANY', scale=True, margin_method='FRACTION', margin=3. / self.res, shape_method='CONCAVE'); bpy.ops.object.mode_set(mode='OBJECT')
        uv = np.empty(len(me.loops) * 2); me.uv_layers[0].data.foreach_get('uv', uv); self.UV = uv.reshape(-1, 3, 2); e1, e2 = self.UV[:, 1] - self.UV[:, 0], self.UV[:, 2] - self.UV[:, 0]
        print(f'[{time.time() - self.t0:5.0f}s] {n} islands, atlas use {np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0]).sum() / 2:.2f}, {np.sqrt(np.median(np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0]) / A3)) * self.res / 1000:.2f} px/mm', flush=True)
        for p in me.polygons: p.use_smooth = True
        me.set_sharp_from_angle(angle=math.radians(55))

    def bake(self, samples=8, aodist=.25, cage=.012, ray=.03):
        if os.environ.get('NOBAKE'):   # maps are already in the work folder and nothing that shapes the unwrap changed
            m = self.lo.data; c = np.empty(len(m.loops) * 3); m.corner_normals.foreach_get('vector', c); self.CN = c.reshape(-1, 3, 3); self.emissive = os.path.exists(self.work + '/emissive.png'); return
        sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False; R = self.res; sc.render.bake.margin = 0
        his = {}; mats = []; gm = {}
        for k, p in enumerate(self.parts):
            o = obj('H' + p['name'], p['HV'], p['HT'], [p['mat'].m]); o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons)); his[k] = o; mats.append(p['mat'])
            if p.get('sharp', True): o.data.set_sharp_from_angle(angle=math.radians(50))
            if p['vcol'] is not None: a = o.data.color_attributes.new('Col', 'FLOAT_COLOR', 'POINT'); a.data.foreach_set('color', np.concatenate([p['vcol'], np.ones((len(p['vcol']), 1))], 1).ravel())
            if p['hiuv'] is not None:
                l = o.data.uv_layers.new(name='UVMap'); vi = np.empty(len(o.data.loops), int); o.data.loops.foreach_get('vertex_index', vi); l.data.foreach_set('uv', np.asarray(p['hiuv'](p['HV']))[vi].ravel())
        mats = list({id(m): m for m in mats}.values()); grps = list(dict.fromkeys(p['grp'] for p in self.parts))
        img = bpy.data.images.new('bk', R, R, alpha=True, float_buffer=True); img.colorspace_settings.name = 'Non-Color'
        lm = bpy.data.materials.new('low'); lm.use_nodes = True; tn = lm.node_tree.nodes.new('ShaderNodeTexImage'); tn.image = img; lm.node_tree.nodes.active = tn
        sc.world.use_nodes = True; sc.world.light_settings.distance = aodist
        lows = {}; me0 = self.lo.data; cn = np.empty(len(me0.loops) * 3); me0.corner_normals.foreach_get('vector', cn); cn = cn.reshape(-1, 3, 3); self.CN = cn
        for g in grps:
            s = np.isin(self.pi, [k for k, p in enumerate(self.parts) if p['grp'] == g]); 
            if not s.any(): continue
            u, inv = np.unique(self.T[s], return_inverse=True); o = obj('L' + g, self.P[u], inv.reshape(-1, 3), [lm]); l = o.data.uv_layers.new(name='UVMap'); l.data.foreach_set('uv', self.UV[s].ravel())
            o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons)); o.data.normals_split_custom_set(cn[s].reshape(-1, 3).tolist()); lows[g] = o
        self.lo.hide_render = True; out = {}; cov = None
        for kind in ('albedo', 'rmt', 'emit', 'normal', 'ao'):
            if kind == 'emit' and not any(m.emit for m in mats): out[kind] = np.zeros((R, R, 3)); continue
            for m in mats: m.mode(None if kind in ('normal', 'ao') else kind)
            buf = np.zeros((R, R, 4), np.float32); sc.cycles.samples = {'albedo': samples, 'normal': samples, 'ao': 10}.get(kind, 4)
            for g, lo in lows.items():
                for o in bpy.data.objects: o.select_set(False)
                for q in lows.values(): q.hide_render = q is not lo
                hs = [his[k] for k, p in enumerate(self.parts) if p['grp'] == g]; [h.select_set(True) for h in hs]; lo.select_set(True); bpy.context.view_layer.objects.active = lo
                if kind != 'ao':
                    for k, h in his.items(): h.hide_render = h not in hs
                else:
                    for h in his.values(): h.hide_render = False
                gp = next(p for p in self.parts if p['grp'] == g); cg = gp.get('cage', cage)
                bpy.ops.object.bake(type={'normal': 'NORMAL', 'ao': 'AO'}.get(kind, 'EMIT'), use_selected_to_active=True, cage_extrusion=cg, max_ray_distance=gp.get('ray', ray + cg), margin=0, use_clear=True, target='IMAGE_TEXTURES')
                a = np.empty(R * R * 4, np.float32); img.pixels.foreach_get(a); a = a.reshape(R, R, 4); m = gm.setdefault(g, a[..., 3] > .5); buf[m] = a[m]; buf[..., 3][m] = 1
            c = buf[..., 3] > .5; print(f'[{time.time() - self.t0:5.0f}s] baked {kind}, cover {c.mean():.3f}', flush=True)
            out[kind] = fill(buf[..., :3], c)
        cp = lambda x: (np.clip(x[::-1], 0, 1) * 255 + .5).astype(np.uint8)
        from PIL import Image
        srgb = lambda x: np.where(x <= .0031308, x * 12.92, 1.055 * np.clip(x, 0, 1) ** (1 / 2.4) - .055); d = self.work
        n = out['normal'] * 2 - 1; n = nz(np.where(np.linalg.norm(n, axis=-1, keepdims=True) < .2, [0, 0, 1.], n)); rm = out['rmt']; ao = __import__('scipy.ndimage').ndimage.median_filter(out['ao'][..., 0], 3)
        Image.fromarray(cp(srgb(out['albedo']))).save(d + '/albedo.png', optimize=True); Image.fromarray(cp(n * .5 + .5)).save(d + '/normal.png', optimize=True)
        Image.fromarray(cp(np.stack([ao, rm[..., 0], rm[..., 1]], -1))).save(d + '/orm.png', optimize=True); Image.fromarray(cp(rm[..., 2])).save(d + '/team.png', optimize=True)
        self.emissive = any(m.emit for m in mats)
        if self.emissive: Image.fromarray(cp(srgb(out['emit']))).save(d + '/emissive.png', optimize=True)

    # ---- levels and files
    def level(self, n):
        """whole-mesh collapse per part, then every triangle gets its corner uvs, normal and weights from LOD0"""
        P = []; T = []; o = 0; ks = np.unique(self.pi); A = {k: np.linalg.norm(np.cross(self.P[self.T[self.pi == k][:, 1]] - self.P[self.T[self.pi == k][:, 0]], self.P[self.T[self.pi == k][:, 2]] - self.P[self.T[self.pi == k][:, 0]]), axis=1).sum() for k in ks}
        cnt = {k: (self.pi == k).sum() for k in ks}; w = {k: (cnt[k] ** .5) * (A[k] ** .5) for k in ks}; tot = sum(w.values()); UVo = []; No = []; Wo = []
        small = n < 3000; budget = {k: max(4, int(n * w[k] / tot)) for k in ks}
        for k in ks:
            p = self.parts[k]; s = self.pi == k; u, inv = np.unique(self.T[s], return_inverse=True); V0 = self.P[u]; T0 = inv.reshape(-1, 3)
            if small and p.get('drop'): continue
            if small and p['thin'] is not None:
                path, r = p['thin']; v, f = tube(path, r, 3); v, t = refine(v, f, 0)
            elif 'S' in p: v, t = decimate(*p['S'], max(2, budget[k] // 2)); t = np.concatenate([t, t[:, ::-1]]); t = t + np.repeat([[0], [len(v)]], len(t) // 2, 0); v = np.concatenate([v, v])
            else: v, t = decimate(V0, T0, budget[k])
            t = shed(v, t, budget[k] * 1.25, 'S' in p)
            if not len(t): continue
            v, t = clean(v, t); ref = Ref(V0, T0, self.UV[s], self.CN[s], self.W[u], self.isl[s], p.get('solid', 0) * .6); uv, nn, ww = ref.sample(v, t); P.append(v[t]); UVo.append(uv); No.append(nn); Wo.append(ww)
        return dict(P=np.concatenate(P), UV=np.concatenate(UVo), N=np.concatenate(No), W=np.concatenate(Wo))

    def solid(self, vox=.0065):
        """the whole figure as one watertight skin: rasterise every surface, close it, fill it, mesh it"""
        if vox in self.__dict__.setdefault('_sol', {}): return self._sol[vox]
        from skimage.measure import marching_cubes
        from scipy import ndimage as ndi
        skip = np.array([p['thin'] is not None or bool(p.get('drop')) for p in self.parts]); t = np.concatenate([p['LV'][p['LT']] for k, p in enumerate(self.parts) if not skip[k] and not p['decal']])
        lo = t.reshape(-1, 3).min(0) - 4 * vox; sh = np.ceil((t.reshape(-1, 3).max(0) + 4 * vox - lo) / vox).astype(int); O = np.zeros(sh, bool); L = np.max(np.linalg.norm(t - np.roll(t, 1, 1), axis=2), axis=1); n = np.ceil(L / (vox * .7)).astype(int).clip(1)
        for m in np.unique(n):
            i, j = np.meshgrid(np.arange(m + 1), np.arange(m + 1), indexing='ij'); q = i + j <= m; b = np.stack([i[q], j[q], m - i[q] - j[q]], 1) / m; p = np.einsum('kb,nbc->nkc', b, t[n == m]).reshape(-1, 3); c = np.floor((p - lo) / vox).astype(int); O[c[:, 0], c[:, 1], c[:, 2]] = True
        O = ndi.binary_closing(O, ndi.generate_binary_structure(3, 1), iterations=2) | O; O = ndi.binary_fill_holes(O); b = [np.maximum.accumulate(O, x) & np.flip(np.maximum.accumulate(np.flip(O, x), x), x) for x in range(3)]; O = O | (np.sum(b, 0) >= 2) if self.fillin else O; O = ndi.binary_fill_holes(O); f =  ndi.gaussian_filter(O.astype(np.float32), .8); v, t, _, _ = marching_cubes(f, .55); v = v * vox + lo + vox * .5
        l = sparse.csgraph.connected_components(sparse.coo_matrix((np.ones(len(t) * 2), (np.r_[t[:, 0], t[:, 1]], np.r_[t[:, 1], t[:, 2]])), (len(v), len(v))), directed=False)[1]; c = np.bincount(l[t[:, 0]]); t = t[c[l[t[:, 0]]] > (300 if vox < .01 else c.max() * .02)]
        a = v[t]; vol = np.einsum('ij,ij->i', a[:, 0], np.cross(a[:, 1], a[:, 2])).sum(); t = t if vol > 0 else t[:, ::-1]; u, i = np.unique(t, return_inverse=True); self._sol[vox] = (v[u], i.reshape(-1, 3)); print('solid skin', sh, len(t), flush=True); return self._sol[vox]

    def inside(self, uv, v, t, sel):
        """a big far triangle can stretch across the gap between two islands: shrink its patch of texture until it lies on one island"""
        if '_ids' not in self.__dict__:
            from PIL import Image, ImageDraw
            R = 1024; im = Image.new('I', (R, R), 0); d = ImageDraw.Draw(im)
            for q, k in zip(self.UV * R, self.isl): d.polygon([(float(x), float(y)) for x, y in q], fill=int(k) + 1)
            self._ids = np.asarray(im)
        ids = self._ids; R = len(ids); tri = self.P[self.T[sel]]; C = v[t].mean(1); i, b = nearest(tri, C); c = np.einsum('ij,ijk->ik', b * .7 + .1, self.UV[sel][i]); want = self.isl[sel][i] + 1
        m = 7; g = np.array([(x, y, m - x - y) for x in range(m + 1) for y in range(m + 1 - x)]) / m; out = uv.copy(); todo = np.ones(len(uv), bool)
        for k in (1., .8, .6, .4, .25, .12, .05, .01):
            q = c[:, None] + (uv - c[:, None]) * k; p = np.clip((np.einsum('gk,nkc->ngc', g, q) * R).astype(int), 0, R - 1); ok = (ids[p[..., 1], p[..., 0]] == want[:, None]).mean(1) > .95; s = todo & (ok | (k == .01)); out[s] = q[s]; todo &= ~s
        return out

    def outer(self):
        """triangles that face open air, so the far skin never picks up the dark inside of a sleeve or skirt"""
        if '_out' not in self.__dict__:
            bvh = BVHTree.FromPolygons(self.P.tolist(), self.T.tolist()); q = self.P[self.T]; N = nz(np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0])); X = nz(np.cross(np.where(np.abs(N[:, :1]) > .9, [[0, 1, 0]], [[1, 0, 0]]), N)); Y = np.cross(N, X); C = q.mean(1) + N * .002
            self._out = np.sum([[bvh.ray_cast(Vector(c), Vector(d), 1.5)[0] is None for c, d in zip(C, nz(N + .7 * (a * X + b * Y)))] for a, b in ((0, 0), (1, 0), (-1, 0), (0, 1), (0, -1))], 0) >= 2
        return self._out

    def level_solid(self, n):
        P = []; UV = []; N = []; W = []; thin = [(k, p) for k, p in enumerate(self.parts) if p['thin'] is not None and (self.pi == k).any()]; used = 0
        for k, p in thin:
            s = self.pi == k; u, inv = np.unique(self.T[s], return_inverse=True); v, f = tube(*p['thin'], 3); v, t = refine(v, f, 0); v, t = clean(v, t); uv, nn, ww = Ref(self.P[u], inv.reshape(-1, 3), self.UV[s], self.CN[s], self.W[u], self.isl[s]).sample(v, t); P.append(v[t]); UV.append(uv); N.append(nn); W.append(ww); used += len(t)
        s = ~np.isin(self.pi, [k for k, _ in thin] + [k for k, p in enumerate(self.parts) if p.get('drop')]) & self.outer(); u, inv = np.unique(self.T[s], return_inverse=True); 
        for vox in ((.0065, .009, .012, .016) if n > 1000 else (.016, .021, .027)):   # coarser until loops and tunnels no longer block the count
            v, t = decimate(*self.solid(vox), n - used); v, t = clean(v, t)
            if len(t) < 1.1 * (n - used): break
        uv, nn, ww = Ref(self.P[u], inv.reshape(-1, 3), self.UV[s], self.CN[s], self.W[u], self.isl[s], .004).sample(v, t); uv = self.inside(uv, v, t, s); q = np.zeros((len(v), NB)); np.add.at(q, t, ww); ww = (q / np.maximum(q.sum(1, keepdims=True), 1e-9))[t]; P.append(v[t]); UV.append(uv); N.append(nn); W.append(ww); return dict(P=np.concatenate(P), UV=np.concatenate(UV), N=np.concatenate(N), W=np.concatenate(W))

    def save(self): import pickle; pickle.dump({k: getattr(self, k) for k in ('P', 'T', 'W', 'pi', 'UV', 'CN', 'isl', 'emissive')} | {'parts': [{k: p[k] for k in ('name', 'LV', 'LT', 'thin', 'decal', 'solid', 'S', 'drop') if k in p} for p in self.parts]}, open(f'{self.work}/state.pkl', 'wb'))

    def load(self):
        import pickle
        self.__dict__.update(pickle.load(open(f'{self.work}/state.pkl', 'rb'))); return self

    def export(self, out, levels=(8000, 2000, 400), clips=None):
        os.makedirs(out, exist_ok=True); self.save() if hasattr(self.parts[0].get('mat', 0), 'm') else None; L = [dict(P=self.P[self.T], UV=self.UV, N=self.CN, W=self.W[self.T])] + [self.level(n) if n > 3000 else self.level_solid(n) for n in levels]; rep = []
        for i, l in enumerate(L):
            m = index(l); path = f'{self.work}/{self.name}_lod{i}.glb'
            cl = [(self.old, c) for c in (self.clip.names if clips is None else clips)] if i == 0 else []
            rig.write(path, ''.join(x.capitalize() for x in self.name.split('-')), m, cl, emissive=self.emissive); rep.append((len(m['I']), len(m['P'])))
        import shutil
        for f in [f'{self.name}_lod{i}.glb' for i in range(4)] + ['albedo.png', 'normal.png', 'orm.png', 'team.png'] + (['emissive.png'] if self.emissive else []): shutil.copyfile(f'{self.work}/{f}', f'{out}/{f}')
        print(f'[{time.time() - self.t0:5.0f}s] wrote', out, '(tris, verts):', rep)


def islands(T, uv):
    key = np.concatenate([T.reshape(-1, 1), np.round(uv.reshape(-1, 2) * 1e5).astype(int)], 1); _, c = np.unique(key, axis=0, return_inverse=True); c = c.reshape(-1, 3); n = c.max() + 1
    e = np.concatenate([c[:, [0, 1]], c[:, [1, 2]]]); _, l = sparse.csgraph.connected_components(sparse.coo_matrix((np.ones(len(e)), (e[:, 0], e[:, 1])), (n, n)), directed=False); _, r = np.unique(l[c[:, 0]], return_inverse=True); return r

def bary(p, a, b, c):
    v0, v1, v2 = b - a, c - a, p - a; d00 = (v0 * v0).sum(-1); d01 = (v0 * v1).sum(-1); d11 = (v1 * v1).sum(-1); d20 = (v2 * v0).sum(-1); d21 = (v2 * v1).sum(-1); D = np.maximum(d00 * d11 - d01 * d01, 1e-20)
    v = (d11 * d20 - d01 * d21) / D; w = (d00 * d21 - d01 * d20) / D; return np.stack([1 - v - w, v, w], -1)

def nearest(tri, Q, lim=None):
    """closest triangle index + clamped barycentrics"""
    V = tri.reshape(-1, 3); bvh = BVHTree.FromPolygons(V.tolist(), np.arange(len(V)).reshape(-1, 3).tolist()); idx = np.zeros(len(Q), int); H = np.zeros((len(Q), 3))
    for i, q in enumerate(Q): c, n, f, d = bvh.find_nearest(Vector(q)); idx[i] = f; H[i] = c
    t = tri[idx]; return idx, bary(H, t[:, 0], t[:, 1], t[:, 2])

def project_uv(C, tri, tuv):
    """C (n,3,3) corners -> uv, all corners of a face from the island its centre lies on"""
    q = np.round(tri.reshape(-1, 3) * 1e5).astype(int); _, idx = np.unique(q, axis=0, return_inverse=True); isl = islands(idx.reshape(-1, 3), tuv); fi, _ = nearest(tri, C.mean(1)); return by_island(C, isl[fi], tri, isl, [tuv])[0]

def by_island(C, want, tri, isl, attrs):
    out = [np.zeros((len(C), 3, a.shape[-1])) for a in attrs]
    for k in np.unique(want):
        s = np.where(want == k)[0]; r = np.where(isl == k)[0]; i, b = nearest(tri[r], C[s].reshape(-1, 3))
        for o, a in zip(out, attrs): o[s] = np.einsum('ij,ijk->ik', b, a[r][i]).reshape(len(s), 3, -1)
    return out

class Ref:
    def __init__(self, V, T, UV, CN, W, isl, off=0.): self.off = off + 1e-4; self.tri = V[T]; self.UV, self.CN, self.W, self.isl = UV, CN, W[T], isl
    def sample(self, v, t):
        C = v[t]; n = nz(np.cross(C[:, 1] - C[:, 0], C[:, 2] - C[:, 0])); fi, _ = nearest(self.tri, C.mean(1) + n * self.off); uv, _ = by_island(C, self.isl[fi], self.tri, self.isl, [self.UV, self.CN])
        i, b = nearest(self.tri, v); w = np.einsum('ij,ijk->ik', b, self.W[i]); J, q = rig.quantise(w); w4 = np.zeros_like(w); np.put_along_axis(w4, J.astype(int), q, 1)
        N = vnormals(v, t); return uv, N[t], w4[t]

def shed(v, t, n, sheet=False):
    """drop the smallest loose pieces until the count fits; the pieces kept carry the shape"""
    if len(t) <= n: return t
    q = np.round(v[t].reshape(-1, 3) * 1e5).astype(int); _, i = np.unique(q, axis=0, return_inverse=True); i = i.reshape(-1, 3); m = i.max() + 1; e = np.concatenate([i[:, :2], i[:, 1:]])
    _, l = sparse.csgraph.connected_components(sparse.coo_matrix((np.ones(len(e)), (e[:, 0], e[:, 1])), (m, m)), directed=False); l = l[i[:, 0]]; A = np.bincount(l, np.linalg.norm(np.cross(v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]]), axis=1)); c = np.bincount(l); keep = np.zeros(len(A), bool); s = 0
    for k in np.argsort(-A):
        if s and s + c[k] > n: continue
        keep[k] = True; s += c[k]
    return t[keep[l]]

def clean(v, t):
    a = np.linalg.norm(np.cross(v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]]), axis=1); t = t[a > 1e-10]; u, i = np.unique(t, return_inverse=True); return v[u], i.reshape(-1, 3)

def index(l):
    """corner soup -> indexed vertices with tangents"""
    P = l['P'].reshape(-1, 3); U = l['UV'].reshape(-1, 2); N = nz(l['N'].reshape(-1, 3)); W = l['W'].reshape(-1, l['W'].shape[-1])
    e1, e2 = l['P'][:, 1] - l['P'][:, 0], l['P'][:, 2] - l['P'][:, 0]; d1, d2 = l['UV'][:, 1] - l['UV'][:, 0], l['UV'][:, 2] - l['UV'][:, 0]; det = d1[:, 0] * d2[:, 1] - d1[:, 1] * d2[:, 0]; sg = np.where(det < 0, -1., 1.)
    T = (e1 * d2[:, 1:] - e2 * d1[:, 1:]) * sg[:, None]; key = np.concatenate([np.round(P * 1e5), np.round(U * 1e5), np.round(N * 200), np.repeat(sg, 3)[:, None]], 1).astype(np.int64)
    _, f, inv = np.unique(key, axis=0, return_index=True, return_inverse=True); inv = inv.ravel(); t = np.zeros((len(f), 3)); np.add.at(t, inv, np.repeat(nz(T), 3, 0)); n = N[f]; t = t - n * (t * n).sum(1, keepdims=True); bad = np.linalg.norm(t, axis=1) < 1e-6; t[bad] = np.cross(n[bad], [.3, .5, .8]); t = nz(t)
    J, q = rig.quantise(W[f]); uv = U[f].copy(); uv[:, 1] = 1 - uv[:, 1]
    return dict(P=P[f], N=n, T=np.concatenate([t, np.repeat(sg, 3)[f][:, None]], 1), U=uv, J=J, W=q, I=inv.reshape(-1, 3))

def fill(a, m):
    from scipy.ndimage import distance_transform_edt
    i = distance_transform_edt(~m, return_distances=False, return_indices=True); return a[i[0], i[1]]


def draft(u, out, shots, size=(560, 720), spp=12, team=(.02, .09, .55)):
    """quick look at the unbaked high model. shots: (clip or None, time, azimuth, zoom, height)"""
    from PIL import Image
    from mathutils import Matrix
    sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = spp; sc.cycles.use_denoising = True; sc.render.resolution_x, sc.render.resolution_y = size; sc.cycles.max_bounces = 3
    sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; sc.world.use_nodes = True; bg = sc.world.node_tree.nodes['Background']; bg.inputs[0].default_value = (.42, .5, .62, 1); bg.inputs[1].default_value = .55
    f = obj('floor', [(-20, 0, -20), (-20, 0, 20), (20, 0, 20), (20, 0, -20)], [(0, 1, 2, 3)]); cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera = cam; cam.data.lens = 70
    def look(o, p, t): p, t = Vector(p), Vector(t); z = (p - t).normalized(); x = Vector((0, 1, 0)).cross(z).normalized(); o.matrix_world = Matrix.Translation(p) @ Matrix((x, z.cross(x), z)).transposed().to_4x4()
    def light(p, e, s, c): l = bpy.data.lights.new('l', 'AREA'); l.energy = e; l.size = s; l.color = c; o = bpy.data.objects.new('l', l); sc.collection.objects.link(o); return o, p
    LI = [light((-2.2, 3.6, 3.2), 260, 1.2, (1, .93, .82)), light((3., 2.4, -2.8), 220, 1.5, (.75, .85, 1))]; ims = []; ob = []
    for m in {id(p['mat']): p['mat'] for p in u.parts}.values():
        b = m.m.node_tree.nodes['Principled BSDF']; m.mode(None)
        if m.emit: s = m.sock['base']; m.m.node_tree.links.new(s, b.inputs['Emission Color']) if m.emit == 'col' and hasattr(s, 'is_output') else setattr(b.inputs['Emission Color'], 'default_value', (*(m.emit if m.emit != 'col' else s)[:3], 1)); b.inputs['Emission Strength'].default_value = 2.2
        if m.team and hasattr(m.sock['base'], 'is_output'):
            n = m.m.node_tree.nodes.new('ShaderNodeMix'); n.data_type = 'RGBA'; n.blend_type = 'MULTIPLY'; n.inputs[0].default_value = 1; m.m.node_tree.links.new(m.sock['base'], n.inputs[6]); n.inputs[7].default_value = (*[1.4 * x for x in team], 1); m.m.node_tree.links.new(n.outputs[2], b.inputs['Base Color'])
    for p in u.parts:
        o = obj('H' + p['name'], p['HV'], p['HT'], [p['mat'].m]); o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons)); o.data.set_sharp_from_angle(angle=math.radians(50)); ob.append((o, p, p['W'](p['HV'])))
        if p['vcol'] is not None: a = o.data.color_attributes.new('Col', 'FLOAT_COLOR', 'POINT'); a.data.foreach_set('color', np.concatenate([p['vcol'], np.ones((len(p['vcol']), 1))], 1).ravel())
        if p['hiuv'] is not None: l = o.data.uv_layers.new(name='UVMap'); vi = np.empty(len(o.data.loops), int); o.data.loops.foreach_get('vertex_index', vi); l.data.foreach_set('uv', np.asarray(p['hiuv'](p['HV']))[vi].ravel())
    for clip, t, az, zoom, hy in shots:
        az = math.radians(az); al = []
        for o, p, w in ob: Q = u.clip.skin(p['HV'], w, clip, t) if clip != 'rest' else p['HV']; o.data.vertices.foreach_set('co', Q.ravel()); o.data.update(); al.append(Q[::50])
        q = np.concatenate(al); c = np.array([np.median(q[:, 0]), 0, np.median(q[:, 2])]); R = np.array([[math.cos(az), 0, math.sin(az)], [0, 1, 0], [-math.sin(az), 0, math.cos(az)]]); look(cam, c + R @ [0, hy + .8 / zoom, 5.1 / zoom], c + [0, hy, 0])
        for l, p in LI: look(l, c + R @ np.array(p), c + [0, 1, 0])
        sc.render.filepath = u.work + '/_d.png'; bpy.ops.render.render(write_still=True); ims.append(Image.open(sc.render.filepath).convert('RGB'))
    S = Image.new('RGB', (size[0] * len(ims), size[1])); [S.paste(i, (k * size[0], 0)) for k, i in enumerate(ims)]; S.save(out); print(f'[{time.time() - u.t0:5.0f}s] draft', out, flush=True)
