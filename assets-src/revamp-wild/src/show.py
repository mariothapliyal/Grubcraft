"""python show.py OUT.png W H cam 'path.glb[@clip:time][,x,z,turn,scale]' ...   cam = az,el,dist,targety,lens
Blender render of finished files (not the game)."""
import sys, math, os
import bpy
from mathutils import Vector, Matrix
out, W, H, cam = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), [float(x) for x in sys.argv[4].split(',')]
bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
for it in sys.argv[5:]:
    q = it.split(','); path, _, cl = q[0].partition('@'); v = [float(a) for a in q[1:5]]; x, z, t, k = (v + [0, 0, 0, 1][len(v):])
    before = set(bpy.data.objects); acts = set(bpy.data.actions); bpy.ops.import_scene.gltf(filepath=path); new = [o for o in bpy.data.objects if o not in before]
    for o in new:
        if o.type == 'MESH' and o.name.startswith('Icosphere'): o.hide_render = True
        if o.type == 'ARMATURE':
            for tr in (o.animation_data.nla_tracks if o.animation_data else []): tr.mute = True
            if cl:
                n, tm = cl.split(':'); a = [a for a in bpy.data.actions if a not in acts and (a.name.split('.')[0].split('_')[0] == n or a.name.startswith(n + '_') or a.name.split('.')[0] == n)][0]; o.animation_data.action = a
                if a.slots: o.animation_data.action_slot = a.slots[0]
                f = float(tm) * a.frame_range[1]; sc.frame_set(int(f)); pose = {b.name: b.matrix_basis.copy() for b in o.pose.bones}; o.animation_data_clear()
                for b in o.pose.bones: b.matrix_basis = pose[b.name]
            elif o.animation_data: o.animation_data_clear()
        if o.parent is None: o.matrix_world = Matrix.Translation((x, -z, 0)) @ Matrix.Rotation(math.radians(t), 4, 'Z') @ Matrix.Scale(k, 4) @ o.matrix_world
grey = os.environ.get('GREY'); wire = os.environ.get('WIRE')
if grey:
    m = bpy.data.materials.new('g'); m.use_nodes = True; m.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = (.5, .5, .5, 1); sc.view_layers[0].material_override = m
if not os.environ.get('NOGROUND'):
    bpy.ops.mesh.primitive_plane_add(size=400); g = bpy.context.object; gm = bpy.data.materials.new('ground'); gm.use_nodes = True; b = gm.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value = (.115, .13, .055, 1); b.inputs['Roughness'].default_value = 1; g.data.materials.append(gm)
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; bg = w.node_tree.nodes['Background']; bg.inputs[0].default_value = (.55, .68, .9, 1); bg.inputs[1].default_value = .55
s = bpy.data.objects.new('s', bpy.data.lights.new('s', 'SUN')); s.data.energy = 4.2; s.data.angle = .02; s.data.color = (1, .9, .76); s.rotation_euler = (math.radians(52), 0, math.radians(float(os.environ.get('SUN', 40)))); sc.collection.objects.link(s)
az, el, d, ty, lens = cam; a, e = math.radians(az), math.radians(el); v = Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e))); c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(c)
tx = float(os.environ.get('TX', 0)); tz = float(os.environ.get('TZ', 0)); c.location = Vector((tx, -tz, ty)) + v * d; c.rotation_euler = (-v).to_track_quat('-Z', 'Y').to_euler(); c.data.lens = lens; sc.camera = c
sc.render.engine = 'CYCLES'; sc.cycles.samples = int(os.environ.get('SPP', 12)); sc.cycles.use_denoising = True; sc.cycles.max_bounces = 3; sc.cycles.use_adaptive_sampling = True; sc.render.resolution_x, sc.render.resolution_y = W, H; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; sc.render.filepath = out
bpy.ops.render.render(write_still=True)
