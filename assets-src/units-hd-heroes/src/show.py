"""Preview renders of a finished glb. python show.py DIR NAME OUT.png shots...   shot = clip:time:azimuth[:lod[:zoom[:height]]]
azimuth 0 = front, 180 = back. TEAM=r,g,b"""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rv, bpy, numpy as np, math
from body import accessor, load_glb
from PIL import Image
d, name, out = sys.argv[1:4]; shots = sys.argv[4:]; W, H = map(int, os.environ.get('SIZE', '700x900').split('x')); team = tuple(map(float, os.environ.get('TEAM', '.02,.09,.55').split(',')))
c0 = rv.Clip(f'{d}/{name}_lod0.glb'); rv.reset(); sc = bpy.context.scene
m = bpy.data.materials.new('m'); m.use_nodes = True; nt = m.node_tree; N = nt.nodes; L = nt.links; b = N['Principled BSDF']; m.use_backface_culling = True
def tex(f, data=True):
    n = N.new('ShaderNodeTexImage'); n.image = bpy.data.images.load(f'{d}/{f}.png'); n.image.colorspace_settings.name = 'Non-Color' if data else 'sRGB'; return n.outputs[0]
mx = N.new('ShaderNodeMix'); mx.data_type = 'RGBA'; mx.blend_type = 'MULTIPLY'; L.new(tex('team'), mx.inputs[0]); al = tex('albedo', False); L.new(al, mx.inputs[6]); mx.inputs[7].default_value = (*[min(1, 1.4 * x) for x in team], 1)
sp = N.new('ShaderNodeSeparateColor'); L.new(tex('orm'), sp.inputs[0]); ao = N.new('ShaderNodeMix'); ao.data_type = 'RGBA'; ao.blend_type = 'MULTIPLY'; ao.inputs[0].default_value = .5; L.new(mx.outputs[2], ao.inputs[6]); cc = N.new('ShaderNodeCombineColor'); [L.new(sp.outputs[0], cc.inputs[i]) for i in range(3)]; L.new(cc.outputs[0], ao.inputs[7])
L.new(al if os.environ.get('RAW') else ao.outputs[2], b.inputs['Base Color']); L.new(sp.outputs[1], b.inputs['Roughness']); L.new(sp.outputs[2], b.inputs['Metallic']); nm = N.new('ShaderNodeNormalMap'); L.new(tex('normal'), nm.inputs[1]); L.new(nm.outputs[0], b.inputs['Normal'])
if os.path.exists(f'{d}/emissive.png'): L.new(tex('emissive', False), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 2.2
if os.environ.get('GREY'):
    for s in ('Base Color', 'Metallic', 'Roughness', 'Emission Color'): [L.remove(l) for l in list(b.inputs[s].links)]
    b.inputs['Base Color'].default_value = (.5, .5, .5, 1); b.inputs['Roughness'].default_value = .6; b.inputs['Emission Strength'].default_value = 0
# back faces show magenta so holes and inside-out parts are obvious
if os.environ.get('BF'):
    g = N.new('ShaderNodeNewGeometry'); e = N.new('ShaderNodeEmission'); e.inputs[0].default_value = (1, 0, 1, 1); ms = N.new('ShaderNodeMixShader'); L.new(g.outputs['Backfacing'], ms.inputs[0]); L.new(b.outputs[0], ms.inputs[1]); L.new(e.outputs[0], ms.inputs[2]); L.new(ms.outputs[0], next(n for n in N if n.type == 'OUTPUT_MATERIAL').inputs[0])
sc.render.engine = 'CYCLES'; sc.cycles.samples = int(os.environ.get('SPP', 40)); sc.cycles.use_denoising = True; sc.render.resolution_x = W; sc.render.resolution_y = H; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; sc.cycles.max_bounces = 4
w = sc.world; w.use_nodes = True; bg = w.node_tree.nodes['Background']; bg.inputs[0].default_value = (.42, .5, .62, 1); bg.inputs[1].default_value = .55
fl = rv.obj('g', [(-20, 0, -20), (-20, 0, 20), (20, 0, 20), (20, 0, -20)], [(0, 1, 2, 3)]); fm = bpy.data.materials.new('f'); fm.use_nodes = True; fm.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.12, .115, .1, 1); fl.data.materials.append(fm)
from mathutils import Matrix, Vector
def look(o, p, t): p, t = Vector(p), Vector(t); z = (p - t).normalized(); x = Vector((0, 1, 0)).cross(z).normalized(); y = z.cross(x); o.matrix_world = Matrix.Translation(p) @ Matrix((x, y, z)).transposed().to_4x4()
def light(p, e, s, c): l = bpy.data.lights.new('l', 'AREA'); l.energy = e; l.size = s; l.color = c; o = bpy.data.objects.new('l', l); sc.collection.objects.link(o); return o, p
LI = [light((-2.2, 3.6, 3.2), 260, 1.2, (1, .93, .82)), light((3., 2.4, -2.8), 220, 1.5, (.75, .85, 1))]
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera = cam; ims = []
cache = {}
for s in shots:
    a = (s.split(':') + [''] * 6)[:6]; clip, t, az, lod, zoom, hy = a[0], float(a[1] or 0), math.radians(float(a[2] or 0)), int(a[3] or 0), float(a[4] or 1), float(a[5] or .95)
    if lod not in cache:
        j, bb = load_glb(f'{d}/{name}_lod{lod}.glb'); q = j['meshes'][0]['primitives'][0]; at = q['attributes']; g = lambda k: accessor(j, bb, at[k]).astype(float)
        J, w4 = g('JOINTS_0').astype(int), g('WEIGHTS_0'); W_ = np.zeros((len(J), len(c0.joints))); [np.add.at(W_, (np.arange(len(J)), J[:, k]), w4[:, k]) for k in range(4)]
        cache[lod] = (g('POSITION'), g('NORMAL'), g('TEXCOORD_0'), W_, accessor(j, bb, q['indices']).reshape(-1, 3).astype(int))
    P, Nn, U, W_, T = cache[lod]; M = c0.mats(clip if clip != 'rest' else None, t) if clip != 'rest' else None
    if M is not None: A = np.einsum('ij,jkl->ikl', W_, M[:, :3]); Q = np.einsum('ikl,il->ik', A, np.c_[P, np.ones(len(P))]); NN = rv.nz(np.einsum('ikl,il->ik', A[:, :, :3], Nn))
    else: Q, NN = P, Nn
    o = rv.obj('u', Q, T, [m]); me = o.data; vi = np.empty(len(me.loops), int); me.loops.foreach_get('vertex_index', vi); uvl = me.uv_layers.new(); uv = U.copy(); uv[:, 1] = 1 - uv[:, 1]; uvl.data.foreach_set('uv', uv[vi].ravel()); me.polygons.foreach_set('use_smooth', [True] * len(me.polygons)); me.normals_split_custom_set(NN[vi].tolist())
    c = (np.array([np.median(Q[:, 0]), 0, np.median(Q[:, 2])])); R = np.array([[math.cos(az), 0, math.sin(az)], [0, 1, 0], [-math.sin(az), 0, math.cos(az)]])
    dist = float(os.environ.get('DIST', 5.2)) / zoom; el = math.radians(float(os.environ.get('EL', 9))); look(cam, c + R @ [0, hy + dist * math.sin(el), dist * math.cos(el)], c + [0, hy, 0]); cam.data.lens = 70
    for l, p in LI: look(l, c + R @ np.array(p), c + [0, 1, 0])
    sc.render.filepath = f'/tmp/work/_s{os.getpid()}.png'; bpy.ops.render.render(write_still=True); ims.append(Image.open(f'/tmp/work/_s{os.getpid()}.png').convert('RGB')); bpy.data.objects.remove(o)
cols = int(os.environ.get('COLS', len(ims))); rows = -(-len(ims) // cols); S = Image.new('RGB', (W * cols, H * rows)); [S.paste(i, ((k % cols) * W, (k // cols) * H)) for k, i in enumerate(ims)]; S.save(out)
