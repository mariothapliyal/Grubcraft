"""The film version of the battlefield: the same valley, path traced in Blender.
blender -b --factory-startup -P build.py -- shot [--scale 0.5] [--spp 64] [--out name] [--save]"""
import bpy, sys, os, json, math, time, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
R = os.path.abspath(os.path.dirname(os.path.abspath(__file__)) + '/../..'); F = R + '/film-src'; L = F + '/land'; T = R + '/battlefield-src/tex'; O = R + '/battlefield-src/out'
A = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else ['wide']
opt = lambda n, d: type(d)(A[A.index(n) + 1]) if n in A else d
from shots import SHOTS
SHOT = SHOTS[A[0]]; t0 = time.time(); log = lambda *a: print(f'[{time.time()-t0:5.1f}s]', *a, flush=True)
rng = np.random.default_rng(11)
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))

# ---------------------------------------------------------------- the valley, in the game renderer's own coordinates (y up, metres)
N, M, FN, FM = 2048, 1024., 1024, 10240.
near = np.fromfile(L + '/near_h.f32', 'f4').reshape(N, N); far = np.fromfile(L + '/far_h.f32', 'f4').reshape(FN, FN)
na = np.fromfile(L + '/near_a.u8', 'u1').reshape(N, N, 4) / 255.; nb = np.fromfile(L + '/near_b.u8', 'u1').reshape(N, N, 4) / 255.
stream = np.array(json.load(open(L + '/stream.json')))
def bil(g, m, x, z):
    n = g.shape[0]; u = np.clip((x / m + .5) * n - .5, 0, n - 1.001); w = np.clip((z / m + .5) * n - .5, 0, n - 1.001)
    i, j = u.astype(int), w.astype(int); a, d = u - i, w - j
    if g.ndim == 3: a, d = a[..., None], d[..., None]
    return (g[j, i] * (1 - a) + g[j, i + 1] * a) * (1 - d) + (g[j + 1, i] * (1 - a) + g[j + 1, i + 1] * a) * d
def height(x, z): return np.where(np.maximum(abs(x), abs(z)) < M / 2 - 1, bil(near, M, x, z), bil(far, FM, x, z))
def field(n, cell, seed, sizes):
    """Tiling noise of the given feature sizes, n by n cells of `cell` metres, about unit spread."""
    r = np.random.default_rng(seed); f = np.fft.fftfreq(n, cell); k = np.hypot(*np.meshgrid(f, f)); w = np.fft.fft2(r.standard_normal((n, n))); out = 0
    for s, a in sizes:
        b = np.exp(-(k * s) ** 2 * 2) - np.exp(-(k * s) ** 2 * 8); q = np.fft.ifft2(w * b).real; out = out + a * q / q.std()
    return out
def tiled(f, cell, x, z):
    n = f.shape[0]; u, w = (x / cell) % n, (z / cell) % n; i, j = u.astype(int) % n, w.astype(int) % n; a, d = u - np.floor(u), w - np.floor(w)
    return (f[j, i] * (1 - a) + f[j, (i + 1) % n] * a) * (1 - d) + (f[(j + 1) % n, i] * (1 - a) + f[(j + 1) % n, (i + 1) % n] * a) * d
big = field(1024, .5, 3, [(40, 1), (14, .6), (5, .4)]); mid = field(1024, .1, 4, [(6, 1), (2, .7), (.7, .5)])
def line(x): return 41 + 4.5 * np.sin(x / 23.) + 2.2 * np.sin(x / 9.3 + 1.3)          # where the armies meet
def mud(x, z):
    """Churned ground: a broad torn band along the contact line, trampled tracks behind it."""
    d = abs(z - line(x)); e = 1 - ss(95, 150, abs(x - 22)); n = tiled(big, .5, x, z)
    return np.clip(np.maximum((1 - ss(11, 25, d + 5 * n)), .75 * (1 - ss(26, 58, d + 9 * n)) * ss(-.7, .9, tiled(mid, .1, x * .35, z * .35) + n * .6)) * e, 0, 1)

# ---------------------------------------------------------------- Blender helpers: x right, y away, z up
bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; lib = bpy.data.collections.new('models')   # models live outside the scene, only their copies show
def B(p): return np.stack([p[..., 0], -p[..., 2], p[..., 1]], -1)
def mesh(name, co, tri, uv=None, nor=None, mats=(), mi=None, attrs={}, smooth=True, quad=False):
    m = bpy.data.meshes.new(name); k = 4 if quad else 3; n = len(tri); m.vertices.add(len(co)); m.vertices.foreach_set('co', co.astype('f4').ravel()); m.loops.add(n * k); m.loops.foreach_set('vertex_index', tri.astype('i4').ravel())
    m.polygons.add(n); m.polygons.foreach_set('loop_start', np.arange(0, n * k, k, dtype='i4')); m.polygons.foreach_set('use_smooth', np.full(n, smooth))
    if mi is not None: m.polygons.foreach_set('material_index', mi.astype('i4'))
    if uv is not None: m.uv_layers.new(name='uv').data.foreach_set('uv', uv[tri.ravel()].astype('f4').ravel())
    for a, v in attrs.items():
        d = m.attributes.new(a, 'FLOAT_VECTOR' if v.ndim == 2 else 'FLOAT', 'POINT'); d.data.foreach_set('vector' if v.ndim == 2 else 'value', v.astype('f4').ravel())
    for x in mats: m.materials.append(x)
    m.update(calc_edges=True)
    if nor is not None: m.normals_split_custom_set_from_vertices(nor.astype('f4'))
    return m
def obj(name, data, coll=None):
    o = bpy.data.objects.new(name, data); (coll or sc.collection).objects.link(o); return o
def grid(x, z, y, **k):
    h, w = x.shape; i = np.arange(h * w).reshape(h, w); q = np.stack([i[:-1, :-1], i[1:, :-1], i[1:, 1:], i[:-1, 1:]], -1).reshape(-1, 4)
    keep = k.pop('keep', None)
    if keep is not None: q = q[keep.ravel()]
    return mesh(k.pop('name'), B(np.stack([x, y, z], -1).reshape(-1, 3)), q, quad=True, **k)
def scatter(name, objs, p, rot, sc_, which, attrs={}):
    """Copies of `objs` at points: one point cloud, instanced by geometry nodes."""
    if not len(p): return
    c = bpy.data.collections.new(name + '_set')
    for i, o in enumerate(objs):
        q = bpy.data.objects.new(f'{name}{i:04d}', o); c.objects.link(q)
    m = mesh(name, B(p), np.zeros((0, 3), int), attrs={'rot': np.stack([rot[:, 0], rot[:, 1], rot[:, 2]], 1), 'sc': sc_, 'which': which.astype('f4'), **attrs}); o = obj(name, m)
    g = bpy.data.node_groups.new(name, 'GeometryNodeTree'); g.interface.new_socket('g', in_out='INPUT', socket_type='NodeSocketGeometry'); g.interface.new_socket('g', in_out='OUTPUT', socket_type='NodeSocketGeometry'); N_ = g.nodes.new; K = g.links.new
    a, z = N_('NodeGroupInput'), N_('NodeGroupOutput'); ci = N_('GeometryNodeCollectionInfo'); ci.inputs[0].default_value = c; ci.inputs[1].default_value = True; ci.inputs[2].default_value = True
    def at(n, t): q = N_('GeometryNodeInputNamedAttribute'); q.data_type = t; q.inputs[0].default_value = n; return q.outputs[0]
    f = N_('FunctionNodeFloatToInt'); K(at('which', 'FLOAT'), f.inputs[0]); e = N_('FunctionNodeEulerToRotation'); K(at('rot', 'FLOAT_VECTOR'), e.inputs[0])
    i = N_('GeometryNodeInstanceOnPoints'); K(a.outputs[0], i.inputs[0]); K(ci.outputs[0], i.inputs['Instance']); i.inputs['Pick Instance'].default_value = True; K(f.outputs[0], i.inputs['Instance Index']); K(e.outputs[0], i.inputs['Rotation']); K(at('sc', 'FLOAT'), i.inputs['Scale']); K(i.outputs[0], z.inputs[0])
    o.modifiers.new('g', 'NODES').node_group = g; log(name, len(p)); return o
class Mat:
    """Small node-graph writer."""
    def __init__(s, name, disp=False):
        s.m = bpy.data.materials.new(name); s.m.use_nodes = True; s.t = s.m.node_tree; s.t.nodes.clear(); s.out = s('OutputMaterial'); s.b = s('BsdfPrincipled'); s.t.links.new(s.b.outputs[0], s.out.inputs[0])
    def __call__(s, k, *a, **p):
        n = s.t.nodes.new('ShaderNode' + k)
        for x, v in p.items(): setattr(n, x, v)
        for i, v in enumerate(a): s.put(n.inputs[i], v)
        return n
    def put(s, i, v):
        if v is None: return
        if hasattr(v, 'outputs'): v = v.outputs[0]
        if hasattr(v, 'links'): s.t.links.new(v, i)
        else: i.default_value = v
    def set(s, **k):
        for n, v in k.items(): s.put(s.b.inputs[n.replace('_', ' ')], v)
    def math(s, op, a, b=0., c=None): return s('Math', a, b, *([] if c is None else [c]), operation=op).outputs[0]
    def mix(s, f, a, b, t='RGBA', blend='MIX'):
        n = s('Mix', data_type=t, blend_type=blend); k = {'RGBA': (0, 6, 7, 2), 'FLOAT': (0, 2, 3, 0)}[t]
        for i, v in zip(k[:3], (f, a, b)): s.put(n.inputs[i], v)
        return n.outputs[k[3]]
    def attr(s, n, kind='GEOMETRY'): return s('Attribute', attribute_name=n, attribute_type=kind).outputs[2]
    def attrv(s, n, kind='GEOMETRY'): return s('Attribute', attribute_name=n, attribute_type=kind).outputs[1]
    def img(s, path, uv=None, color=True, ext='REPEAT', packed=False):
        i = bpy.data.images.load(path, check_existing=True); i.colorspace_settings.name = 'sRGB' if color else 'Non-Color'
        if packed: i.alpha_mode = 'CHANNEL_PACKED'
        return s('TexImage', uv, image=i, extension=ext)
    def ramp(s, x, a, b): return s('MapRange', x, a, b, 0., 1., interpolation_type='SMOOTHSTEP').outputs[0]
    def noise(s, scale, detail=4., vec=None): 
        n = s('TexNoise', vec); n.inputs['Scale'].default_value = scale; n.inputs['Detail'].default_value = detail; return n.outputs[0]

# ---------------------------------------------------------------- materials
def ground_mat():
    m = Mat('ground'); pos = m('NewGeometry').outputs[0]
    def scan(n, size, turn=0.):
        uv = m('Mapping', pos, (0, 0, 0), (0, 0, turn), (1 / size,) * 3); return [m.img(f'{T}/{n}/{k}.jpg', uv, k == 'Diffuse').outputs[0] for k in ('Diffuse', 'nor_gl', 'arm')]
    mu, wet, gr, rd, wd = m.attr('mud'), m.attr('wet'), m.attr('bare'), m.attr('road'), m.attr('forest')
    g, b, d, f = scan('grass_ground', 3.1), scan('brown_mud_02', 2.3), scan('dry_ground_rocks', 3.7, .6), scan('forest_ground_04', 3.3)
    def mixall(i):
        x = m.mix(m.ramp(rd, .2, .8), g[i], d[i]); x = m.mix(m.ramp(wd, .3, .8), x, f[i]); return m.mix(m.ramp(mu, .22, .55), x, b[i])
    col, nor, arm = mixall(0), mixall(1), mixall(2)
    lum = m.noise(.35); col = m.mix(1., col, m('CombineColor', m.math('MULTIPLY_ADD', lum, .7, .55), m.math('MULTIPLY_ADD', lum, .7, .55), m.math('MULTIPLY_ADD', lum, .66, .55)).outputs[0], blend='MULTIPLY')
    col = m.mix(m.math('MULTIPLY', m.ramp(mu, .2, .6), 1.), col, m.mix(1., col, (.52, .42, .34, 1), blend='MULTIPLY')); col = m.mix(m.math('MULTIPLY', wet, .55), col, (.012, .009, .007, 1))
    # An hour of rain: everything darker, hollows shining.
    soak = m.ramp(m.noise(.09, 5.), .46, .60); col = m.mix(1., col, m.mix(soak, (.50, .48, .46, 1), (.26, .25, .25, 1)), blend='MULTIPLY'); wet = m.math('MAXIMUM', wet, m.math('MULTIPLY', soak, .62))
    s = m('SeparateColor', arm); ro = m.math('MULTIPLY', s.outputs[1], m.mix(wet, .85, .16, 'FLOAT')); m.set(Base_Color=col, Roughness=ro, Specular_IOR_Level=m.mix(wet, .3, .6, 'FLOAT'), Normal=m('NormalMap', m.mix(wet, 1.2, .45, 'FLOAT'), nor)); return m.m
def water_mat():
    m = Mat('water'); m.set(Base_Color=(.035, .026, .018, 1), Roughness=.03, IOR=1.33, Specular_IOR_Level=.5); m.set(Normal=m('Bump', .05, .02, None, m.noise(9., 3.))); return m.m
def scan_mat(i, alpha, leaf):
    m = Mat(f'scan{i}'); uv = m('UVMap'); c = m.img(f'{O}/a{i:02d}.png', uv, packed=True); r = m.attr('seed', 'INSTANCER'); v = m.math('MULTIPLY_ADD', r, .5, .62)
    col = m.mix(1., c, m('CombineColor', v, v, m.math('MULTIPLY', v, .9)).outputs[0], blend='MULTIPLY'); m.set(Base_Color=col, Roughness=.42 if leaf else .62, Normal=m('NormalMap', 1., m.img(f'{O}/n{i:02d}.png', uv, False)))
    if leaf:   # light comes through leaves
        t = m('BsdfTranslucent', m.mix(1., col, (1.5, 1.7, .55, 1), blend='MULTIPLY')); a = m('MixShader', .42, m.b, t); p = m('MixShader', m.math('GREATER_THAN', c.outputs[1], .38), m('BsdfTransparent'), a); m.t.links.new(p.outputs[0], m.out.inputs[0])
    return m.m
def made_mat(k, army, maps=None, glow=None):
    from dye import dyed
    m = Mat(f'made_{k[:6]}_{army}'); uv = m('UVMap'); r = m.attr('seed', 'INSTANCER'); man = army != 0 and (maps is not None or k in SOLDIER)
    if maps:
        a, nf, orm = maps[:3]; c = m.img(a if len(maps) > 3 else dyed(a, orm, F + '/cache', army, man), uv).outputs[0]; nm = m('NormalMap', 1., m.img(nf, uv, False)); s = m('SeparateColor', m.img(orm, uv, False)); ro, me = s.outputs[1], s.outputs[2]
    else:
        c = m.img(dyed(f'{O}/x_{k}_a.png', f'{O}/x_{k}_n.png', F + '/cache', army, man), uv).outputs[0]; n = m.img(f'{O}/x_{k}_n.png', uv, False, packed=True); s = m('SeparateColor', n)
        nm = m('NormalMap', 1., m('CombineColor', s.outputs[0], s.outputs[1], 1.).outputs[0]); ro, me = s.outputs[2], n.outputs[1]
    v = m.math('MULTIPLY_ADD', m('TexWhiteNoise', r, noise_dimensions='1D').outputs[0], .55, .62); col = m.mix(1., c, m('CombineColor', v, v, v).outputs[0], blend='MULTIPLY')
    if man:   # rain-wet, with mud climbing from the feet and thrown up in spatters
        p = m('TexCoord').outputs[3]; h = m('SeparateXYZ', p).outputs[2]; off = m('VectorMath', p, m('CombineXYZ', m.math('MULTIPLY', r, 91.), r, r)).outputs[0]
        edge = m.math('MULTIPLY_ADD', m.noise(5., 5., off), 1.3, -.32); d = m.math('SUBTRACT', 1., m.ramp(m.math('SUBTRACT', h, edge), 0., .34)); sp = m.math('MULTIPLY', m.ramp(m.noise(34., 2., off), .63, .69), m.math('SUBTRACT', 1., m.ramp(h, .7, 1.7))); d = m.math('MAXIMUM', d, sp)
        col = m.mix(m.math('MULTIPLY', d, .88), col, (.050, .034, .021, 1)); wet = m.ramp(m.noise(3., 3., off), .35, .65); ro = m.math('MULTIPLY', ro, m.mix(wet, .70, .38, 'FLOAT')); steel = m.ramp(me, .55, .85); d = m.math('MULTIPLY', d, m.math('SUBTRACT', 1., m.math('MULTIPLY', steel, .8))); ro = m.mix(d, ro, .5, 'FLOAT'); me = m.math('MULTIPLY', me, m.math('SUBTRACT', 1., d)); m.set(Coat_Weight=m.math('MULTIPLY', m.math('MULTIPLY_ADD', wet, .75, .15), m.math('SUBTRACT', 1., m.ramp(s.outputs[1] if maps else s.outputs[2], .55, .85))), Coat_Roughness=.09)
        # Hard use up close: weave and grain in the relief, rubbed edges, grime in the hollows, beads of rain.
        fine = m.noise(420., 3., off); wear = m.ramp(m.noise(26., 7., off), .50, .66); grime = m.ramp(m.noise(9., 8., off), .42, .68); drop = m.ramp(m('TexVoronoi', off, None, 210.).outputs[0], .30, .16); drop = m.math('MULTIPLY', drop, m.ramp(m.noise(60., 2., off), .50, .60))
        col = m.mix(m.math('MULTIPLY', m.math('MULTIPLY', grime, .55), m.math('SUBTRACT', 1., steel)), col, m.mix(1., col, (.36, .31, .26, 1), blend='MULTIPLY')); col = m.mix(m.math('MULTIPLY', wear, .16), col, (.16, .14, .12, 1)); ro = m.math('ADD', ro, m.math('MULTIPLY', m.math('SUBTRACT', fine, .5), .5)); ro = m.mix(drop, ro, .06, 'FLOAT')
        hgt = m.math('ADD', m.math('MULTIPLY', fine, .30), m.math('ADD', m.math('MULTIPLY', m.noise(38., 6., off), .9), m.math('MULTIPLY', drop, .5))); nm0 = nm
        sc = m('SeparateColor', c); bare = m.math('MULTIPLY', steel, m.math('MULTIPLY', m.ramp(sc.outputs[2], .16, .25), m.math('SUBTRACT', 1., m.ramp(s.outputs[1] if maps else s.outputs[2], .40, .52)))); nm = m('Bump', .55, .0016, None, m.math('MULTIPLY', hgt, m.math('SUBTRACT', 1., bare)), nm0); col = m.mix(m.math('MULTIPLY', bare, .8), col, (.46, .53, .60, 1)); ro = m.mix(bare, ro, m.math('MULTIPLY_ADD', m.noise(55., 5., off), .16, .13), 'FLOAT'); me = m.math('MULTIPLY', me, m.math('SUBTRACT', 1., m.math('MULTIPLY', bare, .40)))   # a drawn blade: clean polished steel, pale even where it mirrors the mud
    if glow: m.set(Emission_Color=m.img(glow, uv).outputs[0], Emission_Strength=14.)
    if man:   # soaked cloth: darker, matt, with a soft nap and wet patches
        cloth = m.math('MULTIPLY', m.ramp(s.outputs[1] if maps else s.outputs[2], .55, .80), m.math('SUBTRACT', 1., me)); damp = m.ramp(m.noise(6., 5., off), .40, .62); col = m.mix(cloth, col, m.mix(1., col, m.mix(damp, (.74, .72, .70, 1), (.34, .34, .36, 1)), blend='MULTIPLY')); ro = m.mix(cloth, ro, m.mix(damp, .82, .5, 'FLOAT'), 'FLOAT'); m.set(Sheen_Weight=m.math('MULTIPLY', cloth, .25), Sheen_Roughness=.5)
        dist = m.ramp(m('CameraData').outputs[2], 9., 42.); ro = m.mix(dist, ro, m.math('MAXIMUM', ro, .52), 'FLOAT'); me = m.math('MULTIPLY', me, m.mix(dist, 1., .45, 'FLOAT')); w_ = m.b.inputs['Coat Weight']; m.put(w_, m.math('MULTIPLY', w_.links[0].from_socket, m.math('SUBTRACT', 1., dist)))   # far off, wet plates blur into a soft sheen instead of glitter
    m.set(Base_Color=col, Roughness=ro, Metallic=me, Normal=nm); return m.m
def grass_mat():
    m = Mat('blades'); r = m.attr('seed', 'INSTANCER'); h = m.attr('h'); w = m('TexWhiteNoise', r, noise_dimensions='1D').outputs[0]; dry = m.ramp(m.math('ADD', w, m.attr('dry', 'INSTANCER')), .55, 1.1)
    c = m.mix(dry, m.mix(h, (.014, .026, .006, 1), (.075, .115, .022, 1)), m.mix(h, (.05, .038, .014, 1), (.30, .215, .085, 1))); m.set(Base_Color=c, Roughness=.38, Specular_IOR_Level=.45)
    t = m('BsdfTranslucent', m.mix(1., c, (1.7, 1.6, .7, 1), blend='MULTIPLY')); m.t.links.new(m('MixShader', .45, m.b, t).outputs[0], m.out.inputs[0]); return m.m
GROUND, WATER = ground_mat(), water_mat()

# ---------------------------------------------------------------- land
cx, cy, cz = SHOT['cam']; tx, ty, tz = SHOT['look']; eye = np.array([cx, float(height(np.array(cx), np.array(cz))) + cy, cz]); look = np.array([tx, float(height(np.array(tx), np.array(tz))) + ty, tz])
fx0, fx1, fz0, fz1 = SHOT['fine']; cell = SHOT.get('cell', .05); fw, fh = int((fx1 - fx0) / cell), int((fz1 - fz0) / cell)
X, Z = np.meshgrid(fx0 + np.arange(fw + 1) * cell, fz0 + np.arange(fh + 1) * cell); Y = height(X, Z); m_ = mud(X, Z)
rim = np.clip(np.minimum(np.minimum(X - fx0, fx1 - X), np.minimum(Z - fz0, fz1 - Z)) / 3., 0, 1)
def feet(X, Z):
    """Thousands of overlapping boot prints pressed into the mud, each with a small raised rim."""
    h = np.zeros_like(X); n = int((fx1 - fx0) * (fz1 - fz0) * SHOT.get('prints', 7)); r = np.random.default_rng(5); k = int(.26 / cell) + 1; q = np.arange(-k, k + 1) * cell; U, V = np.meshgrid(q, q)
    px, pz, an, dp = r.integers(k, fw - k, n), r.integers(k, fh - k, n), r.normal(0, .8, n) + math.pi / 2 * 0, r.uniform(.02, .075, n)
    stamps = []
    for a in np.linspace(0, math.pi, 24, endpoint=False):
        u, v = U * math.cos(a) + V * math.sin(a), -U * math.sin(a) + V * math.cos(a); d = np.sqrt((u / .055) ** 2 + (v / .145) ** 2); stamps.append(-(1 - ss(.75, 1.05, d)) + .45 * np.exp(-((d - 1.35) / .28) ** 2))
    for x, z, a, d in zip(px, pz, ((an / math.pi * 24).astype(int)) % 24, dp): s = h[z - k:z + k + 1, x - k:x + k + 1]; s[...] = s * .72 + stamps[a] * d
    return h
churn = tiled(mid, .1, X, Z) * .045 + field(1024, cell, 8, [(.35, 1), (.12, .6)])[np.arange(fh + 1)[:, None] % 1024, np.arange(fw + 1)[None] % 1024] * .014
D = (churn + feet(X, Z)) * ss(.12, .6, m_) * rim; pool = Y - .028 + .02 * tiled(big, .5, X * 1.7, Z * 1.7); G = Y + D; wet = np.clip(ss(.05, -.015, G - pool) * ss(.2, .6, m_) + .55 * ss(.3, .9, m_), 0, 1)
ma, mb = bil(na, M, X, Z), bil(nb, M, X, Z)
obj('fine', grid(X, Z, G, name='fine', mats=[GROUND], attrs={'mud': m_.ravel(), 'wet': wet.ravel(), 'road': (ma[..., 0]).ravel(), 'forest': ma[..., 3].ravel()}))
w_ = 2; obj('puddles', grid(X[::w_, ::w_], Z[::w_, ::w_], np.where(m_ > .3, pool, Y - .5)[::w_, ::w_], name='puddles', mats=[WATER]))
log('fine ground', X.shape)
c = (np.arange(N) + .5) / N * M - M / 2; X, Z = np.meshgrid(c, c); m_ = mud(X, Z); hole = lambda X, Z, x0, x1, z0, z1: ~((X[:-1, :-1] > x0) & (X[1:, 1:] < x1) & (Z[:-1, :-1] > z0) & (Z[1:, 1:] < z1))
obj('near', grid(X, Z, near - np.where((X > fx0) & (X < fx1) & (Z > fz0) & (Z < fz1), .12, 0), name='near', mats=[GROUND], keep=hole(X, Z, fx0 + 1, fx1 - 1, fz0 + 1, fz1 - 1), attrs={'mud': m_.ravel(), 'wet': (.6 * ss(.3, .9, m_)).ravel(), 'road': na[..., 0].ravel(), 'forest': na[..., 3].ravel()}))
c = (np.arange(FN) + .5) / FN * FM - FM / 2; X, Z = np.meshgrid(c, c); fa = np.fromfile(L + '/far_a.u8', 'u1').reshape(FN, FN, 4) / 255.
obj('far', grid(X, Z, far - np.where(np.maximum(abs(X), abs(Z)) < 500, 3, 0), name='far', mats=[GROUND], keep=hole(X, Z, -495, 495, -495, 495), attrs={'mud': X.ravel() * 0, 'wet': X.ravel() * 0, 'road': X.ravel() * 0, 'forest': fa[..., 3].ravel()}))
z = np.arange(-500, 501.); x = np.stack([stream[:, 0] - 9, stream[:, 0] + 9], 1); obj('stream', grid(x, np.stack([z, z], 1), np.stack([stream[:, 1]] * 2, 1), name='stream', mats=[WATER]))
pc = np.arange(-500, 500, 1.); X, Z = np.meshgrid(pc, pc); fl = bil(nb, M, X, Z)[..., 0]
if (fl > .5).any(): obj('paddies', grid(X, Z, height(X, Z) + np.where(fl > .4, .05, -.4), name='paddies', mats=[WATER], keep=(fl[:-1, :-1] > .3)))
log('land')

# ---------------------------------------------------------------- what stands in it
J = json.load(open(L + '/models.json')); MS = J['models']; made = J['made_layers']; vr = np.fromfile(L + '/v.bin', np.dtype([('p', 'f4', 3), ('n', 'f4', 3), ('u', 'f4', 2), ('a', 'f4'), ('l', 'u4')])); ix = np.fromfile(L + '/i.bin', 'u4'); sk = np.fromfile(L + '/sk.bin', 'u1').reshape(-1, 8); bones = np.fromfile(O + '/x_b.bin', 'f4').reshape(-1, 3, 4)
idof = {m['name']: i for i, m in enumerate(MS)}; SOLDIER = {made[l] for m in MS if m['name'].startswith(('yari', 'samurai')) for a, b in m['lods'][0] for l in np.unique(vr['l'][ix[a:a + b]])}; mats = {}; LEAF = {2, 5, 8, 11, 12, 13}
def mat(l, is_made, army):
    k = (int(l), is_made, army if is_made else 0)
    if k not in mats: mats[k] = made_mat(made[k[0]], army) if is_made else scan_mat(k[0], True, k[0] in LEAF)
    return mats[k]
cache = {}
def model(name, lod, army=0, clip=None, frame=0):
    k = (name, lod, army, clip, frame)
    if k in cache: return cache[k]
    m = MS[idof[name]]; r = m['lods'][min(lod, 4)]
    while not r: lod -= 1; r = m['lods'][lod]
    i = np.concatenate([ix[a:a + b] for a, b in r]); u, i = np.unique(i, return_inverse=True); v = vr[u]; p, n = v['p'].astype('f8'), v['n'].astype('f8')
    if clip is not None:
        a, q = m['clips'][clip]; fr, nbn = q & 0xffff, q >> 16; b = bones[a + (frame % fr) * nbn: a + (frame % fr + 1) * nbn]; w = sk[u, 4:].astype('f8'); w /= np.maximum(w.sum(1, keepdims=True), 1); q = (b[sk[u, :4]] * w[..., None, None]).sum(1); p = np.einsum('nij,nj->ni', q[:, :, :3], p) + q[:, :, 3]; n = np.einsum('nij,nj->ni', q[:, :, :3], n)
    t = i.reshape(-1, 3); la = v['l'][t[:, 0]]; ls, mi = np.unique(la, return_inverse=True); n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-6)
    cache[k] = mesh('_'.join(map(str, k)), B(p), t, uv=np.stack([v['u'][:, 0], 1 - v['u'][:, 1]], 1), nor=B(n), mats=[mat(l, m['made'], army) for l in ls], mi=mi); return cache[k]
import glob
FILM = {}
for f in glob.glob(F + '/in/4m4jwr/yari/*/*_lod?.glb') + glob.glob(F + '/in/fpssd3/samurai/*/*_lod?.glb') + glob.glob(F + '/in/t7419p/props/**/*_lod?.glb', recursive=True) + glob.glob(F + '/in/t7419p/props/*.glb') + glob.glob(F + '/in/fpssd3/samurai/hero*/*.glb'): FILM[os.path.basename(f)[:-4]] = f
def tuck(P, N, I, name):
    """Draw the face in under the war mask, so no skin shows through the lacquer or between the teeth."""
    w = np.unique(np.round(P, 5), axis=0, return_inverse=True)[1].ravel(); lab = np.arange(w.max() + 1); e = w[I]
    while True:
        m_ = lab[e].min(1); new = lab.copy()
        for c in range(3): np.minimum.at(new, e[:, c], m_)
        new = new[new]
        if (new == lab).all(): break
        lab = new
    r = lab[w]; ids, n = np.unique(r, return_counts=True); mask = np.isin(r, ids[np.isin(n, (4818, 3442, 2519, 1834))]); c_ = P[mask].mean(0) if mask.any() else 0; head = r == min(ids[(n > 4900) & (n < 5200)], key=lambda i: np.linalg.norm(P[r == i].mean(0) - c_), default=-1)
    if not 4900 < head.sum() < 5200 or mask.sum() not in (8260, 4353): log(f'NO MASK FOUND {name} {head.sum()} {mask.sum()}'); return
    h, M = np.where(head)[0], P[mask]; d = np.concatenate([np.sqrt(((P[q, None] - M) ** 2).sum(-1)).min(1) for q in np.array_split(h, 40)]); s = np.clip((.024 - d) / .010, 0, 1); P[h] -= N[h] * (.016 * s * s * (3 - 2 * s))[:, None]
def film(name, lod, army=0, path=None):
    """A model made for this piece: one glb with its maps beside it."""
    f = path or FILM.get(f'{name}_lod{lod}') or FILM.get(f'{name}_lod1') or FILM.get(f'{name}_lod0') or FILM[name]; k = (f, army)
    if k in cache: return cache[k]
    b = open(f, 'rb').read(); n = int.from_bytes(b[12:16], 'little'); j = json.loads(b[20:20 + n]); bin_ = b[28 + n:]; CT = {5126: 'f4', 5125: 'u4', 5123: 'u2', 5121: 'u1'}
    def acc(i): a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; c = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}[a['type']]; assert 'byteStride' not in v or v['byteStride'] == c * np.dtype(CT[a['componentType']]).itemsize; return np.frombuffer(bin_, CT[a['componentType']], a['count'] * c, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, c)
    P_, N_, U_, I_, MI, mt, o = [], [], [], [], [], [], 0
    for me_ in j['meshes']:
        for q in me_['primitives']:
            at = q['attributes']; x = acc(at['POSITION']); P_.append(x); N_.append(acc(at['NORMAL'])); U_.append(acc(at['TEXCOORD_0'])); t = acc(q['indices']).reshape(-1, 3).astype('i8') + o; I_.append(t); MI.append(np.full(len(t), len(mt))); o += len(x)
            g = j['materials'][q['material']]; pb = g['pbrMetallicRoughness']; p_ = [os.path.realpath(os.path.join(os.path.dirname(f), j['images'][j['textures'][z['index']]['source']]['uri'])) for z in (pb['baseColorTexture'], g['normalTexture'], pb['metallicRoughnessTexture'])]; own = [os.path.dirname(q_) + '/indigo/' + os.path.basename(q_) for q_ in p_]; made_ = army > 0 and all(map(os.path.exists, own)); p_ = own if made_ else p_; kk = (p_[0], army)
            if kk not in mats: mats[kk] = made_mat(os.path.basename(p_[0]), army, p_ + ([True] if made_ else []), os.path.realpath(os.path.join(os.path.dirname(f), j['images'][j['textures'][g['emissiveTexture']['index']]['source']]['uri'])) if 'emissiveTexture' in g else None)
            mt.append(mats[kk])
    P_ = np.concatenate(P_).astype('f8')
    if name.startswith(('samurai_v2', 'samurai_v3')) and '_lod0' in os.path.basename(f): tuck(P_, np.concatenate(N_), np.concatenate(I_), name)
    u = np.concatenate(U_); cache[k] = mesh(name, B(P_), np.concatenate(I_), uv=np.stack([u[:, 0], 1 - u[:, 1]], 1), nor=B(np.concatenate(N_).astype('f8')), mats=mt, mi=np.concatenate(MI)); return cache[k]
def pole():
    """The stick and crossbar a back banner hangs from; origin at the middle of the bar."""
    if 'pole' in cache: return cache['pole']
    v, f = [], []
    for a, b, r_ in (((.213, .05, -.012), (.213, -1.45, -.012), .011), ((-.215, .006, 0), (.215, .006, 0), .007)):
        a, b = np.array(a), np.array(b); d_ = (b - a) / np.linalg.norm(b - a); s_ = np.cross(d_, (0, 0, 1.)); t_ = np.cross(d_, s_); o = len(v)
        for p_ in (a, b): v += [p_ + r_ * (math.cos(q) * s_ + math.sin(q) * t_) for q in np.arange(8) * math.pi / 4]
        f += [(o + i, o + (i + 1) % 8, o + 8 + (i + 1) % 8, o + 8 + i) for i in range(8)]
    m = Mat('lacquer_pole'); m.set(Base_Color=(.018, .012, .010, 1), Roughness=.28); cache['pole'] = mesh('pole', B(np.array(v)), np.array(f), quad=True, mats=[m.m]); return cache['pole']
P = np.fromfile(L + '/placed.f32', 'f4').reshape(-1, 10); d = np.hypot(P[:, 1] - eye[0], P[:, 3] - eye[2]); fwd = (look - eye)[[0, 2]]; fwd /= np.linalg.norm(fwd); side = (P[:, 1] - eye[0]) * fwd[0] + (P[:, 3] - eye[2]) * fwd[1]
nameof = np.array([m['name'] for m in MS]); isplant = np.array([n.startswith(('weed', 'grass')) for n in nameof])[P[:, 0].astype(int)]; soldier = (P[:, 7] == 5) & (P[:, 9] > 0); nob = nameof[P[:, 0].astype(int)] == 'nobori'
ang = side / np.maximum(d, 1); field_ = (abs(P[:, 1] - 22) < 105) & (abs(P[:, 3] - line(P[:, 1])) < 42)
keep = ~soldier & ~nob & ~isplant & ((ang > .35) | (d < 60)) & ~(field_ & (P[:, 7] < 5) & (d < 900)); keep &= ~((np.hypot(P[:, 1] - SHOT['keep'][0], P[:, 3] - SHOT['keep'][1]) < 45) if 'keep' in SHOT else np.zeros(len(P), bool)); keep &= ~((nameof[P[:, 0].astype(int)] == 'farmhouse') & ((np.hypot(P[:, 1] + 46, P[:, 3] - 18) < 3) | (np.hypot(P[:, 1] + 58, P[:, 3] + 8) < 3))); keep &= ~((P[:, 7] <= 1) & (d < SHOT.get('clear', 0)))
Q = P[keep]; d = d[keep]; lod = np.where(d < 90, 0, 1) + (d > 420) * (Q[:, 7] > 1); sets, which = [], np.zeros(len(Q))
for k in {(int(a), int(b)) for a, b in zip(Q[:, 0], lod)}:
    s = (Q[:, 0] == k[0]) & (lod == k[1]); which[s] = len(sets); sets.append(model(nameof[k[0]], k[1]))
yaw = lambda a: np.stack([a * 0, a * 0, a], 1)
here = np.hypot(Q[:, 1] - 10, Q[:, 3] - 35) < 105   # the rest stays out of the low sun's way
for n_, s in (('things', here), ('distant', ~here)): scatter(n_, sets, Q[s, 1:4], yaw(Q[s, 5]), Q[s, 4], which[s], {'seed': Q[s, 6]})

from armies import armies
armies(globals())

# ---------------------------------------------------------------- grass: real blades, thick round the camera and thinning with distance
def tuft(seed, blades, tall, spread, wide):
    r = np.random.default_rng(seed); co, tr, hh = [], [], []
    for b in range(blades):
        a, h, bend, w = r.uniform(0, 6.283), tall * r.uniform(.45, 1), r.uniform(.15, .95), wide * r.uniform(.6, 1.2); o = spread * np.sqrt(r.uniform()) * np.array([math.cos(r.uniform(0, 6.28)), math.sin(r.uniform(0, 6.28))]); s = np.linspace(0, 1, 6); x = o[0] + math.cos(a) * bend * h * s ** 2 * .75; z = o[1] + math.sin(a) * bend * h * s ** 2 * .75; y = h * (s - .28 * bend * s ** 2); q = w * (1 - s ** 1.8) + .0003; i = len(co) * 12
        co.append(np.stack([np.stack([x - math.sin(a) * q, y, z + math.cos(a) * q], 1), np.stack([x + math.sin(a) * q, y, z - math.cos(a) * q], 1)], 1).reshape(-1, 3)); k = np.arange(5) * 2 + i; tr.append(np.stack([k, k + 1, k + 3, k + 2], 1)); hh.append(np.repeat(s, 2))
    return mesh(f'tuft{seed}', B(np.concatenate(co)), np.concatenate(tr), quad=True, mats=[BLADES], attrs={'h': np.concatenate(hh)})
BLADES = grass_mat(); g = SHOT.get('grass', 1.)
rings = [(0, 14, 34, 1.), (14, 40, 13, 1.35), (40, 110, 2.6, 2.3), (110, 260, .45, 4.2)]; pts, scs, wh = [], [], []
half = math.radians(SHOT['fov']) * .5 * 1.25
for ri, (r0, r1, den, size) in enumerate(rings):
    n = int(den * g * half * (r1 ** 2 - r0 ** 2)); r = np.sqrt(rng.uniform(r0 ** 2, r1 ** 2, n)); a = math.atan2(fwd[1], fwd[0]) + rng.uniform(-half, half, n); x, z = eye[0] + r * np.cos(a), eye[2] + r * np.sin(a)
    if ri == 0: n2 = 0
    q = bil(na, M, x, z); q2 = bil(nb, M, x, z); mu_ = mud(x, z); lush = tiled(big, .5, x * .8, z * .8); ok = (mu_ < .30 + .12 * rng.standard_normal(n)) & (q[:, 0] < .35) & (q[:, 2] < .3) & (q[:, 3] < .5) & (rng.uniform(size=n) < ss(-1.6, .2, lush + .6)); pts.append(np.stack([x, height(x, z) - .02, z], 1)[ok]); scs.append((size * (.62 + .5 * rng.uniform(size=n)) * (1 - .55 * ss(.03, .3, mu_)) * (.85 + .22 * np.clip(lush, -1, 1)))[ok]); wh.append((rng.integers(0, 5, n) + (5 if ri > 1 else 0))[ok])
p = np.concatenate(pts); n = len(p); yw = rng.uniform(0, 6.283, n)
scatter('grass', [tuft(i, 26, .42, .13, .0032) for i in range(5)] + [tuft(9 + i, 34, .26, .22, .0036) for i in range(5)], p, np.stack([rng.normal(0, .09, n), rng.normal(.10, .09, n), yw], 1), np.concatenate(scs), np.concatenate(wh), {'seed': rng.uniform(size=n), 'dry': .35 * np.clip(tiled(big, .5, p[:, 0] * .6 + 90, p[:, 2] * .6), -1, 1)})

# ---------------------------------------------------------------- light, camera, render
from light import light
light(globals())
from air import air
air(globals()); log('built')
sys.stdout.flush()
if '--save' in A: bpy.ops.wm.save_as_mainfile(filepath=F + '/cache/' + A[0] + '.blend')
if '--move' in A:   # one frozen moment, the camera gliding round it: --move first,last,count
    from grade import grade
    from mathutils import Vector
    f0, f1, n_ = map(int, opt('--move', '').split(',')); q = SHOT['arc']; cam = sc.camera; sc.render.use_persistent_data = True; d_ = f'{F}/out/{opt("--out", A[0] + "_move")}'; os.makedirs(d_, exist_ok=True)
    for i in range(f0, f1 + 1):
        if os.path.exists(f'{d_}/{i:04d}.png'): continue
        t = i / max(n_ - 1, 1); t = t + .5 * (t * t * (3 - 2 * t) - t); mix = lambda k: q[k][0] + (q[k][1] - q[k][0]) * t; an, r_ = math.radians(mix('angle')), mix('radius'); x, z = q['about'][0] + r_ * math.cos(an), q['about'][1] + r_ * math.sin(an); g0 = float(height(np.array(q['about'][0]), np.array(q['about'][1])))
        an += math.radians(q['lead']); a_ = Vector((x, -z, g0 + mix('high'))); b_ = Vector((x - 20 * math.cos(an), -(z - 20 * math.sin(an)), g0 + mix('aim'))); cam.location = a_; cam.rotation_euler = (b_ - a_).to_track_quat('-Z', 'Y').to_euler(); cam.data.dof.focus_distance = r_ - .1; sc.cycles.seed = i
        e = f'{d_}/{i:04d}.exr'; sc.render.filepath = e; bpy.ops.render.render(write_still=True); grade(e, e[:-4] + '.tmp.png', SHOT, i + 1); os.rename(e[:-4] + '.tmp.png', e[:-4] + '.png'); os.remove(e); log('frame', i)
    sys.exit()
name = opt('--out', A[0]); sc.render.filepath = f'{F}/out/{name}.exr'; bpy.ops.render.render(write_still=True); log('rendered')
from grade import grade
grade(f'{F}/out/{name}.exr', f'{F}/out/{name}.png', SHOT); log('graded')
