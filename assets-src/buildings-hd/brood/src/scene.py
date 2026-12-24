"""scene.py OUTDIR PICTURE: finished walls joined up round a gate, with towers and halls behind. A Blender check render, not the game."""
import bpy, sys, math, os
from mathutils import Vector
D, O = sys.argv[1:3]; bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; MT = {}
def mat(n):
    if n in MT: return MT[n]
    m = bpy.data.materials.new(n); m.use_nodes = True; nt = m.node_tree; b = nt.nodes['Principled BSDF']; N = nt.nodes.new; L = nt.links.new
    def tx(k, d=0): t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{D}/{n}/{k}.png'); t.image.colorspace_settings.name = 'Non-Color' if d else 'sRGB'; return t.outputs[0]
    x = N('ShaderNodeMix'); x.data_type = 'RGBA'; x.blend_type = 'MULTIPLY'; x.inputs[7].default_value = (.018, .098, .48, 1); L(tx('albedo'), x.inputs[6]); L(tx('team', 1), x.inputs[0]); L(x.outputs[2], b.inputs['Base Color']); s = N('ShaderNodeSeparateColor'); L(tx('orm', 1), s.inputs[0]); L(s.outputs[1], b.inputs['Roughness'])
    q = N('ShaderNodeNormalMap'); L(tx('normal', 1), q.inputs['Color']); L(q.outputs[0], b.inputs['Normal']); L(tx('emissive'), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1.5; MT[n] = m; return m
def put(n, x, y, turn=0, look=''):
    bpy.ops.import_scene.gltf(filepath=f'{D}/{n}/{n}{look}_lod0.glb'); o = bpy.context.selected_objects[0]; o.data.materials.clear(); o.data.materials.append(mat(n)); o.rotation_mode = 'XYZ'; o.location = (x, y, 0); o.rotation_euler = (0, 0, math.radians(turn))
# the outside looks towards the camera (-y), so wall models turn -90
W = -90; R = ['', '_run_b', '_run_c']
for i in range(5): put('chitin-wall', -2 - i, 0, W, R[i % 3] if i != 3 else '_partial_gap')
put('chitin-wall', -6.5, 0, W, '_post'); put('chitin-maw', 0, 0, W)
for i in range(5): put('thorn-bulwark', 2 + i, 0, W, R[i % 3] if i != 3 else '_cracked')
put('thorn-bulwark', 6.5, 0, W, '_post')
for i in range(4): put('chitin-wall', -6.5, .5 + i, 180, R[(i + 1) % 3]); put('thorn-bulwark', 6.5, .5 + i, 0, R[(i + 1) % 3])
for i in range(5): put('resin-ridge', -9.5 + i * 1.0, -3.2, W, (R + ['_breach', ''])[i])
put('resin-ridge', -10, -3.2, W, '_end_post'); put('resin-ridge', -5, -3.2, W, '_end_post')
put('hive', 0, 7.5); put('spine-bastion', -4.6, 2.6); put('harpoon-maw', 4.6, 2.6); put('acid-gorger', -7.5, 6.5); put('hatchery-pit', 5.6, 7)
g = bpy.data.meshes.new('g'); g.from_pydata([(-80, -80, 0), (80, -80, 0), (80, 80, 0), (-80, 80, 0)], [], [(0, 1, 2, 3)]); o = bpy.data.objects.new('g', g); sc.collection.objects.link(o); m = bpy.data.materials.new('gm'); m.use_nodes = True; m.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.12, .13, .07, 1); g.materials.append(m)
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.55, .65, .8, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .6
l = bpy.data.objects.new('s', bpy.data.lights.new('s', 'SUN')); l.data.energy = 4.2; l.data.angle = .02; l.rotation_euler = (.8, .35, -.5); sc.collection.objects.link(l)
c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(c); sc.camera = c; c.data.lens = 46; c.location = (3, -24, 15); c.rotation_euler = (Vector((-.6, 3.4, 1.6)) - c.location).to_track_quat('-Z', 'Y').to_euler()
sc.render.engine = 'CYCLES'; sc.cycles.samples = 28; sc.cycles.use_denoising = True; sc.render.resolution_x, sc.render.resolution_y = 1760, 990; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; sc.render.filepath = os.path.abspath(O); bpy.ops.render.render(write_still=True)
