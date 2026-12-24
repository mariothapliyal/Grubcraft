"""Look at finished files the way the game will load them. render.py OUT.png GLB[@x,y[,turn]] ... -- opts
opts: view=front|back|top|play|close  size=WxH  team=r,g,b  spp=48  look=x,y,z  dist=d  man=1"""
import sys, os, math
import bpy
from mathutils import Vector
a = sys.argv[1:]; out = a[0]; k = a.index('--') if '--' in a else len(a); files = a[1:k]; o = dict(s.split('=') for s in a[k + 1:])
bpy.ops.wm.read_factory_settings(use_empty=True); S = bpy.context.scene
team = [float(x) for x in o.get('team', '0.02,0.07,0.42').split(',')]
def mat(d, cache={}):
    if d in cache: return cache[d]
    m = bpy.data.materials.new(d); m.use_nodes = True; T = m.node_tree; B = T.nodes['Principled BSDF']; L = T.links
    def img(n, srgb):
        i = T.nodes.new('ShaderNodeTexImage'); i.image = bpy.data.images.load(f'{d}/{n}.png'); i.image.colorspace_settings.name = 'sRGB' if srgb else 'Non-Color'; return i
    al, te, no, orm, em = img('albedo', 1), img('team', 0), img('normal', 0), img('orm', 0), img('emissive', 1)
    mu = T.nodes.new('ShaderNodeMix'); mu.data_type = 'RGBA'; mu.blend_type = 'MULTIPLY'; mu.inputs[7].default_value = [c * 1.7 for c in team] + [1]
    L.new(te.outputs[0], mu.inputs[0]); L.new(al.outputs[0], mu.inputs[6]); L.new(mu.outputs[2], B.inputs['Base Color'])
    n = T.nodes.new('ShaderNodeNormalMap'); L.new(no.outputs[0], n.inputs['Color']); L.new(n.outputs[0], B.inputs['Normal'])
    s = T.nodes.new('ShaderNodeSeparateColor'); L.new(orm.outputs[0], s.inputs[0]); L.new(s.outputs[1], B.inputs['Roughness']); L.new(s.outputs[2], B.inputs['Metallic'])
    L.new(em.outputs[0], B.inputs['Emission Color']); B.inputs['Emission Strength'].default_value = float(o.get('glow', 2.2)); cache[d] = m; return m
lo, hi = Vector((1e9,) * 3), Vector((-1e9,) * 3); tris = []
for f in files:
    f, _, p = f.partition('@'); p = [float(x) for x in p.split(',')] if p else [0, 0]
    old = set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=f); n = 0
    root = bpy.data.objects.new('r', None); S.collection.objects.link(root)
    for ob in set(bpy.data.objects) - old - {root}:
        if ob.type == 'MESH':
            ob.data.materials.clear(); ob.data.materials.append(mat(os.path.dirname(os.path.abspath(f)))); n += len(ob.data.polygons)
        if ob.parent is None: ob.parent = root
    root.location = (p[0], p[1], p[3] if len(p) > 3 else 0); root.rotation_euler = (0, 0, math.radians(p[2]) if len(p) > 2 else 0); bpy.context.view_layer.update()
    for ob in bpy.data.objects:
        if ob.type == 'MESH':
            for c in ob.bound_box:
                w = ob.matrix_world @ Vector(c); lo = Vector(map(min, lo, w)); hi = Vector(map(max, hi, w))
    tris.append(n)
if o.get('man'):
    bpy.ops.mesh.primitive_cylinder_add(radius=0.2, depth=1.6, location=(hi.x + 0.5, lo.y, 0.8))
bpy.ops.mesh.primitive_plane_add(size=200); g = bpy.context.object; gm = bpy.data.materials.new('g'); gm.use_nodes = True; gm.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = (0.075, 0.07, 0.045, 1); gm.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = 0.95; g.data.materials.append(gm)
c = (lo + hi) / 2; size = max((hi - lo).x, (hi - lo).y, (hi - lo).z)
if 'look' in o: c = Vector([float(x) for x in o['look'].split(',')])
v = o.get('view', 'play'); D = {'front': (0.25, -1, 0.22), 'back': (-0.35, 1, 0.35), 'top': (0, -0.25, 1), 'play': (0.55, -1, 0.95), 'close': (0.45, -1, 0.4)}[v]
d = float(o.get('dist', size * 2.0)); cam = bpy.data.cameras.new('c'); cam.lens = 50; co = bpy.data.objects.new('c', cam); S.collection.objects.link(co); co.location = c + Vector(D).normalized() * d
co.rotation_euler = (c - co.location).to_track_quat('-Z', 'Y').to_euler(); S.camera = co
w = bpy.data.worlds.new('w'); S.world = w; w.use_nodes = True; N = w.node_tree; bg = N.nodes['Background']
sky = N.nodes.new('ShaderNodeTexSky'); sky.sun_elevation = math.radians(32); sky.sun_rotation = math.radians(215); sky.sun_intensity = 0.25; N.links.new(sky.outputs[0], bg.inputs[0]); bg.inputs[1].default_value = float(o.get('sky', 0.11))
su = bpy.data.lights.new('s', 'SUN'); su.energy = 2.6; su.angle = 0.02; su.color = (1, .93, .82); so = bpy.data.objects.new('s', su); so.rotation_euler = (math.radians(52), 0, math.radians(38)); S.collection.objects.link(so)
W, H = map(int, o.get('size', '1100x1000').split('x')); S.render.resolution_x, S.render.resolution_y = W, H
S.render.engine = 'CYCLES'; S.cycles.samples = int(o.get('spp', 40)); S.cycles.use_denoising = True; S.cycles.max_bounces = 4; S.view_settings.view_transform = 'AgX'; S.view_settings.look = 'AgX - Medium High Contrast'
S.render.image_settings.file_format = 'PNG' if out.endswith('png') else 'JPEG'; S.render.filepath = os.path.abspath(out); bpy.ops.render.render(write_still=True); print('tris', tris, 'size', [round(x, 2) for x in hi - lo], 'lo', [round(x, 2) for x in lo])
