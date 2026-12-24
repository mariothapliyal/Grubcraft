"""Blender (Cycles) check renders of a creature glb. Not the game.
    python render_check.py DIR NAME OUT.png [--lod 0] [--views front,back,...] [--clip Walk:8 ...] [--res 700] [--grey] [--team 2f6fd0]
Red faces are back faces: seeing one means a hole or a flipped face."""
import argparse, math, sys, os, bpy
import numpy as np
from mathutils import Vector
from PIL import Image
a = argparse.ArgumentParser(); a.add_argument('dir'); a.add_argument('name'); a.add_argument('out'); a.add_argument('--lod', type=int, default=0); a.add_argument('--views', default='front,side,back,top')
a.add_argument('--clip', nargs='*', default=[]); a.add_argument('--res', type=int, default=700); a.add_argument('--grey', action='store_true'); a.add_argument('--team', default='2458b8'); a.add_argument('--spp', type=int, default=24); a.add_argument('--cols', type=int, default=2)
a.add_argument('--scale', type=float, default=1); a = a.parse_args()
V = {'front': ((1.5, -4, 1.7), (0, 0, .7), 62), 'side': ((4.6, .1, 1.0), (0, 0, .7), 66), 'back': ((-2.0, 4, 2.0), (0, .1, .6), 62), 'top': ((.01, -.6, 5), (0, .1, .6), 62), 'under': ((1.2, -2.2, -2.6), (0, .1, .6), 56),
     'dead': ((0, -4.6, 1.1), (0, 0, .75), 66), 'head': ((.75, -2.3, 1.5), (.02, -.55, 1.0), 85), 'shield': ((-.7, -2.4, 1.0), (-.42, -.7, .83), 110), 'shell': ((1.4, 2.0, 1.9), (.1, .4, .8), 85), 'leg': ((2.6, -.9, .8), (.58, .25, .42), 95),
     'neck': ((1.9, -.3, 1.9), (.1, -.05, .95), 95), 'play': ((0, -9, 9), (0, 0, .5), 70), 'q': ((2.6, -3.2, 1.9), (0, 0, .65), 60), 'tall': ((2.2, -6.2, 3.6), (0, 0, 1.02), 50), 'tallb': ((-3, 5.6, 3.6), (0, 0, 1.02), 50), 'mouth': ((1.6, -5.2, 4.2), (0, 0, 2.6), 85), 'nape': ((-2.2, 4.2, 4.6), (0, .1, 2.5), 80), 'long': ((8, -2.5, 3.2), (0, 1.5, 1.3), 62), 'site': ((1.0, -3.0, 2.6), (0, 0, .1), 60), 'site2': ((1.2, -1.3, .9), (.1, 0, .1), 50), 'inner': ((-.2, -2.0, 2.4), (0, -.4, .95), 80)}
bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath=f'{a.dir}/{a.name}_lod{a.lod}.glb')
o = max((x for x in bpy.data.objects if x.type == 'MESH'), key=lambda x: len(x.vertex_groups)); arm = next(x for x in bpy.data.objects if x.type == 'ARMATURE')
for x in list(bpy.data.objects):
    if x not in (o, arm): bpy.data.objects.remove(x)
m = bpy.data.materials.new('chk'); m.use_nodes = True; nt = m.node_tree; L = nt.links; b = nt.nodes['Principled BSDF']; N = nt.nodes.new
def tex(k, data=False):
    t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{os.path.abspath(a.dir)}/{k}.png'); t.image.colorspace_settings.name = 'Non-Color' if data else 'sRGB'; return t.outputs[0]
if a.grey: b.inputs['Base Color'].default_value = (.35, .35, .35, 1); b.inputs['Roughness'].default_value = .5
else:
    t = N('ShaderNodeMix'); t.data_type = 'RGBA'; t.blend_type = 'MULTIPLY'; c = [(int(a.team[i:i + 2], 16) / 255) ** 2.2 for i in (0, 2, 4)]; t.inputs[7].default_value = (*c, 1)
    L.new(tex('albedo'), t.inputs[6]); L.new(tex('team', True), t.inputs[0]); ao = N('ShaderNodeSeparateColor'); L.new(tex('orm', True), ao.inputs[0])
    L.new(t.outputs[2], b.inputs['Base Color']); L.new(ao.outputs[1], b.inputs['Roughness']); L.new(ao.outputs[2], b.inputs['Metallic'])
    nm = N('ShaderNodeNormalMap'); L.new(tex('normal', True), nm.inputs['Color']); L.new(nm.outputs[0], b.inputs['Normal']); L.new(tex('emissive'), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1.2
g = N('ShaderNodeNewGeometry'); ms = N('ShaderNodeMixShader'); em = N('ShaderNodeEmission'); em.inputs[0].default_value = (1, 0, .02, 1); L.new(g.outputs['Backfacing'], ms.inputs[0]); L.new(b.outputs[0], ms.inputs[1]); L.new(em.outputs[0], ms.inputs[2]); L.new(ms.outputs[0], nt.nodes['Material Output'].inputs[0])
o.data.materials.clear(); o.data.materials.append(m)
sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = a.spp; sc.cycles.use_denoising = True; sc.render.resolution_x = sc.render.resolution_y = a.res; sc.view_settings.view_transform = 'AgX'
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; bg = w.node_tree.nodes['Background']; bg.inputs[1].default_value = .75
gr = w.node_tree.nodes.new('ShaderNodeTexGradient'); mp = w.node_tree.nodes.new('ShaderNodeMapping'); tc = w.node_tree.nodes.new('ShaderNodeTexCoord'); mp.inputs['Rotation'].default_value = (0, math.radians(90), 0); mp.inputs['Location'].default_value = (.5, 0, 0); mp.inputs['Scale'].default_value = (.5, .5, .5)
rp = w.node_tree.nodes.new('ShaderNodeValToRGB'); rp.color_ramp.elements[0].color = (.16, .14, .11, 1); rp.color_ramp.elements[1].color = (.62, .75, .95, 1); e = rp.color_ramp.elements.new(.52); e.color = (.75, .74, .70, 1); e = rp.color_ramp.elements.new(.47); e.color = (.2, .17, .13, 1)
wl = w.node_tree.links; wl.new(tc.outputs['Generated'], mp.inputs[0]); wl.new(mp.outputs[0], gr.inputs[0]); wl.new(gr.outputs[0], rp.inputs[0]); wl.new(rp.outputs[0], bg.inputs[0])
for n, e, r, s in (('k', 4.0, (.75, .25, -.6), .02), ('r', 1.6, (-1.0, .3, .5), .1)):
    l = bpy.data.objects.new(n, bpy.data.lights.new(n, 'SUN')); l.data.energy = e; l.data.angle = s; l.rotation_euler = r; sc.collection.objects.link(l)
gm = bpy.data.meshes.new('g'); gm.from_pydata([(-20, -20, 0), (20, -20, 0), (20, 20, 0), (-20, 20, 0)], [], [(0, 1, 2, 3)]); go = bpy.data.objects.new('g', gm); gmat = bpy.data.materials.new('g'); gmat.use_nodes = True; gmat.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.16, .14, .10, 1); gmat.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = .9; gm.materials.append(gmat); sc.collection.objects.link(go)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera = cam; ims = []
for tr in arm.animation_data.nla_tracks if arm.animation_data else []: tr.mute = True
for cl in (a.clip or ['']):
    if cl:
        n, f = cl.split(':'); act = next(x for x in bpy.data.actions if x.name.split('_')[0] == n or x.name == n); arm.data.pose_position = 'POSE'; arm.animation_data.action = act; arm.animation_data.action_slot = act.slots[0]; sc.frame_set(int(f))
    else: arm.data.pose_position = 'REST'
    for v in a.views.split(','):
        p, t, lens = V[v]; p, t = [tuple(a.scale * x for x in q) for q in (p, t)]; cam.location = p; cam.data.lens = lens; cam.rotation_euler = (Vector(t) - Vector(p)).to_track_quat('-Z', 'Y').to_euler(); go.hide_render = v == 'under'
        sc.render.filepath = f'{a.out}.tmp.png'; bpy.ops.render.render(write_still=True); ims.append(Image.open(sc.render.filepath).convert('RGB').copy())
k = min(a.cols, len(ims)); r = a.res; S = Image.new('RGB', (r * k, r * ((len(ims) + k - 1) // k)))
for i, im in enumerate(ims): S.paste(im, ((i % k) * r, (i // k) * r))
S.save(a.out); os.remove(f'{a.out}.tmp.png')
