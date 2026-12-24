# Shared render stage: lights, ground, camera. Import into scripts.
import bpy, math, os
from mathutils import Vector

def stage(target=(0,0,0.9), dist=4.2, az=-35, el=8, lens=55, res=(900,1100), samples=64, ground=True):
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = samples
    sc.cycles.use_denoising = True
    sc.render.resolution_x, sc.render.resolution_y = res
    sc.render.film_transparent = False
    sc.view_settings.view_transform = 'AgX'
    sc.view_settings.look = 'AgX - Medium High Contrast'
    w = bpy.data.worlds.new('W'); sc.world = w; w.use_nodes = True
    bg = w.node_tree.nodes['Background']; bg.inputs[0].default_value = (0.03,0.033,0.04,1); bg.inputs[1].default_value = 1.0
    if os.environ.get('SKY'): bg.inputs[0].default_value = (0.35, 0.6, 1.0, 1); bg.inputs[1].default_value = 3.0
    if ground:
        bpy.ops.mesh.primitive_plane_add(size=40, location=(0,0,0))
        g = bpy.context.object; m = bpy.data.materials.new('Ground'); m.use_nodes = True
        b = m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value = (0.025,0.023,0.02,1); b.inputs['Roughness'].default_value = 0.95
        g.data.materials.append(m)
    def light(name, kind, loc, energy, color, size=1.0):
        d = bpy.data.lights.new(name, kind); d.energy = energy; d.color = color
        if kind == 'AREA': d.size = size
        o = bpy.data.objects.new(name, d); sc.collection.objects.link(o); o.location = loc
        o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat('-Z','Y').to_euler()
        return o
    light('Key', 'AREA', (-3.5,-3.0,4.2), 900, (1.0,0.86,0.70), 2.0)
    light('Rim', 'AREA', (3.0,2.6,2.6), 700, (0.62,0.75,1.0), 1.5)
    light('Fill', 'AREA', (1.5,-4.5,1.6), 60, (0.8,0.85,1.0), 4.0)
    cam_d = bpy.data.cameras.new('Cam'); cam_d.lens = lens
    cam = bpy.data.objects.new('Cam', cam_d); sc.collection.objects.link(cam); sc.camera = cam
    a, e = math.radians(az), math.radians(el)
    cam.location = Vector(target) + Vector((math.sin(a)*math.cos(e), -math.cos(a)*math.cos(e), math.sin(e)))*dist
    cam.rotation_euler = (Vector(target) - cam.location).to_track_quat('-Z','Y').to_euler()
    return cam

def import_char(path):
    bpy.ops.import_scene.gltf(filepath=path)
    arm = [o for o in bpy.data.objects if o.type == 'ARMATURE'][0]
    for o in list(bpy.data.objects):
        if o.name.startswith('Icosphere'): bpy.data.objects.remove(o)
    return arm

def pose(arm, action, frame):
    arm.animation_data_create()
    arm.animation_data.action = bpy.data.actions[action]
    try:
        arm.animation_data.action_slot = bpy.data.actions[action].slots[0]
    except Exception: pass
    bpy.context.scene.frame_set(frame)

def render(path):
    bpy.context.scene.render.filepath = path
    bpy.ops.render.render(write_still=True)
