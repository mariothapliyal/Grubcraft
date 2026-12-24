"""Cycles render of exported glbs with their PBR textures (Blender render, not the game).
python render_tex.py out.png res view1,view2 glb1 [glb2 ...]  (glbs are placed side by side along X per view)"""
import os, sys, math, bpy, mathutils
from PIL import Image
out, res, views = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(',')
glbs = sys.argv[4:]
CAMS = {'hz1': (0.9, -1.9, 1.5, 0, -0.85, 1.1, 45), 'hz2': (-0.9, -1.9, 1.5, 0, -0.85, 1.1, 45), 'face': (0.35, -1.5, 1.75, 0, -0.45, 1.6, 40), 'shoL': (1.0, -0.7, 1.45, 0.17, 0, 1.38, 50), 'shoB': (-0.5, 0.9, 1.55, 0.0, 0, 1.38, 55), 'far5': (1.8, -4.6, 1.9, 0, 0, 1.1, 38), 'face5': (0.6, -1.4, 1.75, 0, -0.3, 1.58, 55), 'eyes': (0.05, -0.45, 1.64, 0, 0, 1.6, 60), 'head': (0.12, -1.0, 1.62, 0, 0, 1.52, 85), 'headfront': (0.0, -1.0, 1.55, 0, 0, 1.52, 85), 'shoulders': (0.2, -1.5, 1.5, 0, 0, 1.42, 70), 'hands': (0.55, -1.5, 1.45, 0, 0.3, 1.05, 50), 'hands2': (-0.7, -1.3, 1.3, 0, 0.3, 1.0, 50), 'front': (0, -5.0, 1.15, 0, 0, 1.05, 42), 'back': (0, 5.0, 1.15, 0, 0, 1.05, 42), 'side': (5.0, 0, 1.15, 0, 0, 1.05, 42), 'top': (0, -2.6, 4.4, 0, 0, .95, 42),
        'close': (0.25, -1.55, 1.55, 0, 0, 1.4, 60), 'closeb': (-0.25, 1.55, 1.55, 0, 0, 1.4, 60)}
ims = []
for g in glbs:
    for vw in views:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=g)
        sc = bpy.context.scene
        for o in bpy.data.objects:
            if o.type == 'MESH':
                for m in o.data.materials:
                    m.use_backface_culling = True
        s = bpy.data.lights.new('s', 'SUN'); s.energy = 3.2; so = bpy.data.objects.new('s', s); sc.collection.objects.link(so); so.rotation_euler = (math.radians(50), 0, math.radians(-30)) if not os.environ.get('LOWSIDE') else (math.radians(78), 0, math.radians(-62))
        w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.6, .63, .68, 1); w.node_tree.nodes['Background'].inputs[1].default_value = 1.0
        sc.render.engine = 'CYCLES'; sc.cycles.samples = 24; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False
        sc.render.resolution_x = res; sc.render.resolution_y = int(res * 1.3)
        sc.view_settings.view_transform = 'Standard'
        px, py, pz, tx, ty, tz, lens = tuple(float(x) for x in os.environ['CAM'].split(',')) if os.environ.get('CAM') else CAMS[vw]
        cam = bpy.data.cameras.new('c'); cam.lens = lens; co = bpy.data.objects.new('c', cam); sc.collection.objects.link(co); sc.camera = co
        co.location = (px, py, pz); co.rotation_euler = (mathutils.Vector((tx, ty, tz)) - mathutils.Vector((px, py, pz))).to_track_quat('-Z', 'Y').to_euler()
        fn = '/tmp/claude-0/work/_t.png'; sc.render.filepath = fn; bpy.ops.render.render(write_still=True); ims.append(Image.open(fn).convert('RGB'))
W = Image.new('RGB', (sum(i.width for i in ims), ims[0].height)); x = 0
for i in ims: W.paste(i, (x, 0)); x += i.width
W.save(out)
