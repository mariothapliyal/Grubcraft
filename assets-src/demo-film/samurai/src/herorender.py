"""python herorender.py glb out.png [W H samples] -- film camera: 3.6 m away, 1.1 m high, front-left, low sun behind his right shoulder.
Blender (Cycles CPU) render, not the game."""
import bpy, sys, math, os
from mathutils import Vector
glb, out = sys.argv[sys.argv.index('--') + 1:][:2] if '--' in sys.argv else sys.argv[1:3]
args = sys.argv[sys.argv.index('--') + 3:] if '--' in sys.argv else sys.argv[3:]
W, H, S = (int(args[0]), int(args[1]), int(args[2])) if len(args) >= 3 else (1400, 1050, 64)
cam_az = float(os.environ.get('CAM_AZ', 40)); cam_h = float(os.environ.get('CAM_H', 1.1)); cam_d = float(os.environ.get('CAM_D', 3.6))
tgt = [float(v) for v in os.environ.get('TGT', '0,1.4,0.15').split(',')]
bpy.ops.wm.read_factory_settings(use_empty=True)
for _g in glb.split(','):
    bpy.ops.import_scene.gltf(filepath=_g)
sc = bpy.context.scene
if os.environ.get('GREY'):
    for m in bpy.data.materials:
        if m.use_nodes:
            bsdf = next((n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED'), None)
            if bsdf:
                for l in list(m.node_tree.links):
                    if l.to_node == bsdf and l.to_socket.name in ('Base Color', 'Normal', 'Roughness', 'Metallic'):
                        m.node_tree.links.remove(l)
                bsdf.inputs['Base Color'].default_value = (0.62, 0.62, 0.62, 1); bsdf.inputs['Roughness'].default_value = 0.55; bsdf.inputs['Metallic'].default_value = 0.0
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'; sc.cycles.samples = S
try:
    sc.cycles.use_denoising = True
except Exception:
    pass
sc.render.resolution_x, sc.render.resolution_y = W, H
# glTF +Y up, +Z fwd -> blender: (x, -z, y)
def B(x, y, z): return Vector((x, -z, y))
# ground: wet mud
bpy.ops.mesh.primitive_plane_add(size=40, location=(0, 0, 0))
g = bpy.context.object
mat = bpy.data.materials.new('mud'); mat.use_nodes = True
bs = mat.node_tree.nodes['Principled BSDF']
bs.inputs['Base Color'].default_value = (0.045, 0.034, 0.025, 1); bs.inputs['Roughness'].default_value = 0.35
g.data.materials.append(mat)
# world: dim cold overcast sky after storm
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True
bg = w.node_tree.nodes['Background']; bg.inputs['Color'].default_value = (0.30, 0.36, 0.45, 1); bg.inputs['Strength'].default_value = 0.55
# low sun behind his right shoulder (his right = -x, behind = -z), warm
sun = bpy.data.lights.new('sun', 'SUN'); sun.energy = 3.6; sun.color = (1.0, 0.62, 0.34); sun.angle = math.radians(2.5)
so = bpy.data.objects.new('sun', sun); sc.collection.objects.link(so)
d = B(0.55, 0.20, 0.80)    # direction towards the sun
so.rotation_euler = (-d).to_track_quat('-Z', 'Y').to_euler()
# fire from the left / front: orange area light
fl = bpy.data.lights.new('fire', 'AREA'); fl.energy = 260; fl.color = (1.0, 0.42, 0.14); fl.size = 1.6
fo = bpy.data.objects.new('fire', fl); sc.collection.objects.link(fo); fo.location = B(2.6, 0.9, 1.2)
fo.rotation_euler = (B(0, 1.1, 0.1) - fo.location).to_track_quat('-Z', 'Y').to_euler()
# camera
az = math.radians(cam_az)
cp = B(tgt[0] + cam_d * math.sin(az), cam_h, tgt[2] + cam_d * math.cos(az))
if os.environ.get('CAMPOS'): cp = B(*[float(v) for v in os.environ['CAMPOS'].split(',')])
cd = bpy.data.cameras.new('cam'); cd.lens = float(os.environ.get('LENS', 62)); cd.sensor_width = 36
co = bpy.data.objects.new('cam', cd); sc.collection.objects.link(co); sc.camera = co; co.location = cp
co.rotation_euler = (B(*tgt) - cp).to_track_quat('-Z', 'Y').to_euler()
sc.render.filepath = out
sc.view_settings.view_transform = 'Filmic' if 'Filmic' in [v.name for v in sc.view_settings.bl_rna.properties['view_transform'].enum_items] else 'Standard'
bpy.ops.render.render(write_still=True)
