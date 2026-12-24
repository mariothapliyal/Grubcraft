"""Look at a glb: show.py out.png file.glb view[,...] ; a view is az:el:zoom:x:y:z[:clip:time] (offsets in metres, glTF axes)."""
import bpy, sys, math, os
from mathutils import Vector
import numpy as np
a = sys.argv[1:]; out, glb, views = a[0], a[1], a[2:]; R = int(os.environ.get('RES', 700))
bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath=glb)
for o in list(bpy.data.objects):
    if o.name.startswith('Icosphere'): bpy.data.objects.remove(o)
arm = next((o for o in bpy.data.objects if o.type == 'ARMATURE'), None); ms = [o for o in bpy.data.objects if o.type == 'MESH']; s = bpy.context.scene
if arm and arm.animation_data:
    for t in list(arm.animation_data.nla_tracks): arm.animation_data.nla_tracks.remove(t)
if 'CLAY' in os.environ:
    M = bpy.data.materials.new('c'); M.use_nodes = True; b = M.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value = (.25, .22, .2, 1); b.inputs['Roughness'].default_value = .5
    for o in ms: o.data.materials.clear(); o.data.materials.append(M)
s.render.engine = 'CYCLES'; s.cycles.samples = int(os.environ.get('SPP', 24)); s.cycles.use_denoising = True; w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True
w.node_tree.nodes['Background'].inputs[0].default_value = (.5, .6, .75, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .55
for e, r, c in ((4.2, (.9, .15, .7), (1, .93, .82)), (1.6, (1.1, 0, 3.6), (.8, .9, 1))):
    L = bpy.data.lights.new('s', 'SUN'); L.energy = e; L.angle = .06; L.color = c; o = bpy.data.objects.new('s', L); o.rotation_euler = r; s.collection.objects.link(o)
g = bpy.data.meshes.new('g'); zf = min((o.matrix_world @ Vector(c)).z for o in ms for c in o.bound_box); g.from_pydata([(-30, -30, zf), (30, -30, zf), (30, 30, zf), (-30, 30, zf)], [], [(0, 1, 2, 3)]); go = bpy.data.objects.new('g', g); s.collection.objects.link(go); gm = bpy.data.materials.new('g'); gm.use_nodes = True; gm.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = (.22, .21, .17, 1); g.materials.append(gm)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); s.collection.objects.link(cam); s.camera = cam; cam.data.lens = 85; s.render.resolution_x = s.render.resolution_y = R; s.view_settings.view_transform = 'AgX'; s.view_settings.look = 'AgX - Medium High Contrast'; ims = []
for i, v in enumerate(views):
    q = v.split(':'); az, el, zoom, x, y, z = [float(k) for k in q[:6]]; az, el = math.radians(az), math.radians(el)
    if arm:
        if len(q) > 6:
            act = bpy.data.actions[q[6]]; arm.data.pose_position = 'POSE'; arm.animation_data_create(); arm.animation_data.action = act
            if act.slots: arm.animation_data.action_slot = act.slots[0]
            f = act.frame_range[0] + float(q[7]) * (act.frame_range[1] - act.frame_range[0]); s.frame_set(int(f))
        else: arm.data.pose_position = 'REST'
    d = Vector((math.sin(az) * math.cos(el), -math.cos(az) * math.cos(el), math.sin(el))); c = Vector((x, -z, y)); cam.location = c + d * zoom * 85 / 36; cam.rotation_euler = (-d).to_track_quat('-Z', 'Y').to_euler()
    s.render.filepath = f'{out}.{i}.png'; bpy.ops.render.render(write_still=True); ims.append(s.render.filepath)
from PIL import Image
n = len(ims); c = min(n, int(os.environ.get('COLS', 3))); W = Image.new('RGB', (R * c, R * math.ceil(n / c)))
for i, p in enumerate(ims): W.paste(Image.open(p).convert('RGB'), (R * (i % c), R * (i // c))); os.remove(p)
W.save(out)
