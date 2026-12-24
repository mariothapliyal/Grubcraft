"""Blender render of frames of a skinned glb clip (Blender render, not the game).
python render_clip.py out.png res glb clip frames(comma) view(front|side|three)"""
import sys, math, bpy, mathutils
from PIL import Image
out, res, glb, clip, frames, view = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4], [int(x) for x in sys.argv[5].split(',')], sys.argv[6]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=glb)
sc = bpy.context.scene
arm = [o for o in bpy.data.objects if o.type == 'ARMATURE'][0]
act = [a for a in bpy.data.actions if clip in a.name][0]
if arm.animation_data is None: arm.animation_data_create()
arm.animation_data.action = act
for o in bpy.data.objects:
    if o.type == 'MESH':
        for m in o.data.materials: m.use_backface_culling = True
s = bpy.data.lights.new('s', 'SUN'); s.energy = 3.2; so = bpy.data.objects.new('s', s); sc.collection.objects.link(so); so.rotation_euler = (math.radians(50), 0, math.radians(-30))
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.6, .63, .68, 1)
sc.render.engine = 'CYCLES'; sc.cycles.samples = 16; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False
sc.render.resolution_x = res; sc.render.resolution_y = int(res * 1.25); sc.view_settings.view_transform = 'Standard'
cam = bpy.data.cameras.new('c'); cam.lens = 45; co = bpy.data.objects.new('c', cam); sc.collection.objects.link(co); sc.camera = co
pos, tgt = {'front': ((0, -4.6, 1.2), (0, 0, 1.0)), 'side': ((4.6, 0, 1.2), (0, 0, 1.0)), 'close': ((-1.5, -1.9, 1.4), (0, 0.4, 1.1)), 'closeb': ((1.6, -1.4, 1.0), (0, 0.5, 1.05)), 'feet': ((0, -2.2, 0.5), (0, 0, 0.35)), 'head': ((0, -1.2, 1.7), (0, 0, 1.58)), 'hand': ((0.5, -1.4, 1.5), (0, -0.62, 1.05)), 'hand2': ((-0.6, -1.3, 1.4), (0, -0.62, 1.05))}[view]
co.location = pos; co.rotation_euler = (mathutils.Vector(tgt) - mathutils.Vector(pos)).to_track_quat('-Z', 'Y').to_euler()
ims = []
for f in frames:
    sc.frame_set(f)
    sc.render.filepath = '/tmp/claude-0/work/_c.png'; bpy.ops.render.render(write_still=True); ims.append(Image.open('/tmp/claude-0/work/_c.png').convert('RGB'))
W = Image.new('RGB', (sum(i.width for i in ims), ims[0].height)); x = 0
for i in ims: W.paste(i, (x, 0)); x += i.width
W.save(out)
print('actions', [(a.name, a.frame_range[:]) for a in bpy.data.actions])
