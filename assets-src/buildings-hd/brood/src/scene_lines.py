"""scene_lines.py OUTDIR PICTURE: banks and ditches in bent, stretched and side-by-side lines, with the ground cut away over the ditch. A Blender check render, not the game."""
import bpy, sys, math, os
from mathutils import Vector
D, O = sys.argv[1:3]; bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; MT = {}
def mat(n):
    if n in MT: return MT[n]
    m = bpy.data.materials.new(n); m.use_nodes = True; nt = m.node_tree; b = nt.nodes['Principled BSDF']; N = nt.nodes.new; L = nt.links.new
    def tx(k, d=0): t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{D}/{n}/{k}.png'); t.image.colorspace_settings.name = 'Non-Color' if d else 'sRGB'; return t.outputs[0]
    x = N('ShaderNodeMix'); x.data_type = 'RGBA'; x.blend_type = 'MULTIPLY'; x.inputs[7].default_value = (.018, .098, .48, 1); L(tx('albedo'), x.inputs[6]); L(tx('team', 1), x.inputs[0]); L(x.outputs[2], b.inputs['Base Color']); s = N('ShaderNodeSeparateColor'); L(tx('orm', 1), s.inputs[0]); L(s.outputs[1], b.inputs['Roughness'])
    q = N('ShaderNodeNormalMap'); L(tx('normal', 1), q.inputs['Color']); L(q.outputs[0], b.inputs['Normal']); L(tx('emissive'), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1.5; MT[n] = m; return m
def put(n, x, y, turn=0, look=''):
    bpy.ops.import_scene.gltf(filepath=f'{D}/{n}/{n}{look}_lod0.glb'); o = bpy.context.selected_objects[0]; o.data.materials.clear(); o.data.materials.append(mat(n)); o.rotation_mode = 'XYZ'; o.location = (x, y, 0); o.rotation_euler = (0, 0, math.radians(turn)); return o
def line(n, pts, looks=('',), end='_end', at=0):
    """Straight pieces along a bent line as the game lays them: one a tile, turned to the line, stretched, .05 overlap; an end piece closes it."""
    i = at
    for a, b in zip(pts, pts[1:]):
        d = Vector(b) - Vector(a); k = max(1, round(d.length / 1.2)); s = d.length / k; tn = math.degrees(math.atan2(d.y, d.x)) - 90; LINES.append((n, a, b))
        for j in range(k):
            p = Vector(a) + d * ((j + .5) / k); e = b is pts[-1] and j == k - 1; o = put(n, p.x, p.y, tn + 180 * e, end if e else looks[i % len(looks)]); o.scale = (1, s + .05, 1); i += 1
LINES = []
def bend(cx, cy, r, a0, a1, k): return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / k)), cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / k))) for i in range(k + 1)]
line('spoil-bank', [(-7, 3.4), (-1, 3.4)] + bend(-1, -.6, 4, 90, 30, 4)[1:] + [(4.4, -1.6)], ('', '_b', '', '_damaged', '_b'))
line('gnawed-ditch', [(-7, .6), (-3, .6)] + bend(-3, -2.4, 3, 90, 20, 4)[1:], ('', '', '_full', '_full', '_damaged-full'))
# three lines side by side, and a causeway
for x, k, tn in ((-5.5, 'side', 0), (-4.5, 'middle', 0), (-3.5, 'side', 180)):
    for j in range(4): put('gnawed-ditch', x, -5.5 + j, tn, f'_{k}-full' if j < 2 else f'_{k}')
    LINES.append(('gnawed-ditch', (x, -6.5), (x, -1.5)))
for x, a, b in ((-5.5, 'side-end', 'side-end-b'), (-4.5, 'middle-end', 'middle-end'), (-3.5, 'side-end-b', 'side-end')): put('gnawed-ditch', x, -1.5, 180, f'_{b}'); put('gnawed-ditch', x, -6.5, 0, f'_{a}-full')
for j in range(4): put('gnawed-ditch', 1 + j, -4.6, 90, '_causeway' if j == 2 else '_full')
LINES.append(('gnawed-ditch', (.5, -4.6), (4.5, -4.6)))
C = [l for l in LINES if l[0] == 'gnawed-ditch']; vs, fs = [], []; h = .05
def cut(x, y):
    for _, a, b in C:
        a, b, p = Vector(a), Vector(b), Vector((x, y)); d = b - a; q = max(0, min(1, (p - a).dot(d) / d.dot(d)))
        if (a + d * q - p).length < .56: return True
for i in range(-260, 260):
    for j in range(-200, 260):
        x, y = i * h, j * h
        if not cut(x + h / 2, y + h / 2): k = len(vs); vs += [(x, y, 0), (x + h, y, 0), (x + h, y + h, 0), (x, y + h, 0)]; fs.append((k, k + 1, k + 2, k + 3))
g = bpy.data.meshes.new('g'); g.from_pydata(vs, [], fs); o = bpy.data.objects.new('g', g); sc.collection.objects.link(o); m = bpy.data.materials.new('gm'); m.use_nodes = True; m.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.12, .13, .07, 1); g.materials.append(m)
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.55, .65, .8, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .6
l = bpy.data.objects.new('s', bpy.data.lights.new('s', 'SUN')); l.data.energy = 4.2; l.data.angle = .02; l.rotation_euler = (.8, .35, -.5); sc.collection.objects.link(l)
c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(c); sc.camera = c; c.data.lens = 46; c.location = (0, -15, 14); c.rotation_euler = (Vector((-.8, -1.8, 0)) - c.location).to_track_quat('-Z', 'Y').to_euler()
sc.render.engine = 'CYCLES'; sc.cycles.samples = 28; sc.cycles.use_denoising = True; sc.render.resolution_x, sc.render.resolution_y = 1760, 990; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; sc.render.filepath = os.path.abspath(O); bpy.ops.render.render(write_still=True)
