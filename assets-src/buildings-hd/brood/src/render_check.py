"""Blender (Cycles) check renders of a building. Not the game.
    python render_check.py DIR NAME OUT.png [--looks ',-damaged'] [--views front,back,top,close] [--lods 0] [--res 700] [--grey] [--explode .5] [--red]
A soldier-sized post (1.6 m) stands beside it for scale. --red paints back faces red (a hole)."""
import argparse, math, sys, os, bpy
import numpy as np
from mathutils import Vector
from PIL import Image
a = argparse.ArgumentParser(); a.add_argument('dir'); a.add_argument('name'); a.add_argument('out'); a.add_argument('--looks', default=''); a.add_argument('--views', default='front,back,top,close'); a.add_argument('--lods', default='0'); a.add_argument('--res', type=int, default=700)
a.add_argument('--grey', action='store_true'); a.add_argument('--red', action='store_true'); a.add_argument('--team', default='2458b8'); a.add_argument('--spp', type=int, default=20); a.add_argument('--cols', type=int, default=2); a.add_argument('--explode', type=float, default=0); a.add_argument('--post', action='store_true'); a.add_argument('--ground', type=float, default=0)
a.add_argument('--line', action='store_true', help='stand the looks side by side in one picture'); a = a.parse_args(); D = os.path.abspath(f'{a.dir}/{a.name}')
bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
m = bpy.data.materials.new('chk'); m.use_nodes = True; nt = m.node_tree; L = nt.links; b = nt.nodes['Principled BSDF']; N = nt.nodes.new
def tex(k, data=False):
    t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{D}/{k}.png'); t.image.colorspace_settings.name = 'Non-Color' if data else 'sRGB'; return t.outputs[0]
if a.grey: b.inputs['Base Color'].default_value = (.35, .35, .35, 1); b.inputs['Roughness'].default_value = .5
else:
    t = N('ShaderNodeMix'); t.data_type = 'RGBA'; t.blend_type = 'MULTIPLY'; c = [(int(a.team[i:i + 2], 16) / 255) ** 2.2 for i in (0, 2, 4)]; t.inputs[7].default_value = (*c, 1)
    L.new(tex('albedo'), t.inputs[6]); L.new(tex('team', True), t.inputs[0]); ao = N('ShaderNodeSeparateColor'); L.new(tex('orm', True), ao.inputs[0]); L.new(t.outputs[2], b.inputs['Base Color']); L.new(ao.outputs[1], b.inputs['Roughness']); L.new(ao.outputs[2], b.inputs['Metallic'])
    nm = N('ShaderNodeNormalMap'); L.new(tex('normal', True), nm.inputs['Color']); L.new(nm.outputs[0], b.inputs['Normal']); L.new(tex('emissive'), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1.5
if a.red:
    g = N('ShaderNodeNewGeometry'); ms = N('ShaderNodeMixShader'); em = N('ShaderNodeEmission'); em.inputs[0].default_value = (1, 0, .02, 1); L.new(g.outputs['Backfacing'], ms.inputs[0]); L.new(b.outputs[0], ms.inputs[1]); L.new(em.outputs[0], ms.inputs[2]); L.new(ms.outputs[0], nt.nodes['Material Output'].inputs[0])
sc.render.engine = 'CYCLES'; sc.cycles.samples = a.spp; sc.cycles.use_denoising = True; sc.render.resolution_x = sc.render.resolution_y = a.res; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; bg = w.node_tree.nodes['Background']; bg.inputs[1].default_value = .8; sk = w.node_tree.nodes.new('ShaderNodeTexGradient'); mp = w.node_tree.nodes.new('ShaderNodeMapping'); tc = w.node_tree.nodes.new('ShaderNodeTexCoord'); mp.inputs['Rotation'].default_value = (0, math.radians(90), 0); mp.inputs['Location'].default_value = (.5, 0, 0); mp.inputs['Scale'].default_value = (.5, .5, .5)
rp = w.node_tree.nodes.new('ShaderNodeValToRGB'); rp.color_ramp.elements[0].color = (.16, .14, .11, 1); rp.color_ramp.elements[1].color = (.62, .75, .95, 1); e = rp.color_ramp.elements.new(.52); e.color = (.75, .74, .70, 1); e = rp.color_ramp.elements.new(.47); e.color = (.2, .17, .13, 1); wl = w.node_tree.links
for x, y in ((tc.outputs['Generated'], mp.inputs[0]), (mp.outputs[0], sk.inputs[0]), (sk.outputs[0], rp.inputs[0]), (rp.outputs[0], bg.inputs[0])): wl.new(x, y)
for n, e, r, s in (('k', 4.2, (.75, .25, -.6), .02), ('r', 1.6, (-1.0, .3, .5), .1)):
    l = bpy.data.objects.new(n, bpy.data.lights.new(n, 'SUN')); l.data.energy = e; l.data.angle = s; l.rotation_euler = r; sc.collection.objects.link(l)
def flat(n, me, col):
    o = bpy.data.objects.new(n, me); mt = bpy.data.materials.new(n); mt.use_nodes = True; p = mt.node_tree.nodes['Principled BSDF']; p.inputs[0].default_value = (*col, 1); p.inputs['Roughness'].default_value = .9; me.materials.append(mt); sc.collection.objects.link(o); return o
gm = bpy.data.meshes.new('g'); gm.from_pydata([(-60, -60, a.ground), (60, -60, a.ground), (60, 60, a.ground), (-60, 60, a.ground)], [], [(0, 1, 2, 3)]); flat('g', gm, (.13, .13, .07))
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera = cam; ims = []; cur = []; keep = set(sc.collection.all_objects); lo = hi = None
def load(look, lod, at=0.0):
    global lo, hi
    if look == '_pieces':
        k = 1; new = []
        while os.path.exists(f'{D}/{a.name}_piece{k}_lod{lod}.glb'):
            bpy.ops.import_scene.gltf(filepath=f'{D}/{a.name}_piece{k}_lod{lod}.glb'); o = bpy.context.selected_objects[0]; bpy.context.view_layer.update(); c = sum((o.matrix_world @ Vector(q) for q in o.bound_box), Vector()) / 8; o.location += c * a.explode; new.append(o); k += 1
    else: bpy.ops.import_scene.gltf(filepath=f'{D}/{a.name}{look}_lod{lod}.glb'); new = [o for o in bpy.data.objects if o not in keep and o not in cur]
    for o in new:
        if o.type == 'MESH': o.data.materials.clear(); o.data.materials.append(m)
        if at: o.location.x += at
    cur.extend(new); bpy.context.view_layer.update(); P = np.array([o.matrix_world @ Vector(c) for o in new if o.type == 'MESH' for c in o.bound_box]); return P.min(0), P.max(0)
def shoot(views):
    c = (lo + hi) / 2; c[2] = hi[2] * .46; R = max(np.linalg.norm(hi - lo) / 2, .5)
    for v in views:
        d, k, t = {'front': ((.62, -1, .55), 1.0, c), 'back': ((-.7, 1, .6), 1.0, c), 'side': ((1, .02, .25), 1.0, c), 'wall': ((1, -.62, .6), 1.0, c), 'wallin': ((-1, -.62, .6), 1.0, c), 'top': ((.01, -.25, 1), 1.0, c), 'play': ((0, -1, 1.05), 2.4, c), 'close': ((-.5, -1, .5), .5, c + np.array([-.1, -.25, .05]) * (hi - lo)), 'eye': ((-.35, -1, .10), .8, c), 'end': ((0, -1, .12), 1, c), 'closeb': ((.8, .6, .5), .5, c + np.array([.2, .1, .1]) * (hi - lo))}[v]
        d = np.array(d) / np.linalg.norm(d); cam.data.lens = 60; p = c * 0 + t + d * R * k * 3.55; cam.location = p; cam.rotation_euler = (Vector(t) - Vector(p)).to_track_quat('-Z', 'Y').to_euler(); sc.render.filepath = f'{a.out}.tmp.png'; bpy.ops.render.render(write_still=True); ims.append(Image.open(sc.render.filepath).convert('RGB').copy())
LK = a.looks.split(',')
if a.line:
    x = 0; B = []
    for lod in a.lods.split(','):
        for l in LK: q = load(l, lod, x); wd = 1.25 * (q[1][0] - q[0][0]); B.append(q); x += wd + .3
    lo = np.min([q[0] for q in B], 0); hi = np.max([q[1] for q in B], 0); shoot(a.views.split(','))
else:
    for l in LK:
        for lod in a.lods.split(','):
            for o in cur: bpy.data.objects.remove(o)
            cur.clear(); lo, hi = load(l, lod); po = None
            if a.post: bpy.ops.mesh.primitive_cylinder_add(radius=.22, depth=1.6, location=(hi[0] + .6, lo[1], .8)); po = bpy.context.object; cur.append(po)
            shoot(a.views.split(','))
k = min(a.cols, len(ims)); r = a.res; Z = Image.new('RGB', (r * k, r * ((len(ims) + k - 1) // k)))
for i, im in enumerate(ims): Z.paste(im, ((i % k) * r, (i // k) * r))
Z.save(a.out); os.remove(f'{a.out}.tmp.png')
