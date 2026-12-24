"""Blender check sheet of a prop folder: every look side by side. Not the game. Red = a back face shows; --red 2 leaves them out, as the game does.
    python prop_check.py DIR OUT.png [--lod 0] [--looks a,b] [--res 420] [--cols 4] [--az 35] [--el 25] [--zoom 1] [--team b81c14] [--same]"""
import argparse, math, os, json, bpy
from mathutils import Vector
from PIL import Image
a = argparse.ArgumentParser(); a.add_argument('dir'); a.add_argument('out'); a.add_argument('--lod', type=int, default=0); a.add_argument('--looks', default=''); a.add_argument('--res', type=int, default=420); a.add_argument('--cols', type=int, default=4); a.add_argument('--az', type=float, default=35); a.add_argument('--el', type=float, default=22); a.add_argument('--zoom', type=float, default=1); a.add_argument('--team', default='2458b8'); a.add_argument('--spp', type=int, default=20); a.add_argument('--same', action='store_true'); a.add_argument('--red', type=int, default=1); a = a.parse_args()
bpy.ops.wm.read_factory_settings(use_empty=True); names = [n for n in json.load(open(a.dir + '/facts.json')) if not a.looks or n in a.looks.split(',')]
m = bpy.data.materials.new('chk'); m.use_nodes = True; nt = m.node_tree; L = nt.links; b = nt.nodes['Principled BSDF']; N = nt.nodes.new
def tex(k, data=False): t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{os.path.abspath(a.dir)}/{k}.png'); t.image.colorspace_settings.name = 'Non-Color' if data else 'sRGB'; return t.outputs[0]
t = N('ShaderNodeMix'); t.data_type = 'RGBA'; t.blend_type = 'MULTIPLY'; t.inputs[7].default_value = (*[(int(a.team[i:i + 2], 16) / 255) ** 2.2 for i in (0, 2, 4)], 1); L.new(tex('albedo'), t.inputs[6]); L.new(tex('team', True), t.inputs[0]); s = N('ShaderNodeSeparateColor'); L.new(tex('orm', True), s.inputs[0]); L.new(t.outputs[2], b.inputs['Base Color']); L.new(s.outputs[1], b.inputs['Roughness']); L.new(s.outputs[2], b.inputs['Metallic'])
nm = N('ShaderNodeNormalMap'); L.new(tex('normal', True), nm.inputs['Color']); L.new(nm.outputs[0], b.inputs['Normal']); L.new(tex('emissive'), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1.5
if a.red: g = N('ShaderNodeNewGeometry'); ms = N('ShaderNodeMixShader'); em = N('ShaderNodeEmission' if a.red == 1 else 'ShaderNodeBsdfTransparent'); em.inputs[0].default_value = (1, 0, .02, 1) if a.red == 1 else (1, 1, 1, 1); L.new(g.outputs['Backfacing'], ms.inputs[0]); L.new(b.outputs[0], ms.inputs[1]); L.new(em.outputs[0], ms.inputs[2]); L.new(ms.outputs[0], nt.nodes['Material Output'].inputs[0])
sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = a.spp; sc.cycles.use_denoising = True; sc.render.resolution_x = sc.render.resolution_y = a.res; sc.view_settings.view_transform = 'AgX'
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.55, .62, .72, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .7
for n, e, r in (('k', 4.0, (.75, .25, -.6)), ('r', 1.4, (-1.0, .3, .5))): l = bpy.data.objects.new(n, bpy.data.lights.new(n, 'SUN')); l.data.energy = e; l.data.angle = .03; l.rotation_euler = r; sc.collection.objects.link(l)
gm = bpy.data.meshes.new('g'); gm.from_pydata([(-20, -20, 0), (20, -20, 0), (20, 20, 0), (-20, 20, 0)], [], [(0, 1, 2, 3)]); go = bpy.data.objects.new('g', gm); q = bpy.data.materials.new('g'); q.use_nodes = True; q.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.16, .14, .10, 1); q.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = .9; gm.materials.append(q); sc.collection.objects.link(go)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera = cam; cam.data.lens = 60; cam.data.clip_start = .01; ims = []; R = []
def load(n): old = set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=f'{a.dir}/{n}_lod{a.lod}.glb'); return [o for o in bpy.data.objects if o not in old]
def ext(ob): c = [o.matrix_world @ Vector(x) for o in ob if o.type == 'MESH' for x in o.bound_box]; lo = Vector([min(p[i] for p in c) for i in range(3)]); hi = Vector([max(p[i] for p in c) for i in range(3)]); return lo, hi
big = max((ext(o)[1] - ext(o)[0]).length for o in [load(n) for n in names]) if a.same else 0
for o in [o for o in bpy.data.objects if o.type in ('MESH', 'EMPTY') and o.name != 'g']: bpy.data.objects.remove(o)
for n in names:
    ob = load(n)
    for o in ob:
        if o.type == 'MESH': o.data.materials.clear(); o.data.materials.append(m)
    bpy.context.view_layer.update(); lo, hi = ext(ob); go.location.z = min(lo.z, 0) if lo.z < -.03 and hi.z > .01 and (lo.z + hi.z) < hi.z * .8 else 0; c = (lo + hi) / 2; d = (big or (hi - lo).length) * 1.75 / a.zoom; az, el = math.radians(a.az), math.radians(a.el)
    cam.location = c + Vector((math.sin(az) * math.cos(el), -math.cos(az) * math.cos(el), math.sin(el))) * d; cam.rotation_euler = (c - cam.location).to_track_quat('-Z', 'Y').to_euler(); sc.render.filepath = a.out + '.tmp.png'; bpy.ops.render.render(write_still=True); ims.append(Image.open(sc.render.filepath).convert('RGB').copy())
    for o in ob: bpy.data.objects.remove(o)
k = min(a.cols, len(ims)); S = Image.new('RGB', (a.res * k, a.res * ((len(ims) + k - 1) // k)))
for i, im in enumerate(ims): S.paste(im, ((i % k) * a.res, (i // k) * a.res))
S.save(a.out); os.remove(a.out + '.tmp.png')
