"""python sheet.py OUT.png CELLW CELLH SPP az[,el] dir:name:clip,clip... : rows of one person, one column a clip@time; 3D render of finished glbs"""
import sys, os, math
import bpy
from mathutils import Vector, Matrix
from PIL import Image, ImageDraw, ImageFont
def scene(w, h, spp):
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; bpy.ops.mesh.primitive_plane_add(size=60); g = bpy.data.materials.new('g'); g.use_nodes = True; b = g.node_tree.nodes['Principled BSDF']; b.inputs[0].default_value = (.20, .22, .15, 1); b.inputs['Roughness'].default_value = 1; bpy.context.object.data.materials.append(g)
    W = bpy.data.worlds.new('w'); sc.world = W; W.use_nodes = True; W.node_tree.nodes['Background'].inputs[0].default_value = (.62, .72, .9, 1); W.node_tree.nodes['Background'].inputs[1].default_value = .75; s = bpy.data.objects.new('s', bpy.data.lights.new('s', 'SUN')); s.data.energy = 3.8; s.data.angle = .06; s.data.color = (1, .93, .82); sc.collection.objects.link(s); c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(c); sc.camera = c
    sc.render.engine = 'CYCLES'; sc.cycles.samples = spp; sc.cycles.use_denoising = True; sc.cycles.max_bounces = 3; sc.render.resolution_x, sc.render.resolution_y = w, h; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; return sc, s, c
def person(path):
    acts = set(bpy.data.actions); old = set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=path); new = [o for o in bpy.data.objects if o not in old]; rig = next(o for o in new if o.type == 'ARMATURE')
    for o in new:
        if o.name.startswith('Icosphere'): o.hide_render = True
    for t in list(rig.animation_data.nla_tracks) if rig.animation_data else []: rig.animation_data.nla_tracks.remove(t)
    return rig, {a.name.split('.')[0].split('_')[0]: a for a in bpy.data.actions if a not in acts}
def pose(sc, rig, a, f):
    rig.animation_data.action = a
    if a.slots: rig.animation_data.action_slot = a.slots[0]
    x = a.frame_range[0] + f * (a.frame_range[1] - a.frame_range[0]); sc.frame_set(int(x), subframe=x % 1)
def cam(s, c, az, el, ty=.52, dist=4.2, lens=78, tz=0, tx=0):
    a, e = math.radians(az), math.radians(el); v = Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e))); c.location = Vector((tx, -tz, ty)) + v * dist; c.rotation_euler = (-v).to_track_quat('-Z', 'Y').to_euler(); c.data.lens = lens; s.rotation_euler = (math.radians(48), 0, a + math.radians(38))
if __name__ == '__main__':
    out, w, h, spp = sys.argv[1], *map(int, sys.argv[2:5]); views = [tuple(map(float, v.split(','))) for v in sys.argv[5].split('/')]; rows = sys.argv[6:]; lens = float(os.environ.get('LENS', 78)); ty = float(os.environ.get('TY', .52)); n = max(len(r.split('|')[1].split(',')) for r in rows); I = Image.new('RGB', (w * n, h * len(rows) * len(views)))
    d = ImageDraw.Draw(I)
    for i, r in enumerate(rows):
        path, clips = r.split('|'); sc, s, c = scene(w, h, spp); rig, A = person(path)
        for vi, v in enumerate(views):
            cam(s, c, v[0], v[1] if len(v) > 1 else 8, ty=ty, lens=lens)
            for j, k in enumerate(clips.split(',')):
                nme, f = k.split('@'); A.get(nme) and pose(sc, rig, A[nme], float(f)); t = f'/tmp/folk/_s{os.getpid()}.png'; sc.render.filepath = t; bpy.ops.render.render(write_still=True); I.paste(Image.open(t).convert('RGB'), (j * w, (i * len(views) + vi) * h)); os.environ.get('NOLABEL') or d.text((j * w + 6, (i * len(views) + vi) * h + 4), k, fill=(255, 255, 255))
    I.save(out)
