"""Blender (bpy, Cycles CPU) preview of a glb with backface culling emulated in the shader.
Usage: python preview.py model.glb out.png view [W H samples]. view: ground | above | side | close:x,y,z,tx,ty,tz"""
import sys, math, bpy
from mathutils import Vector
glb, out, view = sys.argv[1:4]
W = int(sys.argv[4]) if len(sys.argv) > 4 else 1280
H = int(sys.argv[5]) if len(sys.argv) > 5 else 800
SAMP = int(sys.argv[6]) if len(sys.argv) > 6 else 48
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=glb)
import os
LIFT = float(os.environ.get('LIFT', 0))
for o in bpy.context.selected_objects:
    o.location.z += LIFT
# emulate backface culling: back faces become fully transparent
for m in bpy.data.materials:
    nt = m.node_tree
    outn = next(n for n in nt.nodes if n.type == "OUTPUT_MATERIAL")
    src = outn.inputs["Surface"].links[0].from_socket
    geo = nt.nodes.new("ShaderNodeNewGeometry"); tr = nt.nodes.new("ShaderNodeBsdfTransparent"); mix = nt.nodes.new("ShaderNodeMixShader")
    nt.links.new(geo.outputs["Backfacing"], mix.inputs[0]); nt.links.new(src, mix.inputs[1]); nt.links.new(tr.outputs[0], mix.inputs[2])
    nt.links.new(mix.outputs[0], outn.inputs["Surface"])
# ground plane
bpy.ops.mesh.primitive_plane_add(size=80, location=(0, 0, 0))
g = bpy.context.object; gm = bpy.data.materials.new("ground"); gm.use_nodes = True
gm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.20, 0.17, 0.10, 1); gm.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 1
g.data.materials.append(gm); g.location = (0, 0, -0.02)  # blender z-up; glb imported with Y-up converted to Z-up
# sun + sky
w = bpy.data.worlds.new("w"); bpy.context.scene.world = w; w.use_nodes = True
bg = w.node_tree.nodes["Background"]; bg.inputs[0].default_value = (0.55, 0.68, 0.85, 1); bg.inputs[1].default_value = 0.9
sun = bpy.data.lights.new("sun", "SUN"); sun.energy = 4.0; sun.angle = math.radians(3)
so = bpy.data.objects.new("sun", sun); bpy.context.collection.objects.link(so)
so.rotation_euler = (math.radians(float(os.environ.get("SUN_EL", 52))), 0, math.radians(float(os.environ.get("SUN_AZ", -35))))
cam = bpy.data.cameras.new("c"); co = bpy.data.objects.new("c", cam); bpy.context.collection.objects.link(co)
bpy.context.scene.camera = co
cam.lens = 35
# glb Y-up -> blender Z-up with X same, glb Z -> blender -Y. front (+Z glb) = -Y blender
views = {"ground": ((6, -17, 1.7), (0, 0, 2.6)), "above": ((14, -22, 16), (0, 0, 2.5)), "side": ((-24, -3, 6), (0, 0, 3)),
         "back": ((-8, 20, 6), (0, 0, 3)), "top": ((0.1, -0.1, 30), (0, 0, 0))}
if view.startswith("close:"):
    v = [float(x) for x in view[6:].split(",")]; loc, tgt = tuple(v[:3]), tuple(v[3:])
else:
    loc, tgt = views[view]
co.location = loc
d = Vector(tgt) - Vector(loc); co.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
sc = bpy.context.scene
sc.render.engine = "CYCLES"; sc.cycles.samples = SAMP; sc.cycles.device = "CPU"; sc.cycles.use_denoising = True
sc.render.resolution_x = W; sc.render.resolution_y = H; sc.render.filepath = out
sc.view_settings.view_transform = "Standard"
sc.cycles.max_bounces = 4; sc.cycles.transparent_max_bounces = 8
bpy.ops.render.render(write_still=True)
