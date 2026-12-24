"""Blender check renders of kit pieces (not the game).  shots.py DIR NAME OUT.png [--res 420] [--cols 6] [--dir x,y,z] [--lod 0] LOOK[*N[@dx,dy,deg]]... : one picture a look; a+b+c stands looks together."""
import argparse, bpy, os, re, numpy as np
from mathutils import Vector
from PIL import Image, ImageDraw
a = argparse.ArgumentParser(); a.add_argument('dir'); a.add_argument('name'); a.add_argument('out'); a.add_argument('looks', nargs='+'); a.add_argument('--res', type=int, default=420); a.add_argument('--cols', type=int, default=6); a.add_argument('--dir_', '--dir', dest='d', default='.8,-1,.75'); a.add_argument('--lod', type=int, default=0); a.add_argument('--spp', type=int, default=10); a.add_argument('--ground', type=float, default=None); a.add_argument('--zoom', type=float, default=1); a.add_argument('--water', action='store_true'); a = a.parse_args()
bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; mats = {}
def mat(D):
    if D in mats: return mats[D]
    m = bpy.data.materials.new(D); m.use_nodes = True; nt = m.node_tree; L = nt.links; b = nt.nodes['Principled BSDF']; N = nt.nodes.new
    def tex(k, data=False): t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{D}/{k}.png'); t.image.colorspace_settings.name = 'Non-Color' if data else 'sRGB'; return t.outputs[0]
    t = N('ShaderNodeMix'); t.data_type = 'RGBA'; t.blend_type = 'MULTIPLY'; t.inputs[7].default_value = (.018, .098, .48, 1); L.new(tex('albedo'), t.inputs[6]); L.new(tex('team', True), t.inputs[0]); ao = N('ShaderNodeSeparateColor'); L.new(tex('orm', True), ao.inputs[0]); L.new(t.outputs[2], b.inputs['Base Color']); L.new(ao.outputs[1], b.inputs['Roughness'])
    nm = N('ShaderNodeNormalMap'); L.new(tex('normal', True), nm.inputs['Color']); L.new(nm.outputs[0], b.inputs['Normal']); L.new(tex('emissive'), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1.5
    g = N('ShaderNodeNewGeometry'); ms = N('ShaderNodeMixShader'); em = N('ShaderNodeEmission'); em.inputs[0].default_value = (1, 0, .02, 1); L.new(g.outputs['Backfacing'], ms.inputs[0]); L.new(b.outputs[0], ms.inputs[1]); L.new(em.outputs[0], ms.inputs[2]); L.new(ms.outputs[0], nt.nodes['Material Output'].inputs[0]); mats[D] = m; return m
sc.render.engine = 'CYCLES'; sc.cycles.samples = a.spp; sc.cycles.use_denoising = True; sc.render.resolution_x = sc.render.resolution_y = a.res; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.55, .6, .66, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .8
for e, r in ((4.2, (.75, .25, -.6)), (1.6, (-1.0, .3, .5))): l = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); l.data.energy = e; l.rotation_euler = r; sc.collection.objects.link(l)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(cam); sc.camera = cam; cam.data.lens = 60; ims = []; keep = set(sc.objects)
if a.ground is not None:
    me = bpy.data.meshes.new('g'); q = a.ground; me.from_pydata([(-60, -60, q), (60, -60, q), (60, 60, q), (-60, 60, q)], [], [(0, 1, 2, 3)]); o = bpy.data.objects.new('g', me); m = bpy.data.materials.new('g'); m.use_nodes = True; p = m.node_tree.nodes['Principled BSDF']; p.inputs[0].default_value = (.02, .05, .06, 1) if a.water else (.13, .13, .07, 1); p.inputs['Roughness'].default_value = .15 if a.water else .9; me.materials.append(m); sc.collection.objects.link(o); keep.add(o)
def load(item):
    m = re.match(r'(?:([\w-]+):)?([^@]*)(?:@([-\d.]+),([-\d.]+)(?:,([-\d.]+))?(?:,([-\d.]+))?)?$', item); n, l, x, y, r, z = m.groups(); n = n or a.name; D = f'{a.dir}/{n}'; l = '' if l in ('', 'full') else '_' + l
    g = set(sc.objects); bpy.ops.import_scene.gltf(filepath=f'{D}/{n}{l}_lod{a.lod}.glb')
    for o in set(sc.objects) - g:
        o.data.materials.clear(); o.data.materials.append(mat(D)); o.rotation_mode = 'XYZ'; o.rotation_euler = (0, 0, np.radians(float(r or 0))); o.location = (float(x or 0), float(y or 0), float(z or 0))
for look in a.looks:
    for o in set(sc.objects) - keep: bpy.data.objects.remove(o)
    for i in look.split('+'): load(i)
    bpy.context.view_layer.update(); P = np.array([o.matrix_world @ Vector(c) for o in set(sc.objects) - keep for c in o.bound_box]); lo, hi = P.min(0), P.max(0); c = (lo + hi) / 2; R = np.linalg.norm(hi - lo) / 2
    d = np.array([float(x) for x in a.d.split(',')]); d /= np.linalg.norm(d); p = c + d * R * 3.5 / a.zoom; cam.location = p; cam.rotation_euler = (Vector(c) - Vector(p)).to_track_quat('-Z', 'Y').to_euler(); sc.render.filepath = a.out + '.t.png'; bpy.ops.render.render(write_still=True); im = Image.open(sc.render.filepath).convert('RGB').copy(); ImageDraw.Draw(im).text((6, 4), look[:60], fill=(255, 255, 255)); ims.append(im)
k = min(a.cols, len(ims)); r = a.res; Z = Image.new('RGB', (r * k, r * ((len(ims) + k - 1) // k)))
for i, im in enumerate(ims): Z.paste(im, ((i % k) * r, (i // k) * r))
Z.save(a.out); os.remove(a.out + '.t.png')
