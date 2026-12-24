"""Cycles render of exported glbs with their PBR textures (Blender render, not the game).
python render_tex.py out.png res view1,view2 glb1 [glb2 ...]  (glbs are placed side by side along X per view)"""
import os, sys, math, bpy, mathutils
from PIL import Image
out, res = sys.argv[1], int(sys.argv[2])
glbs = sys.argv[3:]
CAMS = {'hz1': (0.9, -1.9, 1.5, 0, -0.85, 1.1, 45), 'hz2': (-0.9, -1.9, 1.5, 0, -0.85, 1.1, 45), 'face': (0.35, -1.5, 1.75, 0, -0.45, 1.6, 40), 'shoL': (1.0, -0.7, 1.45, 0.17, 0, 1.38, 50), 'shoB': (-0.5, 0.9, 1.55, 0.0, 0, 1.38, 55), 'far5': (1.8, -4.6, 1.9, 0, 0, 1.1, 38), 'face5': (0.6, -1.4, 1.75, 0, -0.3, 1.58, 55), 'eyes': (0.05, -0.45, 1.64, 0, 0, 1.6, 60), 'head': (0.12, -1.0, 1.62, 0, 0, 1.52, 85), 'headfront': (0.0, -1.0, 1.55, 0, 0, 1.52, 85), 'shoulders': (0.2, -1.5, 1.5, 0, 0, 1.42, 70), 'hands': (0.55, -1.5, 1.45, 0, 0.3, 1.05, 50), 'hands2': (-0.7, -1.3, 1.3, 0, 0.3, 1.0, 50), 'front': (0, -5.0, 1.15, 0, 0, 1.05, 42), 'back': (0, 5.0, 1.15, 0, 0, 1.05, 42), 'side': (5.0, 0, 1.15, 0, 0, 1.05, 42), 'top': (0, -2.6, 4.4, 0, 0, .95, 42),
        'close': (0.25, -1.55, 1.55, 0, 0, 1.4, 60), 'closeb': (-0.25, 1.55, 1.55, 0, 0, 1.4, 60)}

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
pos = [(-3.0, 0.0), (-2.0, 0.9), (-1.0, -0.2), (0.0, 0.7), (1.0, -0.3), (2.0, 0.8), (3.0, 0.0), (0.5, 2.0)]
for k, g in enumerate(glbs):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=g)
    new = [o for o in bpy.data.objects if o not in before]
    bx, by = pos[k % len(pos)]
    for o in new:
        if o.parent is None:
            o.location.x += bx; o.location.y += by
    for o in new:
        if o.type == 'MESH':
            for m in o.data.materials: m.use_backface_culling = True
s = bpy.data.lights.new('s', 'SUN'); s.energy = 3.2; so = bpy.data.objects.new('s', s); sc.collection.objects.link(so); so.rotation_euler = (math.radians(78), 0, math.radians(-62))
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.6, .63, .68, 1); w.node_tree.nodes['Background'].inputs[1].default_value = 0.8
sc.render.engine = 'CYCLES'; sc.cycles.samples = 32; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False
sc.render.resolution_x = res; sc.render.resolution_y = int(res * 0.42)
sc.view_settings.view_transform = 'Standard'
cam = bpy.data.cameras.new('c'); cam.lens = 24; co = bpy.data.objects.new('c', cam); sc.collection.objects.link(co); sc.camera = co
co.location = (0.0, -5.0 - 0.0, 1.45); co.rotation_euler = (mathutils.Vector((0, 0, 1.0)) - mathutils.Vector(co.location)).to_track_quat('-Z', 'Y').to_euler()
sc.render.filepath = out; bpy.ops.render.render(write_still=True)
